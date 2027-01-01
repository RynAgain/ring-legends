//! Floors and roofs seen from the side, on a small made-up fort.

use super::atlas::Atlas;
use super::mesh::{self, Layer};
use super::scene::{Grid, LEVEL, SLAB};
use crate::render::{Decor, MechLook};
use bevy::math::Vec3;
use sim::{Map, MaterialId, MechKind, Pos, Shape, Tile, material};

pub(super) const GROUND: i32 = 4;
const SIZE: i32 = 32;
const UP: i32 = GROUND + 1;

pub(super) fn fill(map: &mut Map, (x0, x1): (i32, i32), (y0, y1): (i32, i32), z: i32, tile: Tile) {
    for (x, y) in (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))) {
        map.set(Pos::new(x, y, z), tile.with_revealed(true));
    }
}

pub(super) fn open_ground() -> Map {
    let air = Tile::new(material::AIR, Shape::Open).with_revealed(true);
    let mut map = Map::new(2, 2, 1, air);
    let all = (0, SIZE - 1);
    for z in 0..GROUND {
        fill(
            &mut map,
            all,
            all,
            z,
            Tile::new(material::STONE, Shape::Wall),
        );
    }
    fill(&mut map, all, all, GROUND, floor(material::SOIL));
    map
}

pub(super) fn floor(m: MaterialId) -> Tile {
    Tile::new(m, Shape::Floor)
}

fn grid(map: &Map) -> Grid {
    Grid::build(map, |_| Vec::new())
}

/// A stone hut with a wood roof and a door, a house with a balcony, a
/// stairwell, two bridges over a channel and a ramp up to a deck, with each
/// level's decoration.
pub(super) fn fort() -> (Map, Vec<Vec<Decor>>) {
    let mut map = open_ground();
    let mut decor = vec![vec![Decor::default(); (SIZE * SIZE) as usize]; map.size().2 as usize];
    let (x, y) = (Shape::Wall, Shape::Stair);
    let (wall, stair) = (Tile::new(material::BLOCK, x), Tile::new(material::BLOCK, y));
    let (block, wood) = (floor(material::BLOCK), floor(material::WOOD));
    let air = Tile::new(material::AIR, Shape::Open);
    let mut mech = |x: i32, y: i32, z: i32, kind, on| {
        let at = &mut decor[z as usize][(y * SIZE + x) as usize];
        at.mech = Some(MechLook {
            kind,
            on,
            facing: 0,
        });
        at.made = material::WOOD;
    };

    fill(&mut map, (3, 7), (3, 7), GROUND, wall);
    fill(&mut map, (4, 6), (4, 6), GROUND, block);
    fill(&mut map, (5, 5), (7, 7), GROUND, block.with_blocked(true));
    mech(5, 7, GROUND, MechKind::Door, true);
    fill(&mut map, (3, 7), (3, 7), UP, wood);

    for (z, floor) in [(GROUND, block), (UP, wood)] {
        fill(&mut map, (12, 17), (3, 7), z, wall);
        fill(&mut map, (13, 16), (4, 6), z, floor);
        fill(&mut map, (14, 14), (7, 7), z, floor);
    }
    fill(&mut map, (13, 17), (8, 9), UP, wood);
    fill(&mut map, (12, 17), (3, 7), UP + 1, wood);

    fill(&mut map, (22, 26), (3, 7), UP, block);
    fill(&mut map, (23, 25), (4, 6), UP, air);
    fill(&mut map, (24, 24), (4, 4), UP, block);
    for z in GROUND..=UP + 1 {
        fill(&mut map, (24, 24), (5, 5), z, stair);
    }

    fill(&mut map, (1, 30), (14, 16), GROUND, air);
    fill(
        &mut map,
        (1, 30),
        (14, 16),
        GROUND - 1,
        floor(material::STONE),
    );
    let lake = Tile::new(material::WATER, Shape::Liquid);
    fill(&mut map, (16, 30), (14, 16), GROUND - 1, lake);
    for (x, y) in (10..=11).flat_map(|x| (14..=16).map(move |y| (x, y))) {
        mech(x, y, GROUND, MechKind::Bridge, false);
    }
    fill(&mut map, (10, 11), (14, 16), GROUND, wood);
    fill(&mut map, (20, 20), (14, 16), GROUND, wood);
    for (x, y) in (1..=15).flat_map(|x| (14..=16).map(move |y| (x, y))) {
        decor[GROUND as usize - 1][(y * SIZE + x) as usize].water = 7;
    }

    fill(&mut map, (26, 30), (22, 25), UP, block);
    let ramp = Tile::new(material::BLOCK, Shape::Ramp);
    fill(&mut map, (28, 28), (26, 26), GROUND, ramp);
    (map, decor)
}

