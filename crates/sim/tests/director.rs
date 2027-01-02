//! The auto fort director: phases, the Defence part, the save, and a
//! Full auto colony of seven run for a year.
use sim::{
    AutoPart, BloodKind, BloodMark, CHUNK, Command, DAY_TICKS, Death, Event, Favour, MOST_BLOOD,
    Map, MechKind, Need, Phase, Piece, Pos, Preset, Rng, RoomFor, Shape, Tile, World, material,
};

const SURFACE: i32 = 10;

/// A surface colony of `n`, with food, drink and stone, and two stairs
/// down from the surface when `stairs` says so.
fn colony(n: i32, stairs: bool) -> World {
    build(n, stairs, false)
}

/// A colony with two stairs and a dug-out hall joining them one level
/// down, so a way in can be walled and a gate laid.
fn dug_colony(n: i32) -> World {
    build(n, true, true)
}

fn build(n: i32, stairs: bool, hall: bool) -> World {
    let mut map = Map::layered(2, 2, 1, SURFACE, &mut Rng::new(3));
    if hall {
        for x in 4..=30 {
            for y in 3..=5 {
                map.set(
                    Pos::new(x, y, SURFACE - 1),
                    Tile::new(material::STONE, Shape::Floor).with_revealed(true),
                );
            }
        }
    }
    if stairs {
        for x in [8, 26] {
            let down = Pos::new(x, 4, SURFACE - 1);
            map.set(
                down,
                Tile::new(material::STONE, Shape::Stair).with_revealed(true),
            );
            if hall {
                map.set(
                    Pos::new(x, 4, SURFACE),
                    Tile::new(material::STONE, Shape::Stair).with_revealed(true),
                );
            }
        }
    }
    let mut w = World::new(map);
    w.set_migration(false);
    for i in 0..n {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(CHUNK / 2 + i, CHUNK / 2, SURFACE),
        });
    }
    for m in [material::FOOD, material::DRINK, material::STONE] {
        w.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2, CHUNK / 2 + 3, SURFACE),
            material: m,
            amount: 400,
        });
    }
    w.step();
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
    w.check_invariants().unwrap();
}

fn defence(w: &mut World, level: u8) {
    w.submit(Command::SetAutoLevel {
        part: AutoPart::Defence,
        level,
    });
}

fn advice_has(w: &World, text: &str) -> bool {
    w.auto_advice()
        .iter()
        .any(|a| a.part == AutoPart::Defence && a.label.contains(text))
}

#[test]
fn defence_level_one_advises_about_ways_in_and_the_shelter() {
    let mut w = colony(7, true);
    defence(&mut w, 1);
    run(&mut w, DAY_TICKS * 2);
    assert!(advice_has(&w, "1 ways in besides the main stair"));
    assert!(advice_has(&w, "No shelter"));
    assert!(w.alert().shelter.is_none());
    assert!(!w.alert().auto);
}

#[test]
fn defence_level_one_is_quiet_with_one_way_in_and_a_shelter() {
    let mut w = colony(7, false);
    defence(&mut w, 3);
    run(&mut w, DAY_TICKS * 2);
    defence(&mut w, 1);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.auto_advice().iter().all(|a| a.part != AutoPart::Defence));
}

#[test]
fn defence_level_two_sets_the_shelter_and_the_alert_at_once_and_logs_it() {
    let mut w = colony(7, false);
    defence(&mut w, 2);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.alert().auto);
    let shelter = w.alert().shelter.expect("a shelter");
    assert!(!w.burrows()[&shelter].tiles.is_empty());
    assert!(w.auto_pending().iter().all(|p| p.part != AutoPart::Defence));
    let done: Vec<_> = w
        .auto_log()
        .filter(|d| d.part == AutoPart::Defence)
        .collect();
    assert!(!done.is_empty());
    assert!(done.iter().all(|d| d.can_undo()));
    let id = done[0].id;
    w.submit(Command::UndoAuto { id });
    w.step();
    assert!(w.alert().shelter.is_none() || !w.alert().auto);
}

