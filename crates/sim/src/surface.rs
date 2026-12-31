//! The surface of the world, as one function of world position: height,
//! water, soil or bare rock, trees and wild plants. World position is
//! `region * REGION_TILES + tile`. A colony's ground and the pictures of
//! the land are both read from here, so they cannot differ.

use crate::atlas::{Water, hash, layered};
use crate::{Atlas, Biome, CHUNK, Flora, PlantKind};
use std::collections::VecDeque;

/// Chunks a side of one region: twice the largest play area.
pub const REGION_CHUNKS: i32 = 32;
/// Tiles a side of one region.
pub const REGION_TILES: i32 = REGION_CHUNKS * CHUNK;
/// The most levels any ground stands above water.
const MOST_LEVELS: i32 = 12;
/// Size of the hills, in tiles between noise lattice points.
const HILL_CELL: f32 = 40.0;
/// Most of a sapling-free surface a forest covers at the start.
const MAX_TREE_CHANCE: f32 = 0.3;
/// The flat ground the embark needs around its start: citizens stand on
/// the first row, supplies on the rows below.
pub(crate) const CAMP: (i32, i32, i32) = (3, 0, 3);
/// Dry tiles a square needs to be settled: the camp's own.
const ROOM: usize = ((2 * CAMP.0 + 1) * (CAMP.1 + CAMP.2 + 1)) as usize;
/// How far, as a share of a region, noise bends the lines between lands.
const BIOME_WARP: f32 = 0.75;
/// Size of those bends, in tiles.
const BIOME_BEND: f32 = 420.0;
/// Share of the way between two region middles over which each keeps its
/// own land unmixed.
const HEARTLAND: f32 = 0.2;
/// A tile is under the sea or a lake when the share of water around it is
/// above this, moved by up to `COAST_WOBBLE` by noise. It stays between
/// the 0.25 a water region touching only a corner gives, so that shows no
/// shore, and the 0.5 at a shared edge, so a water neighbour always does.
const COAST: f32 = 0.36;
const COAST_WOBBLE: f32 = 0.1;
/// How far, as a share of a region, a coast bulges or bays.
const COAST_SWING: f32 = 0.45;
/// Size of those bends, in tiles.
const COAST_BEND: f32 = 384.0;
/// Share of a region about the middle of a shared edge where no headland
/// stands.
const HOLD: f32 = 0.3;
/// Share of a region next to one that must stay dry over which the swing dies
/// out.
const BAY_FADE: f32 = 0.35;
/// Half the width of a river, in tiles.
const RIVER_HALF: f32 = 1.5;
/// How far a river swings from the straight line, at most.
const MEANDER: f32 = 80.0;

/// One column of the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Column {
    /// Levels the ground stands above water.
    pub level: u8,
    pub water: bool,
    /// Levels of soil over the stone; 0 is bare rock.
    pub soil: u8,
    /// A slope up to higher dry ground beside it.
    pub ramp: bool,
    pub tree: bool,
    pub plant: Option<PlantKind>,
}

/// A rectangle of the surface, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub width: usize,
    pub height: usize,
    pub columns: Vec<Column>,
}

impl Surface {
    pub fn at(&self, x: usize, y: usize) -> Column {
        self.columns[y * self.width + x]
    }
}

/// The surface of one play area as it will be founded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Square {
    /// Tiles a side.
    pub size: i32,
    pub columns: Vec<Column>,
    /// Middle of the first row of the embark's camp.
    pub camp: (i32, i32),
}

impl Square {
    pub fn at(&self, x: i32, y: i32) -> Column {
        self.columns[(y * self.size + x) as usize]
    }
}

/// The corner, in chunks, of the square in the middle of a region.
pub fn middle_corner(chunks: i32) -> (i32, i32) {
    let c = (REGION_CHUNKS - chunks) / 2;
    (c, c)
}

/// What a region's ground is like at its middle.
#[derive(Debug, Clone, Copy)]
struct Land {
    relief: f32,
    soil: f32,
    bare: f32,
    trees: f32,
    flora: Flora,
}

impl Land {
    /// A sea or lake region lies under water but for the shore it shares
    /// with the land beside it, which looks like that land, lying low.
    fn of(atlas: &Atlas, x: u32, y: u32) -> Land {
        if !atlas.get(x, y).biome.is_water() {
            return Land::inland(atlas, x, y);
        }
        let near = |c: u32| c.saturating_sub(1)..=(c + 1).min(atlas.size - 1);
        let mut shore: Option<(Land, f32)> = None;
        for ny in near(y) {
            for nx in near(x).filter(|&nx| !atlas.get(nx, ny).biome.is_water()) {
                let land = Land::inland(atlas, nx, ny);
                shore = Some(match shore {
                    None => (land, 1.0),
                    Some((sum, n)) => (Land::mix(sum, land, 1.0 / (n + 1.0)), n + 1.0),
                });
            }
        }
        let land = shore.map_or_else(|| Land::inland(atlas, x, y), |(land, _)| land);
        Land {
            relief: 1.0,
            ..land
        }
    }

    fn inland(atlas: &Atlas, x: u32, y: u32) -> Land {
        let region = atlas.get(x, y);
        let terrain = region.biome.terrain();
        let flora = Flora::at(region.biome, region.temperature);
        Land {
            relief: terrain.relief as f32,
            soil: terrain.soil as f32,
            bare: f32::from(u8::from(terrain.bare_tops)),
            trees: (atlas.site(x, y).trees as f32 / 200.0).min(MAX_TREE_CHANCE),
            flora,
        }
    }

    fn mix(a: Land, b: Land, t: f32) -> Land {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Land {
            relief: m(a.relief, b.relief),
            soil: m(a.soil, b.soil),
            bare: m(a.bare, b.bare),
            trees: m(a.trees, b.trees),
            flora: Flora {
                grass: m(a.flora.grass, b.flora.grass),
                shrub: m(a.flora.shrub, b.flora.shrub),
                berry: m(a.flora.berry, b.flora.berry),
                apple: m(a.flora.apple, b.flora.apple),
                pear: m(a.flora.pear, b.flora.pear),
            },
        }
    }
}

/// The regions around a window, with what is needed of each.
struct Around {
    x0: i64,
    y0: i64,
    width: i64,
    land: Vec<Land>,
    /// 1 for sea and lake, else 0.
    water: Vec<f32>,
    /// Land with water at a corner only, which shows no shore.
    dry: Vec<bool>,
}

