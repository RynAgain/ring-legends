//! Pictures of strangers' bodies, their bones, the burial pit and demon
//! ash in the three views, for looking at by hand: `cargo test -p game --bin
//! ring-legends -- --ignored fps::body_shots`. Pictures go to
//! `$BODIES_OUT`.

use super::shots::Walk;
use super::tomb_shots::shoot_all;
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use sim::{
    Area, Command, Folk, ItemKind, Likeness, PersonId, Pos, Pose, Quality, Shape, Tile, World,
    ZoneKind, material,
};

const Z: i32 = SURFACE - 3;
/// How many lie in each tile of the pit, from the west.
pub(crate) const HELD: [usize; 5] = [0, 1, 4, 7, sim::PIT_HOLDS];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Grown people who live elsewhere, a list for each folk.
fn strangers(world: &World) -> Vec<Vec<PersonId>> {
    let people = world.people();
    let grown = |id: &PersonId| {
        let p = people.get(*id);
        let here = matches!(p.home, sim::Home::Colony);
        p.alive() && !here && p.age(people.year) >= p.folk.adult_age()
    };
    let of = |folk: Folk| {
        let all = 0..people.len() as PersonId;
        all.filter(grown)
            .filter(|&id| people.get(id).folk == folk)
            .collect::<Vec<_>>()
    };
    Folk::ALL
        .map(of)
        .into_iter()
        .filter(|who| who.len() > 2)
        .collect()
}

/// People until `adults` of them are grown.
fn fill(world: &mut World, adults: usize) {
    for n in (20..).step_by(20) {
        world.fill_for_tests(n);
        if View::adults(world).len() >= adults {
            return;
        }
        assert!(n < 400, "too few people");
    }
}

/// A lit hall under the ground, with one citizen in it.
fn room() -> World {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(47, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(46, 24)).positions() {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(p, floor);
    }
    let mut world = World::new(map);
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(40, 23) });
    world.apply_pending();
    world
}

/// A hall under the ground. At the top a stranger of each folk, then the
/// colony's own dead with sleepers beside them, then more strangers and
/// bones; a pit below from empty to full.
pub(crate) fn hall() -> Sim {
    let mut world = room();
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.submit(Command::SetZone {
        area: Area::new(at(32, 20), at(31 + HELD.len() as i32, 20)),
        zone: Some(ZoneKind::BurialPit),
    });
    world.submit(Command::SetZone {
        area: Area::new(at(39, 19), at(42, 21)),
        zone: Some(ZoneKind::BurialPit),
    });
    world.apply_pending();
    fill(&mut world, 12);
    for (i, id) in View::adults(&world).into_iter().skip(1).take(4).enumerate() {
        world.die_for_tests(id, at(32 + 2 * i as i32, 14));
    }
    for (i, id) in View::adults(&world).into_iter().skip(1).take(4).enumerate() {
        world.sleep_for_tests(id, at(40 + i as i32, 14));
    }
    let of = strangers(&world);
    for (i, who) in of.iter().enumerate() {
        let (x, y) = (32 + 2 * (i % 7) as i32, i as i32 / 7);
        world.put_stranger_for_tests(who[0], at(x, 12 - y), false);
        world.put_stranger_for_tests(who[1], at(x + 1, 17 - y), i % 2 == 0);
    }
    let mut rest = of.iter().flat_map(|who| &who[2..]).copied();
    for (i, n) in HELD.into_iter().enumerate() {
        for who in rest.by_ref().take(n) {
            world.bury_stranger_for_tests(who, at(32 + i as i32, 20));
        }
    }
    for (x, y, n) in [
        (39, 19, 8),
        (40, 19, 8),
        (41, 19, 8),
        (39, 20, 8),
        (40, 20, 5),
    ] {
        for who in rest.by_ref().take(n) {
            world.bury_stranger_for_tests(who, at(x, y));
        }
    }
    Sim::running(world)
}

