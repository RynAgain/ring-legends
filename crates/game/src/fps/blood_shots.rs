//! Pictures of blood in the three views, for looking at by hand: `cargo
//! test -p game --bin ring-legends -- --ignored fps::blood_shots`. Pictures
//! go to `$BLOOD_OUT`. Below them, what it costs.

use super::body_shots::told;
use super::mourning_shots::{feed, grown};
use super::tomb_shots::shoot_all;
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::math::Vec2;
use sim::{
    Area, BloodKind, BloodMark, CitizenId, Command, DAY_TICKS, DebugAction, DebugEvent, Furniture,
    Pos, Shape, Tile, World, ZoneKind, material,
};

const Z: i32 = SURFACE - 3;
const ROWS: [(i32, u8); 3] = [(12, 2), (15, 3), (18, 4)];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A name for a picture, in a run of tests that soon ends.
fn named(name: String) -> &'static str {
    name.leak()
}

fn folder() -> String {
    let dir = std::env::var("BLOOD_OUT").expect("BLOOD_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

/// A lit hall under the ground with floors of stone, planks and sandstone from
/// west to east.
fn room() -> World {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(53, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(52, 24)).positions() {
        let made = match p.x {
            ..38 => material::STONE,
            38..46 => material::OAK,
            _ => material::SANDSTONE,
        };
        map.set(p, Tile::new(made, Shape::Floor).with_revealed(true));
    }
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(41, 23) });
    world.apply_pending();
    world
}

fn newcomer(world: &mut World, at: Pos) -> CitizenId {
    let before: Vec<CitizenId> = world.citizens().iter().map(|(id, _)| id).collect();
    world.submit(Command::SpawnCitizen { at });
    world.apply_pending();
    let new = |id: &CitizenId| !before.contains(id);
    let id = world.citizens().iter().map(|(id, _)| id).find(new);
    id.expect("came")
}

/// Just past the turn of a day, when a cut may clot.
fn morning(world: &mut World) {
    while world.tick() % DAY_TICKS != 1 {
        world.step();
    }
}

/// A light, a bad and a grave cut walk side by side along `rows`.
fn trails(world: &mut World, rows: [Pos; 3], long: i32) {
    morning(world);
    let walkers: Vec<_> = rows
        .into_iter()
        .zip(ROWS)
        .map(|(from, (_, points))| {
            let id = newcomer(world, from);
            let path = (1..=long).rev().map(|dx| from.offset(dx, 0, 0)).collect();
            world.bleeding_walk_for_tests(id, points, path);
            (id, from.offset(long, 0, 0))
        })
        .collect();
    for _ in 0..long * 7 {
        world.step();
        let there = |&(id, to): &(CitizenId, Pos)| {
            world.citizens().get(id).is_none_or(|c| c.pos.x >= to.x - 1)
        };
        if walkers.iter().all(there) {
            break;
        }
    }
    println!("trails: {} tiles", world.blood().len());
}

/// The same blood `ticks` older, with nobody adding to it.
fn older(world: &World, ticks: u16) -> World {
    let mut w = World::load_bytes(&world.save_bytes()).expect("loads");
    let marks: Vec<(Pos, BloodMark)> = w.blood().iter().map(|(&p, &m)| (p, m)).collect();
    for (p, m) in marks {
        let age = (m.age + ticks).min(BloodMark::life(m.amount) - 1);
        w.lay_blood(p, BloodMark { age, ..m });
    }
    w
}

#[test]
#[ignore = "draws with the GPU to $BLOOD_OUT"]
fn pictures_of_trails() {
    let dir = folder();
    let mut world = room();
    trails(&mut world, ROWS.map(|(y, _)| at(31, y)), 20);
    for (name, old) in [("fresh", 0), ("dried", 160)] {
        shoot_all(
            Sim::running(older(&world, old)),
            &dir,
            &[
                (
                    named(format!("trails-flat-{name}")),
                    false,
                    0,
                    at(41, 16),
                    0.5,
                ),
                (
                    named(format!("trails-flat-near-{name}")),
                    false,
                    0,
                    at(37, 16),
                    0.25,
                ),
                (
                    named(format!("trails-iso-{name}")),
                    true,
                    0,
                    at(41, 16),
                    0.6,
                ),
            ],
            &[
                (
                    named(format!("trails-fp-{name}")),
                    at(31, 20),
                    (40.0, 15.0),
                    -0.45,
                ),
                (
                    named(format!("trails-fp-sand-{name}")),
                    at(52, 20),
                    (44.0, 15.5),
                    -0.5,
                ),
            ],
        );
    }
}

