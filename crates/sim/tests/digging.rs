use sim::{Area, Command, DIG_TICKS, DigKind, Event, Map, Pos, Replay, Rng, Shape, World};

const SURFACE: i32 = 10;

fn world(seed: u64) -> World {
    World::new(Map::layered(2, 2, 1, SURFACE, &mut Rng::new(seed)))
}

fn run(world: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        world.step();
        events.extend_from_slice(world.events());
        world.check_invariants().unwrap();
    }
    events
}

fn shape(world: &World, p: Pos) -> Shape {
    world.map().get(p).unwrap().shape()
}

/// Spawns two citizens, digs a stair shaft three levels down from the
/// surface and a tunnel along the bottom.
fn shaft_and_tunnel() -> Replay {
    let mut replay = Replay::default();
    replay.push(
        0,
        Command::SpawnCitizen {
            at: Pos::new(2, 2, SURFACE),
        },
    );
    replay.push(
        0,
        Command::SpawnCitizen {
            at: Pos::new(3, 2, SURFACE),
        },
    );
    replay.push(
        0,
        Command::Designate {
            area: Area::new(Pos::new(8, 8, SURFACE - 3), Pos::new(8, 8, SURFACE)),
            kind: DigKind::Stair,
        },
    );
    replay.push(
        5,
        Command::Designate {
            area: Area::new(Pos::new(9, 8, SURFACE - 3), Pos::new(14, 8, SURFACE - 3)),
            kind: DigKind::Floor,
        },
    );
    replay
}

#[test]
fn citizens_dig_a_shaft_and_tunnel() {
    let world = shaft_and_tunnel().run(world(1), 3_000);
    world.check_invariants().unwrap();
    for z in SURFACE - 3..=SURFACE {
        assert_eq!(shape(&world, Pos::new(8, 8, z)), Shape::Stair, "z {z}");
    }
    for x in 9..=14 {
        assert_eq!(
            shape(&world, Pos::new(x, 8, SURFACE - 3)),
            Shape::Floor,
            "x {x}"
        );
    }
    assert!(world.jobs().is_empty());
    assert!(world.citizens().iter().any(|(_, c)| c.pos.z < SURFACE));
}

#[test]
fn replay_is_deterministic() {
    let replay = shaft_and_tunnel();
    let a = replay.run(world(1), 2_000).state_hash();
    let b = replay.run(world(1), 2_000).state_hash();
    assert_eq!(a, b);

    let mut changed = replay.clone();
    changed.push(
        6,
        Command::SpawnCitizen {
            at: Pos::new(5, 5, SURFACE),
        },
    );
    assert_ne!(a, changed.run(world(1), 2_000).state_hash());
}

#[test]
fn unreachable_jobs_are_never_assigned() {
    let mut w = world(2);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 1, SURFACE),
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 5, 2), Pos::new(7, 7, 2)),
        kind: DigKind::Floor,
    });
    let events = run(&mut w, 500);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::JobAssigned { .. }))
    );
    assert!(w.jobs().iter().all(|(_, j)| j.worker.is_none()));
    assert_eq!(w.jobs().len(), 9);
}

#[test]
fn cancelling_releases_the_worker() {
    let mut w = world(3);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 1, SURFACE),
    });
    let target = Pos::new(12, 12, SURFACE);
    w.submit(Command::Designate {
        area: Area::single(target),
        kind: DigKind::Stair,
    });
    let events = run(&mut w, 15);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::JobAssigned { .. }))
    );

    w.submit(Command::CancelDesignation {
        area: Area::single(target),
    });
    let events = run(&mut w, 200);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::JobCancelled { .. }))
    );
    assert!(w.jobs().is_empty());
    assert!(
        w.citizens()
            .iter()
            .all(|(_, c)| c.job.is_none() && c.path.is_empty())
    );
    assert_eq!(shape(&w, target), Shape::Floor);
    assert!(!w.map().get(target).unwrap().designated());
}

