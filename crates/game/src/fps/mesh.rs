//! The blocks of one chunk as triangles. Faces nothing can see are left
//! out, and light is painted into the corners.

use super::atlas::{Atlas, GROUNDS, Lies, Over, Tex, uv};
use super::plants::{self, Kit};
use super::plate;
use super::scene::{BRIM, Cell, Grid, Kind, LAKE, LEVEL, SLAB};
use crate::render::shapes::{Cube, LEAF, Part, Stuff, UNIT};
use crate::render::{Decor, PlotLook, PlotStage, TreeLook, blood, noise, trunk_half};
use bevy::math::{FloatExt, Vec3};
use sim::{CHUNK, MaterialId, MechKind, Pos, TreePart, material};

/// Which material a face is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Lit by the sky, so it darkens at night.
    Outdoor,
    Indoor,
    /// Magma, and plans laid over what is there.
    Liquid,
    /// Zones and stockpiles, shown while an order is in hand.
    Areas,
    /// What `waves.wesl` moves.
    Water,
}

/// How full a face of water is, as `waves.wesl` takes it, for open water,
/// which waves lift.
pub const LIFTED: f32 = -1.0;
/// Parts a tile of open water has each way, for waves to bend it.
const SPLIT: u8 = 2;

#[derive(Default, Debug, PartialEq)]
pub struct Quads {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// For plants under the sky: how far each corner blows, and its own
    /// beat. For water: how full it is, and whether it lies under the sky.
    pub sway: Vec<[f32; 2]>,
}

impl Quads {
    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
}

/// A flat picture that turns to face the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub at: [f32; 3],
    pub size: f32,
    pub slot: usize,
    pub layer: Layer,
}

/// How many tiles a [`Patch`] spans each way.
const PATCH: i32 = 8;

/// The plants on a few tiles, which are drawn simpler from further away.
#[derive(Debug, PartialEq)]
pub struct Patch {
    at: Pos,
    /// Under the sky, where the wind moves them.
    pub open: bool,
    pub near: Quads,
    pub far: Quads,
}

impl Patch {
    /// Its middle, which the corners of its plants are counted from.
    pub fn middle(&self) -> Vec3 {
        let half = PATCH as f32 / 2.0;
        let [x, y] = [self.at.x, self.at.y].map(|v| (v * PATCH) as f32 + half);
        Vec3::new(x, self.at.z as f32 * LEVEL, y)
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct ChunkMesh {
    pub layers: [Quads; 5],
    pub patches: Vec<Patch>,
    pub cards: Vec<Card>,
    /// Doors, which move and so are drawn on their own.
    pub doors: Vec<Pos>,
}

/// Corner points clockwise from the top left as seen, with how far across
/// and down the texture each takes.
type Face = [([f32; 3], [f32; 2], f32); 4];

struct Builder<'a> {
    grid: &'a Grid,
    atlas: &'a mut Atlas,
    out: ChunkMesh,
}

/// How bright a face under a roof is, next to one under the sky.
pub const ROOFED: f32 = 0.55;
/// How far plans are drawn off what they lie on.
const LIFT: f32 = 0.02;
/// The same for blood, over what stands flush with the floor.
const STAIN: f32 = 0.014;
/// How high in units a thing must hang for its underside to show.
const EYE_LOW: f32 = 18.0;
/// North, east, south and west, as the sides of a box go.
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
/// Plans are as easy to read at night and under a roof.
const PLAIN: [f32; 4] = [1.0; 4];

impl Builder<'_> {
    fn quad(&mut self, layer: Layer, tex: Tex, face: Face, tint: [f32; 4]) {
        let slot = self.atlas.slot(tex);
        let q = &mut self.out.layers[layer as usize];
        let first = q.positions.len() as u32;
        for (at, [u, v], shade) in face {
            q.positions.push(at);
            q.uvs.push(uv(slot, u, v));
            q.colors
                .push([tint[0] * shade, tint[1] * shade, tint[2] * shade, tint[3]]);
        }
        q.indices.extend([0, 2, 1, 0, 3, 2].map(|i| first + i));
    }

    /// The layer and light of a face looking into the tile `into`.
    fn light(&self, into: Pos, shade: f32) -> (Layer, [f32; 4]) {
        let cell = self.grid.cell(into);
        let mut glow = 0.0f32;
        for (dx, dy) in [
            (0, 0),
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
        ] {
            let near = self.grid.cell(into.offset(dx, dy, 0)).things;
            if near.fire || near.magma > 0 {
                let far = (dx.abs() + dy.abs()) as f32;
                glow = glow.max(1.0 - far * 0.3);
            }
        }
        let base = if cell.sky { 1.0 } else { ROOFED };
        let lit = [
            shade * (base + glow * 0.6),
            shade * (base + glow * 0.3),
            shade * (base + glow * 0.1),
            1.0,
        ];
        let layer = if cell.sky && glow == 0.0 {
            Layer::Outdoor
        } else {
            Layer::Indoor
        };
        (layer, lit)
    }

    /// Darkens a floor corner by the walls meeting there.
    fn corner(&self, p: Pos, dx: i32, dy: i32) -> f32 {
        let walls = [(dx, 0), (0, dy), (dx, dy)]
            .into_iter()
            .filter(|&(x, y)| self.grid.cell(p.offset(x, y, 0)).solid())
            .count();
        1.0 - 0.13 * walls as f32
    }

    /// A level square across the tile at height `y`, facing up or down.
    fn flat(&mut self, layer: Layer, tex: Tex, p: Pos, y: f32, up: bool, tint: [f32; 4]) {
        let (x, z) = (p.x as f32, p.y as f32);
        let shades = if up {
            [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(dx, dy)| self.corner(p, dx, dy))
        } else {
            [1.0; 4]
        };
        let north = [
            ([x, y, z], [0.0, 0.0], shades[0]),
            ([x + 1.0, y, z], [1.0, 0.0], shades[1]),
        ];
        let south = [
            ([x + 1.0, y, z + 1.0], [1.0, 1.0], shades[2]),
            ([x, y, z + 1.0], [0.0, 1.0], shades[3]),
        ];
        let face = if up {
            [north[0], north[1], south[0], south[1]]
        } else {
            [north[1], north[0], south[1], south[0]]
        };
        self.quad(layer, tex, face, tint);
    }