/// Every kind of it, from a drop to a pool, wet to dry, on three floors.
#[test]
#[ignore = "draws with the GPU to $BLOOD_OUT"]
fn pictures_of_every_kind() {
    let dir = folder();
    let mut world = room();
    for (i, amount) in [1, 2, 5, 12].into_iter().enumerate() {
        for part in 0..4 {
            for x in [31, 39, 47] {
                let age = BloodMark::life(amount) / 4 * part;
                let kind = BloodKind::Blood;
                let p = at(x + i32::from(part), 11 + i as i32);
                world.lay_blood(p, BloodMark { kind, amount, age });
            }
        }
    }
    let kinds = [
        BloodKind::Embers,
        BloodKind::Dust,
        BloodKind::Metal,
        BloodKind::Glass,
        BloodKind::Ice,
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        for (j, amount) in [1, 2, 5, 12].into_iter().enumerate() {
            for x in [31, 39, 47] {
                let p = at(x + j as i32, 17 + i as i32);
                let old = BloodMark::life(amount) / 2;
                world.lay_blood(
                    p,
                    BloodMark {
                        kind,
                        amount,
                        age: 0,
                    },
                );
                let age = old + 1;
                world.lay_blood(p.offset(4, 0, 0), BloodMark { kind, amount, age });
            }
        }
    }
    shoot_all(
        Sim::running(world),
        &dir,
        &[
            ("kinds-flat-stone", false, 0, at(34, 16), 0.25),
            ("kinds-flat-wood", false, 0, at(42, 16), 0.25),
            ("kinds-flat-sand", false, 0, at(50, 16), 0.25),
            ("kinds-iso", true, 0, at(41, 16), 0.5),
        ],
        &[("kinds-fp", at(33, 24), (34.5, 17.0), -0.7)],
    );
}

/// The ground under the sky round `(x, y)`.
fn ground(world: &World, x: i32, y: i32) -> Pos {
    let (_, _, sz) = world.map().size();
    let mut column = (0..sz).rev().map(|z| Pos::new(x, y, z));
    column.find(|&p| world.map().walkable(p)).expect("ground")
}

/// A place in a desert, for its sand.
fn desert() -> sim::WorldMap {
    let atlas = sim::Atlas::generate_land(3, sim::ATLAS_SIZES[0]);
    let mut all = (0..atlas.size).flat_map(|y| (0..atlas.size).map(move |x| (x, y)));
    let sand = |x: u32, y: u32| atlas.get(x, y).biome == sim::Biome::Desert;
    let site = all.find(|&(x, y)| {
        (1..atlas.size - 1).contains(&x) && sand(x, y) && sand(x - 1, y) && sand(x + 1, y)
    });
    sim::WorldMap::new(&atlas, site.expect("a desert"))
}

fn outside(land: &str) -> World {
    let map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    if land == "sand" {
        world.set_world_map(desert());
    }
    if land == "snow" {
        let mut lands = world.world_map().clone();
        lands.climate = Some(sim::Climate {
            temperature: -8,
            rain: 100,
        });
        world.set_world_map(lands);
        while world.snow_depth() < 500 || world.weather() != sim::Weather::Clear {
            world.step();
        }
    }
    let at = ground(&world, 41, 23);
    world.submit(Command::SpawnCitizen { at });
    world.apply_pending();
    world
}

#[test]
#[ignore = "draws with the GPU to $BLOOD_OUT"]
fn pictures_of_trails_outside() {
    let dir = folder();
    for land in ["grass", "sand", "snow"] {
        let mut world = outside(land);
        let rows = ROWS.map(|(y, _)| ground(&world, 31, y));
        trails(&mut world, rows, 18);
        let z = ground(&world, 40, 15).z;
        let at = |x, y| Pos::new(x, y, z);
        for (name, old) in [("fresh", 0), ("dried", 160)] {
            shoot_all(
                Sim::running(older(&world, old)),
                &dir,
                &[
                    (
                        named(format!("{land}-flat-{name}")),
                        false,
                        0,
                        at(40, 16),
                        0.45,
                    ),
                    (
                        named(format!("{land}-iso-{name}")),
                        true,
                        0,
                        at(40, 16),
                        0.55,
                    ),
                ],
                &[(
                    named(format!("{land}-fp-{name}")),
                    at(31, 20),
                    (40.0, 15.0),
                    -0.45,
                )],
            );
        }
    }
}

