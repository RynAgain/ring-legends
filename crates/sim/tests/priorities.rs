use sim::{
    Area, Command, DigKind, DigOrder, Event, Labors, Map, Pos, Priority, Rng, World, material,
};

const Z: i32 = 10;

/// One citizen with a dig and a haul both open and in reach.
fn both(mining: u8, hauling: u8) -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(2, 6, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(2, 6, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(2, 6, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.apply_pending();
    let citizen = w.citizens().iter().next().unwrap().0;
    for (labor, level) in [(Labors::MINING, mining), (Labors::HAULING, hauling)] {
        w.submit(Command::SetLaborPriority {
            citizen,
            labor,
            priority: Priority::new(level),
        });
    }
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(15, 6, Z)),
        on: true,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(4, 6, Z),
        material: material::STONE,
        amount: 3,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(8, 6, Z)),
        order: DigOrder::new(DigKind::Stair),
    });
    w.apply_pending();
    w
}

/// Whether the first work taken is the dig (true) or the haul (false).
fn digs_first(w: &mut World) -> bool {
    for _ in 0..200 {
        w.step();
        w.check_invariants().unwrap();
        for e in w.events() {
            match e {
                Event::JobAssigned { .. } => return true,
                Event::Hauled { .. } => return false,
                _ => {}
            }
        }
        let c = w.citizens().iter().next().unwrap().1;
        if c.haul.is_some() {
            return false;
        }
    }
    panic!("nothing was taken");
}

#[test]
fn a_citizen_takes_the_labor_they_rank_first() {
    assert!(digs_first(&mut both(1, 4)));
    assert!(!digs_first(&mut both(4, 1)));
}

#[test]
fn priority_decides_even_when_the_other_labor_is_nearer_or_later() {
    assert!(digs_first(&mut both(2, 3)));
    assert!(!digs_first(&mut both(7, 6)));
}

#[test]
fn equal_priorities_work_as_before() {
    let a = digs_first(&mut both(4, 4));
    let b = digs_first(&mut both(1, 1));
    assert_eq!(a, b);
}

#[test]
fn a_labor_that_is_off_is_never_taken_whatever_its_priority() {
    let mut w = both(1, 4);
    let citizen = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen,
        labors: Labors::HAULING,
    });
    assert!(!digs_first(&mut w));
}

#[test]
fn a_lower_priority_labor_is_taken_when_the_first_has_no_work() {
    let mut w = both(1, 4);
    w.submit(Command::CancelDesignation {
        area: Area::single(Pos::new(8, 6, Z)),
    });
    assert!(!digs_first(&mut w));
}

#[test]
fn priorities_are_part_of_the_state_hash_and_survive_a_save() {
    let a = both(4, 4);
    let b = both(1, 4);
    assert_ne!(a.state_hash(), b.state_hash());
    let loaded = World::load_bytes(&b.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), b.state_hash());
    let c = loaded.citizens().iter().next().unwrap().1;
    assert_eq!(c.priority(Labors::MINING), Priority::new(1));
}

#[test]
fn setting_a_priority_turns_the_labor_on_for_an_adult() {
    let mut w = both(4, 4);
    let citizen = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen,
        labors: Labors::NONE,
    });
    w.submit(Command::SetLaborPriority {
        citizen,
        labor: Labors::FARMING,
        priority: Priority::new(2),
    });
    w.apply_pending();
    let c = w.citizens().get(citizen).unwrap();
    assert!(c.labors.contains(Labors::FARMING));
    assert!(!c.labors.contains(Labors::MINING));
}

#[test]
fn hauling_waits_its_turn_behind_a_higher_priority_labor_in_the_same_pass() {
    let mut w = both(4, 4);
    let citizen = w.citizens().iter().next().unwrap().0;
    w.submit(Command::CancelDesignation {
        area: Area::single(Pos::new(8, 6, Z)),
    });
    w.submit(Command::PlantTree {
        at: Pos::new(3, 7, Z),
        grown: true,
    });
    w.submit(Command::MarkTrees {
        area: Area::single(Pos::new(3, 7, Z)),
        on: true,
    });
    for (labor, level) in [(Labors::WOODCUTTING, 1), (Labors::HAULING, 4)] {
        w.submit(Command::SetLaborPriority {
            citizen,
            labor,
            priority: Priority::new(level),
        });
    }
    w.apply_pending();
    for _ in 0..30 {
        w.step();
        let c = w.citizens().get(citizen).unwrap();
        if c.fell.is_some() {
            return;
        }
        assert!(c.haul.is_none(), "hauled before felling");
    }
    panic!("never felled");
}