impl Around {
    /// The regions from `lo` to `hi`, both counted, the atlas's edge
    /// repeated past it.
    fn new(atlas: &Atlas, lo: (i64, i64), hi: (i64, i64)) -> Around {
        let max = i64::from(atlas.size) - 1;
        let width = hi.0 - lo.0 + 1;
        let cells: Vec<(u32, u32)> = (lo.1..=hi.1)
            .flat_map(|y| (lo.0..=hi.0).map(move |x| (x, y)))
            .map(|(x, y)| (x.clamp(0, max) as u32, y.clamp(0, max) as u32))
            .collect();
        let sea = |x: i64, y: i64| {
            let cell = |v: i64| v.clamp(0, max) as u32;
            atlas.get(cell(x), cell(y)).biome.is_water()
        };
        let dry = cells
            .iter()
            .map(|&(x, y)| {
                let (x, y) = (i64::from(x), i64::from(y));
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                let corners = [(1, 1), (-1, 1), (1, -1), (-1, -1)];
                !sea(x, y)
                    && !beside.iter().any(|&(dx, dy)| sea(x + dx, y + dy))
                    && corners.iter().any(|&(dx, dy)| sea(x + dx, y + dy))
            })
            .collect();
        Around {
            dry,
            x0: lo.0,
            y0: lo.1,
            width,
            land: cells.iter().map(|&(x, y)| Land::of(atlas, x, y)).collect(),
            water: cells
                .iter()
                .map(|&(x, y)| f32::from(u8::from(atlas.get(x, y).biome.is_water())))
                .collect(),
        }
    }

    /// The four regions whose middles surround `(u, v)`, counted in regions
    /// from the middle of the first, and how far between them it lies.
    fn corners(&self, u: f32, v: f32) -> ([usize; 4], f32, f32) {
        let (ix, iy) = (u.floor(), v.floor());
        let at = |dx: i64, dy: i64| {
            ((iy as i64 + dy - self.y0) * self.width + ix as i64 + dx - self.x0) as usize
        };
        ([at(0, 0), at(1, 0), at(0, 1), at(1, 1)], u - ix, v - iy)
    }

    fn land(&self, u: f32, v: f32) -> Land {
        let ([a, b, c, d], tx, ty) = self.corners(u, v);
        let ease = |t: f32| smooth(((t - HEARTLAND) / (1.0 - 2.0 * HEARTLAND)).clamp(0.0, 1.0));
        let (tx, ty) = (ease(tx), ease(ty));
        let top = Land::mix(self.land[a], self.land[b], tx);
        let bottom = Land::mix(self.land[c], self.land[d], tx);
        Land::mix(top, bottom, ty)
    }

    /// Whether land and water both lie within `reach` of `(u, v)`.
    fn coastal(&self, u: f32, v: f32, reach: f32) -> bool {
        let at = [
            (0.0, 0.0),
            (-1.0, -1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ];
        let shares = at.map(|(x, y)| self.water(u + x * reach, v + y * reach));
        shares.iter().any(|&s| s > 0.0) && shares.iter().any(|&s| s < 1.0)
    }

    /// How freely bays may reach at `(u, v)`: not at all in or on the edge
    /// of a region that must stay dry, fully a short way off.
    fn bays(&self, u: f32, v: f32) -> f32 {
        // In regions from the west edge of the first, not its middle.
        let (u, v) = (u + 0.5, v + 0.5);
        let (ix, iy) = (u.floor() as i64, v.floor() as i64);
        let mut open = 1.0f32;
        for (y, x) in (iy - 1..=iy + 1).flat_map(|y| (ix - 1..=ix + 1).map(move |x| (y, x))) {
            if self.dry[((y - self.y0) * self.width + x - self.x0) as usize] {
                let off = |at: f32, c: i64| (c as f32 - at).max(at - c as f32 - 1.0).max(0.0);
                open = open.min(off(u, x).hypot(off(v, y)) / BAY_FADE);
            }
        }
        open
    }

    /// The share of sea or lake around `(u, v)`.
    fn water(&self, u: f32, v: f32) -> f32 {
        let ([a, b, c, d], tx, ty) = self.corners(u, v);
        let (tx, ty) = (smooth(tx), smooth(ty));
        let w = &self.water;
        let top = w[a] + (w[b] - w[a]) * tx;
        let bottom = w[c] + (w[d] - w[c]) * tx;
        top + (bottom - top) * ty
    }
}

/// 1 at the middle of an edge two regions share, 0 well away from any.
/// `(u, v)` is in regions, whole numbers at their middles.
fn held(u: f32, v: f32) -> f32 {
    let between = |a: f32, b: f32| (a - a.floor() - 0.5).hypot(b - b.round());
    (2.0 - between(u, v).min(between(v, u)) * 2.0 / HOLD).clamp(0.0, 1.0)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 fixed by a tile of the world.
fn roll(seed: u64, layer: u64, x: i64, y: i64) -> f32 {
    (hash(seed, layer, x, y) >> 40) as f32 / (1u64 << 24) as f32
}

/// Where a river crosses the edge between two neighbouring regions, in
/// world tiles. Both sides work out the same point.
fn crossing(atlas: &Atlas, a: (i64, i64), b: (i64, i64)) -> (f32, f32) {
    let size = i64::from(atlas.size);
    let (i, j) = (a.1 * size + a.0, b.1 * size + b.0);
    let tiles = i64::from(REGION_TILES);
    let off = tiles / 4 + (hash(atlas.seed, 9002, i.min(j), i.max(j)) % (tiles as u64 / 2)) as i64;
    let (x, y) = if a.1 == b.1 {
        (a.0.max(b.0) * tiles, a.1 * tiles + off)
    } else {
        (a.0 * tiles + off, a.1.max(b.1) * tiles)
    };
    (x as f32, y as f32)
}

/// Where the rivers of a region meet: near its middle, and in the middle of
/// the sea or a lake.
fn hub(atlas: &Atlas, (x, y): (i64, i64)) -> (f32, f32) {
    let tiles = i64::from(REGION_TILES);
    let jitter = |k: u64| {
        if atlas.get(x as u32, y as u32).biome.is_water() {
            0
        } else {
            (hash(atlas.seed, 9003 + k, x, y) % 64) as i64 - 32
        }
    };
    (
        (x * tiles + tiles / 2 + jitter(0)) as f32,
        (y * tiles + tiles / 2 + jitter(1)) as f32,
    )
}

/// One stretch of river, `key` setting how it winds.
struct Stretch {
    from: (f32, f32),
    to: (f32, f32),
    key: i64,
}

/// The stretches of river in one region: from each edge water comes in by
/// to the hub, and from the hub out towards the region it drains into.
fn stretches(atlas: &Atlas, (x, y): (i64, i64), out: &mut Vec<Stretch>) {
    let size = i64::from(atlas.size);
    let index = y * size + x;
    let region = atlas.get(x as u32, y as u32);
    let sea = region.biome.is_water();
    for (k, (dx, dy)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
        let (nx, ny) = (x + dx, y + dy);
        if nx < 0 || ny < 0 || nx >= size || ny >= size {
            continue;
        }
        let other = atlas.get(nx as u32, ny as u32);
        if i64::from(other.down) != index || (ny * size + nx) == index {
            continue;
        }
        // A river also starts where a lake overflows.
        if other.river || (region.river && other.biome.is_water()) {
            out.push(Stretch {
                from: crossing(atlas, (nx, ny), (x, y)),
                to: hub(atlas, (x, y)),
                key: index * 8 + k as i64,
            });
        }
    }
    let down = i64::from(region.down);
    if region.river && !sea && down != index {
        out.push(Stretch {
            from: hub(atlas, (x, y)),
            to: crossing(atlas, (x, y), (down % size, down / size)),
            key: index * 8 + 4,
        });
    }
}

/// Marks the columns of a window that a stretch of river covers.
fn paint(
    atlas: &Atlas,
    s: &Stretch,
    origin: (i64, i64),
    (width, height): (i64, i64),
    step: i64,
    wet: &mut [bool],
) {
    let (dx, dy) = (s.to.0 - s.from.0, s.to.1 - s.from.1);
    let length = (dx * dx + dy * dy).sqrt();
    let swing = MEANDER.min(length * 0.35);
    let pad = swing + RIVER_HALF + 1.0;
    let (ox, oy) = (origin.0 as f32, origin.1 as f32);
    let (right, bottom) = (ox + (width * step) as f32, oy + (height * step) as f32);
    if s.from.0.min(s.to.0) - pad > right
        || s.from.0.max(s.to.0) + pad < ox
        || s.from.1.min(s.to.1) - pad > bottom
        || s.from.1.max(s.to.1) + pad < oy
    {
        return;
    }
    let steps = (length * 6.0) as i32 + 1;
    let mut mark = |x: i64, y: i64| {
        let (x, y) = (x - origin.0, y - origin.1);
        if x >= 0 && y >= 0 && x / step < width && y / step < height {
            wet[(y / step * width + x / step) as usize] = true;
        }
    };
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let n = layered(
            atlas.seed,
            212,
            t * length,
            (s.key % 4096) as f32 * 97.0,
            96.0,
            2,
        );
        // Still at both ends, so stretches meet where they are meant to.
        let side = (n - 0.5) * 2.0 * swing * 4.0 * t * (1.0 - t) / length;
        let (px, py) = (s.from.0 + dx * t - dy * side, s.from.1 + dy * t + dx * side);
        let (cx, cy) = (px.floor() as i64, py.floor() as i64);
        if step > 1 {
            mark(cx, cy);
            continue;
        }
        for ty in cy - 2..=cy + 2 {
            for tx in cx - 2..=cx + 2 {
                let (ex, ey) = (tx as f32 + 0.5 - px, ty as f32 + 0.5 - py);
                if ex * ex + ey * ey <= RIVER_HALF * RIVER_HALF {
                    mark(tx, ty);
                }
            }
        }
    }
}

/// Lowers levels until none stands more than one above the four beside it.
/// Two sweeps give the lowest of `h(q) + |p - q|` over every `q`.
fn slope(levels: &mut [u8], width: usize) {
    let height = levels.len() / width;
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if x > 0 {
                levels[i] = levels[i].min(levels[i - 1] + 1);
            }
            if y > 0 {
                levels[i] = levels[i].min(levels[i - width] + 1);
            }
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let i = y * width + x;
            if x + 1 < width {
                levels[i] = levels[i].min(levels[i + 1] + 1);
            }
            if y + 1 < height {
                levels[i] = levels[i].min(levels[i + width] + 1);
            }
        }
    }
}