fn pieces(w: &World, piece: Piece) -> Vec<Pos> {
    w.sites()
        .iter()
        .filter(|(_, s)| s.piece == piece)
        .map(|(&p, _)| p)
        .collect()
}

fn fortify(level: u8) -> World {
    let mut w = dug_colony(7);
    w.set_auto_phase_for_tests(Phase::Fortify);
    defence(&mut w, level);
    w
}

fn far(w: &World) -> Vec<Pos> {
    let hatch = pieces(w, Piece::Mechanism(MechKind::Hatch));
    let stairs = [Pos::new(8, 4, SURFACE - 1), Pos::new(26, 4, SURFACE - 1)];
    stairs.into_iter().filter(|s| !hatch.contains(s)).collect()
}

#[test]
fn defence_level_three_in_fortify_walls_the_other_stair_gates_the_main_one_and_lays_traps() {
    let mut w = fortify(3);
    // The gate waits for the shelter its lever goes in.
    run(&mut w, DAY_TICKS * 3);
    let hatch = pieces(&w, Piece::Mechanism(MechKind::Hatch));
    assert_eq!(hatch.len(), 1);
    let main = hatch[0];
    let levers = pieces(&w, Piece::Mechanism(MechKind::Lever));
    assert_eq!(levers.len(), 1);
    let near = |p: Pos| (p.x - main.x).abs() + (p.y - main.y).abs() <= 4 && p.z == main.z;
    assert!(near(levers[0]));
    let traps = pieces(&w, Piece::Mechanism(MechKind::Trap));
    assert_eq!(traps.len(), 3);
    assert!(traps.iter().all(|&p| near(p) && p != levers[0]));
    let other = far(&w);
    assert_eq!(other.len(), 1);
    assert!(walled_in(&w, other[0]));
}

/// Whether the four tiles beside the stair are wall, built or sited.
fn walled_in(w: &World, stair: Pos) -> bool {
    let sited = pieces(w, Piece::Wall);
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dy)| {
        let p = stair.offset(dx, dy, 0);
        sited.contains(&p) || w.map().get(p).unwrap().shape() == Shape::Wall
    })
}

#[test]
fn defence_level_three_does_not_repeat_itself() {
    let mut w = fortify(3);
    run(&mut w, DAY_TICKS * 3);
    let before = w.sites().len();
    run(&mut w, DAY_TICKS * 4);
    assert_eq!(w.sites().len(), before);
    assert_eq!(before, 5);
}

#[test]
fn defence_builds_nothing_while_founding_and_nothing_below_level_three() {
    let mut w = dug_colony(7);
    w.set_auto_phase_for_tests(Phase::Found);
    defence(&mut w, 3);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.sites().is_empty());
    for level in [0, 1] {
        let mut w = fortify(level);
        run(&mut w, DAY_TICKS * 2);
        assert!(w.sites().is_empty(), "level {level}");
        assert!(w.auto_pending().is_empty(), "level {level}");
    }
}

#[test]
fn from_settle_on_defence_gates_the_main_stair_and_lays_traps_but_walls_nothing() {
    for phase in [Phase::Settle, Phase::Grow] {
        let mut w = dug_colony(7);
        defence(&mut w, 3);
        // The test colony has no beds, so Settle would fall back to Found.
        for _ in 0..DAY_TICKS * 3 {
            w.set_auto_phase_for_tests(phase);
            w.step();
        }
        w.check_invariants().unwrap();
        let hatch = pieces(&w, Piece::Mechanism(MechKind::Hatch));
        assert_eq!(hatch.len(), 1, "{phase:?}");
        assert_eq!(
            pieces(&w, Piece::Mechanism(MechKind::Lever)).len(),
            1,
            "{phase:?}"
        );
        assert_eq!(
            pieces(&w, Piece::Mechanism(MechKind::Trap)).len(),
            3,
            "{phase:?}"
        );
        assert!(pieces(&w, Piece::Wall).is_empty(), "{phase:?}");
        assert!(!walled_in(&w, far(&w)[0]), "{phase:?}");
    }
}

