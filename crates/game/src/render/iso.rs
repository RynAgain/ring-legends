//! An offline isometric (2:1) view of the map, as a mockup for judging the
//! look: solid tiles are blocks whose top is the top-down art sheared into
//! a diamond, levels stack under a cutaway at the view level, and creatures
//! and trees stand up as billboards. Nothing here is wired into the game;
//! the ignored test `dump_iso` writes review PNGs (`I62_OUT=dir cargo test
//! -p game dump_iso -- --include-ignored`).

use super::{Art, Decor, Rgb};
use sim::{Map, Pos, Shape};

/// Diamond width and height of one tile, and pixels one level rises.
pub const W: i32 = 64;
pub const H: i32 = 32;
pub const Z: i32 = 32;
/// Thickness of a floor slab.
const LIP: i32 = 2;
/// Percent of the top's brightness the left and right faces keep.
const LEFT: u32 = 70;
const RIGHT: u32 = 55;
const SKY: [u8; 3] = [150, 190, 214];

/// A creature standing at `pos`, as an RGBA square of `side` pixels.
pub struct Unit {
    pub pos: Pos,
    pub rgba: Vec<u8>,
    pub side: usize,
}

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    fn new(w: usize, h: usize) -> Image {
        let mut rgba = vec![255; w * h * 4];
        for i in 0..w * h {
            let shade = 100 - (i / w) as u32 * 18 / h as u32;
            rgba[i * 4..i * 4 + 3]
                .copy_from_slice(&SKY.map(|c| (u32::from(c) * shade / 100) as u8));
        }
        Image { w, h, rgba }
    }

    fn put(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let o = (y as usize * self.w + x as usize) * 4;
            self.rgba[o..o + 3].copy_from_slice(&c);
        }
    }

    pub fn zoomed(&self, k: usize) -> Image {
        let mut out = Image::new(self.w * k, self.h * k);
        for y in 0..out.h {
            for x in 0..out.w {
                let (s, d) = ((y / k * self.w + x / k) * 4, (y * out.w + x) * 4);
                out.rgba[d..d + 4].copy_from_slice(&self.rgba[s..s + 4]);
            }
        }
        out
    }

    pub fn save(&self, path: &std::path::Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc =
            png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&self.rgba)
            .unwrap();
    }
}

/// What one cell of the map is made of, painted once.
struct Cell {
    shape: Shape,
    art: Vec<Rgb>,
    /// For a ramp, the way it climbs, as a step on the map.
    rise: Option<(i32, i32)>,
    /// An upright tree or plant cut out of the tile art, RGBA.
    standing: Option<Vec<u8>>,
}

enum Draw {
    Block(usize),
    Standing(usize),
    Unit(usize),
}

/// Where a tile's solid part starts and ends, in pixels above level 0.
fn extent(shape: Shape, z: i32) -> Option<(i32, i32)> {
    let base = z * Z;
    match shape {
        Shape::Open => None,
        Shape::Wall => Some((base, base + Z)),
        Shape::Ramp | Shape::Stair => Some((base, base + Z / 2)),
        Shape::Floor | Shape::Liquid => Some((base, base + LIP)),
    }
}

/// Where a creature on `shape` at level `z` has its feet.
fn feet(shape: Shape, z: i32) -> i32 {
    extent(shape, z).map_or(
        z * Z,
        |(_, top)| if shape == Shape::Wall { z * Z } else { top },
    )
}

/// Where tile `(x, y)` of a map `n` tiles across lies in the view turned
/// `rot` quarter turns.
fn turn(rot: u8, n: (i32, i32), (x, y): (i32, i32)) -> (i32, i32) {
    match rot % 4 {
        0 => (x, y),
        1 => (n.1 - 1 - y, x),
        2 => (n.0 - 1 - x, n.1 - 1 - y),
        _ => (y, n.0 - 1 - x),
    }
}

/// A point `(u, v)` of the turned unit square, as a point of the tile's art.
fn art_at(rot: u8, u: f32, v: f32) -> (f32, f32) {
    match rot % 4 {
        0 => (u, v),
        1 => (v, 1.0 - u),
        2 => (1.0 - u, 1.0 - v),
        _ => (1.0 - v, u),
    }
}

fn scale(c: Rgb, percent: u32) -> Rgb {
    c.map(|v| (u32::from(v) * percent / 100) as u8)
}