/// Somebody cut in the west who walks to a hospital bed in the east, where a
/// doctor binds them.
#[test]
#[ignore = "draws with the GPU to $BLOOD_OUT"]
fn pictures_of_the_way_to_a_bed() {
    let dir = folder();
    let mut world = room();
    world.submit(Command::SetZone {
        area: Area::new(at(47, 11), at(51, 13)),
        zone: Some(ZoneKind::Hospital),
    });
    world.apply_pending();
    for x in [48, 50] {
        world.put_made_for_tests(at(x, 12), Furniture::Bed, material::OAK);
    }
    let hurt = newcomer(&mut world, at(32, 20));
    newcomer(&mut world, at(46, 20));
    morning(&mut world);
    world.bleeding_walk_for_tests(hurt, 4, Vec::new());
    world.lay_blood(
        at(32, 20),
        BloodMark {
            kind: BloodKind::Blood,
            amount: 5,
            age: 0,
        },
    );
    for _ in 0..160 {
        world.step();
    }
    let c = world.citizens().get(hurt).expect("lives");
    println!("at {:?}, bleeds {}", c.pos, c.body.bleeds());
    shoot_all(
        Sim::running(world),
        &dir,
        &[
            ("bed-flat", false, 0, at(41, 16), 0.5),
            ("bed-iso", true, 0, at(41, 16), 0.6),
        ],
        &[
            ("bed-fp-start", at(31, 22), (42.0, 16.0), -0.35),
            ("bed-fp-end", at(44, 16), (49.0, 12.5), -0.4),
        ],
    );
}

/// The tile with the most blood round it.
fn worst(world: &World) -> Pos {
    let near = |p: Pos| {
        let here = world
            .blood()
            .iter()
            .filter(|(q, _)| q.z == p.z && (q.x - p.x).abs() <= 8 && (q.y - p.y).abs() <= 6);
        here.map(|(_, m)| u32::from(m.amount)).sum::<u32>()
    };
    let all = world.blood().keys().copied();
    all.max_by_key(|&p| near(p)).expect("somebody bled")
}

fn call(world: &mut World, event: DebugEvent) -> bool {
    let free = world.debug_blocked(event).is_none();
    world.submit(Command::Debug(DebugAction::Event(event)));
    world.apply_pending();
    println!("{} come", world.raiders().len());
    free
}

#[test]
#[ignore = "draws with the GPU to $BLOOD_OUT"]
fn pictures_of_a_fight_and_a_field() {
    let dir = folder();
    for (name, event, ticks) in [
        ("raid", DebugEvent::Raid, 2_000),
        ("siege", DebugEvent::Siege, 6_000),
    ] {
        let mut world = grown(1, 30_000);
        assert!(call(&mut world, event));
        let mut shot = false;
        for tick in 0..ticks {
            feed(&mut world, tick);
            world.step();
            let pools = world.blood().values().filter(|m| m.amount >= sim::POOL_AT);
            let over = world.raiders().is_empty() && tick > 200;
            if !shot && pools.count() >= 4 {
                shot = true;
                pictures_at(&world, &dir, &format!("{name}-fight"));
            }
            if over {
                println!("{name} over after {tick}");
                break;
            }
        }
        pictures_at(&world, &dir, &format!("{name}-after"));
        pictures_at(
            &older(&world, 2 * DAY_TICKS as u16),
            &dir,
            &format!("{name}-dried"),
        );
    }
}

fn pictures_at(world: &World, dir: &str, name: &str) {
    let world = World::load_bytes(&world.save_bytes()).expect("loads");
    let p = worst(&world);
    println!("{name}: {} tiles, most at {p:?}", world.blood().len());
    let stand = Area::new(p.offset(-4, -4, 0), p.offset(4, 4, 0));
    let stand = (stand.positions())
        .filter(|&q| world.map().walkable(q) && !world.furniture().contains_key(&q))
        .max_by_key(|q| ((q.x - p.x).pow(2) + (q.y - p.y).pow(2)).min(18))
        .unwrap_or(p);
    let to = (p.x as f32 + 0.5, p.y as f32 + 0.5);
    shoot_all(
        Sim::running(world),
        dir,
        &[
            (named(format!("{name}-flat")), false, 0, p, 0.5),
            (named(format!("{name}-iso")), true, 0, p, 0.6),
        ],
        &[(named(format!("{name}-fp")), stand, to, -0.5)],
    );
}

fn again(world: &World, blood: bool) -> World {
    let mut w = World::load_bytes(&world.save_bytes()).expect("loads");
    if !blood {
        w.stop_blood_for_tests();
    }
    w
}

