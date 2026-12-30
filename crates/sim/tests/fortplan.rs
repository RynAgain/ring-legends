//! The fort plan fits flat rock, and its parts do what its counts say.

use sim::fortplan::{self, BAND_BOTTOM, BAND_TOP, Use};
use sim::{CHUNK, Command, Map, Pos, Preset, Priority, Rng, World};

const SURFACE: i32 = 20;
/// Index of the surface site phase; the entry comes first.
const SITE: usize = 1;

/// Flat ground at `SURFACE` over rock, 48 tiles a side, sky above.
fn ground() -> (World, Pos) {
    let mut map = Map::layered(3, 3, 2, SURFACE, &mut Rng::new(3));
    map.reveal_from([Pos::new(CHUNK, CHUNK, SURFACE)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::SetAutoPreset {
        preset: Preset::Manual,
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(CHUNK, CHUNK, SURFACE),
    });
    w.step();
    (w, Pos::new(4, 4, SURFACE))
}

#[test]
fn every_part_fits_flat_rock() {
    let (w, at) = ground();
    for (i, phase) in fortplan::plan()
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != SITE)
    {
        for part in &phase.parts {
            let plan = w.plan_stamp(&part.stamp, part.anchor(at));
            assert_eq!(plan.refused(), &[], "phase {i} {}", part.name);
            let digs = plan.steps().iter().filter(|(_, c)| c.dig.is_some()).count();
            let want = part.cells().filter(|(_, c)| c.dig.is_some()).count();
            assert!(
                digs + 1 >= want && digs <= want + 2,
                "phase {i} {}: {digs} of {want}",
                part.name
            );
        }
    }
}