#[test]
fn spawning_inside_rock_is_rejected() {
    let mut w = world(4);
    let at = Pos::new(1, 1, SURFACE - 1);
    w.submit(Command::SpawnCitizen { at });
    w.step();
    assert_eq!(w.events(), &[Event::SpawnRejected { at }]);
    assert!(w.citizens().is_empty());
}

#[test]
fn digging_takes_dig_ticks_once_adjacent() {
    let mut w = world(5);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 4, SURFACE),
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(5, 4, SURFACE)),
        kind: DigKind::Stair,
    });
    let events = run(&mut w, u64::from(DIG_TICKS) - 1);
    assert!(!events.iter().any(|e| matches!(e, Event::TileDug { .. })));
    let events = run(&mut w, 1);
    assert!(events.iter().any(|e| matches!(e, Event::TileDug { .. })));
}

#[test]
fn designating_twice_makes_one_job() {
    let mut w = world(6);
    let area = Area::new(Pos::new(0, 0, SURFACE - 1), Pos::new(3, 0, SURFACE - 1));
    w.submit(Command::Designate {
        area,
        kind: DigKind::Floor,
    });
    w.submit(Command::Designate {
        area,
        kind: DigKind::Floor,
    });
    run(&mut w, 1);
    assert_eq!(w.jobs().len(), 4);
}

#[test]
fn channel_opens_a_hole_with_a_ramp_down() {
    let mut w = world(7);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 4, SURFACE),
    });
    let hole = Pos::new(6, 4, SURFACE);
    w.submit(Command::Designate {
        area: Area::single(hole),
        kind: DigKind::Channel,
    });
    run(&mut w, 200);
    assert_eq!(shape(&w, hole), Shape::Open);
    assert_eq!(shape(&w, hole.down()), Shape::Ramp);

    let tunnel = Pos::new(7, 4, SURFACE - 1);
    w.submit(Command::Designate {
        area: Area::single(tunnel),
        kind: DigKind::Floor,
    });
    run(&mut w, 300);
    assert_eq!(shape(&w, tunnel), Shape::Floor);
    assert!(w.citizens().iter().any(|(_, c)| c.pos.z == SURFACE - 1));
}

#[test]
fn citizens_on_a_channelled_tile_drop_onto_the_ramp() {
    let mut w = world(8);
    let hole = Pos::new(6, 4, SURFACE);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(5, 4, SURFACE),
    });
    w.submit(Command::SpawnCitizen { at: hole });
    w.submit(Command::Designate {
        area: Area::single(hole),
        kind: DigKind::Channel,
    });
    let events = run(&mut w, 200);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::TileDug {
            kind: DigKind::Channel,
            ..
        }
    )));
    assert!(w.citizens().iter().any(|(_, c)| c.pos == hole.down()));
}

#[test]
fn ramp_dig_needs_a_wall() {
    let mut w = world(9);
    w.submit(Command::Designate {
        area: Area::single(Pos::new(3, 3, SURFACE)),
        kind: DigKind::Ramp,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(3, 3, SURFACE - 1)),
        kind: DigKind::Ramp,
    });
    run(&mut w, 1);
    assert_eq!(w.jobs().len(), 1);
}

#[test]
fn applying_early_matches_applying_on_step() {
    let mut a = world(10);
    let mut b = world(10);
    let order = Command::Designate {
        area: Area::new(Pos::new(2, 2, SURFACE - 1), Pos::new(6, 2, SURFACE - 1)),
        kind: DigKind::Floor,
    };
    a.submit(Command::SpawnCitizen {
        at: Pos::new(2, 3, SURFACE),
    });
    b.submit(Command::SpawnCitizen {
        at: Pos::new(2, 3, SURFACE),
    });
    a.submit(order.clone());
    b.submit(order);
    let version = a.map().version();
    a.apply_pending();
    assert_ne!(a.map().version(), version);
    run(&mut a, 500);
    run(&mut b, 500);
    assert_eq!(a.state_hash(), b.state_hash());
}
