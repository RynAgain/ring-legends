use super::atlas::{Atlas, Tex, uv};
use super::mesh::{self, CORNERS, ChunkMesh, LIFTED, Layer, Quads};
use super::scene::{Grid, LEVEL};
use super::slab_tests::{fill, floor, open_ground};
use super::waves::{HIGHEST, lift};
use crate::render::Decor;
use crate::water::Waters;
use bevy::math::Vec2;
use sim::{Pos, Shape, Tile, WorldMap, material};
use std::collections::BTreeMap;

const WIDE: i32 = 32;
const TOP: i32 = 4;
const PIT: i32 = TOP - 1;
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Ground with a lake in one corner, and a pit in it that the lake and a
/// pool of every depth beside every other fall into.
fn pools(magma: bool) -> Grid {
    let mut map = open_ground();
    let air = Tile::new(material::AIR, Shape::Open);
    fill(&mut map, (10, 20), (10, 20), PIT, floor(material::STONE));
    fill(&mut map, (10, 20), (10, 20), TOP, air);
    let lake = Tile::new(material::WATER, Shape::Liquid);
    fill(&mut map, (2, 9), (2, 14), TOP, lake);
    Grid::build(&map, |z| {
        let mut level = vec![Decor::default(); (WIDE * WIDE) as usize];
        let mut put = |x: i32, y: i32, deep: u8| {
            let at = &mut level[(y * WIDE + x) as usize];
            *(if magma { &mut at.magma } else { &mut at.water }) = deep;
        };
        for (x, y) in (10..=20).flat_map(|x| (10..=20).map(move |y| (x, y))) {
            if z == PIT && x < 20 {
                put(x, y, (((x * 7) ^ (y * 5)) % 8) as u8);
            }
        }
        for (x, y) in (10..=20).flat_map(|x| (4..=9).map(move |y| (x, y))) {
            if z == TOP {
                put(x, y, (((x * 3) ^ (y * 11)) % 8) as u8);
            }
        }
        level
    })
}

fn built(grid: &Grid) -> ChunkMesh {
    built_from(grid, &mut Atlas::default())
}

fn built_from(grid: &Grid, atlas: &mut Atlas) -> ChunkMesh {
    let mut all = ChunkMesh::default();
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let mesh = mesh::build(grid, atlas, (x, y, 0));
        for (to, from) in all.layers.iter_mut().zip(mesh.layers) {
            to.positions.extend(from.positions);
            to.uvs.extend(from.uvs);
            to.sway.extend(from.sway);
        }
    }
    all
}

fn water(mesh: &ChunkMesh) -> &Quads {
    &mesh.layers[Layer::Water as usize]
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.002
}

/// The highest and lowest points of the faces of water straight over each
/// edge of a tile, by the edge's ends.
fn curtains(mesh: &ChunkMesh) -> BTreeMap<[i32; 4], Vec<[f32; 4]>> {
    let mut found: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for face in water(mesh).positions.chunks(4) {
        let [a, b, c, d] = [face[0], face[1], face[2], face[3]];
        if a[0] == b[0] || a[2] == b[2] {
            // A top has its third corner a part of a tile further on.
            let across = (c[0] - b[0]).abs().max((c[2] - b[2]).abs());
            if across < 0.3 {
                let ends = [a[0], a[2], b[0], b[2]].map(|v| v as i32);
                found
                    .entry(ends)
                    .or_default()
                    .push([a[1], b[1], c[1], d[1]]);
            }
        }
    }
    found
}