/// A quad: its corners and which way it looks.
type Side = ([Vec3; 4], Vec3);

fn faces(grid: &Grid, layers: &[Layer]) -> Vec<Side> {
    let mut atlas = Atlas::default();
    let mut all = Vec::new();
    for (cx, cy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let built = mesh::build(grid, &mut atlas, (cx, cy, 0));
        for &layer in layers {
            for q in built.layers[layer as usize].positions.as_chunks::<4>().0 {
                let q = q.map(Vec3::from);
                let way = (q[2] - q[0]).cross(q[1] - q[0]).normalize_or_zero();
                all.push((q, way));
            }
        }
    }
    all
}

const LIT: [Layer; 2] = [Layer::Outdoor, Layer::Indoor];

/// Which ways the rims of the floor at `p` look.
fn rims(grid: &Grid, p: Pos) -> Vec<(i32, i32)> {
    let top = p.z as f32 * LEVEL;
    let middle = Vec3::new(p.x as f32 + 0.5, top - SLAB / 2.0, p.y as f32 + 0.5);
    let mut out: Vec<_> = faces(grid, &LIT)
        .into_iter()
        .filter(|(q, way)| {
            let (low, high) = (q[2].y, q[0].y);
            let at = q.iter().sum::<Vec3>() / 4.0;
            (low, high) == (top - SLAB, top) && at.distance(middle + *way * 0.5) < 1e-3
        })
        .map(|(_, way)| (way.x as i32, way.z as i32))
        .collect();
    out.sort();
    out
}

#[test]
fn a_floor_shows_a_rim_at_open_edges_and_none_where_it_goes_on() {
    let mut map = open_ground();
    fill(&mut map, (10, 11), (10, 10), UP, floor(material::WOOD));
    let grid = grid(&map);
    let (west, east) = (Pos::new(10, 10, UP), Pos::new(11, 10, UP));
    assert_eq!(rims(&grid, west), [(-1, 0), (0, -1), (0, 1)]);
    assert_eq!(rims(&grid, east), [(0, -1), (0, 1), (1, 0)]);
    // A top and an underside each, three rims each.
    let bare = faces(&self::grid(&open_ground()), &LIT).len();
    assert_eq!(faces(&grid, &LIT).len(), bare + 2 * (2 + 3));
}

#[test]
fn a_floor_is_walked_at_the_height_it_was_and_thick_below_it() {
    let (map, decor) = fort();
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    let (top, middle) = (UP as f32 * LEVEL, Vec3::new(15.5, 0.0, 9.5));
    let over = |way: Vec3| -> Vec<f32> {
        let all = faces(&grid, &LIT).into_iter();
        let here = all.filter(|(q, w)| {
            let at = q.iter().sum::<Vec3>() / 4.0;
            *w == way && (at - middle).with_y(0.0).length() < 0.1
        });
        here.map(|(q, _)| q[0].y).collect()
    };
    assert_eq!(over(Vec3::Y), [top, GROUND as f32 * LEVEL]);
    assert_eq!(over(Vec3::NEG_Y), [top - SLAB]);
}

#[test]
fn a_roof_shows_over_a_door_and_along_the_walls_it_lies_on() {
    let (map, decor) = fort();
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    for x in 4..=6 {
        assert_eq!(rims(&grid, Pos::new(x, 7, UP)), [(0, 1)], "{x}");
    }
    let door = Pos::new(5, 7, GROUND);
    let leaf = mesh::door(&mut Atlas::default(), &grid, door);
    let top = leaf.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
    assert!(
        (top - (LEVEL - SLAB)).abs() < 1e-4,
        "the leaf ends at {top}"
    );

    // Rock with a floor of its own kind is all one.
    let mut map = open_ground();
    fill(
        &mut map,
        (4, 4),
        (4, 4),
        GROUND,
        Tile::new(material::WOOD, Shape::Wall),
    );
    fill(&mut map, (4, 4), (4, 4), UP, floor(material::WOOD));
    assert!(rims(&self::grid(&map), Pos::new(4, 4, UP)).is_empty());
}