fn average(art: &[Rgb]) -> Rgb {
    let n = art.len() as u32;
    [0, 1, 2].map(|i| (art.iter().map(|c| u32::from(c[i])).sum::<u32>() / n) as u8)
}

/// The map from the bottom of the window at `view - depth` up to the
/// cutaway at `view`, seen from the quarter turn `rot`. `decor[z]` holds
/// the trees and plants of level `z` (an empty slice for none).
pub fn render(
    art: &dyn Art,
    map: &Map,
    decor: &[Vec<Decor>],
    units: &[Unit],
    (view, depth): (i32, i32),
    rot: u8,
) -> Image {
    let (sx, sy, _) = map.size();
    let px = art.px();
    let low = (view - depth).max(0);
    let (nx, ny) = if rot.is_multiple_of(2) {
        (sx, sy)
    } else {
        (sy, sx)
    };
    let cell_at = |x: i32, y: i32, z: i32| ((z - low) * sy + y) as usize * sx as usize + x as usize;
    let mut cells: Vec<Option<Cell>> = (0..(view - low + 1) * sx * sy).map(|_| None).collect();
    let mut order: Vec<((i32, i32, u8, i32), Draw)> = Vec::new();
    let mut tile = vec![[0; 3]; (px * px) as usize];
    let mut bare = tile.clone();
    for z in low..=view {
        for y in 0..sy {
            for x in 0..sx {
                let p = Pos::new(x, y, z);
                let shape = map.get(p).map_or(Shape::Open, |t| t.shape());
                let d = decor
                    .get(z as usize)
                    .and_then(|l| l.get((y * sx + x) as usize))
                    .copied()
                    .unwrap_or_default();
                let stands = d.tree.is_some() || d.plant.is_some();
                if shape == Shape::Open && !stands {
                    continue;
                }
                let solid = |dx, dy, dz| {
                    let q = p.offset(dx, dy, dz);
                    q.z <= view && map.get(q).is_none_or(|t| t.shape() == Shape::Wall)
                };
                let buried = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1)]
                    .into_iter()
                    .all(|(dx, dy, dz)| solid(dx, dy, dz));
                if shape == Shape::Wall && buried && !stands {
                    continue;
                }
                let flat = Decor {
                    tree: None,
                    plant: None,
                    ..d
                };
                art.paint(map, flat, p, &mut bare);
                let standing = stands.then(|| {
                    art.paint(map, d, p, &mut tile);
                    let mut rgba = vec![0u8; tile.len() * 4];
                    for (i, (c, b)) in tile.iter().zip(&bare).enumerate() {
                        if c != b {
                            rgba[i * 4..i * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                        }
                    }
                    rgba
                });
                let (rx, ry) = turn(rot, (sx, sy), (x, y));
                let key = (rx + ry + z, z, 0, rx);
                let i = cell_at(x, y, z);
                if extent(shape, z).is_some() {
                    order.push((key, Draw::Block(i)));
                }
                if standing.is_some() {
                    order.push(((key.0, key.1, 1, key.3), Draw::Standing(i)));
                }
                let rise = (shape == Shape::Ramp)
                    .then(|| {
                        [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .find(|&(dx, dy)| map.walkable(p.offset(dx, dy, 1)))
                    })
                    .flatten();
                cells[i] = Some(Cell {
                    shape,
                    art: bare.clone(),
                    rise,
                    standing,
                });
            }
        }
    }
    for (i, u) in units.iter().enumerate() {
        if (low..=view).contains(&u.pos.z) {
            let (rx, ry) = turn(rot, (sx, sy), (u.pos.x, u.pos.y));
            order.push(((rx + ry + u.pos.z, u.pos.z, 2, rx), Draw::Unit(i)));
        }
    }
    order.sort_by_key(|(k, _)| *k);

    let top_room = 96;
    let w = (nx + ny) * W / 2 + W;
    let base_y = (view + 1 - low) * Z + top_room;
    let h = base_y + (nx + ny) * H / 2 + H;
    let mut img = Image::new(w as usize, h as usize);
    let origin = ny * W / 2 + W / 2;
    // The centre of a tile's diamond at height `up` pixels above the window's bottom.
    let centre = |(x, y): (i32, i32), up: i32| {
        let (rx, ry) = turn(rot, (sx, sy), (x, y));
        (
            origin + (rx - ry) * W / 2,
            base_y - (up - low * Z) + (rx + ry) * H / 2,
        )
    };
    let (zx, zy) = (sx, sy);
    for (_, what) in &order {
        match *what {
            Draw::Block(i) => {
                let z = i as i32 / (zx * zy) + low;
                let (x, y) = ((i as i32 % (zx * zy)) % zx, (i as i32 % (zx * zy)) / zx);
                let cell = cells[i].as_ref().unwrap();
                let (bottom, top) = extent(cell.shape, z).unwrap();
                let (cx, cy) = centre((x, y), top);
                let fade = 100 - 4 * (view - z).min(8) as u32;
                if let Some((dx, dy)) = cell.rise {
                    let (a, b) = (
                        turn(rot, (sx, sy), (x, y)),
                        turn(rot, (sx, sy), (x + dx, y + dy)),
                    );
                    let (cx, cy) = centre((x, y), bottom);
                    wedge(
                        &mut img,
                        (cx, cy),
                        (b.0 - a.0, b.1 - a.1),
                        cell,
                        px,
                        rot,
                        fade,
                    );
                } else {
                    block(&mut img, (cx, cy), top - bottom, cell, px, rot, fade);
                }
            }
            Draw::Standing(i) => {
                let z = i as i32 / (zx * zy) + low;
                let (x, y) = ((i as i32 % (zx * zy)) % zx, (i as i32 % (zx * zy)) / zx);
                let cell = cells[i].as_ref().unwrap();
                let (cx, cy) = centre((x, y), feet(cell.shape, z));
                let sprite = cell.standing.as_ref().unwrap();
                blit(&mut img, (cx - px / 2, cy - px + 2), sprite, px as usize);
            }
            Draw::Unit(i) => {
                let u = &units[i];
                let shape = map.get(u.pos).map_or(Shape::Open, |t| t.shape());
                let (cx, cy) = centre((u.pos.x, u.pos.y), feet(shape, u.pos.z));
                let s = u.side as i32;
                blit(&mut img, (cx - s / 2, cy - s + 3), &u.rgba, u.side);
            }
        }
    }
    img
}