    /// The four sides of an upright box, with `foot` darkening their base.
    /// `shown` says which of north, east, south and west to draw.
    #[allow(clippy::too_many_arguments)]
    fn sides(
        &mut self,
        layer: Layer,
        tex: Tex,
        [x0, y0, z0]: [f32; 3],
        [x1, y1, z1]: [f32; 3],
        tint: [f32; 4],
        foot: f32,
        shown: [bool; 4],
    ) {
        let v = 1.0 - ((y1 - y0) / LEVEL).min(1.0);
        for ((left, right, shade), shown) in ends([x0, z0], [x1, z1]).into_iter().zip(shown) {
            if !shown {
                continue;
            }
            let face = [
                ([left[0], y1, left[1]], [0.0, v], shade),
                ([right[0], y1, right[1]], [1.0, v], shade),
                ([right[0], y0, right[1]], [1.0, 1.0], shade * foot),
                ([left[0], y0, left[1]], [0.0, 1.0], shade * foot),
            ];
            self.quad(layer, tex, face, tint);
        }
    }

    /// A small box standing on the floor of `p`.
    fn boxed(&mut self, p: Pos, inset: f32, height: f32, top: Tex, side: Tex) {
        let (layer, tint) = self.light(p, 1.0);
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        let (a, b) = (
            [x + inset, y, z + inset],
            [x + 1.0 - inset, y + height, z + 1.0 - inset],
        );
        self.sides(layer, side, a, b, tint, 0.7, [true; 4]);
        let lid = [
            ([a[0], b[1], a[2]], [0.0, 0.0], 1.0),
            ([b[0], b[1], a[2]], [1.0, 0.0], 1.0),
            ([b[0], b[1], b[2]], [1.0, 1.0], 1.0),
            ([a[0], b[1], b[2]], [0.0, 1.0], 1.0),
        ];
        self.quad(layer, top, lid, tint);
    }

    /// What of a piece of furniture stands on `p`, which is its `part`.
    fn shape(&mut self, p: Pos, part: Part, made: MaterialId) {
        for cube in part.cubes().unwrap_or_default() {
            self.cube(p, part, cube, made);
        }
    }

    fn cube(&mut self, p: Pos, part: Part, cube: Cube, made: MaterialId) {
        let (west, north) = part.corner();
        // What reaches up into the floor overhead would show at its rim.
        let room = self.headroom(p) / LEVEL * UNIT;
        let (from, to) = ([west, north, 0.0], [west + UNIT, north + UNIT, room]);
        let a = [0, 1, 2].map(|k| cube.lo[k].max(from[k]));
        let b = [0, 1, 2].map(|k| cube.hi[k].min(to[k]));
        if (0..3).any(|k| a[k] >= b[k]) {
            return;
        }
        let (mut layer, mut tint) = self.light(p, 1.0);
        if cube.stuff.glows() {
            (layer, tint) = (Layer::Indoor, [1.25, 1.2, 1.1, 1.0]);
        }
        let at = |[x, y, h]: [f32; 3]| {
            [
                p.x as f32 + (x - west) / UNIT,
                (p.z as f32 + h / UNIT) * LEVEL,
                p.y as f32 + (y - north) / UNIT,
            ]
        };
        // Each side from its left end to its right as seen from outside,
        // but for those where the box goes on in the next tile.
        let sides = [
            ([b[0], a[1]], [a[0], a[1]], 0.72, 1, a[1] == cube.lo[1]),
            ([b[0], b[1]], [b[0], a[1]], 0.64, 0, b[0] == cube.hi[0]),
            ([a[0], b[1]], [b[0], b[1]], 0.82, 1, b[1] == cube.hi[1]),
            ([a[0], a[1]], [a[0], b[1]], 0.7, 0, a[0] == cube.lo[0]),
        ];
        let sides = sides.into_iter().filter(|s| s.4).map(|(l, r, s, axis, _)| {
            let up = |[x, y]: [f32; 2], h: f32| [x, y, h];
            let corners = [up(l, b[2]), up(r, b[2]), up(r, a[2]), up(l, a[2])];
            let foot = if a[2] <= 1.0 { s * 0.75 } else { s };
            (axis, corners, [s, s, foot, foot])
        });
        let lid = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
        let lid = (2, lid.map(|[x, y]| [x, y, b[2]]), [1.0; 4]);
        // The eye only sees under what hangs about as high as itself.
        let under = [[b[0], a[1]], [a[0], a[1]], [a[0], b[1]], [b[0], b[1]]];
        let under = (2, under.map(|[x, y]| [x, y, a[2]]), [0.5; 4]);
        let under = (a[2] >= EYE_LOW).then_some(under);
        for (axis, corners, shades) in sides.chain([lid]).chain(under) {
            let spots = corners.map(|c| cube.texel(axis, c));
            let cell = |uv: fn(&(Stuff, f32, f32)) -> f32| {
                let low = spots.iter().map(uv).fold(f32::MAX, f32::min);
                (low / UNIT).floor() * UNIT
            };
            let (u0, v0) = (cell(|s| s.1), cell(|s| s.2));
            let stuff = spots[0].0;
            let dye = if stuff.dyed() {
                cube.of.unwrap_or(made)
            } else {
                material::WOOD
            };
            let mut face = [([0.0; 3], [0.0; 2], 1.0); 4];
            for (i, out) in face.iter_mut().enumerate() {
                let (_, u, v) = spots[i];
                let shade = if stuff.glows() { 1.0 } else { shades[i] };
                *out = (at(corners[i]), [(u - u0) / UNIT, (v - v0) / UNIT], shade);
            }
            self.quad(layer, Tex::Stuff(stuff, dye), face, tint);
        }
    }

    /// The brass on a coffin's foot and the name in it.
    fn plate(&mut self, p: Pos, name: &str) {
        let ([x0, x1], [y0, y1], out) = plate::PLATE;
        let (layer, tint) = self.light(p, 0.9);
        let mut lay = |stuff, [a, b]: [[f32; 2]; 2], out: f32| {
            let at = |x: f32, y: f32| {
                let h = (plate::HUNG - y) / UNIT;
                [
                    p.x as f32 + x / UNIT,
                    (p.z as f32 + h) * LEVEL,
                    p.y as f32 + out / UNIT,
                ]
            };
            let face = [
                (at(a[0], a[1]), [0.3, 0.3], 1.0),
                (at(b[0], a[1]), [0.4, 0.3], 1.0),
                (at(b[0], b[1]), [0.4, 0.4], 1.0),
                (at(a[0], b[1]), [0.3, 0.4], 1.0),
            ];
            self.quad(layer, Tex::Stuff(stuff, material::WOOD), face, tint);
        };
        lay(Stuff::Brass, [[x0, y0], [x1, y1]], out);
        for stroke in plate::strokes(name) {
            lay(Stuff::Soot, stroke, out + 0.1);
        }
    }