impl Atlas {
    /// `width` by `height` columns of the world's surface from the world
    /// tile `origin`, one every `step` tiles.
    ///
    /// At `step` 1 this is the ground itself. Coarser, each column is the
    /// tile in the middle of its cell, any river through the cell shows,
    /// and slopes are not lowered or marked as ramps: that needs every tile.
    pub fn surface(&self, origin: (i64, i64), width: usize, height: usize, step: i32) -> Surface {
        assert!(step >= 1 && width > 0 && height > 0);
        let step = i64::from(step);
        // Far enough out that no ground further off can lower ground inside,
        // or the ramp beside it.
        let margin = if step == 1 {
            i64::from(MOST_LEVELS) + 1
        } else {
            0
        };
        let origin_out = (origin.0 - margin, origin.1 - margin);
        let w = width as i64 + 2 * margin;
        let h = height as i64 + 2 * margin;
        let tiles = i64::from(REGION_TILES);
        let region = |t: i64| t.div_euclid(tiles);
        // Two regions more each way, for blending and the bent border lines.
        let around = Around::new(
            self,
            (region(origin_out.0) - 2, region(origin_out.1) - 2),
            (
                region(origin_out.0 + w * step) + 2,
                region(origin_out.1 + h * step) + 2,
            ),
        );
        let seed = self.seed;
        let len = (w * h) as usize;
        let mut wet = vec![false; len];
        let mut lands = Vec::with_capacity(len);
        let mut levels = vec![0u8; len];
        let spot = |i: i64| {
            (
                origin_out.0 + (i % w) * step + step / 2,
                origin_out.1 + (i / w) * step + step / 2,
            )
        };
        for i in 0..w * h {
            let (x, y) = spot(i);
            let (fx, fy) = (x as f32, y as f32);
            let (u, v) = (fx / tiles as f32 - 0.5, fy / tiles as f32 - 0.5);
            // Nothing bends at a region's middle, so that it stays itself.
            let out = 2.0 * (u - u.round()).abs().max((v - v.round()).abs());
            let warp = |layer| {
                let n = layered(seed, layer, fx, fy, BIOME_BEND, 4);
                ((n - 0.5) * 3.0).clamp(-1.0, 1.0) * BIOME_WARP * out.sqrt()
            };
            lands.push(around.land(u + warp(210), v + warp(213)));
            let mut share = around.water(u, v);
            // Bays and headlands, so that a row of sea regions is no ruled
            // line. The middle of each shared edge is held, so a water
            // neighbour keeps its shore, and a region's own middle barely
            // moves.
            let reach = around.bays(u, v) * COAST_SWING * out.sqrt();
            if reach > 0.0 && around.coastal(u, v, reach) {
                let swing = |layer| {
                    let n = layered(seed, layer, fx, fy, COAST_BEND, 4);
                    ((n - 0.5) * 4.0).clamp(-1.0, 1.0) * reach
                };
                let swung = around.water(u + swing(217), v + swing(218));
                share = swung + (share.max(swung) - swung) * held(u, v);
            }
            // The coast noise is only worth making where it decides.
            wet[i as usize] = share > COAST + COAST_WOBBLE
                || share > COAST - COAST_WOBBLE && {
                    let n = layered(seed, 211, fx, fy, 160.0, 5);
                    share > COAST + ((n - 0.5) * 4.0).clamp(-1.0, 1.0) * COAST_WOBBLE
                };
        }
        self.rivers(origin_out, (w, h), step, &mut wet);
        for i in 0..w * h {
            let (x, y) = spot(i);
            if wet[i as usize] {
                continue;
            }
            // Octaves pile up near the middle; spread them back out.
            let n = layered(seed, 200, x as f32, y as f32, HILL_CELL, 3);
            let n = ((n - 0.5) * 2.2 + 0.5).clamp(0.0, 1.0);
            levels[i as usize] = (n * lands[i as usize].relief + 0.5) as u8;
        }
        if step == 1 {
            slope(&mut levels, w as usize);
        }
        let mut columns = Vec::with_capacity(width * height);
        for row in 0..height as i64 {
            for col in 0..width as i64 {
                let i = (row + margin) * w + col + margin;
                let (x, y) = spot(i);
                let i = i as usize;
                let (land, level, water) = (lands[i], levels[i], wet[i]);
                let ramp = step == 1
                    && [i - 1, i + 1, i - w as usize, i + w as usize]
                        .iter()
                        .any(|&n| !wet[n] && levels[n] > level);
                let soil = self.soil(&land, level, x, y);
                let grows = !water && !ramp && soil > 0;
                let tree = grows && roll(seed, 9004, x, y) < land.trees * self.grove(x, y);
                let plant = (grows && !tree)
                    .then(|| land.flora.pick(roll(seed, 9005, x, y)))
                    .flatten();
                columns.push(Column {
                    level,
                    water,
                    soil,
                    ramp,
                    tree,
                    plant,
                });
            }
        }
        Surface {
            width,
            height,
            columns,
        }
    }