fn blit(img: &mut Image, at: (i32, i32), rgba: &[u8], side: usize) {
    for sy in 0..side {
        for sx in 0..side {
            let i = (sy * side + sx) * 4;
            let a = u32::from(rgba[i + 3]);
            if a == 0 {
                continue;
            }
            let (x, y) = (at.0 + sx as i32, at.1 + sy as i32);
            if x < 0 || y < 0 || x as usize >= img.w || y as usize >= img.h {
                continue;
            }
            let o = (y as usize * img.w + x as usize) * 4;
            for c in 0..3 {
                img.rgba[o + c] = ((u32::from(rgba[i + c]) * a
                    + u32::from(img.rgba[o + c]) * (255 - a))
                    / 255) as u8;
            }
        }
    }
}

/// A ramp: a wedge climbing one level toward `up` (a step in the turned
/// view), drawn by laying down its surface and the rock under it from the
/// back to the front.
fn wedge(
    img: &mut Image,
    (cx, cy): (i32, i32),
    up: (i32, i32),
    cell: &Cell,
    px: i32,
    rot: u8,
    fade: u32,
) {
    const N: i32 = 96;
    let tex = |u: f32, v: f32| {
        let i = ((v * px as f32) as i32).clamp(0, px - 1) * px
            + ((u * px as f32) as i32).clamp(0, px - 1);
        cell.art[i as usize]
    };
    let mean = average(&cell.art);
    for s in 0..2 * N - 1 {
        for iu in (s - N + 1).max(0)..=s.min(N - 1) {
            let iv = s - iu;
            let (u, v) = ((iu as f32 + 0.5) / N as f32, (iv as f32 + 0.5) / N as f32);
            let t = match up {
                (1, 0) => u,
                (-1, 0) => 1.0 - u,
                (0, 1) => v,
                _ => 1.0 - v,
            };
            let rise = (t * Z as f32) as i32;
            let x = cx + ((u - v) * W as f32 / 2.0) as i32;
            let y = cy + ((u + v - 1.0) * H as f32 / 2.0) as i32 - rise;
            let (au, av) = art_at(rot, u, v);
            let shade = if v > 1.0 - 1.5 / N as f32 {
                LEFT
            } else if u > 1.0 - 1.5 / N as f32 {
                RIGHT
            } else {
                60
            };
            let rock = scale(mean, fade * shade / 100);
            for d in 1..=rise {
                img.put(x, y + d, rock);
            }
            img.put(x, y, scale(tex(au, av), fade));
        }
    }
}