#[test]
fn a_stairwell_shows_the_edge_of_its_hole_and_landings() {
    let (map, _) = fort();
    let grid = grid(&map);
    // Beside the hole, and the landing with a floor to its north only.
    assert_eq!(rims(&grid, Pos::new(23, 7, UP)), [(0, -1), (0, 1)]);
    assert_eq!(rims(&grid, Pos::new(24, 5, UP)), [(-1, 0), (0, 1), (1, 0)]);
    // The last tread is the landing: nothing else comes up through it.
    let top = UP as f32 * LEVEL;
    let inside = |q: &[Vec3; 4]| {
        let (low, high) = (q[0].min(q[2]), q[0].max(q[2]));
        let here = low.x >= 24.0 && high.x <= 25.0 && low.z >= 5.0 && high.z <= 6.0;
        here && high.y > top - SLAB && (low.y < top || high.y == top)
    };
    let found = faces(&grid, &LIT);
    let found = found
        .iter()
        .filter(|(q, way)| inside(q) && *way != Vec3::NEG_Y)
        .count();
    assert_eq!(found, 1 + 3, "the landing's top and rims");
}

#[test]
fn a_bridge_shows_its_edges_over_the_channel_clear_of_the_water() {
    let (map, decor) = fort();
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    assert_eq!(rims(&grid, Pos::new(10, 15, GROUND)), [(-1, 0)]);
    assert_eq!(rims(&grid, Pos::new(11, 15, GROUND)), [(1, 0)]);
    assert_eq!(rims(&grid, Pos::new(20, 14, GROUND)), [(-1, 0), (1, 0)]);
    let under = GROUND as f32 * LEVEL - SLAB;
    let wet = faces(&grid, &[Layer::Water]);
    let wet: Vec<_> = wet.iter().filter(|(_, way)| *way == Vec3::Y).collect();
    assert!(!wet.is_empty());
    for (q, _) in wet {
        assert!(q[0].y < under, "water at {} under {under}", q[0].y);
    }
}

#[test]
fn a_ramp_meets_its_floor_with_no_rim_between() {
    let (map, _) = fort();
    let grid = grid(&map);
    assert_eq!(rims(&grid, Pos::new(28, 25, UP)), []);
    assert_eq!(rims(&grid, Pos::new(27, 25, UP)), [(0, 1)]);
}

/// Two faces in one plane flicker.
#[test]
fn no_two_faces_lie_in_one_plane() {
    let (mut map, mut decor) = fort();
    // Under a roof, all that stands tall and reaches the edge of its tile.
    fill(&mut map, (1, 9), (19, 29), UP, floor(material::WOOD));
    let shelf = sim::Furniture::Bookcase;
    for (i, x) in (1..=9).enumerate() {
        let piece = [
            shelf,
            sim::Furniture::WeaponRack,
            sim::Furniture::ArmorStand,
        ][i % 3];
        let here = &mut decor[GROUND as usize][(29 * SIZE + x) as usize];
        here.part = crate::render::shapes::Part::of(piece, Pos::new(x, 29, GROUND))
            .next()
            .map(|(_, part)| part);
    }
    // A lake, and a ramp that leads nowhere, on rock.
    let ramp = Tile::new(material::BLOCK, Shape::Ramp);
    fill(&mut map, (20, 20), (27, 27), GROUND, ramp);
    let lake = Tile::new(material::WATER, Shape::Liquid);
    fill(&mut map, (12, 14), (22, 24), GROUND, lake);
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    let all: Vec<_> = faces(&grid, &LIT)
        .into_iter()
        // The flanks of a ramp, seen only from outside, where no rim is.
        .filter(|(q, _)| q[0] != q[3] && q[1] != q[2])
        .map(|(q, way)| {
            let low = q.into_iter().reduce(Vec3::min).expect("four");
            (low, q.into_iter().reduce(Vec3::max).expect("four"), way)
        })
        .collect();
    let roof = UP as f32 * LEVEL - SLAB;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let (low, high) = (a.0.max(b.0), a.1.min(b.1));
            let shared = (high - low).to_array();
            let wide = shared.iter().filter(|&&v| v > 1e-3).count();
            let flat = shared.iter().all(|&v| v > -1e-4);
            // How a piece's own boxes meet is the piece's affair.
            if low.z >= 29.0 && high.z <= 30.0 && high.y < roof {
                continue;
            }
            assert!(!(a.2 == b.2 && wide == 2 && flat), "{a:?} and {b:?}");
        }
    }
}