    /// Marks the columns of a window that any river covers.
    fn rivers(&self, origin: (i64, i64), (w, h): (i64, i64), step: i64, wet: &mut [bool]) {
        let tiles = i64::from(REGION_TILES);
        let region = |t: i64| t.div_euclid(tiles);
        let max = i64::from(self.size) - 1;
        let mut courses = Vec::new();
        let last = (region(origin.0 + w * step), region(origin.1 + h * step));
        for y in (region(origin.1) - 1).max(0)..=(last.1 + 1).min(max) {
            for x in (region(origin.0) - 1).max(0)..=(last.0 + 1).min(max) {
                stretches(self, (x, y), &mut courses);
            }
        }
        for s in &courses {
            paint(self, s, origin, (w, h), step, wet);
        }
    }

    /// The columns of the region `(x, y)` that hold the water [`Atlas::site`]
    /// promises there; none where it promises none in the region.
    fn promised_water(&self, x: u32, y: u32) -> Option<Vec<bool>> {
        let promised = self.site(x, y).water;
        let sea = match promised {
            Water::River => None,
            Water::Lake => Some(Biome::Lake),
            Water::Coast => Some(Biome::Ocean),
            Water::NearRiver | Water::Dry => return None,
        };
        let tiles = i64::from(REGION_TILES);
        let origin = (i64::from(x) * tiles, i64::from(y) * tiles);
        let side = REGION_TILES as usize;
        let mut river = vec![false; side * side];
        self.rivers(origin, (tiles, tiles), 1, &mut river);
        let Some(sea) = sea else {
            return Some(river);
        };
        // The water region nearest a tile says whether it is lake or sea.
        let near = |c: u32| c.saturating_sub(1)..=(c + 1).min(self.size - 1);
        let waters: Vec<(i64, i64, Biome)> = near(y)
            .flat_map(|ny| near(x).map(move |nx| (nx, ny)))
            .filter(|&(nx, ny)| self.get(nx, ny).biome.is_water())
            .map(|(nx, ny)| {
                let mid = |c: u32| i64::from(c) * tiles + tiles / 2;
                (mid(nx), mid(ny), self.get(nx, ny).biome)
            })
            .collect();
        let columns = self.surface(origin, side, side, 1).columns;
        Some(
            (0..side * side)
                .map(|i| {
                    let (tx, ty) = (origin.0 + (i % side) as i64, origin.1 + (i / side) as i64);
                    columns[i].water
                        && !river[i]
                        && waters
                            .iter()
                            .min_by_key(|w| (w.0 - tx).pow(2) + (w.1 - ty).pow(2))
                            .is_some_and(|w| w.2 == sea)
                })
                .collect(),
        )
    }

    /// Where a square of `chunks` a side starts out in the region `(x, y)`,
    /// in chunks from its corner: the place nearest the middle with room to
    /// camp that also holds the water the region is said to have. Without
    /// such water it is the place nearest the middle with room.
    pub fn start_corner(&self, x: u32, y: u32, chunks: i32) -> (i32, i32) {
        let middle = middle_corner(chunks);
        let last = REGION_CHUNKS - chunks;
        let mut corners: Vec<(i32, i32)> = (0..=last)
            .flat_map(|cy| (0..=last).map(move |cx| (cx, cy)))
            .collect();
        corners.sort_by_key(|&(cx, cy)| ((cx - middle.0).pow(2) + (cy - middle.1).pow(2), cy, cx));
        let side = REGION_TILES as usize;
        let size = (chunks * CHUNK) as usize;
        if let Some(water) = self.promised_water(x, y) {
            let held = |(cx, cy): (i32, i32), square: Option<&Square>| {
                let (ox, oy) = ((cx * CHUNK) as usize, (cy * CHUNK) as usize);
                (0..size * size)
                    .filter(|i| {
                        water[(oy + i / size) * side + ox + i % size]
                            && square.is_none_or(|s| s.columns[*i].water)
                    })
                    .count()
            };
            // A square's side of water shows as a shore or a stream, not as
            // a stray puddle in a corner; less will do where there is no more.
            for least in [size, 1] {
                let found = corners.iter().copied().find(|&c| {
                    held(c, None) >= least
                        && self
                            .square(x, y, c, chunks)
                            .is_ok_and(|s| held(c, Some(&s)) >= least)
                });
                if let Some(c) = found {
                    return c;
                }
            }
        }
        corners
            .into_iter()
            .find(|&c| self.square(x, y, c, chunks).is_ok())
            .unwrap_or(middle)
    }

    /// How thick the trees stand here against the land's share: 0 in a
    /// clearing, 2 in the heart of a grove, 1 on the whole.
    fn grove(&self, x: i64, y: i64) -> f32 {
        let n = layered(self.seed, 216, x as f32, y as f32, 48.0, 3);
        2.0 * smooth(((n - 0.5) / 0.24 + 0.5).clamp(0.0, 1.0))
    }

    /// Levels of soil on a column, none where the rock is bare. Both change
    /// over in patches, not along a line.
    fn soil(&self, land: &Land, level: u8, x: i64, y: i64) -> u8 {
        let (fx, fy) = (x as f32, y as f32);
        let patch = |layer| layered(self.seed, layer, fx, fy, 24.0, 2);
        let high = f32::from(level) * 2.0 > land.relief;
        if high && land.bare > 0.0 && land.bare > patch(214).clamp(0.001, 0.999) {
            return 0;
        }
        let soil = if land.soil.fract() == 0.0 {
            land.soil
        } else {
            land.soil + (patch(215) - 0.5) * 0.8
        };
        (soil + 0.5).max(1.0) as u8
    }