    /// Two upright pictures crossed in the middle of `p`, seen both ways.
    fn crossed(&mut self, p: Pos, width: f32, low: f32, high: f32, tex: Tex) {
        let (layer, tint) = self.light(p, 1.0);
        let (x, y, z) = (p.x as f32 + 0.5, p.z as f32 * LEVEL, p.y as f32 + 0.5);
        let half = width / 2.0;
        let d = half * std::f32::consts::FRAC_1_SQRT_2;
        for [ax, az, bx, bz] in [[-d, -d, d, d], [-d, d, d, -d]] {
            for [lx, lz, rx, rz] in [[ax, az, bx, bz], [bx, bz, ax, az]] {
                let face = [
                    ([x + lx, y + high, z + lz], [0.0, 0.0], 1.0),
                    ([x + rx, y + high, z + rz], [1.0, 0.0], 1.0),
                    ([x + rx, y + low, z + rz], [1.0, 1.0], 1.0),
                    ([x + lx, y + low, z + lz], [0.0, 1.0], 1.0),
                ];
                self.quad(layer, tex, face, tint);
            }
        }
    }

    /// One level of a tree: a trunk in its bark, as thick as the tree is,
    /// or a picture of its boughs, leaning with the rest of the tree.
    fn tree(&mut self, p: Pos, tree: TreeLook) {
        let (half, lean) = trunk_of(tree.form);
        let from = self.out.layers.each_ref().map(|l| l.positions.len());
        match tree.part {
            TreePart::Base | TreePart::Trunk => {
                // One texture for a kind's whole trunk, but for the moss
                // on the lowest level.
                let bark = Tex::Bark(tree);
                self.boxed(p, 0.5 - half, self.headroom(p), bark, bark);
            }
            TreePart::Crown => self.crossed(p, 2.2, -0.35, 1.85, Tex::Tree(tree)),
            TreePart::Branch => self.crossed(p, 1.4, 0.0, LEVEL, Tex::Tree(tree)),
            _ => return self.crossed(p, 1.0, 0.0, 1.1, Tex::Tree(tree)),
        }
        // Levels of the same tree under this one.
        let below = (1..i32::from(sim::TREE_HEIGHT))
            .take_while(|&k| self.grid.cell(p.offset(0, 0, -k)).things.tree.is_some())
            .count();
        let foot = (p.z - below as i32) as f32 * LEVEL;
        for (layer, from) in self.out.layers.iter_mut().zip(from) {
            for v in &mut layer.positions[from..] {
                let up = (v[1] - foot).max(0.0);
                v[0] += lean[0] * up;
                v[2] += lean[1] * up;
            }
        }
    }

    fn card(&mut self, p: Pos, up: f32, size: f32, tex: Tex) {
        let slot = self.atlas.slot(tex);
        let (layer, _) = self.light(p, 1.0);
        let at = [p.x as f32 + 0.5, p.z as f32 * LEVEL + up, p.y as f32 + 0.5];
        self.out.cards.push(Card {
            at,
            size,
            slot,
            layer,
        });
    }

    /// Whether the face of the solid tile toward `q` can be seen.
    fn open_to(&self, q: Pos) -> bool {
        let (sx, sy, sz) = self.grid.size;
        (0..sx).contains(&q.x)
            && (0..sy).contains(&q.y)
            && (0..sz).contains(&q.z)
            && !self.grid.cell(q).solid()
    }

    /// From the floor of `p` to what is over it.
    fn headroom(&self, p: Pos) -> f32 {
        if self.grid.cell(p.up()).kind.floored() {
            LEVEL - SLAB
        } else {
            LEVEL
        }
    }

    /// Which sides of the floor of `p` show: those where neither a floor
    /// nor rock goes on.
    fn rims(&self, p: Pos) -> [bool; 4] {
        let cell = self.grid.cell(p);
        let under = self.grid.cell(p.down());
        // On rock of its own kind it is one with it, as is a lake's bed.
        let one = cell.kind == Kind::Liquid || cell.material == under.material;
        if !cell.kind.floored() || under.solid() && one {
            return [false; 4];
        }
        SIDES.map(|(dx, dy)| {
            let beside = p.offset(dx, dy, 0);
            let low = beside.down();
            !self.grid.cell(beside).kind.floored()
                && !self.grid.cell(low).solid()
                // Behind the top of a ramp that leads up to it.
                && self.grid.slope(low) != Some((-dx, -dy))
        })
    }

    fn rim(&mut self, p: Pos, m: MaterialId) {
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        let tex = if self.grid.cell(p).kind == Kind::Liquid {
            Tex::Floor(m)
        } else {
            wall_tex(p.down(), m)
        };
        let ends = ends([x, z], [x + 1.0, z + 1.0]);
        for (i, shown) in self.rims(p).into_iter().enumerate() {
            if !shown {
                continue;
            }
            let (left, right, shade) = ends[i];
            let (dx, dy) = SIDES[i];
            let (layer, tint) = self.light(p.offset(dx, dy, -1), 1.0);
            // The top of the wall's picture, so the two run on.
            let v = SLAB / LEVEL;
            let face = [
                ([left[0], y, left[1]], [0.0, 0.0], shade),
                ([right[0], y, right[1]], [1.0, 0.0], shade),
                ([right[0], y - SLAB, right[1]], [1.0, v], shade),
                ([left[0], y - SLAB, left[1]], [0.0, v], shade),
            ];
            self.quad(layer, tex, face, tint);
        }
    }

    fn solid(&mut self, p: Pos, cell: Cell) {
        let tex = if cell.kind == Kind::Hidden {
            Tex::Unknown
        } else {
            wall_tex(p, cell.material)
        };
        let dim = if cell.kind == Kind::Hidden { 0.6 } else { 1.0 };
        let mark = cell.things.mark.map(|m| Tex::Over(Over::Mark(m)));
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        let mut rims = None;
        for (i, (dx, dy)) in SIDES.into_iter().enumerate() {
            let q = p.offset(dx, dy, 0);
            if !self.open_to(q) {
                continue;
            }
            let (layer, tint) = self.light(q, dim);
            let mut shown = [false; 4];
            shown[i] = true;
            let rims = *rims.get_or_insert_with(|| self.rims(p.up()));
            let tall = if rims[i] { LEVEL - SLAB } else { LEVEL };
            let top = [x + 1.0, y + tall, z + 1.0];
            self.sides(layer, tex, [x, y, z], top, tint, 0.75, shown);
            if let Some(mark) = mark {
                let low = [x - LIFT, y, z - LIFT];
                let high = [x + 1.0 + LIFT, y + LEVEL, z + 1.0 + LIFT];
                self.sides(Layer::Liquid, mark, low, high, PLAIN, 1.0, shown);
            }
        }
        let above = self.grid.cell(p.up()).kind;
        if self.open_to(p.up()) && !above.floored() {
            let (layer, tint) = self.light(p.up(), dim);
            let open = cell.kind == Kind::Wall && self.grid.cell(p.up()).sky;
            let tex = if open {
                Tex::Outdoor(Lies::Top, cell.material, cell.things.snow)
            } else {
                tex
            };
            self.flat(layer, tex, p, y + LEVEL, true, tint);
        }
        if let Some(mark) = mark
            && self.open_to(p.up())
            && above != Kind::Floor
        {
            self.flat(Layer::Liquid, mark, p, y + LEVEL + LIFT, true, PLAIN);
        }
        if self.open_to(p.down()) {
            let (layer, tint) = self.light(p.down(), dim * 0.75);
            self.flat(layer, tex, p, y, false, tint);
        }
    }