/// Every ash in a heap from three units to a full tile, a column each.
/// Below them, each set in a ring and in a sword, and five in statues.
fn ashes() -> Sim {
    let mut world = room();
    for (x, ash) in (32..).zip((0..material::ASHES).map(material::ash_of)) {
        for (y, amount) in (11..).zip([3, 20, 30, 40]) {
            world.submit(Command::AddGoods {
                at: at(x, y),
                material: ash,
                amount,
            });
        }
        for (y, kind, made) in [
            (16, ItemKind::PlainRing, material::GOLD),
            (17, ItemKind::Crown, material::SILVER),
            (18, ItemKind::Sword, material::STEEL_BAR),
        ] {
            let item = world.lay_item_for_tests(kind, made, at(x, y));
            world.set_gem_for_tests(item, ash, Quality::Plain);
        }
    }
    for (y, gem) in (11..).zip(material::GEMS) {
        world.submit(Command::AddGoods {
            at: at(43, y),
            material: material::cut_of(gem, 1),
            amount: 40,
        });
    }
    let king = Likeness::Person(Folk::Men, Pose::Ruling);
    for (i, n) in [1, 3, 6, 7, 9].into_iter().enumerate() {
        let p = at(32 + 2 * i as i32, 20);
        world.put_statue_for_tests(p, material::MARBLE, king, 2);
        let item = world.placed_items()[&p];
        world.set_gem_for_tests(item, material::ash_of(n), Quality::Plain);
    }
    world.apply_pending();
    Sim::running(world)
}

