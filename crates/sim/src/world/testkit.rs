//! Small worlds for the unit tests in the other modules.

use super::{CitizenId, World};
use crate::{
    ATLAS_SIZES, Area, Atlas, CHUNK, Command, Home, Map, MechKind, PersonId, Pos, Register, Rng,
    Shape, Tile, WorldMap, material,
};

/// Z of the floor in [`hall`].
pub const Z: i32 = 5;

/// A walled-in floor 40 by 16 at z 5 and z 6, nobody in it.
pub fn hall() -> World {
    let mut map = Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
    for z in [Z, Z + 1] {
        for y in 0..16 {
            for x in 0..40 {
                map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Floor));
            }
        }
    }
    map.reveal_from([Pos::new(0, 0, Z), Pos::new(0, 0, Z + 1)]);
    World::new(map)
}

/// A citizen off the register at `x`, `y` on the hall floor.
pub fn citizen(w: &mut World, x: i32, y: i32) -> CitizenId {
    w.add_citizen(Pos::new(x, y, Z), None)
}

/// A hall with a citizen held to a burrow over the east end, on both
/// floors, with searches recorded. The west end is barred to them.
pub fn held_east() -> (World, CitizenId) {
    let mut w = hall();
    let cid = citizen(&mut w, 2, 2);
    w.submit(Command::AddBurrow);
    for z in [Z, Z + 1] {
        w.submit(Command::PaintBurrow {
            burrow: 0,
            area: Area::new(Pos::new(30, 0, z), Pos::new(39, 15, z)),
            on: true,
        });
    }
    w.submit(Command::AssignBurrow {
        citizen: cid,
        burrow: Some(0),
    });
    w.apply_pending();
    w.record_searches(true);
    (w, cid)
}

/// A citizen for each of the first `n` genesis people, in a row.
pub fn folk(w: &mut World, n: usize) -> Vec<(CitizenId, PersonId)> {
    w.people = Register::lineage(7, 6);
    (0..n)
        .map(|i| {
            let p = i as PersonId;
            (w.add_citizen(Pos::new(i as i32, 0, Z), Some(p)), p)
        })
        .collect()
}

/// A colony of `folk` citizens in the surface world, where every faction
/// stands at `standing` with it and every town has heard of it.
pub fn hostile_colony(standing: i8, folk: usize) -> World {
    const SURFACE: i32 = 10;
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let town = &a.settlements[0];
    let site = (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .filter(|&(x, y)| a.can_settle(x, y))
        .find(|&s| {
            WorldMap::new(&a, s)
                .travel_days((town.x, town.y), s)
                .is_some_and(|d| (6..12).contains(&d))
        })
        .expect("a site");
    let mut w = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    w.set_migration(false);
    let mut wm = WorldMap::new(&a, site);
    wm.standing.iter_mut().for_each(|s| *s = standing);
    wm.heard.iter_mut().for_each(|h| *h = Some(0));
    w.set_world_map(wm);
    w.set_people(a.people.clone());
    for (i, &person) in a
        .people
        .adults_at(Home::Town(1))
        .iter()
        .take(folk)
        .enumerate()
    {
        w.submit(Command::SpawnPerson {
            at: Pos::new(CHUNK / 2 + i as i32, CHUNK / 2, SURFACE),
            person,
        });
    }
    w.step();
    w
}

/// Two walled rooms one above the other at z 5 and z 6, joined by a stair
/// at (6, 2) with a hatch on top of it, worked by a lever at `lever`. The
/// hatch is open, and both kinds of stores lie upstairs.
pub fn cellar(lever: Pos) -> (World, Pos) {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for z in [Z, Z + 1] {
        for y in 0..5 {
            for x in 0..8 {
                map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map.set(Pos::new(6, 2, z), Tile::new(material::STONE, Shape::Stair));
    }
    map.reveal_from([Pos::new(0, 0, Z), Pos::new(0, 0, Z + 1)]);
    let mut w = World::new(map);
    let hatch = Pos::new(6, 2, Z + 1);
    for (p, kind) in [(hatch, MechKind::Hatch), (lever, MechKind::Lever)] {
        w.submit(Command::PlaceMechanism {
            area: Area::single(p),
            kind,
        });
    }
    w.submit(Command::LinkSignal {
        source: lever,
        target: hatch,
        on: true,
    });
    w.apply_pending();
    w.add_goods(Pos::new(1, 1, Z + 1), material::DRINK, 20);
    w.add_goods(Pos::new(2, 1, Z + 1), material::FOOD, 20);
    (w, hatch)
}