/// One block whose top diamond is centred at `(cx, cy)` and which reaches
/// `height` pixels down the two front faces.
fn block(
    img: &mut Image,
    (cx, cy): (i32, i32),
    height: i32,
    cell: &Cell,
    px: i32,
    rot: u8,
    fade: u32,
) {
    let (hw, hh) = (W as f32 / 2.0, H as f32 / 2.0);
    let side = scale(average(&cell.art), fade);
    let wall = cell.shape == Shape::Wall || matches!(cell.shape, Shape::Ramp | Shape::Stair);
    let tex = |u: f32, v: f32| {
        let i = ((v * px as f32) as i32).clamp(0, px - 1) * px
            + ((u * px as f32) as i32).clamp(0, px - 1);
        cell.art[i as usize]
    };
    for y in cy - H / 2..cy + H / 2 + height {
        for x in cx - W / 2..cx + W / 2 {
            let (dx, dy) = (x as f32 + 0.5 - cx as f32, y as f32 + 0.5 - cy as f32);
            let (a, b) = (dx / hw, dy / hh);
            if a.abs() + b.abs() <= 1.0 {
                let (u, v) = ((a + b + 1.0) / 2.0, (b - a + 1.0) / 2.0);
                let (au, av) = art_at(rot, u, v);
                img.put(x, y, scale(tex(au, av), fade));
                continue;
            }
            let edge = hh * (1.0 - a.abs());
            if dy < edge || dy >= edge + height as f32 {
                continue;
            }
            let left = dx < 0.0;
            let t = (dy - edge) / height as f32;
            let base = if wall {
                tex((dx + hw) / W as f32, t)
            } else {
                side
            };
            let mut c = scale(base, fade * if left { LEFT } else { RIGHT } / 100);
            if dx.abs() < 1.0 || dy - edge < 1.0 {
                c = scale(c, 82);
            }
            img.put(x, y, c);
        }
    }
}

#[cfg(test)]
mod dump {
    use super::*;
    use crate::render::{Baked, PlantLook, TreeLook, lay_plants, lay_trees};
    use crate::{DEPTH, Sim, founding, site_sim, systems};
    use sim::{Area, Command, DigKind, DigOrder};
    use std::time::Instant;

