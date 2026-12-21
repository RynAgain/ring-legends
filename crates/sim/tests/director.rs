//! The auto fort director: phases, the Defence part, the save, and a
//! Full auto colony of seven run for a year.
use sim::{
    AutoPart, CHUNK, Command, DAY_TICKS, Death, Event, Favour, Map, Need, Phase, Pos, Preset, Rng,
    RoomFor, Shape, Tile, World, material,
};

const SURFACE: i32 = 10;

/// A surface colony of `n`, with food, drink and stone, and two stairs
/// down from the surface when `stairs` says so.
fn colony(n: i32, stairs: bool) -> World {
    let mut map = Map::layered(2, 2, 1, SURFACE, &mut Rng::new(3));
    if stairs {
        for x in [8, 26] {
            let down = Pos::new(x, 4, SURFACE - 1);
            map.set(down, Tile::new(material::STONE, Shape::Stair));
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
fn defence_level_two_queues_a_shelter_and_the_alert_for_accepting() {
    let mut w = colony(7, false);
    defence(&mut w, 2);
    run(&mut w, DAY_TICKS * 2);
    assert!(w.alert().shelter.is_none());
    let id = w
        .auto_pending()
        .iter()
        .find(|p| p.part == AutoPart::Defence)
        .expect("a pending shelter")
        .id;
    w.submit(Command::AcceptPending { id });
    w.step();
    assert!(w.alert().auto);
    let shelter = w.alert().shelter.expect("a shelter");
    assert!(!w.burrows()[&shelter].tiles.is_empty());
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

#[test]
fn full_auto_colony_of_seven_lives_a_year() {
    let mut w = colony(7, false);
    w.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
    let mut hunger_deaths = 0;
    let mut phases = vec![w.auto_phase()];
    for _ in 0..sim::YEAR_TICKS {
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
