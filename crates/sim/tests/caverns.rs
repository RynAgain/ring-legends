//! A colony on a four chunk deep site digs stairwells from the surface to
//! each of the three cavern layers, and walkers can then reach them.

use sim::{Area, Atlas, Command, ItemKind, Pos, Shape, World, material};

/// The surface tile nearest the middle whose column also has a cavern
/// floor of `layer` on a flat, open spot, and that floor.
fn shaft(world: &World, layer: usize, near: Pos) -> (Pos, Pos) {
    let (sx, sy, sz) = world.map().size();
    let mut best: Option<(i32, Pos, Pos)> = None;
    for y in 0..sy {
        for x in 0..sx {
            let Some(top) = world.map().top(x, y) else {
                continue;
            };
            let flat = world
                .map()
                .get(top)
                .is_some_and(|t| t.shape() == Shape::Floor)
                && top.z + 1 < sz;
            if !flat {
                continue;
            }
            let Some(floor) = (0..top.z)
                .map(|z| Pos::new(x, y, z))
                .find(|&p| world.cavern_of(p) == Some(layer) && world.map().walkable(p))
            else {
                continue;
            };
            let d = (x - near.x).abs() + (y - near.y).abs();
            if best.is_none_or(|(b, ..)| d < b) {
                best = Some((d, top, floor));
            }
        }
    }
    let (_, top, floor) = best.expect("a column with this cavern");
    (top, floor)
}

#[test]
fn stairs_dug_from_the_surface_reach_every_cavern_layer() {
    let atlas = Atlas::generate(3, 65);
    let (x, y) = (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .find(|&(x, y)| atlas.can_settle(x, y) && atlas.cavern_layers(x, y) == 3)
        .expect("a site with three caverns");
    let ground = atlas.ground(x, y, 3, 4);
    let start = ground.start;
    let mut world = World::new(ground.map);
    for i in 0..8 {
        let at = Pos::new(start.x + i - 4, start.y, start.z);
        world.submit(Command::SpawnCitizen { at });
        world.submit(Command::AddItem {
            at,
            kind: ItemKind::Pick,
            material: material::STONE,
        });
    }
    world.submit(Command::AddGoods {
        at: start,
        material: material::STONE,
        amount: 200,
    });
    world.step();
    let shafts: Vec<(Pos, Pos)> = (0..3).map(|k| shaft(&world, k, start)).collect();
    for &(top, floor) in &shafts {
        assert!(
            !world.connected(start, floor),
            "{top:?} reaches {floor:?} undug"
        );
    }
    // The colony digs a well from its bottom, so the player takes it one
    // level lower at a time, as the stairs above are made.
    let mut next: Vec<i32> = shafts.iter().map(|&(top, _)| top.z).collect();
    let all_reached = |world: &World| {
        shafts
            .iter()
            .all(|&(_, floor)| world.connected(start, floor))
    };
    for tick in 0..400_000 {
        world.step();
        if tick % 100 == 0 {
            world.check_invariants().unwrap();
        }
        if world.stairwells().is_empty() {
            for (i, &(top, floor)) in shafts.iter().enumerate() {
                if next[i] >= floor.z {
                    let area = Area::new(
                        Pos::new(top.x, top.y, next[i]),
                        Pos::new(top.x, top.y, top.z),
                    );
                    world.submit(Command::PlanStairwell { area });
                    next[i] -= 1;
                }
            }
        }
        if all_reached(&world) {
            break;
        }
    }
    for (k, &(_, floor)) in shafts.iter().enumerate() {
        assert!(world.connected(start, floor), "cavern {k} not reached");
    }
}

#[test]
fn a_founded_site_keeps_its_cavern_mushroom_trees_and_forage_fungi() {
    let atlas = Atlas::generate(3, 65);
    let (x, y) = (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .find(|&(x, y)| atlas.can_settle(x, y) && atlas.cavern_layers(x, y) == 3)
        .expect("a site with three caverns");
    let ground = atlas.ground(x, y, 3, 4);
    let mut world = World::new(ground.map);
    for &at in &ground.trees {
        world.submit(Command::PlantTree { at, grown: true });
    }
    for &(at, kind) in &ground.plants {
        world.submit(Command::PlantWild {
            at,
            kind,
            grown: true,
        });
    }
    world.step();
    let in_caves = |p: &&Pos| world.cavern_of(**p).is_some();
    let planned = ground.trees.iter().filter(in_caves).count();
    assert!(planned > 0, "worldgen plans cavern mushroom trees");
    let grown = world.trees().keys().filter(in_caves).count();
    assert_eq!(grown, planned, "every planned mushroom tree takes root");
    let fungi = world
        .plants()
        .keys()
        .filter(|p| world.cavern_of(**p).is_some());
    assert!(fungi.count() > 0, "cavern fungi take root too");
}