/// Grass where fifty raiders fell on one day.
fn field() -> Sim {
    let map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    let stand = |world: &World, x: i32, y: i32| {
        let tops = (0..world.map().size().2).rev().map(|z| Pos::new(x, y, z));
        tops.into_iter()
            .find(|&p| world.map().walkable(p))
            .expect("ground")
    };
    let mid = stand(&world, 38, 24);
    world.submit(Command::SpawnCitizen { at: mid });
    world.apply_pending();
    world.fill_for_tests(8);
    let of = strangers(&world);
    let band: Vec<PersonId> = of
        .iter()
        .flat_map(|who| who.iter().take(12))
        .copied()
        .collect();
    let mut rng = sim::Rng::new(5);
    for who in band.into_iter().take(50) {
        let near = |rng: &mut sim::Rng| (rng.range_i32(0, 12) + rng.range_i32(0, 12)) / 2;
        let p = stand(&world, 32 + near(&mut rng), 18 + near(&mut rng));
        world.put_stranger_for_tests(who, p, false);
    }
    for _ in 0..40 {
        world.step();
    }
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $BODIES_OUT"]
fn pictures_of_bodies_and_pits() {
    let dir = std::env::var("BODIES_OUT").expect("BODIES_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    shoot_all(
        hall(),
        &dir,
        &[
            ("flat-folk", false, 0, at(37, 14), 0.3),
            ("flat-pit", false, 0, at(37, 20), 0.3),
            ("flat-all", false, 0, at(38, 17), 0.6),
            ("iso-folk", true, 0, at(37, 14), 0.45),
            ("iso-pit", true, 0, at(37, 20), 0.45),
            ("iso-turned", true, 1, at(37, 20), 0.45),
        ],
        &[
            ("fp-folk", at(35, 15), (36.5, 12.0), -0.5),
            ("fp-body", at(36, 13), (36.5, 12.2), -0.7),
            ("fp-bones", at(35, 19), (35.5, 17.2), -0.7),
            ("fp-pit", at(35, 22), (34.5, 20.0), -0.6),
            ("fp-big-pit", at(40, 23), (40.5, 20.0), -0.5),
        ],
    );
    shoot_all(
        ashes(),
        &dir,
        &[
            ("ash-flat", false, 0, at(37, 13), 0.35),
            ("ash-flat-near", false, 0, at(34, 13), 0.15),
            ("ash-iso", true, 0, at(37, 13), 0.5),
            ("ash-set-flat", false, 0, at(37, 18), 0.3),
            ("ash-set-iso", true, 0, at(37, 18), 0.4),
        ],
        &[
            ("ash-fp", at(36, 15), (36.5, 12.0), -0.6),
            ("ash-set-fp", at(35, 19), (35.5, 16.5), -0.9),
            ("ash-statue-fp", at(36, 22), (36.5, 20.5), -0.2),
        ],
    );
    let sim = field();
    let mid = sim.world.citizens().iter().next().expect("one").1.pos;
    shoot_all(
        sim,
        &dir,
        &[
            ("field-flat", false, 0, mid, 0.5),
            ("field-iso", true, 0, mid, 0.7),
        ],
        &[("field-fp", mid, (38.0, 20.0), -0.3)],
    );
}

/// A fort that has run itself for some days, and the same fort after fifty
/// strangers died in and around it, without and with a pit.
fn forts() -> [(&'static str, Sim); 3] {
    let mut sim = crate::new_sim(1, crate::AREA);
    let world = &mut sim.world;
    world.submit(Command::SetAutoPreset {
        preset: sim::Preset::FullAuto,
    });
    fill(world, 40);
    for _ in 0..30_000 {
        world.step();
    }
    let saved = world.save_bytes();
    let fort = |dead: usize, pit: bool| {
        let mut world = World::load_bytes(&saved).expect("loads");
        let (sx, sy, _) = world.map().size();
        let top = |world: &World, x: i32, y: i32| {
            let mut column = (0..world.map().size().2).rev().map(|z| Pos::new(x, y, z));
            column.find(|&p| world.map().walkable(p))
        };
        if pit {
            let min = top(&world, sx / 2 + 12, sy / 2 + 12).expect("ground");
            world.submit(Command::SetZone {
                area: Area::new(min, min.offset(3, 1, 0)),
                zone: Some(ZoneKind::BurialPit),
            });
            world.apply_pending();
        }
        let band: Vec<PersonId> = strangers(&world).into_iter().flatten().take(dead).collect();
        let mut rng = sim::Rng::new(5);
        for who in band {
            let near = |rng: &mut sim::Rng, mid: i32| mid + rng.range_i32(-16, 16);
            let (x, y) = (near(&mut rng, sx / 2), near(&mut rng, sy / 2));
            if let Some(p) = top(&world, x, y) {
                world.put_stranger_for_tests(who, p, false);
            }
        }
        Sim::running(world)
    };
    [
        ("no dead", fort(0, false)),
        ("50 dead, no pit", fort(50, false)),
        ("50 dead, a pit", fort(50, true)),
    ]
}

/// The mean, the median, the 99th percentile and the worst, in microseconds.
pub(super) fn told(took: &mut [f64]) -> String {
    took.sort_by(f64::total_cmp);
    let n = took.len();
    format!(
        "mean {:.1} median {:.1} p99 {:.1} max {:.1}",
        took.iter().sum::<f64>() / n as f64,
        took[n / 2],
        took[n * 99 / 100],
        took[n - 1]
    )
}

#[test]
#[ignore = "times ticks and frames, for a release build on a quiet machine"]
fn cost_of_fifty_dead() {
    let us = |from: std::time::Instant| from.elapsed().as_secs_f64() * 1e6;
    let mut forts = forts();
    let mut ticks = [const { Vec::new() }; 3];
    let mut frames = [const { Vec::new() }; 3];
    for (i, (_, sim)) in forts.iter().enumerate() {
        let sim = Sim::running(World::load_bytes(&sim.world.save_bytes()).expect("loads"));
        let (sx, sy, _) = sim.world.map().size();
        println!("lying {}", sim.world.remains().len());
        let mut walk = Walk::on(sim, true);
        let mut view = walk.app.world_mut().resource_mut::<View>();
        view.z = SURFACE;
        view.look_at = Some(Pos::new(sx / 2, sy / 2, SURFACE));
        for _ in 0..120 {
            walk.app.update();
        }
        for _ in 0..1500 {
            let from = std::time::Instant::now();
            walk.app.update();
            frames[i].push(us(from));
        }
    }
    for _ in 0..60 {
        for (i, (_, sim)) in forts.iter_mut().enumerate() {
            for _ in 0..500 {
                let from = std::time::Instant::now();
                sim.world.step();
                ticks[i].push(us(from));
            }
        }
    }
    for (i, (name, _)) in forts.iter().enumerate() {
        println!("{name}: frame us {}", told(&mut frames[i]));
        println!(
            "{name}: first 5000 ticks us {}",
            told(&mut ticks[i][..5000].to_vec())
        );
        println!("{name}: tick us {}", told(&mut ticks[i]));
    }
}