    /// The surface of a play area of `chunks` a side in the region `(x, y)`,
    /// its corner `corner` chunks from the region's. Beyond [`Atlas::surface`]
    /// it has only the fords and the camp's clearing, which depend on the
    /// square itself.
    pub fn square(
        &self,
        x: u32,
        y: u32,
        corner: (i32, i32),
        chunks: i32,
    ) -> Result<Square, &'static str> {
        let fits = |c: i32| c >= 0 && c <= REGION_CHUNKS - chunks;
        if x >= self.size || y >= self.size || chunks < 1 || !fits(corner.0) || !fits(corner.1) {
            return Err("The square does not fit in the region");
        }
        let size = chunks * CHUNK;
        let origin = (
            i64::from(x) * i64::from(REGION_TILES) + i64::from(corner.0 * CHUNK),
            i64::from(y) * i64::from(REGION_TILES) + i64::from(corner.1 * CHUNK),
        );
        let mut columns = self
            .surface(origin, size as usize, size as usize, 1)
            .columns;
        let mut wet: Vec<bool> = columns.iter().map(|c| c.water).collect();
        if wet.iter().filter(|&&w| !w).count() < ROOM {
            return Err("No room to camp: this square is nearly all water");
        }
        ford(&mut wet, size, size);
        for (c, &w) in columns.iter_mut().zip(&wet) {
            c.water = w;
        }
        // A ramp off the edge of the square leads nowhere.
        for i in 0..columns.len() as i32 {
            let (x, y) = (i % size, i / size);
            let here = columns[i as usize].level;
            columns[i as usize].ramp = !wet[i as usize]
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    (0..size).contains(&nx)
                        && (0..size).contains(&ny)
                        && !wet[(ny * size + nx) as usize]
                        && columns[(ny * size + nx) as usize].level > here
                });
        }
        let camp = camp(&columns, size);
        for y in (camp.1 - CAMP.1).max(0)..=(camp.1 + CAMP.2).min(size - 1) {
            for x in (camp.0 - CAMP.0).max(0)..=(camp.0 + CAMP.0).min(size - 1) {
                let c = &mut columns[(y * size + x) as usize];
                c.tree = false;
                c.plant = None;
            }
        }
        Ok(Square {
            size,
            columns,
            camp,
        })
    }
}

/// The flat spot nearest the middle with room for the camp; failing that
/// the nearest dry one, and failing that the nearest dry tile.
fn camp(columns: &[Column], size: i32) -> (i32, i32) {
    let at = |x: i32, y: i32| columns[(y * size + x) as usize];
    let middle = |&(x, y): &(i32, i32)| (x - size / 2).pow(2) + (y - size / 2).pow(2);
    let area = |(x, y): (i32, i32), fits: &dyn Fn(Column) -> bool| {
        (-CAMP.0..=CAMP.0).all(|dx| (-CAMP.1..=CAMP.2).all(|dy| fits(at(x + dx, y + dy))))
    };
    let flat = |p: (i32, i32)| {
        let level = at(p.0, p.1).level;
        area(p, &|c| !c.water && !c.ramp && c.level == level)
    };
    let inner =
        || (CAMP.0..size - CAMP.0).flat_map(|x| (CAMP.1..size - CAMP.2).map(move |y| (x, y)));
    inner()
        .filter(|p| middle(p) < (CHUNK * 3).pow(2) && flat(*p))
        .min_by_key(middle)
        .or_else(|| {
            inner()
                .filter(|&p| area(p, &|c| !c.water))
                .min_by_key(middle)
        })
        .or_else(|| {
            (0..size)
                .flat_map(|y| (0..size).map(move |x| (x, y)))
                .filter(|&(x, y)| !at(x, y).water)
                .min_by_key(middle)
        })
        .expect("some ground is dry")
}