    /// Whether rows are raised on `p`.
    fn tilled(&self, p: Pos) -> bool {
        let cell = self.grid.cell(p);
        cell.kind == Kind::Floor
            && cell.things.tree.is_none()
            && cell
                .things
                .plot
                .is_some_and(|plot| !plot.soil && plot.stage != PlotStage::Planned)
    }

    /// The earth of plot `p` heaped in rows, and what grows on them.
    fn rows(&mut self, p: Pos, m: MaterialId, plot: PlotLook) {
        let (layer, mut tint) = self.light(p, 1.0);
        if plot.fed {
            tint = [tint[0] * 0.66, tint[1] * 0.66, tint[2] * 0.66, 1.0];
        }
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        const FOOT: f32 = 0.2;
        const TOP: f32 = 0.1;
        let ends = [(-1, x, 1.0), (1, x + 1.0, -1.0)].map(|(dx, at, way)| {
            let beside = p.offset(dx, 0, 0);
            let open = !self.tilled(beside) && !self.grid.cell(beside).solid();
            (at, way, open)
        });
        for row in plants::ROWS {
            let mid = z + row;
            let top = y + plants::RIDGE;
            // Each end falls away where the next tile has no row.
            let inner = ends.map(|(at, way, open)| if open { at + way * 0.07 } else { at });
            let at = |i: usize, h: f32, off: f32, v: f32, shade: f32| {
                let x = if h == top { inner[i] } else { ends[i].0 };
                ([x, h, mid + off], [i as f32, v], shade)
            };
            let v = [0.0, 0.3, 0.7, 1.0];
            let faces = [
                [
                    at(1, top, -TOP, v[1], 0.94),
                    at(0, top, -TOP, v[1], 0.94),
                    at(0, y, -FOOT, v[0], 0.62),
                    at(1, y, -FOOT, v[0], 0.62),
                ],
                [
                    at(0, top, -TOP, v[1], 1.08),
                    at(1, top, -TOP, v[1], 1.08),
                    at(1, top, TOP, v[2], 1.08),
                    at(0, top, TOP, v[2], 1.08),
                ],
                [
                    at(0, top, TOP, v[2], 1.0),
                    at(1, top, TOP, v[2], 1.0),
                    at(1, y, FOOT, v[3], 0.68),
                    at(0, y, FOOT, v[3], 0.68),
                ],
            ];
            let tex = self.bare_tex(p, m);
            for face in faces {
                self.quad(layer, tex, face, tint);
            }
            for (i, side) in [(0, -1.0), (1, 1.0)] {
                if ends[i].2 {
                    let face = [
                        at(i, top, TOP * side, v[1], 0.9),
                        at(i, top, -TOP * side, v[2], 0.9),
                        at(i, y, -FOOT * side, v[3], 0.64),
                        at(i, y, FOOT * side, v[0], 0.64),
                    ];
                    // The picture runs across the end, not along the row.
                    let face = face.map(|(at, [_, v], s)| (at, [v, (at[1] - y) * 2.0], s));
                    self.quad(layer, tex, face, tint);
                }
            }
        }
        if let Some(kind) = plot.crop {
            self.plant(p, |kit, p| plants::crop(kit, p, kind, plot.stage));
        }
    }

    /// Has `grow` lay down what grows on `p`, once for near by and once for
    /// far off.
    fn plant(&mut self, p: Pos, grow: impl Fn(&mut Kit, Pos)) {
        let (layer, tint) = self.light(p, 1.0);
        let open = layer == Layer::Outdoor;
        let at = Pos::new(p.x / PATCH, p.y / PATCH, p.z);
        let patches = &mut self.out.patches;
        let known = patches.iter().rposition(|q| q.at == at && q.open == open);
        let i = known.unwrap_or_else(|| {
            patches.push(Patch {
                at,
                open,
                near: Quads::default(),
                far: Quads::default(),
            });
            patches.len() - 1
        });
        let patch = &mut patches[i];
        let middle = patch.middle().to_array();
        for (quads, far) in [(&mut patch.near, false), (&mut patch.far, true)] {
            grow(&mut Kit::new(self.atlas, quads, tint, open, far, middle), p);
        }
    }

    /// A floor with nothing growing on it.
    fn bare_tex(&self, p: Pos, m: MaterialId) -> Tex {
        let cell = self.grid.cell(p);
        if cell.sky {
            Tex::Outdoor(Lies::Floor, m, cell.things.snow)
        } else {
            Tex::Floor(m)
        }
    }

    fn floor_tex(&self, p: Pos, m: MaterialId) -> Tex {
        let cell = self.grid.cell(p);
        if self.tilled(p) {
            self.bare_tex(p, m)
        } else if let Some(plot) = cell.things.plot {
            Tex::Plot(plot)
        } else if m == material::SOIL && cell.sky {
            let turf = cell.things.turf;
            // Few are ever dug out, so these do without the finer points.
            if let Some(snow) = cell.things.snow {
                return Tex::Ground([turf[0]; 4], 0, Some(snow));
            }
            // A painting beside itself shows, and more of them cost room.
            let plain = turf.iter().all(|t| *t == turf[0]);
            let roll = noise(p.x, p.y, p.z) >> 7;
            let variant = (roll % u32::from(GROUNDS)) as u8;
            Tex::Ground(turf, if plain { variant } else { 0 }, None)
        } else {
            self.bare_tex(p, m)
        }
    }

    /// The floor of an open tile and, seen from the level below, the
    /// ceiling it makes.
    fn slab(&mut self, p: Pos, m: MaterialId, top: bool) {
        let y = p.z as f32 * LEVEL;
        if top {
            let dim = if self.tilled(p) { 0.68 } else { 1.0 };
            let (layer, tint) = self.light(p, dim);
            let tex = self.floor_tex(p, m);
            self.flat(layer, tex, p, y, true, tint);
        }
        let below = p.down();
        if p.z > 0 && !self.grid.cell(below).solid() {
            let (layer, tint) = self.light(below, 0.7);
            self.flat(layer, Tex::Floor(m), p, y - SLAB, false, tint);
        }
        self.rim(p, m);
    }