    fn out_dir() -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(std::env::var("I62_OUT").expect("set I62_OUT"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn revealed(map: &Map) -> Map {
        let mut map = map.clone();
        let (sx, sy, sz) = map.size();
        for z in 0..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let p = Pos::new(x, y, z);
                    let t = map.get(p).unwrap();
                    map.set(p, t.with_revealed(true));
                }
            }
        }
        map
    }

    fn decor_levels(sim: &Sim) -> Vec<Vec<Decor>> {
        let world = &sim.world;
        let map = world.map();
        let (sx, sy, sz) = map.size();
        (0..sz)
            .map(|z| {
                let mut d = vec![Decor::default(); (sx * sy) as usize];
                lay_trees(
                    map,
                    &mut d,
                    world
                        .tree_parts()
                        .map(|(p, part, marked)| (p, TreeLook { part, marked })),
                    z,
                );
                lay_plants(
                    map,
                    &mut d,
                    world.plants().iter().map(|(&p, plant)| {
                        let look = PlantLook {
                            kind: plant.kind,
                            grown: plant.grown(),
                            ripe: plant.ripe,
                            season: world.season(),
                        };
                        (p, look)
                    }),
                    z,
                );
                d
            })
            .collect()
    }

    fn units(sim: &Sim, art: &Baked) -> Vec<Unit> {
        let world = &sim.world;
        let mut out = Vec::new();
        let side = art.sprite_px();
        for (id, c) in world.citizens().iter() {
            let look = systems::citizen_look(world, id, c);
            out.push(Unit {
                pos: c.pos,
                rgba: art.citizen(look),
                side,
            });
        }
        for (_, a) in world.animals().iter() {
            out.push(Unit {
                pos: a.pos,
                rgba: art.animal(a.species, a.tame()),
                side,
            });
        }
        for m in world.monsters() {
            let look = systems::monster_look(world, m);
            out.push(Unit {
                pos: m.pos,
                rgba: art.monster(look),
                side: look.side(),
            });
        }
        out
    }

    fn topdown(art: &Baked, sim: &Sim, decor: &[Vec<Decor>], z: i32) -> Image {
        let map = sim.world.map();
        let (sx, sy, _) = map.size();
        let n = (sx * 32) as usize;
        let mut img = Image::new(n, (sy * 32) as usize);
        let mut chunk = vec![0u8; 16 * 32 * 16 * 32 * 4];
        for cy in 0..sy / 16 {
            for cx in 0..sx / 16 {
                crate::render::draw_chunk(
                    art,
                    map,
                    &decor[z as usize],
                    z,
                    true,
                    (cx, cy),
                    &mut chunk,
                );
                for y in 0..512usize {
                    for x in 0..512usize {
                        let s = (y * 512 + x) * 4;
                        let d = ((cy as usize * 512 + y) * n + cx as usize * 512 + x) * 4;
                        img.rgba[d..d + 4].copy_from_slice(&chunk[s..s + 4]);
                    }
                }
            }
        }
        img
    }

    fn site() -> (sim::Atlas, (u32, u32)) {
        let mut best = None;
        for seed in 1..=8u64 {
            let atlas = sim::Atlas::generate(seed, 65);
            for y in (0..65).step_by(3) {
                for x in (0..65).step_by(3) {
                    if !atlas.can_settle(x, y) {
                        continue;
                    }
                    let g = atlas.ground(x, y, 2, DEPTH);
                    let (sx, sy, sz) = g.map.size();
                    let mut tops = std::collections::BTreeSet::new();
                    let mut water = 0;
                    for yy in 0..sy {
                        for xx in 0..sx {
                            if let Some(t) = (0..sz).rev().find(|&z| {
                                g.map
                                    .get(Pos::new(xx, yy, z))
                                    .is_some_and(|t| t.shape() != Shape::Open)
                            }) {
                                tops.insert(t);
                                if g.map.get(Pos::new(xx, yy, t)).unwrap().shape() == Shape::Liquid
                                {
                                    water += 1;
                                }
                            }
                        }
                    }
                    let score = (tops.len().min(5) as i32) * 100
                        + water.min(150)
                        + g.trees.len().min(60) as i32;
                    if tops.len() >= 3
                        && water > 20
                        && best
                            .as_ref()
                            .is_none_or(|b: &(i32, u64, u32, u32)| score > b.0)
                    {
                        best = Some((score, seed, x, y));
                    }
                }
            }
            if best.is_some_and(|b| b.0 >= 600) {
                break;
            }
        }
        let (score, seed, x, y) = best.expect("a site with hills and water");
        println!("site seed {seed} at ({x},{y}) score {score}");
        (sim::Atlas::generate(seed, 65), (x, y))
    }

    fn sx_of(sim: &Sim) -> i32 {
        sim.world.map().size().0
    }

    fn sy_of(sim: &Sim) -> i32 {
        sim.world.map().size().1
    }

    fn surface_top(sim: &Sim) -> i32 {
        let map = sim.world.map();
        let (sx, sy, sz) = map.size();
        (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                (0..sz).rev().find(|&z| {
                    map.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.shape() != Shape::Open)
                })
            })
            .max()
            .unwrap()
    }

    fn save_views(
        out: &std::path::Path,
        name: &str,
        art: &Baked,
        sim: &Sim,
        view: (i32, i32),
        top: &Image,
    ) {
        let decor = decor_levels(sim);
        let us = units(sim, art);
        let map = revealed(sim.world.map());
        for (rot, dir) in "nesw".chars().enumerate() {
            let t = Instant::now();
            let img = render(art, &map, &decor, &us, view, rot as u8);
            println!("{name} {dir}: {}x{} in {:?}", img.w, img.h, t.elapsed());
            img.save(&out.join(format!("{name}_{dir}.png")));
            if rot == 0 {
                img.zoomed(2).save(&out.join(format!("{name}_n_2x.png")));
            }
        }
        top.save(&out.join(format!("{name}_topdown.png")));
    }

    #[test]
    #[ignore]
    fn dump_iso() {
        let out = out_dir();
        let art = Baked::new();
        let (atlas, at) = site();
        let plan = founding::Plan::standard(&atlas.people, atlas.site_seed(at.0, at.1));
        let mut sim = site_sim(&atlas, at, 2, &plan);
        let top = surface_top(&sim);
        println!("highest ground z {top}, start {:?}", sim.surface);
        let decor = decor_levels(&sim);
        let low = (0..sy_of(&sim))
            .flat_map(|y| (0..sx_of(&sim)).map(move |x| (x, y)))
            .filter_map(|(x, y)| sim.world.map().top(x, y).map(|p| p.z))
            .min()
            .unwrap();
        let view = (top, top - low + 3);
        let td = topdown(&art, &sim, &decor, top);
        save_views(&out, "scene1", &art, &sim, view, &td);

        let map = sim.world.map();
        let (sx, sy, _) = map.size();
        let (_, _, sz) = map.size();
        let level = |x: i32, y: i32| {
            let z = (0..sz).rev().find(|&z| {
                map.get(Pos::new(x, y, z))
                    .is_some_and(|t| t.shape() != Shape::Open)
            })?;
            (map.get(Pos::new(x, y, z))?.shape() == Shape::Floor).then_some(z)
        };
        let flat = |x0: i32, y0: i32, w: i32, h: i32| {
            let s = level(x0, y0);
            s.filter(|_| (0..h).all(|j| (0..w).all(|i| level(x0 + i, y0 + j) == s)))
        };
        let (ox, oy, s) = (0..sy - 6)
            .flat_map(|y| (0..sx - 7).map(move |x| (x, y)))
            .filter_map(|(x, y)| flat(x, y, 7, 6).map(|s| (x, y, s)))
            .min_by_key(|&(x, y, s)| (s, (x - sx / 2).pow(2) + (y - sy / 2).pow(2), x, y))
            .expect("a flat 7x6 patch");
        println!("dig patch at ({ox},{oy}) level {s}");
        let dig = |kind: DigKind, a: (i32, i32, i32), b: (i32, i32, i32)| Command::Designate {
            area: Area::new(Pos::new(a.0, a.1, a.2), Pos::new(b.0, b.1, b.2)),
            order: DigOrder::new(kind),
        };
        let world = &mut sim.world;
        world.submit(dig(DigKind::Stair, (ox, oy + 1, s), (ox, oy + 1, s - 3)));
        for (x, y) in (1..5).flat_map(|x| (0..3).map(move |y| (x, y))) {
            if (x, y) != (3, 1) {
                let at = (ox + x, oy + y, s - 1);
                world.submit(dig(DigKind::Floor, at, at));
            }
        }
        world.submit(dig(
            DigKind::Floor,
            (ox + 1, oy + 1, s - 3),
            (ox + 4, oy + 3, s - 3),
        ));
        world.submit(dig(
            DigKind::Channel,
            (ox + 5, oy + 4, s),
            (ox + 6, oy + 5, s - 1),
        ));
        world.apply_pending();
        let t = Instant::now();
        for _ in 0..30_000 {
            world.step();
        }
        println!("sim 30000 ticks in {:?}", t.elapsed());
        for (i, (x, y, z)) in [
            (2, 0, s - 1),
            (4, 2, s - 1),
            (2, 2, s - 1),
            (2, 1, s - 3),
            (4, 3, s - 3),
        ]
        .into_iter()
        .enumerate()
        {
            let at = Pos::new(ox + x, oy + y, z);
            if world
                .map()
                .get(at)
                .is_some_and(|t| t.shape() == Shape::Floor)
            {
                world.submit(Command::SpawnCitizen { at });
            } else {
                println!("room spot {i} {at:?} not a floor");
            }
        }
        world.apply_pending();
        for z in [s - 3, s - 1, s] {
            let m = sim.world.map();
            let n = (0..sy)
                .flat_map(|y| (0..sx).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    m.get(Pos::new(x, y, z))
                        .is_some_and(|t| t.shape() == Shape::Floor)
                })
                .count();
            println!("level {z}: {n} floor tiles");
        }
        let decor = decor_levels(&sim);
        let td = topdown(&art, &sim, &decor, s);
        save_views(&out, "scene2", &art, &sim, (s - 1, 4), &td);
        let td = topdown(&art, &sim, &decor, s - 3);
        save_views(&out, "scene3", &art, &sim, (s - 3, 4), &td);
        let td = topdown(&art, &sim, &decor, s);
        save_views(&out, "scene2_surface", &art, &sim, (s, 5), &td);
    }
}