#[test]
fn defence_builds_in_deep_too() {
    let mut w = dug_colony(7);
    w.set_auto_phase_for_tests(Phase::Deep);
    defence(&mut w, 3);
    run(&mut w, DAY_TICKS * 2);
    assert_eq!(pieces(&w, Piece::Mechanism(MechKind::Hatch)).len(), 1);
    assert!(walled_in(&w, far(&w)[0]));
}

#[test]
fn defence_level_two_queues_the_walls_and_the_gate_for_accepting() {
    let mut w = fortify(2);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.alert().auto);
    assert!(w.sites().is_empty());
    let labels: Vec<&str> = w
        .auto_pending()
        .iter()
        .filter(|p| p.part == AutoPart::Defence)
        .map(|p| p.label.as_str())
        .collect();
    assert!(labels.contains(&"Wall off a way in besides the main stair"));
    assert!(labels.contains(&"Put the main stair's gate on a lever"));
    let id = w
        .auto_pending()
        .iter()
        .find(|p| p.label.starts_with("Wall off"))
        .unwrap()
        .id;
    w.submit(Command::AcceptPending { id });
    w.step();
    assert_eq!(pieces(&w, Piece::Wall).len(), 4);
}

#[test]
fn undoing_the_wall_takes_the_sites_back_and_lets_it_be_planned_again() {
    let mut w = fortify(3);
    for _ in 0..DAY_TICKS {
        w.step();
        if !pieces(&w, Piece::Wall).is_empty() {
            break;
        }
    }
    assert_eq!(pieces(&w, Piece::Wall).len(), 4);
    let id = w
        .auto_log()
        .find(|d| d.label.starts_with("Wall off"))
        .expect("logged")
        .id;
    w.submit(Command::UndoAuto { id });
    w.apply_pending();
    assert!(pieces(&w, Piece::Wall).is_empty());
    run(&mut w, DAY_TICKS * 2);
    assert!(walled_in(&w, far(&w)[0]));
}

#[test]
fn a_raid_in_a_colony_with_two_stairs_goes_to_fortify_then_walls_in_and_goes_deep() {
    let mut w = dug_colony(7);
    w.set_auto_phase_for_tests(Phase::Grow);
    defence(&mut w, 3);
    w.see_raid_for_tests();
    run(&mut w, DAY_TICKS * 4);
    assert_eq!(w.auto_phase(), Phase::Fortify);
    assert_eq!(w.auto_phase_why(), "A raid or siege has come");
    let mut days = 0;
    while w.auto_phase() == Phase::Fortify && days < 30 {
        run(&mut w, DAY_TICKS);
        days += 1;
    }
    assert_eq!(w.auto_phase(), Phase::Deep, "after {days} days");
    let other = far(&w);
    assert_eq!(other.len(), 1);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let t = w.map().get(other[0].offset(dx, dy, 0)).unwrap();
        assert_eq!(t.shape(), Shape::Wall);
        assert_eq!(t.material(), material::STONE);
    }
}

#[test]
fn without_defence_a_colony_with_two_stairs_stays_in_fortify() {
    let mut w = dug_colony(7);
    w.set_auto_phase_for_tests(Phase::Grow);
    defence(&mut w, 1);
    w.see_raid_for_tests();
    run(&mut w, DAY_TICKS * 12);
    assert_eq!(w.auto_phase(), Phase::Fortify);
}

#[test]
fn walls_of_a_colony_with_metal_in_stock_are_metal() {
    let mut w = dug_colony(7);
    w.submit(Command::AddGoods {
        at: Pos::new(CHUNK / 2, CHUNK / 2 + 4, SURFACE),
        material: material::METAL,
        amount: 40,
    });
    w.set_auto_phase_for_tests(Phase::Fortify);
    defence(&mut w, 3);
    let mut days = 0;
    while w.auto_phase() != Phase::Deep && days < 30 {
        run(&mut w, DAY_TICKS);
        days += 1;
    }
    assert_eq!(w.auto_phase(), Phase::Deep);
    let other = far(&w);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let t = w.map().get(other[0].offset(dx, dy, 0)).unwrap();
        assert_eq!(t.shape(), Shape::Wall);
        assert_eq!(t.material(), material::METAL);
    }
}