    fn ramp(&mut self, p: Pos, m: MaterialId) {
        let Some((dx, dy)) = self.grid.slope(p) else {
            return self.slab(p, m, true);
        };
        // On rock the floor is drawn too, as the rock leaves its top to it.
        self.slab(p, m, self.grid.cell(p.down()).solid());
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        let high = |cx: f32, cz: f32| y + along((dx, dy), cx, cz) * LEVEL;
        let (layer, tint) = self.light(p, 1.0);
        self.quad(layer, self.floor_tex(p, m), slope(p, (dx, dy), 0.0), tint);
        // The two flanks of the wedge, each seen from outside and in.
        let flanks = if dx != 0 {
            [[[0.0, 0.0], [1.0, 0.0]], [[1.0, 1.0], [0.0, 1.0]]]
        } else {
            [[[0.0, 1.0], [0.0, 0.0]], [[1.0, 0.0], [1.0, 1.0]]]
        };
        for [a, b] in flanks {
            for [l, r] in [[a, b], [b, a]] {
                let top = |c: [f32; 2]| [x + c[0], high(c[0], c[1]), z + c[1]];
                let foot = |c: [f32; 2]| [x + c[0], y, z + c[1]];
                let face = [
                    (top(l), [0.0, 0.0], 0.7),
                    (top(r), [1.0, 0.0], 0.7),
                    (foot(r), [1.0, 1.0], 0.55),
                    (foot(l), [0.0, 1.0], 0.55),
                ];
                self.quad(layer, Tex::Wall(m, 0), face, tint);
            }
        }
    }

    /// A stair: treads winding up round the tile, clear of the middle
    /// where the climber goes.
    fn stair(&mut self, p: Pos, m: MaterialId) {
        // A landing at every level: an open shaft would look like a pit
        // where the eye can in fact walk.
        self.slab(p, m, true);
        if self.grid.cell(p.up()).kind != Kind::Stair {
            return;
        }
        let (layer, tint) = self.light(p, 1.0);
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        const W: f32 = 0.3;
        const C: f32 = 1.0 - W;
        let ring = [
            [0.0, 0.0],
            [(1.0 - W) / 2.0, 0.0],
            [C, 0.0],
            [C, (1.0 - W) / 2.0],
            [C, C],
            [(1.0 - W) / 2.0, C],
            [0.0, C],
            [0.0, (1.0 - W) / 2.0],
        ];
        let tex = Tex::Wall(m, 0);
        // The last is the landing above.
        for (i, [ox, oz]) in ring.into_iter().take(7).enumerate() {
            let top = y + (i + 1) as f32 * LEVEL / 8.0;
            // As thick as it rises, so each step meets the next.
            let under = top - LEVEL / 8.0;
            let (a, b) = ([x + ox, under, z + oz], [x + ox + W, top, z + oz + W]);
            self.sides(layer, tex, a, b, tint, 0.65, [true; 4]);
            for (height, up, shade) in [(b[1], true, 1.35), (a[1], false, 0.45)] {
                let lit = [tint[0] * shade, tint[1] * shade, tint[2] * shade, 1.0];
                let north = [
                    ([a[0], height, a[2]], [0.0, 0.0], 1.0),
                    ([b[0], height, a[2]], [W, 0.0], 1.0),
                ];
                let south = [
                    ([b[0], height, b[2]], [W, W], 1.0),
                    ([a[0], height, b[2]], [0.0, W], 1.0),
                ];
                let face = if up {
                    [north[0], north[1], south[0], south[1]]
                } else {
                    [north[1], north[0], south[1], south[0]]
                };
                self.quad(layer, tex, face, lit);
            }
        }
    }

    fn magma(&mut self, p: Pos, depth: f32) {
        let tint = [1.2, 1.2, 1.2, 1.0];
        let y = p.z as f32 * LEVEL + depth;
        self.flat(Layer::Liquid, Tex::Magma, p, y, true, tint);
        self.flat(Layer::Liquid, Tex::Magma, p, y, false, tint);
    }

    /// Where the side of water on `p` toward `q` ends: the height of a
    /// floor, and how high over it water stands at the corners of `q`.
    fn falls_to(&self, p: Pos, q: Pos) -> Option<(f32, [f32; 4])> {
        let beside = self.grid.cell(q);
        let floor = |p: Pos| p.z as f32 * LEVEL;
        let (below, lake) = (q.down(), |p| self.grid.cell(p).kind == Kind::Liquid);
        match (pooled(self.grid, q), pooled(self.grid, below)) {
            _ if beside.solid() => None,
            // The two meet at their corners.
            (Some(_), _) if lake(p) == lake(q) => None,
            (Some(_), _) => Some((floor(q), brims(self.grid, q))),
            (None, Some(_)) if beside.kind == Kind::Open => {
                Some((floor(below), brims(self.grid, below)))
            }
            _ => Some((floor(p), [0.0; 4])),
        }
    }