/// How much blood a siege of 60 leaves, and how long it lasts.
#[test]
#[ignore = "runs sieges, for a release build"]
fn marks_of_a_siege() {
    for seed in 1..=5 {
        let mut world = grown(seed, 30_000);
        if !call(&mut world, DebugEvent::Siege) {
            continue;
        }
        let (mut most, mut bytes, mut shown) = (0, 0, 0);
        let mut version = world.blood_version();
        let came = world.raiders().len();
        for tick in 0..8_000 {
            feed(&mut world, tick);
            world.step();
            if world.blood().len() > most {
                most = world.blood().len();
                bytes = world.blood_bytes_for_tests().len();
            }
            shown += u32::from(world.blood_version() != version);
            version = world.blood_version();
        }
        println!(
            "seed {seed}: {came} came, most {most} tiles, {bytes} bytes, shown {shown} times in 8000 ticks, {} living, save {} bytes",
            world.citizens().len(),
            world.save_bytes().len()
        );
    }
}

/// Both forts run side by side, so that whatever else the machine does falls
/// on both.
fn race(name: &str, world: &World, rounds: u32, ticks: u32) {
    let mut took = [const { Vec::new() }; 2];
    let mut tiles = 0;
    for round in 0..rounds {
        let mut forts = [again(world, false), again(world, true)];
        for tick in 0..ticks {
            let first = (round + tick) as usize % 2;
            for i in [first, 1 - first] {
                feed(&mut forts[i], tick);
                let from = std::time::Instant::now();
                forts[i].step();
                took[i].push(from.elapsed().as_secs_f64() * 1e6);
            }
            tiles = tiles.max(forts[1].blood().len());
        }
        assert_eq!(forts[0].events(), forts[1].events());
    }
    println!("{name}: up to {tiles} tiles");
    for (what, took) in ["without", "with"].into_iter().zip(&mut took) {
        println!("{name}: {what} blood, tick us {}", told(took));
    }
}

#[test]
#[ignore = "times ticks, for a release build on a quiet machine"]
fn cost_of_a_tick() {
    let world = grown(1, 30_000);
    race("quiet fort", &world, 4, 5_000);
    let mut world = world;
    for n in (20..).step_by(20) {
        if View::adults(&world).len() >= 60 {
            break;
        }
        world.fill_for_tests(n);
    }
    assert!(call(&mut world, DebugEvent::Raid));
    world.step();
    race("fight", &world, 40, 500);
}

/// Frames over a field of battle as it goes on, with the switch on and off.
#[test]
#[ignore = "times frames with the GPU, for a release build"]
fn cost_of_a_frame() {
    let mut world = grown(1, 30_000);
    assert!(call(&mut world, DebugEvent::Siege));
    while world.blood().len() < 150 {
        world.step();
    }
    let saved = world.save_bytes();
    let p = worst(&world);
    let mut walk = crate::rain::tests::fort(Sim::running(world), p, false);
    let run = |walk: &mut super::shots::Walk, name: &str| {
        let mut took = [const { Vec::new() }; 2];
        for round in 0..8 {
            for blood in [round % 2, 1 - round % 2] {
                let all = walk.app.world_mut();
                all.resource_mut::<View>().feel.blood = blood;
                all.resource_mut::<Sim>().world = World::load_bytes(&saved).expect("loads");
                for i in 0..260 {
                    let from = std::time::Instant::now();
                    walk.app.world_mut().resource_mut::<Sim>().world.step();
                    let stepped = from.elapsed();
                    walk.app.update();
                    if i >= 60 {
                        let all = (from.elapsed() - stepped).as_secs_f64() * 1e6;
                        took[blood as usize].push(all);
                    }
                }
            }
        }
        for (what, took) in ["off", "on"].into_iter().zip(&mut took) {
            println!("{name}: blood {what}, frame us {}", told(took));
        }
    };
    for (name, iso) in [("flat", false), ("iso", true)] {
        crate::rain::tests::look(&mut walk, p, iso, 1.0);
        run(&mut walk, name);
    }
    for blood in [0, 1, 0, 1] {
        let all = walk.app.world_mut();
        all.resource_mut::<View>().iso = false;
        all.resource_mut::<View>().feel.blood = blood;
        all.resource_mut::<Sim>().world = World::load_bytes(&saved).expect("loads");
        walk.enter();
        walk.stand(p, Vec2::new(p.x as f32 + 5.0, p.y as f32), -0.3);
        let mut took = Vec::new();
        for i in 0..800 {
            walk.app.world_mut().resource_mut::<Sim>().world.step();
            let from = std::time::Instant::now();
            walk.app.update();
            if i >= 60 {
                took.push(from.elapsed().as_secs_f64() * 1e6);
            }
        }
        println!("first person: blood {blood}, frame us {}", told(&mut took));
        println!("pictures {}", walk.session().atlas.len());
        walk.app.world_mut().resource_mut::<View>().first_person = None;
        for _ in 0..5 {
            walk.app.update();
        }
    }
}