#[test]
fn phases_are_placed_by_the_commands_they_make() {
    let (mut w, at) = ground();
    let phase = &fortplan::plan()[0];
    let mut dug = std::collections::BTreeSet::new();
    for part in phase.parts.iter().filter(|p| p.wave == 0) {
        let anchor = part.anchor(at);
        for (p, c) in w.plan_stamp(&part.stamp, anchor).steps() {
            if c.dig.is_some() {
                dug.insert(*p);
            }
        }
        w.submit(Command::PlaceStamp {
            stamp: part.stamp.clone(),
            at: anchor,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
    }
    w.step();
    assert!(dug.len() > 50);
    assert_eq!(w.jobs().len(), dug.len());
}

#[test]
fn stone_is_dug_in_the_band_and_beds_reach_250() {
    let plan = fortplan::plan();
    let stats: Vec<_> = plan.iter().map(|p| p.stats()).collect();
    for (i, s) in stats.iter().enumerate().filter(|(i, _)| *i != SITE) {
        assert!(s.stone > 0, "phase {i}");
        assert!(
            s.levels.iter().all(|&z| (BAND_BOTTOM..=0).contains(&z)),
            "phase {i}"
        );
    }
    assert_eq!(stats[SITE].stone, 0);
    let dorm: usize = plan
        .iter()
        .flat_map(|p| p.parts.iter())
        .flat_map(|p| p.uses.iter().map(move |(k, u)| (p, k, u)))
        .filter(|(p, k, u)| {
            matches!(u, Use::Dorm | Use::Barracks | Use::Bedroom)
                && p.cells()
                    .any(|(at, c)| at == **k && c.furniture == Some(sim::Furniture::Bed))
        })
        .count();
    assert!(dorm >= 250, "{dorm} beds");
    let first_stone = BAND_TOP;
    assert!(stats[0].levels.contains(&first_stone));
}

#[test]
fn the_kept_names_are_the_plans_own_and_are_worked_out_once() {
    let plan: Vec<_> = fortplan::plan().iter().map(|p| p.name).collect();
    assert_eq!(fortplan::names(), plan);
    assert!(std::ptr::eq(fortplan::names(), fortplan::names()));
}

#[test]
fn guilds_cover_every_labor_but_hauling() {
    let plan = fortplan::plan();
    let halls = plan[4]
        .parts
        .iter()
        .filter(|p| p.uses.values().any(|u| *u == Use::Guild))
        .count();
    assert_eq!(halls, 10);
}

#[test]
fn entry_comes_first_and_the_site_is_small() {
    let plan = fortplan::plan();
    assert!(plan[0].name.contains("Entry"));
    assert!(plan[0].stats().beds > 0 && plan[0].stats().benches > 0);
    let later: usize = plan[2..].iter().map(|p| p.stats().dig).sum();
    assert!(plan[SITE].stats().dig < later);
}

#[test]
fn core_has_a_well_and_the_last_level_is_private_rooms() {
    let plan = fortplan::plan();
    let well = plan[2]
        .parts
        .iter()
        .flat_map(|p| p.cells())
        .filter(|(_, c)| c.furniture == Some(sim::Furniture::Well))
        .count();
    assert_eq!(well, 1);
    let doors: usize = plan[6]
        .parts
        .iter()
        .flat_map(|p| p.cells())
        .filter(|(_, c)| c.door)
        .count();
    let beds = plan[6].stats().beds;
    assert_eq!((doors, beds), (48, 48));
}

#[test]
fn two_stair_cores_keep_walks_short() {
    let walk = fortplan::longest_bed_walk().expect("every bed reaches a dining hall");
    assert!(walk <= 40, "{walk}");
}

/// Flat ground with a lake on its west side: water on the tiles of x 20..30
/// at the ground level, as the seeds' lakes are.
fn shore() -> (World, (i32, i32, i32)) {
    let (w, _) = ground();
    let mut map = w.map().clone();
    for y in 10..40 {
        for x in 20..30 {
            map.set(
                Pos::new(x, y, SURFACE),
                sim::Tile::new(sim::material::WATER, sim::Shape::Liquid).with_revealed(true),
            );
        }
    }
    let mut w2 = World::new(map);
    w2.set_migration(false);
    w2.submit(Command::SetAutoPreset {
        preset: Preset::Manual,
    });
    for i in 0..4 {
        w2.submit(Command::SpawnCitizen {
            at: Pos::new(CHUNK + i, CHUNK, SURFACE),
        });
    }
    let kit = Pos::new(CHUNK, CHUNK + 1, SURFACE);
    for (material, amount) in [
        (sim::material::STONE, 40),
        (sim::material::BLOCK, 20),
        (sim::material::WOOD, 20),
        (sim::material::METAL, 1),
        (sim::material::FOOD, 400),
        (sim::material::DRINK, 400),
    ] {
        w2.submit(Command::AddGoods {
            at: kit,
            material,
            amount,
        });
    }
    w2.submit(Command::AddItem {
        at: kit,
        kind: sim::ItemKind::Stool,
        material: sim::material::WOOD,
    });
    w2.step();
    drop(w);
    (w2, (30, 25, SURFACE))
}

fn order_command(o: &fortplan::Order, p: Pos) -> Command {
    use fortplan::Step;
    let area = sim::Area::single(p);
    match o.step {
        Step::Wall => Command::PlanWall {
            area,
            material: None,
        },
        Step::Ramp => Command::PlanRamp { area },
        Step::Floor => Command::PlanFloor {
            area,
            material: None,
        },
        Step::Cistern => Command::PlanFurniture {
            area,
            furniture: sim::Furniture::Cistern,
        },
        Step::ScrewPump => Command::PlanFurniture {
            area,
            furniture: sim::Furniture::ScrewPump,
        },
    }
}

/// The pump house on a flat shore is built wave by wave, the cistern before
/// the pump, the pump's outlet is that cistern, and a hand-cranked pump
/// fills it to the brim, says so, and puts no loose water on the ground.
#[test]
fn the_pump_house_fills_its_cistern_and_stops_without_a_flood() {
    use fortplan::Step;
    use sim::{CISTERN_CAPACITY, Furniture, Shape};
    let (mut w, pump) = shore();
    let orders = fortplan::pump_house(pump, (0, 1), (0, 1));
    assert_eq!(
        orders.iter().map(|o| (o.wave, o.step)).collect::<Vec<_>>(),
        [
            (0, Step::Wall),
            (0, Step::Ramp),
            (1, Step::Floor),
            (2, Step::Cistern),
            (3, Step::ScrewPump)
        ]
    );
    let dry: Vec<bool> = (0..w.map().volume())
        .map(|i| w.water_depth(w.map().pos_of(i)) == 0)
        .collect();
    let tile = |o: &fortplan::Order| Pos::new(o.at.0, o.at.1, o.at.2);
    let cistern = orders.iter().find(|o| o.step == Step::Cistern).unwrap();
    let screw = orders.iter().find(|o| o.step == Step::ScrewPump).unwrap();
    let (mut wave, mut cistern_at, mut pump_at) = (0u8, None, None);
    for o in orders.iter().filter(|o| o.wave == 0) {
        w.submit(order_command(o, tile(o)));
    }
    for t in 0..40_000u64 {
        if t % 200 == 0 {
            w.submit(Command::MakeSiteItems {
                area: sim::Area::new(Pos::new(0, 0, SURFACE), Pos::new(60, 60, SURFACE + 3)),
            });
        }
        w.step();
        let built = orders.iter().filter(|o| o.wave == wave).all(|o| {
            let (at, t) = (tile(o), w.map().get(tile(o)));
            match o.step {
                Step::Wall => t.is_some_and(|t| t.shape() == Shape::Wall),
                Step::Ramp => t.is_some_and(|t| t.shape() == Shape::Ramp),
                Step::Floor => t.is_some_and(|t| t.shape() == Shape::Floor),
                Step::Cistern => w.furniture().get(&at) == Some(&Furniture::Cistern),
                Step::ScrewPump => w.furniture().get(&at) == Some(&Furniture::ScrewPump),
            }
        });
        if built && wave < 3 {
            wave += 1;
            for o in orders.iter().filter(|o| o.wave == wave) {
                w.submit(order_command(o, tile(o)));
            }
        }
        if cistern_at.is_none() && w.furniture().get(&tile(cistern)) == Some(&Furniture::Cistern) {
            cistern_at = Some(t);
        }
        if pump_at.is_none() && w.furniture().get(&tile(screw)) == Some(&Furniture::ScrewPump) {
            pump_at = Some(t);
        }
        if w.cistern_stored(tile(cistern)) == Some(CISTERN_CAPACITY) {
            break;
        }
    }
    let (c, p) = (
        cistern_at.expect("cistern built"),
        pump_at.expect("pump built"),
    );
    assert!(c < p, "the cistern is built first: {c} then {p}");
    assert_eq!(w.cistern_stored(tile(cistern)), Some(CISTERN_CAPACITY));
    for _ in 0..600 {
        w.step();
    }
    let info = w.pump_info(tile(screw)).unwrap();
    assert_eq!((info.rate, info.why), (0, "Cistern full"));
    let loose = (0..w.map().volume())
        .filter(|&i| dry[i] && w.water_depth(w.map().pos_of(i)) > 0)
        .count();
    assert_eq!(loose, 0, "no loose water was made");
}