#[test]
fn no_gap_shows_where_water_meets_water_a_bank_or_a_fall() {
    let grid = pools(false);
    let mesh = built(&grid);
    let curtains = curtains(&mesh);
    let (mut met, mut banks, mut falls) = (0, 0, 0);
    let all = (PIT..=TOP).flat_map(|z| (0..WIDE).map(move |x| (x, z)));
    for p in all.flat_map(|(x, z)| (0..WIDE).map(move |y| Pos::new(x, y, z))) {
        if grid.cell(p).solid() || mesh::pooled(&grid, p).is_none() {
            continue;
        }
        for (dx, dy) in SIDES {
            let q = p.offset(dx, dy, 0);
            if grid.cell(q).solid() {
                continue;
            }
            // The two ends of the edge between them, as the side has them.
            let (mx, my) = ((1 + dx) as f32 / 2.0, (1 + dy) as f32 / 2.0);
            let (tx, ty) = (-dy as f32 / 2.0, dx as f32 / 2.0);
            let ends = [[mx - tx, my - ty], [mx + tx, my + ty]];
            let height = |r: Pos, [x, y]: [f32; 2]| {
                let within = [x - (r.x - p.x) as f32, y - (r.y - p.y) as f32];
                let over = mesh::surface(&grid, r, within)?;
                Some(r.z as f32 * LEVEL + over)
            };
            let tops = ends.map(|e| height(p, e).expect("wet"));
            let fallen = grid.cell(q).kind == super::scene::Kind::Open;
            let land = |e| {
                let down = || height(q.down(), e).filter(|_| fallen);
                height(q, e).or_else(down)
            };
            let feet = ends.map(|e| land(e).unwrap_or(p.z as f32 * LEVEL));
            if (0..2).all(|i| feet[i] >= tops[i] - 0.001) {
                met += 1;
                continue;
            }
            let at = ends.map(|[x, y]| [p.x as f32 + x, p.y as f32 + y].map(|v| v as i32));
            let key = |[a, b]: [[i32; 2]; 2]| [a[0], a[1], b[0], b[1]];
            let (one, other) = (key(at), key([at[1], at[0]]));
            // A fall's foot stands a little out from the rock.
            let slack = if feet[0] < p.z as f32 * LEVEL {
                0.1
            } else {
                0.002
            };
            let shuts = |h: &[f32; 4], i: usize, j: usize| {
                near(h[0], tops[i])
                    && near(h[1], tops[j])
                    && h[3] <= feet[i].min(tops[i]) + slack
                    && h[2] <= feet[j].min(tops[j]) + slack
            };
            let drawn = |edge, i, j| {
                let at = curtains.get(&edge).into_iter().flatten();
                at.into_iter().any(|h| shuts(h, i, j))
            };
            let drawn = drawn(one, 0, 1) || drawn(other, 1, 0);
            assert!(drawn, "{p:?} to {q:?}: {tops:?} over {feet:?}");
            if fallen { falls += 1 } else { banks += 1 }
        }
    }
    assert!(met > 50 && banks > 10 && falls > 5, "{met} {banks} {falls}");
}

#[test]
fn waves_lift_open_water_alone_and_leave_it_level_with_its_bank() {
    let mut map = open_ground();
    let lake = Tile::new(material::WATER, Shape::Liquid);
    fill(&mut map, (0, 20), (0, 31), TOP, lake);
    let waters = Waters::of(&map, &WorldMap::default());
    let mut highest = 0.0f32;
    for step in 0..2000 {
        let secs = step as f32 * 0.07;
        let y = 1.0 + (step % 290) as f32 / 10.0;
        // The bank is flat from a little before its edge.
        for x in [20.7, 20.9, 21.0, 21.5] {
            assert_eq!(lift(&waters, Vec2::new(x, y), secs), 0.0, "{x} {y}");
        }
        for x in [3.0, 12.5, 17.0, 19.0] {
            let up = lift(&waters, Vec2::new(x, y), secs);
            assert!((0.0..=HIGHEST).contains(&up), "{x} {y} up {up}");
            highest = highest.max(up);
        }
    }
    assert!(highest > 0.01, "waves rise {highest}");

    let grid = pools(false);
    let mesh = built(&grid);
    let quads = water(&mesh);
    for (at, sway) in quads.positions.iter().zip(&quads.sway) {
        let by_lake = at[0] <= 10.5 && at[2] <= 15.5;
        assert!(by_lake || sway[0] >= 0.0, "a pool is lifted at {at:?}");
    }
    assert!(quads.sway.iter().any(|s| s[0] == LIFTED));
}

#[test]
fn magma_keeps_its_own_look_and_lies_as_it_did() {
    let grid = pools(true);
    let mut atlas = Atlas::default();
    let slot = atlas.slot(Tex::Magma);
    let mesh = built_from(&grid, &mut atlas);
    for at in &water(&mesh).positions {
        assert!(at[0] <= 10.1 && at[2] <= 15.1, "magma waves at {at:?}");
    }
    let liquid = &mesh.layers[Layer::Liquid as usize];
    let mut level = 0;
    for p in (0..WIDE).flat_map(|x| (0..WIDE).map(move |y| Pos::new(x, y, TOP))) {
        let deep = grid.cell(p).things.magma;
        if deep == 0 {
            continue;
        }
        level += 1;
        let h = TOP as f32 * LEVEL + mesh::deepness(deep);
        for (a, b) in CORNERS {
            let corner = [(p.x + i32::from(a)) as f32, h, (p.y + i32::from(b)) as f32];
            assert!(liquid.positions.contains(&corner), "{p:?} {corner:?}");
        }
    }
    assert!(level > 20);
    let own = CORNERS.map(|(a, b)| uv(slot, a.into(), b.into()));
    assert!(liquid.uvs.iter().all(|at| own.contains(at)));
}
