//! The fort plan placed in play: one phase per command, the same
//! designations the soak driver made, and Layout leaves the rooms alone.

use sim::fortplan;
use sim::{AutoPart, CHUNK, Command, Map, Pos, Preset, Priority, Rng, World};

const SURFACE: i32 = 20;

fn ground() -> World {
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
    w
}

fn targets(w: &World) -> Vec<(Pos, String)> {
    let mut v: Vec<_> = w
        .jobs()
        .iter()
        .map(|(_, j)| (j.target, format!("{:?}", j.kind)))
        .collect();
    v.sort();
    v
}

#[test]
fn a_phase_button_waits_for_the_one_before() {
    let mut w = ground();
    assert_eq!(w.fort_phase_blocked(0), None);
    assert_eq!(
        w.fort_phase_blocked(1).unwrap(),
        format!("Place {} first", sim::fortplan::names()[0])
    );
    let phases = sim::fortplan::names().len();
    assert!(w.fort_phase_blocked(phases - 1).unwrap().contains("first"));
    assert!(w.fort_phase_blocked(phases).unwrap().contains("no such"));
    assert!(w.fort_phase_blocked(9).unwrap().contains("no such"));
    w.submit(Command::PlaceFortPhase { phase: 1 });
    w.step();
    assert!(!w.fort_run().is_placed(), "phase 1 out of order is ignored");
    w.submit(Command::PlaceFortPhase { phase: 0 });
    w.step();
    assert!(w.fort_run().is_placed());
    assert_eq!(w.fort_run().placed(), 1);
    assert_eq!(w.fort_phase_blocked(0).as_deref(), Some("Already placed"));
}

#[test]
fn the_entry_phase_designates_what_its_stamps_plan() {
    let mut a = ground();
    let fit = a.fort_fit().expect("the plan fits flat ground");
    let mut b = ground();
    a.submit(Command::PlaceFortPhase { phase: 0 });
    for _ in 0..3 {
        a.step();
    }
    let phase = &fortplan::plan()[0];
    for part in phase.parts.iter().filter(|p| p.wave == 0) {
        b.submit(Command::PlaceStamp {
            stamp: part.stamp.clone(),
            at: part.anchor(fit.origin),
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
    }
    for _ in 0..3 {
        b.step();
    }
    assert!(!targets(&a).is_empty());
    assert_eq!(targets(&a), targets(&b));
}

#[test]
fn layout_proposes_rooms_without_a_plan_and_none_with_one() {
    let mut free = ground();
    free.submit(Command::SetAutoLevel {
        part: AutoPart::Layout,
        level: 2,
    });
    let mut held = ground();
    held.submit(Command::SetAutoLevel {
        part: AutoPart::Layout,
        level: 2,
    });
    held.submit(Command::PlaceFortPhase { phase: 0 });
    for _ in 0..4000 {
        free.step();
        held.step();
    }
    let layout = |w: &World| {
        w.auto_pending()
            .iter()
            .filter(|p| p.part == AutoPart::Layout)
            .count()
            + w.auto_log().filter(|d| d.part == AutoPart::Layout).count()
    };
    assert!(layout(&free) > 0, "without a plan Layout proposes rooms");
    assert_eq!(layout(&held), 0, "with a plan it does not");
    held.submit(Command::ResetFortPlan);
    held.step();
    assert!(!held.fort_run().is_placed());
}

#[test]
fn the_plan_state_survives_a_save() {
    let mut w = ground();
    w.submit(Command::PlaceFortPhase { phase: 0 });
    for _ in 0..3 {
        w.step();
    }
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.fort_run().placed(), 1);
    assert_eq!(back.fort_run().fit(), w.fort_run().fit());
    assert_eq!(back.fort_run().finished(), w.fort_run().finished());
    assert_eq!(back.fort_run().hold(), w.fort_run().hold());
}

#[test]
fn a_shore_plan_says_what_the_kit_lacks() {
    let w = ground();
    let mut fit = w.fort_fit().expect("fits");
    fit.shore = Some((fit.origin, fit.origin));
    fit.orders = fortplan::pump_house((0, 0, 0), (1, 0), (0, 1));
    let needs = w.fort_needs(&fit);
    assert!(needs.iter().any(|n| n.contains("metal")), "{needs:?}");
    assert!(needs.iter().any(|n| n.contains("stool")), "{needs:?}");
    fit.shore = None;
    assert!(w.fort_needs(&fit).is_empty());
}

#[test]
fn no_felling_is_due_on_bare_ground() {
    let mut w = ground();
    assert_eq!(w.fort_fell_due(1), None, "no fit yet");
    w.submit(Command::PlaceFortPhase { phase: 0 });
    for _ in 0..3 {
        w.step();
    }
    assert_eq!(w.fort_fell_due(0), None, "phase 0 never waits for trees");
    assert_eq!(w.fort_fell_due(1), None, "no trees stand on bare ground");
}