/// Dries a path across the water from each stretch of ground it cuts off,
/// so all the dry ground is one piece. Neighbouring dry columns are never
/// more than a level apart, so dry ground that touches can be walked.
fn ford(wet: &mut [bool], sx: i32, sy: i32) {
    let beside = |i: usize| {
        let (x, y) = (i as i32 % sx, i as i32 / sx);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(move |(dx, dy)| (x + dx, y + dy))
            .filter(|&(x, y)| (0..sx).contains(&x) && (0..sy).contains(&y))
            .map(move |(x, y)| (y * sx + x) as usize)
    };
    loop {
        let mut part = vec![usize::MAX; wet.len()];
        let mut sizes = Vec::new();
        for i in 0..wet.len() {
            if wet[i] || part[i] != usize::MAX {
                continue;
            }
            let label = sizes.len();
            let (mut stack, mut size) = (vec![i], 0);
            part[i] = label;
            while let Some(j) = stack.pop() {
                size += 1;
                for n in beside(j) {
                    if !wet[n] && part[n] == usize::MAX {
                        part[n] = label;
                        stack.push(n);
                    }
                }
            }
            sizes.push(size);
        }
        let Some(cut) = (sizes.len() > 1)
            .then(|| (0..sizes.len()).min_by_key(|&l| sizes[l]))
            .flatten()
        else {
            return;
        };
        let mut from = vec![usize::MAX; wet.len()];
        let mut queue: VecDeque<usize> = (0..wet.len()).filter(|&i| part[i] == cut).collect();
        for &i in &queue {
            from[i] = i;
        }
        let shore = loop {
            let i = queue.pop_front().expect("the water has another side");
            if !wet[i] && part[i] != cut {
                break i;
            }
            for n in beside(i) {
                if from[n] == usize::MAX && (wet[n] || part[n] != cut) {
                    from[n] = i;
                    queue.push_back(n);
                }
            }
        };
        let mut i = from[shore];
        while wet[i] {
            wet[i] = false;
            i = from[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::Water;
    use crate::{Biome, Ground, Shape};
    use std::collections::HashSet;

    const T: i64 = REGION_TILES as i64;

    fn world() -> Atlas {
        Atlas::generate(3, 65)
    }

    fn places(atlas: &Atlas) -> impl Iterator<Item = (u32, u32)> {
        let size = atlas.size;
        (0..size).flat_map(move |y| (0..size).map(move |x| (x, y)))
    }

    fn land_where(atlas: &Atlas, fits: impl Fn(u32, u32) -> bool) -> (u32, u32) {
        places(atlas)
            .find(|&(x, y)| atlas.can_settle(x, y) && fits(x, y))
            .expect("such a region")
    }

    fn tile(x: u32, y: u32) -> (i64, i64) {
        (i64::from(x) * T, i64::from(y) * T)
    }

    fn whole_region(atlas: &Atlas, x: u32, y: u32) -> Surface {
        atlas.surface(tile(x, y), T as usize, T as usize, 1)
    }

    fn assert_no_cliff(s: &Surface) {
        for y in 0..s.height {
            for x in 0..s.width {
                let c = s.at(x, y);
                let beside = [(x + 1, y), (x, y + 1)];
                for (nx, ny) in beside {
                    if nx < s.width && ny < s.height {
                        let n = s.at(nx, ny);
                        assert!(c.level.abs_diff(n.level) <= 1, "cliff at {x}, {y}");
                    }
                }
            }
        }
    }

    /// The colony's ground holds exactly the square's surface.
    fn assert_founded(square: &Square, g: &Ground) {
        let size = square.size;
        let (cx, cy) = square.camp;
        let base = g.start.z - i32::from(square.at(cx, cy).level);
        let trees: HashSet<(i32, i32, i32)> = g.trees.iter().map(|p| (p.x, p.y, p.z)).collect();
        let plants: HashSet<(i32, i32, i32, PlantKind)> =
            g.plants.iter().map(|(p, k)| (p.x, p.y, p.z, *k)).collect();
        for y in 0..size {
            for x in 0..size {
                let c = square.at(x, y);
                let z = base + i32::from(c.level);
                let t = g.map.get(crate::Pos::new(x, y, z)).unwrap();
                let above = g.map.get(crate::Pos::new(x, y, z + 1)).unwrap();
                assert_eq!(above.shape(), Shape::Open, "higher ground at {x}, {y}");
                let want = match (c.water, c.ramp) {
                    (true, _) => Shape::Liquid,
                    (false, true) => Shape::Ramp,
                    (false, false) => Shape::Floor,
                };
                assert_eq!(t.shape(), want, "at {x}, {y}");
                if !c.water {
                    let soil = t.material() == crate::material::SOIL;
                    assert_eq!(soil, c.soil > 0, "soil at {x}, {y}");
                }
                assert_eq!(trees.contains(&(x, y, z)), c.tree, "tree at {x}, {y}");
                for kind in [c.plant].into_iter().flatten() {
                    assert!(plants.contains(&(x, y, z, kind)), "plant at {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn what_is_shown_is_what_is_founded() {
        let atlas = world();
        let chunks = 6;
        let last = REGION_CHUNKS - chunks;
        let corners = [(5, 19), (0, 0), (last, last), (0, last), (last, 0)];
        // Sites with room to camp in every one of those squares.
        let dry = |x, y| {
            corners
                .iter()
                .all(|&c| atlas.square(x, y, c, chunks).is_ok())
        };
        let river = land_where(&atlas, |x, y| atlas.get(x, y).river && dry(x, y));
        let coast = land_where(&atlas, |x, y| {
            atlas.site(x, y).water == Water::Coast && dry(x, y)
        });
        let hills = land_where(&atlas, |x, y| {
            atlas.get(x, y).biome == Biome::Mountains && dry(x, y)
        });
        for (x, y) in [river, coast, hills] {
            for corner in corners {
                let square = atlas.square(x, y, corner, chunks).unwrap();
                let g = atlas.ground_at(x, y, corner, chunks, 3).unwrap();
                assert_founded(&square, &g);
                let again = atlas.ground_at(x, y, corner, chunks, 3).unwrap();
                assert_eq!(g.map.tiles(), again.map.tiles());
                assert_eq!((g.start, &g.trees), (again.start, &again.trees));
            }
        }
        let (x, y) = hills;
        assert_eq!(
            atlas.ground(x, y, chunks, 3).map.tiles(),
            atlas
                .ground_at(x, y, middle_corner(chunks), chunks, 3)
                .unwrap()
                .map
                .tiles()
        );
    }

    #[test]
    fn a_square_is_the_region_s_own_surface() {
        let atlas = world();
        for (x, y) in [
            land_where(&atlas, |x, y| atlas.get(x, y).biome == Biome::Mountains),
            land_where(&atlas, |x, y| atlas.get(x, y).river),
        ] {
            let region = whole_region(&atlas, x, y);
            assert_no_cliff(&region);
            let (ox, oy) = tile(x, y);
            for (cx, cy) in [(0, 0), (96, 208), (416, 416)] {
                let part = atlas.surface((ox + cx, oy + cy), 96, 96, 1);
                for row in 0..96 {
                    for col in 0..96 {
                        assert_eq!(
                            part.at(col, row),
                            region.at(col + cx as usize, row + cy as usize),
                            "{x}, {y}: {col}, {row} of {cx}, {cy}"
                        );
                    }
                }
            }
        }
        // Small windows side by side, so that every edge one can have is
        // tried: water beyond it lowers high ground inside.
        let (x, y) = land_where(&atlas, |x, y| {
            let region = atlas.get(x, y);
            let water = atlas.site(x, y).water;
            matches!(region.biome, Biome::Mountains | Biome::Hills)
                && matches!(water, Water::River | Water::Lake | Water::Coast)
        });
        let region = whole_region(&atlas, x, y);
        let (ox, oy) = tile(x, y);
        for (cx, cy) in (0..16 * 16).map(|i| (i % 16 * 32, i / 16 * 32)) {
            let part = atlas.surface((ox + cx, oy + cy), 32, 32, 1);
            for (i, &c) in part.columns.iter().enumerate() {
                let at = (i % 32 + cx as usize, i / 32 + cy as usize);
                assert_eq!(c, region.at(at.0, at.1), "{at:?}");
            }
        }
    }

    #[test]
    fn a_coast_has_bays_that_reach_well_inland() {
        let atlas = world();
        // Along the middle row the blend alone brings the sea no further
        // than 0.82 of the way across a region with water to its east.
        let mut furthest = T;
        let mut checked = 0;
        for (x, y) in places(&atlas) {
            if !atlas.can_settle(x, y) || x == 0 || y == 0 || x + 1 >= atlas.size {
                continue;
            }
            let at = |x: u32, y: u32| atlas.get(x, y);
            let beside = [(x - 1, y), (x, y - 1), (x, y + 1)];
            let river = at(x, y).river || beside.iter().any(|&(x, y)| at(x, y).river);
            if river || !at(x + 1, y).biome.is_water() {
                continue;
            }
            if beside.iter().any(|&(x, y)| at(x, y).biome.is_water()) {
                continue;
            }
            let (ox, oy) = tile(x, y);
            let row = atlas.surface((ox, oy + T / 2), T as usize, 1, 1);
            if let Some(shore) = row.columns.iter().position(|c| c.water) {
                furthest = furthest.min(shore as i64);
                checked += 1;
            }
        }
        assert!(checked > 10, "{checked}");
        assert!(furthest < T * 4 / 5, "{furthest}");
    }

    #[test]
    fn a_square_starts_on_the_water_its_region_is_said_to_have() {
        let atlas = world();
        for kind in [Water::River, Water::Lake, Water::Coast] {
            let found: Vec<(u32, u32)> = places(&atlas)
                .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.site(x, y).water == kind)
                .take(4)
                .collect();
            assert!(!found.is_empty(), "no {kind:?} site");
            for (x, y) in found {
                let water = atlas.promised_water(x, y).unwrap();
                for chunks in [3, 4, 10, 16] {
                    let corner = atlas.start_corner(x, y, chunks);
                    let square = atlas.square(x, y, corner, chunks).expect("room to camp");
                    let held = (0..square.size * square.size).any(|i| {
                        let (tx, ty) = (i % square.size, i / square.size);
                        let at = (corner.1 * CHUNK + ty) * REGION_TILES + corner.0 * CHUNK + tx;
                        water[at as usize] && square.at(tx, ty).water
                    });
                    assert!(held, "{kind:?} {x}, {y} at {chunks}: {corner:?}");
                }
            }
        }
    }

    #[test]
    fn a_square_without_promised_water_starts_in_the_middle() {
        let atlas = world();
        let dry = places(&atlas)
            .filter(|&(x, y)| {
                atlas.can_settle(x, y)
                    && matches!(atlas.site(x, y).water, Water::Dry | Water::NearRiver)
            })
            .take(8);
        for (x, y) in dry {
            for chunks in [3, 4, 10, 16] {
                assert_eq!(atlas.start_corner(x, y, chunks), middle_corner(chunks));
            }
        }
    }

    #[test]
    fn overlapping_squares_agree_on_their_shared_tiles() {
        let atlas = world();
        let (x, y) = land_where(&atlas, |x, y| atlas.get(x, y).river);
        let (chunks, shift) = (8, 3);
        let size = chunks * CHUNK;
        let by = shift * CHUNK;
        let a = atlas.square(x, y, (10, 10), chunks).unwrap();
        let b = atlas
            .square(x, y, (10 + shift, 10 + shift), chunks)
            .unwrap();
        let (ox, oy) = tile(x, y);
        let origin = |c: i32| i64::from(c * CHUNK);
        let raw = atlas.surface(
            (ox + origin(10 + shift), oy + origin(10 + shift)),
            (size - by) as usize,
            (size - by) as usize,
            1,
        );
        let cleared = |s: &Square, x: i32, y: i32| {
            (x - s.camp.0).abs() <= CAMP.0 && (y - s.camp.1) >= -CAMP.1 && y - s.camp.1 <= CAMP.2
        };
        for row in 0..size - by {
            for col in 0..size - by {
                let r = raw.at(col as usize, row as usize);
                for (s, sx, sy) in [(&a, col + by, row + by), (&b, col, row)] {
                    let c = s.at(sx, sy);
                    assert_eq!((c.level, c.soil), (r.level, r.soil), "{col}, {row}");
                    // A ford may dry water, never make it.
                    assert!(c.water == r.water || r.water, "{col}, {row}");
                    if cleared(s, sx, sy) {
                        assert!(!c.tree && c.plant.is_none());
                    } else {
                        assert_eq!((c.tree, c.plant), (r.tree, r.plant), "{col}, {row}");
                    }
                }
            }
        }
    }

    #[test]
    fn neighbouring_regions_join_without_a_step() {
        let atlas = world();
        let max = atlas.size - 1;
        let mut seen: HashSet<(Biome, Biome)> = HashSet::new();
        let mut pairs = 0;
        // How much the trees differ from one strip to the next: across the
        // shared edges, and beside them inside one region.
        let (mut across_edges, mut beside_them) = (0, 0);
        for (x, y) in places(&atlas) {
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx > max || ny > max {
                    continue;
                }
                let kinds = (atlas.get(x, y).biome, atlas.get(nx, ny).biome);
                if kinds.0 == kinds.1 || !seen.insert(kinds) {
                    continue;
                }
                pairs += 1;
                // A strip astride the shared edge.
                let (ox, oy) = tile(nx, ny);
                let across = nx != x;
                let (origin, w, h) = if across {
                    ((ox - 32, oy), 64, T as usize)
                } else {
                    ((ox, oy - 32), T as usize, 64)
                };
                let s = atlas.surface(origin, w, h, 1);
                assert_no_cliff(&s);
                // Water, soil and trees run on across the edge.
                let along = if across { h } else { w };
                let column = |i: usize, k: usize| if across { s.at(k, i) } else { s.at(i, k) };
                let changes = |k: usize| {
                    (0..along)
                        .filter(|&i| {
                            let (a, b) = (column(i, k - 1), column(i, k));
                            a.water != b.water || (a.soil == 0) != (b.soil == 0)
                        })
                        .count()
                };
                let edge = changes(32);
                assert!(edge <= along / 5, "{kinds:?}: {edge} of {along} change");
                let trees = |k: usize| (0..along).filter(|&i| column(i, k).tree).count();
                let strip = |n: usize| (n * 16..n * 16 + 16).map(trees).sum::<usize>();
                across_edges += 2 * strip(1).abs_diff(strip(2));
                beside_them += strip(0).abs_diff(strip(1)) + strip(2).abs_diff(strip(3));
            }
        }
        assert!(pairs >= 30, "{pairs}");
        assert!(
            across_edges * 2 <= beside_them * 3,
            "trees differ by {across_edges} across edges, {beside_them} beside them"
        );
    }

    /// Whether water joins two points of a surface, a window of which holds
    /// both.
    fn flows(atlas: &Atlas, from: (f32, f32), to: (f32, f32)) -> bool {
        let pad = MEANDER as i64 + 160;
        let lo = (from.0.min(to.0) as i64 - pad, from.1.min(to.1) as i64 - pad);
        let w = (from.0 - to.0).abs() as usize + 2 * pad as usize;
        let h = (from.1 - to.1).abs() as usize + 2 * pad as usize;
        let s = atlas.surface(lo, w, h, 1);
        let at = |p: (f32, f32)| (p.0 as i64 - lo.0, p.1 as i64 - lo.1);
        let near = |p: (i64, i64), q: (i64, i64)| (p.0 - q.0).abs() <= 2 && (p.1 - q.1).abs() <= 2;
        let (start, end) = (at(from), at(to));
        let mut seen = vec![false; w * h];
        let mut stack: Vec<(i64, i64)> = (-2..=2)
            .flat_map(|dy| (-2..=2).map(move |dx| (start.0 + dx, start.1 + dy)))
            .filter(|&(x, y)| s.at(x as usize, y as usize).water)
            .collect();
        while let Some(p) = stack.pop() {
            if near(p, end) {
                return true;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (x, y) = (p.0 + dx, p.1 + dy);
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    continue;
                }
                let i = y as usize * w + x as usize;
                if !seen[i] && s.at(x as usize, y as usize).water {
                    seen[i] = true;
                    stack.push((x, y));
                }
            }
        }
        false
    }

    #[test]
    fn a_river_can_be_followed_from_region_to_region_to_the_sea() {
        for seed in [3, 7, 11] {
            let atlas = Atlas::generate(seed, 65);
            let size = i64::from(atlas.size);
            let cell = |i: i64| (i % size, i / size);
            let region = |i: i64| atlas.get((i % size) as u32, (i / size) as u32);
            let down = |i: i64| i64::from(region(i).down);
            let length = |mut i: i64| {
                let mut n = 0;
                while !region(i).biome.is_water() && down(i) != i && n < 200 {
                    i = down(i);
                    n += 1;
                }
                n
            };
            // The longest river of the world.
            let mut at = (0..size * size)
                .filter(|&i| region(i).river && !region(i).biome.is_water())
                .max_by_key(|&i| length(i))
                .expect("a river");
            assert!(length(at) >= 4, "{seed}: {}", length(at));
            let mut from = hub(&atlas, cell(at));
            while !region(at).biome.is_water() {
                let next = down(at);
                assert_ne!(next, at, "{seed}: the river stops inland");
                let cross = crossing(&atlas, cell(at), cell(next));
                assert!(
                    flows(&atlas, from, cross),
                    "{seed}: stops short of {cross:?}"
                );
                let onward = hub(&atlas, cell(next));
                assert!(
                    region(next).river || region(next).biome.is_water(),
                    "{seed}: runs into dry land"
                );
                assert!(flows(&atlas, cross, onward), "{seed}: stops past {cross:?}");
                (at, from) = (next, onward);
            }
        }
    }

    #[test]
    fn trees_stand_in_groves_with_clearings_between() {
        let atlas = world();
        let (x, y) = land_where(&atlas, |x, y| atlas.get(x, y).biome == Biome::Forest);
        let s = atlas.surface(tile(x, y), T as usize, T as usize, 1);
        let share = |x: usize, y: usize, side: usize| {
            let columns = (y..y + side).flat_map(|y| (x..x + side).map(move |x| (x, y)));
            columns.filter(|&(x, y)| s.at(x, y).tree).count() as f32 / (side * side) as f32
        };
        let cells: Vec<f32> = (0..32 * 32)
            .map(|i| share(i % 32 * 16, i / 32 * 16, 16))
            .collect();
        let count = |f: &dyn Fn(f32) -> bool| cells.iter().filter(|&&c| f(c)).count();
        let all = share(0, 0, T as usize);
        assert!(all > 0.1, "{all}");
        assert!(count(&|c| c < all / 4.0) > 100, "no clearings");
        assert!(count(&|c| c > all * 1.5) > 100, "no groves");
    }

    #[test]
    fn a_river_region_has_its_river_in_the_middle_square() {
        let atlas = world();
        let mut checked = 0;
        for (x, y) in places(&atlas) {
            let region = atlas.get(x, y);
            if !region.river || !atlas.can_settle(x, y) || region.down == y * atlas.size + x {
                continue;
            }
            let square = atlas.square(x, y, middle_corner(4), 4);
            if let Ok(square) = square {
                assert!(square.columns.iter().any(|c| c.water), "{x}, {y}");
                checked += 1;
            }
        }
        assert!(checked > 20, "{checked}");
    }

    #[test]
    fn the_same_seed_gives_the_same_land() {
        let (a, b) = (world(), world());
        let other = Atlas::generate(4, 65);
        let at = (20 * T + 100, 30 * T + 40);
        let s = a.surface(at, 64, 64, 1);
        assert_eq!(s, b.surface(at, 64, 64, 1));
        assert_ne!(s, other.surface(at, 64, 64, 1));
    }

    #[test]
    fn a_shore_lies_towards_the_water_region() {
        let atlas = world();
        let mut checked = 0;
        for (x, y) in places(&atlas) {
            if !atlas.can_settle(x, y) || x == 0 || y == 0 || x + 1 >= atlas.size {
                continue;
            }
            let sea = |nx: u32, ny: u32| atlas.get(nx, ny).biome.is_water();
            // Water to the east only, of the four.
            if !(sea(x + 1, y) && !sea(x - 1, y) && !sea(x, y - 1) && !sea(x, y + 1)) {
                continue;
            }
            let (ox, oy) = tile(x, y);
            let coarse = atlas.surface((ox, oy), 16, 16, REGION_TILES / 16);
            let wet = |col: usize| (0..16).filter(|&r| coarse.at(col, r).water).count();
            assert!(wet(15) >= 4, "{x}, {y}: no shore on the east: {}", wet(15));
            assert_ne!(atlas.site(x, y).water, Water::Dry);
            assert_ne!(atlas.site(x, y).water, Water::NearRiver);
            checked += 1;
            if checked == 5 {
                break;
            }
        }
        assert_eq!(checked, 5);
    }

    #[test]
    fn a_region_with_water_only_at_a_corner_has_no_shore() {
        let atlas = world();
        let mut checked = 0;
        for (x, y) in places(&atlas) {
            if !atlas.can_settle(x, y) || atlas.get(x, y).river {
                continue;
            }
            let wet = |dx: i32, dy: i32| {
                let near = |c: u32, d: i32| (c as i32 + d).clamp(0, atlas.size as i32 - 1) as u32;
                atlas.get(near(x, dx), near(y, dy)).biome.is_water()
            };
            let beside = wet(1, 0) || wet(-1, 0) || wet(0, 1) || wet(0, -1);
            let corner = wet(1, 1) || wet(-1, 1) || wet(1, -1) || wet(-1, -1);
            if beside || !corner {
                continue;
            }
            let s = whole_region(&atlas, x, y);
            assert!(s.columns.iter().all(|c| !c.water), "{x}, {y}");
            let said = atlas.site(x, y).water;
            assert!(!matches!(said, Water::Lake | Water::Coast), "{x}, {y}");
            checked += 1;
            if checked == 12 {
                break;
            }
        }
        assert_eq!(checked, 12);
    }

    #[test]
    fn a_square_with_no_room_is_refused_with_a_reason() {
        let atlas = world();
        let (x, y) = places(&atlas)
            .find(|&(x, y)| {
                let near = |d: u32| (x + d).saturating_sub(1).min(atlas.size - 1);
                (0..3).all(|dy| {
                    (0..3).all(|dx| {
                        atlas
                            .get(near(dx), (y + dy).saturating_sub(1).min(atlas.size - 1))
                            .biome
                            .is_water()
                    })
                })
            })
            .expect("open sea");
        let wet = "No room to camp: this square is nearly all water";
        assert_eq!(atlas.square(x, y, (10, 10), 4), Err(wet));
        assert_eq!(atlas.ground_at(x, y, (10, 10), 4, 3).err(), Some(wet));
        let (x, y) = land_where(&atlas, |_, _| true);
        let off = Err("The square does not fit in the region");
        let last = REGION_CHUNKS - 4;
        assert!(atlas.square(x, y, (last, last), 4).is_ok());
        for corner in [(-1, 0), (0, -1), (last + 1, 0), (0, last + 1)] {
            assert_eq!(atlas.square(x, y, corner, 4), off);
        }
        assert_eq!(atlas.square(atlas.size, y, (0, 0), 4), off);
        assert_eq!(atlas.square(x, atlas.size, (0, 0), 4), off);
        assert_eq!(atlas.square(x, y, (0, 0), 0), off);
    }

    #[test]
    fn fords_join_ground_the_water_cuts_off() {
        let (sx, sy) = (10, 6);
        let mut wet = vec![false; (sx * sy) as usize];
        for y in 0..sy {
            wet[(y * sx + 4) as usize] = true;
            wet[(y * sx + 5) as usize] = true;
        }
        wet[(2 * sx + 8) as usize] = true;
        let before = wet.iter().filter(|&&w| w).count();
        ford(&mut wet, sx, sy);
        assert_eq!(wet.iter().filter(|&&w| w).count(), before - 2);
        assert!(wet[(2 * sx + 8) as usize]);
        let crossing: Vec<i32> = (0..sy).filter(|y| !wet[(y * sx + 4) as usize]).collect();
        assert_eq!(crossing.len(), 1);
        assert!(!wet[(crossing[0] * sx + 5) as usize]);
    }

    #[test]
    fn steep_ground_is_lowered_into_slopes() {
        let mut levels = vec![0, 9, 9, 9, 9, 9, 9, 9, 0];
        slope(&mut levels, 3);
        assert_eq!(levels, [0, 1, 2, 1, 2, 1, 2, 1, 0]);
    }
}