#[test]
fn defence_marks_are_saved_hashed_and_undone() {
    let mut w = dug_colony(7);
    let clean = w.state_hash();
    let (a, b) = (Pos::new(26, 4, SURFACE - 1), Pos::new(25, 4, SURFACE - 1));
    let mark =
        |on: bool, closed: Vec<Pos>, metal: Vec<Pos>| Command::MarkDefence { closed, metal, on };
    w.submit(mark(true, vec![a], vec![]));
    w.apply_pending();
    let closed = w.state_hash();
    assert_ne!(clean, closed);
    w.submit(mark(true, vec![], vec![b]));
    w.apply_pending();
    let both = w.state_hash();
    assert_ne!(closed, both);
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), both);
    w.submit(mark(false, vec![], vec![b]));
    w.apply_pending();
    assert_eq!(w.state_hash(), closed);
    w.submit(mark(false, vec![a], vec![]));
    w.apply_pending();
    assert_eq!(w.state_hash(), clean);
}

#[test]
fn defence_level_three_sets_the_shelter_and_logs_it() {
    let mut w = colony(7, false);
    defence(&mut w, 3);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.alert().auto);
    let shelter = w.alert().shelter.expect("a shelter");
    assert!(!w.burrows()[&shelter].tiles.is_empty());
    assert!(w.auto_log().any(|d| d.part == AutoPart::Defence));
    let done = w.auto_log().find(|d| d.part == AutoPart::Defence).unwrap();
    assert!(done.can_undo());
    let id = done.id;
    w.submit(Command::UndoAuto { id });
    w.step();
    assert!(!w.alert().auto);
    assert!(w.alert().shelter.is_none());
}

#[test]
fn the_phase_and_favour_survive_a_save() {
    let mut w = colony(7, false);
    w.submit(Command::SetAutoFavour {
        room: RoomFor::Store,
        favour: Favour::DugIn,
    });
    w.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
    run(&mut w, DAY_TICKS * 10);
    assert_ne!(w.auto_phase(), Phase::Found);
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.auto_phase(), w.auto_phase());
    assert_eq!(loaded.auto_phase_why(), w.auto_phase_why());
    assert_eq!(loaded.auto_phase_since(), w.auto_phase_since());
    assert_eq!(loaded.auto_favour(RoomFor::Store), Favour::DugIn);
    assert_eq!(loaded.state_hash(), w.state_hash());
}