    /// The water on `p`: its top, and its sides where less stands beside it.
    fn water(&mut self, p: Pos, deep: f32) {
        let (layer, tint) = self.light(p, 1.0);
        let sky = f32::from(u8::from(layer == Layer::Outdoor));
        let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL, p.y as f32);
        let open = self.grid.cell(p).kind == Kind::Liquid;
        let parts = if open { SPLIT } else { 1 };
        let high = brims(self.grid, p);
        let full = |deep: f32| {
            if open { LIFTED } else { (deep / BRIM).min(1.0) }
        };
        if deep < LEVEL {
            for (i, j) in (0..parts).flat_map(|i| (0..parts).map(move |j| (i, j))) {
                let face = CORNERS.map(|(a, b)| {
                    let at = [i + a, j + b].map(|v| f32::from(v) / f32::from(parts));
                    let (dx, dy) = (i32::from(a) * 2 - 1, i32::from(b) * 2 - 1);
                    let shade = if open { 1.0 } else { self.corner(p, dx, dy) };
                    let deep = between(high, at);
                    ([x + at[0], y + deep, z + at[1]], [full(deep), sky], shade)
                });
                self.wave(face, false, tint);
            }
        }
        let ends = ends([x, z], [x + 1.0, z + 1.0]);
        for (i, (dx, dy)) in SIDES.into_iter().enumerate() {
            let Some((ground, lands)) = self.falls_to(p, p.offset(dx, dy, 0)) else {
                continue;
            };
            let (left, right, shade) = ends[i];
            let falls = ground < y;
            let (nx, nz) = (dx as f32, dy as f32);
            let edge = |at: [f32; 2], foot: bool| {
                let deep = between(high, [at[0] - x, at[1] - z]);
                let top = y + deep;
                let low = |far: f32| {
                    let [u, v] = [at[0] - x - nx, at[1] - z - nz];
                    (ground + between(lands, [u + nx * far, v + nz * far])).min(top)
                };
                // Clear of the rock it falls past.
                let far = if falls && foot {
                    0.01 + (top - low(0.0)) * 0.06
                } else {
                    0.0
                };
                let h = if foot { low(far) } else { top };
                let full = full(deep);
                // A fall's foot stays where it lands.
                let full = if falls && foot { full.abs() } else { full };
                let out = [at[0] + nx * far, h, at[1] + nz * far];
                (out, [full, sky], shade)
            };
            let face = [
                edge(left, false),
                edge(right, false),
                edge(right, true),
                edge(left, true),
            ];
            if face[0].0[1] > face[3].0[1] + 0.001 || face[1].0[1] > face[2].0[1] + 0.001 {
                self.wave(face, falls, tint);
            }
        }
    }

    /// A face of water, which needs no picture: what [`Quads::sway`] holds
    /// of each corner stands in the picture's place.
    fn wave(&mut self, face: Face, falls: bool, tint: [f32; 4]) {
        let first = self.out.layers[Layer::Water as usize].sway.len();
        let q = &mut self.out.layers[Layer::Water as usize];
        for (at, sway, shade) in face {
            q.positions.push(at);
            q.uvs.push([f32::from(u8::from(falls)), 0.0]);
            q.sway.push(sway);
            q.colors
                .push([tint[0] * shade, tint[1] * shade, tint[2] * shade, 1.0]);
        }
        q.indices
            .extend([0, 2, 1, 0, 3, 2].map(|i| first as u32 + i));
    }

    /// Orders and areas on a tile that is not solid, lying on what is there.
    fn plans(&mut self, p: Pos, things: Decor) {
        let floor = p.z as f32 * LEVEL + LIFT;
        let mark = things.mark.map(Over::Mark);
        let top = things.part.map_or(0.0, |part| part.height() / UNIT * LEVEL);
        let site = things.plan.map(Over::Plan);
        let site = site.or(things.site.map(Over::Site));
        let plans = [
            (mark, Layer::Liquid, floor + top),
            (site, Layer::Liquid, floor),
            (
                things.stockpile.then_some(Over::Stockpile),
                Layer::Areas,
                floor,
            ),
            (things.gather.then_some(Over::Gather), Layer::Areas, floor),
            (things.zone.map(Over::Zone), Layer::Areas, floor),
        ];
        for (over, layer, y) in plans {
            let Some(over) = over else { continue };
            self.flat(layer, Tex::Over(over), p, y, true, PLAIN);
            if self.grid.cell(p).kind == Kind::Open {
                self.flat(layer, Tex::Over(over), p, y, false, PLAIN);
            }
        }
    }

    /// Blood lying on the floor or the slope of `p`.
    fn blood(&mut self, p: Pos, look: sim::BloodLook) {
        let (layer, light) = self.light(p, 1.0);
        let (dry, _) = blood::dried(look);
        // Colours are written as they look, and light is counted straight.
        let tint = [0, 1, 2].map(|i| light[i] * dry[i].powf(2.2));
        let tint = [tint[0], tint[1], tint[2], 1.0];
        let size = look.size - u8::from(look.dry == 3 && look.size > 0);
        let tex = Tex::Blood(look.kind, size, blood::variant(p));
        match self.grid.slope(p) {
            Some(way) if self.grid.cell(p).kind == Kind::Ramp => {
                let face = slope(p, way, STAIN);
                self.quad(layer, tex, face, tint);
            }
            _ => self.flat(layer, tex, p, p.z as f32 * LEVEL + STAIN, true, tint),
        }
    }

    fn things(&mut self, p: Pos, cell: Cell) {
        let things = cell.things;
        if let Some(part) = things.part {
            self.shape(p, part, things.made);
        }
        if let Some(name) = self.grid.name(p) {
            self.plate(p, name);
        }
        if let Some(mech) = things.mech {
            match mech.kind {
                MechKind::Door => self.out.doors.push(p),
                MechKind::Grate | MechKind::Floodgate if cell.blocked => {
                    let along = jamb(self.grid, p).x == 0.0;
                    let part = Part::mech(mech.kind, true, along);
                    self.shape(p, part.expect("a gate stands"), things.made);
                }
                MechKind::Lever => {
                    let part = Part::mech(mech.kind, mech.on, false);
                    self.shape(p, part.expect("a lever stands"), things.made);
                }
                _ => {
                    let y = p.z as f32 * LEVEL + 0.01;
                    let (layer, tint) = self.light(p, 1.0);
                    self.flat(layer, Tex::Mech(mech), p, y, true, tint);
                }
            }
        }
        if let Some(look) = things.blood {
            self.blood(p, look);
        }
        if let Some(tree) = things.tree {
            self.tree(p, tree);
        }
        if let Some(plant) = things.plant {
            let room = self.headroom(p);
            let room = if room < LEVEL { room } else { f32::MAX };
            self.plant(p, |kit, p| plants::wild(kit, p, room, plant));
        }
        let rows = things.plot.filter(|_| self.tilled(p));
        if let Some(plot) = rows {
            self.rows(p, cell.material, plot);
        }
        let low = if rows.is_some() { plants::RIDGE } else { 0.0 };
        let up = things.part.map_or(low, |part| part.rest() / UNIT * LEVEL);
        if let Some(goods) = things.goods {
            self.card(p, up, 0.7, Tex::Goods(goods));
        }
        if let Some(item) = things.item {
            match Part::item(item).filter(|_| things.part.is_none()) {
                Some(part) => self.shape(p, part, item.material),
                None => self.card(p, up, 0.6, Tex::Item(item)),
            }
        }
    }
}

/// How far up a slope rising to `(dx, dy)` a spot of its tile is, 0 to 1.
fn along((dx, dy): (i32, i32), cx: f32, cz: f32) -> f32 {
    match (dx, dy) {
        (1, _) => cx,
        (-1, _) => 1.0 - cx,
        (_, 1) => cz,
        _ => 1.0 - cz,
    }
}

/// The top of the slope on `p`, `lift` off it.
fn slope(p: Pos, way: (i32, i32), lift: f32) -> Face {
    let (x, y, z) = (p.x as f32, p.z as f32 * LEVEL + lift, p.y as f32);
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[cx, cz]| {
        let at = [x + cx, y + along(way, cx, cz) * LEVEL, z + cz];
        (at, [cx, cz], 0.92)
    })
}

/// Half the width of a trunk of form `n`, and how far it leans east and
/// south for each unit of height: never out of its tile at a tree's full
/// height.
fn trunk_of(n: u8) -> (f32, [f32; 2]) {
    const LEAN: [[f32; 2]; 8] = [
        [0.0, 0.0],
        [0.035, 0.02],
        [-0.03, 0.01],
        [0.01, -0.035],
        [-0.04, -0.02],
        [0.045, -0.01],
        [-0.015, 0.03],
        [-0.01, -0.025],
    ];
    (
        trunk_half(n) as f32 * 0.04,
        LEAN[usize::from(n) % LEAN.len()],
    )
}

/// Each side of a box from its left end to its right as seen from outside,
/// and how bright it is, in the order of [`SIDES`].
fn ends([x0, z0]: [f32; 2], [x1, z1]: [f32; 2]) -> [([f32; 2], [f32; 2], f32); 4] {
    [
        ([x1, z0], [x0, z0], 0.82),
        ([x1, z1], [x1, z0], 0.7),
        ([x0, z1], [x1, z1], 0.9),
        ([x0, z0], [x0, z1], 0.76),
    ]
}

fn wall_tex(p: Pos, m: MaterialId) -> Tex {
    Tex::Wall(m, (p.x * 7 + p.y * 13 + p.z * 5).rem_euclid(4) as u8)
}

/// Toward the side a door draws back to: a solid one, where there is one.
pub fn jamb(grid: &Grid, p: Pos) -> Vec3 {
    let solid = |dx, dy| grid.cell(p.offset(dx, dy, 0)).solid();
    match (solid(-1, 0), solid(1, 0)) {
        (true, _) => Vec3::NEG_X,
        (false, true) => Vec3::X,
        _ if solid(0, -1) => Vec3::NEG_Z,
        _ => Vec3::Z,
    }
}

/// How high `deep` parts in seven of water or magma stand in a tile.
pub fn deepness(deep: u8) -> f32 {
    f32::from(deep) / 7.0 * BRIM
}

/// How high the water on `p` stands over its floor.
pub fn pooled(grid: &Grid, p: Pos) -> Option<f32> {
    let (cell, over) = (grid.cell(p), grid.cell(p.up()));
    match (cell.kind, cell.things.water) {
        (Kind::Liquid, _) => Some(LAKE),
        (_, 0) => None,
        // One with the water right over it.
        _ if over.kind == Kind::Open && over.things.water > 0 => Some(LEVEL),
        (_, deep) => Some(deepness(deep)),
    }
}

pub const CORNERS: [(u8, u8); 4] = [(0, 0), (1, 0), (1, 1), (0, 1)];

/// How high water stands at each of the [`CORNERS`] of `p`. Tiles that share
/// a corner agree on it, so no gap shows where more stands beside less.
fn brims(grid: &Grid, p: Pos) -> [f32; 4] {
    if grid.cell(p).kind == Kind::Liquid {
        return [LAKE; 4];
    }
    CORNERS.map(|(a, b)| {
        let round = [(0, 0), (-1, 0), (0, -1), (-1, -1)];
        let wet = round.into_iter().filter_map(|(dx, dy)| {
            let q = p.offset(i32::from(a) + dx, i32::from(b) + dy, 0);
            let cell = grid.cell(q);
            let still = !cell.solid() && cell.kind != Kind::Liquid;
            still.then(|| pooled(grid, q)).flatten()
        });
        let (sum, count, most) = wet.fold((0.0, 0.0, 0.0f32), |(sum, n, most), deep| {
            (sum + deep, n + 1.0, most.max(deep))
        });
        // Water falling in fills it to the top.
        if most == LEVEL { LEVEL } else { sum / count }
    })
}

/// The height at `at` within a tile with these at its corners.
fn between([a, b, c, d]: [f32; 4], [x, y]: [f32; 2]) -> f32 {
    a.lerp(b, x).lerp(d.lerp(c, x), y)
}

/// How high the water on `p` stands at `at` within it.
pub fn surface(grid: &Grid, p: Pos, at: [f32; 2]) -> Option<f32> {
    pooled(grid, p).map(|_| between(brims(grid, p), at))
}

/// A door's slab, standing on the floor with its middle at the origin, and
/// spanning east to west or north to south.
pub fn door(atlas: &mut Atlas, grid: &Grid, p: Pos) -> Quads {
    let east_west = jamb(grid, p).x != 0.0;
    let mut b = Builder {
        grid,
        atlas,
        out: ChunkMesh::default(),
    };
    let things = grid.cell(p).things;
    let shut = things.mech.is_some_and(|m| m.on);
    let part = Part::mech(MechKind::Door, shut, !east_west).expect("a door stands");
    for cube in part.leaf() {
        b.cube(p, part, cube, things.made);
    }
    let tall = b.headroom(p);
    // The leaf fills the whole doorway: there is no frame to walk through.
    let mut slab = std::mem::take(&mut b.out.layers[b.light(p, 1.0).0 as usize]);
    let fit = |v: f32, (from, to): (f32, f32)| (v * UNIT - from) / (to - from);
    for [x, y, z] in &mut slab.positions {
        (*x, *z) = (*x - p.x as f32, *z - p.y as f32);
        let across = if east_west { &mut *x } else { &mut *z };
        *across = fit(*across, LEAF.0);
        *y = fit(*y / LEVEL - p.z as f32, LEAF.1) * tall;
        (*x, *z) = (*x - 0.5, *z - 0.5);
    }
    slab
}