#[test]
fn the_phase_is_part_of_the_state_hash() {
    let mut a = colony(7, false);
    let mut b = colony(7, false);
    a.submit(Command::SetAutoFavour {
        room: RoomFor::Beds,
        favour: Favour::Surface,
    });
    a.step();
    b.step();
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn nothing_moves_while_every_part_is_off() {
    let mut w = colony(7, false);
    run(&mut w, DAY_TICKS * 10);
    assert_eq!(w.auto_phase(), Phase::Found);
    assert_eq!(w.auto_phase_why(), "The colony is new");
}

/// The same colony with blood all over it and without does the same work.
#[test]
fn a_full_auto_colony_neither_cleans_blood_nor_stalls_on_it() {
    let mut clean = dug_colony(7);
    clean.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
    clean.step();
    let saved = clean.save_bytes();
    let mut clean = World::load_bytes(&saved).expect("loads");
    let mut bloody = World::load_bytes(&saved).expect("loads");
    let floors: Vec<Pos> = (0..2 * CHUNK * 2 * CHUNK)
        .map(|i| (i % (2 * CHUNK), i / (2 * CHUNK)))
        .flat_map(|(x, y)| [Pos::new(x, y, SURFACE), Pos::new(x, y, SURFACE - 1)])
        .filter(|&p| clean.map().walkable(p))
        .collect();
    for day in 0..12 {
        for &p in &floors {
            let pool = BloodMark {
                kind: BloodKind::Blood,
                amount: MOST_BLOOD,
                age: 0,
            };
            bloody.lay_blood(p, pool);
        }
        for _ in 0..DAY_TICKS {
            clean.step();
            bloody.step();
            assert_eq!(clean.events(), bloody.events(), "day {day}");
            assert!(bloody.citizens().iter().all(|(_, c)| c.clean.is_none()));
        }
        assert!(bloody.scrub_marks().is_empty());
    }
    assert!(clean.auto_log().next().is_some(), "it was at work");
    bloody.stop_blood_for_tests();
    clean.stop_blood_for_tests();
    assert_eq!(clean.state_hash(), bloody.state_hash());
}

#[test]
fn full_auto_colony_of_seven_lives_20000_ticks() {
    let mut w = colony(7, false);
    w.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
    let mut hunger_deaths = 0;
    let mut phases = vec![w.auto_phase()];
    for _ in 0..20_000 {
        w.step();
        hunger_deaths += w
            .events()
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    Event::CitizenDied {
                        cause: Death::Need(Need::Hunger | Need::Thirst),
                        ..
                    }
                )
            })
            .count();
        if phases.last() != Some(&w.auto_phase()) {
            phases.push(w.auto_phase());
        }
    }
    w.check_invariants().unwrap();
    println!("phases {phases:?}, why {}", w.auto_phase_why());
    println!("people {}", w.citizens().iter().count());
    assert_eq!(hunger_deaths, 0, "phases {phases:?}");
    assert!(w.citizens().iter().count() >= 7);
    assert!(phases.contains(&Phase::Settle), "{phases:?}");
    assert!(w.alert().shelter.is_some());
    assert!(w.alert().auto);
}

fn benches_planned(w: &World) -> Vec<sim::WorkshopKind> {
    let mut kinds: Vec<_> = w
        .sites()
        .values()
        .filter_map(|s| match s.piece {
            Piece::Furniture(sim::Furniture::Workshop(k)) => Some(k),
            _ => None,
        })
        .chain(w.workshops().values().map(|s| s.kind))
        .collect();
    kinds.sort();
    kinds
}

fn layout_with(goods: &[(u16, u16)]) -> World {
    let mut w = colony(7, false);
    for &(material, amount) in goods {
        w.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2, CHUNK / 2 + 4, SURFACE),
            material,
            amount,
        });
    }
    w.submit(Command::SetAutoLevel {
        part: AutoPart::Layout,
        level: 3,
    });
    run(&mut w, DAY_TICKS * 20);
    w
}

#[test]
fn layout_plans_a_forge_when_tools_are_short_and_metal_is_in_stock() {
    let w = layout_with(&[(material::METAL, 20)]);
    let kinds = benches_planned(&w);
    assert!(kinds.contains(&sim::WorkshopKind::Forge), "{kinds:?}");
    assert!(!kinds.contains(&sim::WorkshopKind::Smelter), "{kinds:?}");
}

#[test]
fn layout_plans_a_smelter_after_the_forge_when_there_is_ore() {
    let w = layout_with(&[(material::ORE, 4000)]);
    let kinds = benches_planned(&w);
    assert!(kinds.contains(&sim::WorkshopKind::Forge), "{kinds:?}");
    assert!(kinds.contains(&sim::WorkshopKind::Smelter), "{kinds:?}");
}

#[test]
fn layout_plans_no_forge_without_metal_or_ore() {
    let w = layout_with(&[]);
    let kinds = benches_planned(&w);
    assert!(!kinds.contains(&sim::WorkshopKind::Forge), "{kinds:?}");
    assert!(!kinds.contains(&sim::WorkshopKind::Smelter), "{kinds:?}");
}