pub fn build(grid: &Grid, atlas: &mut Atlas, (cx, cy, cz): (i32, i32, i32)) -> ChunkMesh {
    let mut b = Builder {
        grid,
        atlas,
        out: ChunkMesh::default(),
    };
    let span = |c: i32| c * CHUNK..(c + 1) * CHUNK;
    for z in span(cz) {
        for y in span(cy) {
            for x in span(cx) {
                let p = Pos::new(x, y, z);
                let cell = grid.cell(p);
                let m = cell.material;
                match cell.kind {
                    Kind::Hidden | Kind::Wall => b.solid(p, cell),
                    Kind::Floor => b.slab(p, m, true),
                    Kind::Ramp => b.ramp(p, m),
                    Kind::Stair => b.stair(p, m),
                    Kind::Liquid => b.slab(p, m, true),
                    Kind::Open => {}
                }
                if !cell.solid() {
                    if let Some(deep) = pooled(grid, p) {
                        b.water(p, deep);
                    }
                    if cell.things.magma > 0 {
                        b.magma(p, deepness(cell.things.magma));
                    }
                    b.things(p, cell);
                    b.plans(p, cell.things);
                }
            }
        }
    }
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{TREE_FORMS, trunk_side};
    use std::collections::BTreeSet;

    #[test]
    fn a_trunk_of_any_form_stays_inside_its_tile_to_the_top() {
        let tallest = f32::from(sim::TREE_HEIGHT) * LEVEL;
        let mut widths = BTreeSet::new();
        for form in 0..TREE_FORMS {
            let (half, lean) = trunk_of(form);
            widths.insert((half * 100.0) as i32);
            for slope in lean {
                assert!(half + slope.abs() * tallest < 0.5, "form {form}");
            }
        }
        assert!(widths.len() > 1);
    }

    #[test]
    fn each_form_has_its_own_bark() {
        let bark = |form| {
            let look = TreeLook {
                part: TreePart::Trunk,
                wood: material::WOOD,
                marked: false,
                cave: false,
                form,
            };
            (0..32 * 32)
                .map(|i| trunk_side(look, Default::default(), i % 32, i / 32))
                .collect::<Vec<_>>()
        };
        let seen: BTreeSet<_> = (0..TREE_FORMS).map(bark).collect();
        assert_eq!(seen.len(), usize::from(TREE_FORMS));
    }

    #[test]
    fn a_lake_lies_level_with_its_shore() {
        let mut map = sim::Map::new(3, 1, 1, Default::default());
        for x in 0..3 {
            let tile = if x == 1 {
                sim::Tile::new(material::WATER, sim::Shape::Liquid)
            } else {
                sim::Tile::new(material::SOIL, sim::Shape::Floor)
            };
            map.set(Pos::new(x, 0, 0), tile.with_revealed(true));
        }
        let grid = Grid::build(&map, |_| vec![Decor::default(); 3]);
        let mesh = build(&grid, &mut Atlas::default(), (0, 0, 0));
        let water = &mesh.layers[Layer::Water as usize].positions;
        assert!(!water.is_empty());
        for &[_, h, _] in water {
            // Its side goes down to the shore, so no crack shows between.
            assert!(h == 0.0 || h == LAKE, "the water lies at {h}");
        }
    }

    #[test]
    fn tilled_ground_lies_in_rows_with_its_crop_and_goods_on_them() {
        let mut map = sim::Map::new(1, 1, 1, Default::default());
        let soil = sim::Tile::new(material::SOIL, sim::Shape::Floor);
        let air = sim::Tile::new(material::AIR, sim::Shape::Open);
        for i in 0..9 {
            map.set(Pos::new(i % 3, i / 3, 0), soil.with_revealed(true));
            map.set(Pos::new(i % 3, i / 3, 1), air.with_revealed(true));
        }
        let (wide, deep, _) = map.size();
        let mesh = |plot: Option<PlotLook>| {
            let mut decor = vec![Decor::default(); (wide * deep) as usize];
            decor[wide as usize + 1].plot = plot;
            let grid = Grid::build(&map, |_| decor.clone());
            build(&grid, &mut Atlas::default(), (0, 0, 0))
        };
        // Neither the rock round the map nor the one over it.
        let inside = |p: &&[f32; 3]| {
            let middle = |v: f32| (0.5..2.5).contains(&v);
            middle(p[0]) && middle(p[2]) && p[1] < 1.0
        };
        let high = |q: &Quads| {
            let tile = q.positions.iter().filter(inside);
            tile.map(|p| p[1]).fold(f32::MIN, f32::max)
        };
        let ground = |plot| mesh(plot).layers.iter().map(high).fold(f32::MIN, f32::max);
        let tilled = PlotLook {
            crop: None,
            stage: PlotStage::Tilled,
            fed: false,
            soil: false,
        };
        let ripe = PlotLook {
            crop: Some(sim::CropKind::Goldgrain),
            stage: PlotStage::Ripe,
            ..tilled
        };
        let planned = PlotLook {
            stage: PlotStage::Planned,
            ..tilled
        };
        let flat = ground(None);
        assert!(ground(Some(planned)) - flat < 0.03);
        let rise = ground(Some(tilled)) - flat;
        assert!((rise - plants::RIDGE).abs() < 1e-3, "{rise} above {flat}");
        assert_eq!(mesh(Some(tilled)).patches, []);
        let [field] = &mesh(Some(ripe)).patches[..] else {
            panic!("one patch of plants");
        };
        for plants in [&field.near, &field.far] {
            assert!(plants.positions.iter().any(|p| p[1] > 0.5));
        }
        assert!(field.far.triangles() * 2 < field.near.triangles());
    }

    #[test]
    fn each_tile_of_a_bench_stands_on_it_and_reaches_no_further() {
        let grid = Grid::new(&sim::Map::new(1, 1, 1, Default::default()));
        let mut atlas = Atlas::default();
        let whole = |kind| Part::of(sim::Furniture::Workshop(kind), Pos::new(8, 8, 2));
        for (p, part) in sim::WorkshopKind::ALL.into_iter().flat_map(whole) {
            let mut b = Builder {
                grid: &grid,
                atlas: &mut atlas,
                out: ChunkMesh::default(),
            };
            b.shape(p, part, material::OAK);
            let all = b.out.layers.iter().flat_map(|q| &q.positions);
            let mut top = 0.0f32;
            for &[x, h, y] in all {
                let (x, y) = (x - p.x as f32, y - p.y as f32);
                let h = h - p.z as f32 * LEVEL;
                assert!((-1e-4..=1.0001).contains(&x), "{part:?} at {x}");
                assert!((-1e-4..=1.0001).contains(&y), "{part:?} at {y}");
                assert!((-1e-4..LEVEL).contains(&h), "{part:?} at {h}");
                top = top.max(h);
            }
            assert!(top > 0.0, "{part:?} is not there");
        }
    }

    #[test]
    fn a_shut_gate_fills_the_gap_between_its_walls() {
        use crate::render::yard::{Yard, Z};
        let yard = Yard::new();
        let mut grid = Grid::new(&yard.map);
        grid.set_level(&yard.map, Z, &yard.decor(Z));
        let mut atlas = Atlas::default();
        for (p, east_west) in [(Pos::new(25, 12, Z), true), (Pos::new(33, 5, Z), false)] {
            let chunk = (p.x / CHUNK, p.y / CHUNK, p.z / CHUNK);
            let built = build(&grid, &mut atlas, chunk);
            let (mut across, mut deep) = (0.0f32, 0.0f32);
            for &[x, h, y] in built.layers.iter().flat_map(|q| &q.positions) {
                let (x, y) = (x - p.x as f32 - 0.5, y - p.y as f32 - 0.5);
                let h = h - p.z as f32 * LEVEL;
                if x.abs() < 0.49 && y.abs() < 0.49 && (0.1..LEVEL).contains(&h) {
                    let (a, d) = if east_west { (x, y) } else { (y, x) };
                    (across, deep) = (across.max(a.abs()), deep.max(d.abs()));
                }
            }
            assert!(across > 0.3, "{p:?} spans {across}");
            assert!(deep < 0.3, "{p:?} is {deep} deep");
        }
    }
}
