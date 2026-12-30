use sim::{
    Area, CARRY, Command, DIG_TICKS, DigKind, DigOrder, Event, HAUL_TRIPS_PER_PASS, Labors, Map,
    Pos, Priority, Replay, Rng, Select, Shape, Tile, World, material,
};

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

/// Runs until a citizen has a job, after fetching the pick it needs.
fn run_until_job(world: &mut World) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..60 {
        events.extend(run(world, 1));
        if world.citizens().iter().any(|(_, c)| c.job.is_some()) {
            break;
        }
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
        Command::AddItem {
            at: Pos::new(2, 2, SURFACE),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        },
    );
    replay.push(
        0,
        Command::AddItem {
            at: Pos::new(2, 2, SURFACE),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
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
        Command::AddItem {
            at: Pos::new(3, 2, SURFACE),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        },
    );
    replay.push(
        0,
        Command::AddItem {
            at: Pos::new(3, 2, SURFACE),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        },
    );
    replay.push(
        0,
        Command::Designate {
            area: Area::new(Pos::new(8, 8, SURFACE - 3), Pos::new(8, 8, SURFACE)),
            order: DigOrder::new(DigKind::Stair),
        },
    );
    replay.push(
        5,
        Command::Designate {
            area: Area::new(Pos::new(9, 8, SURFACE - 3), Pos::new(14, 8, SURFACE - 3)),
            order: DigOrder::new(DigKind::Floor),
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
    changed.push(
        6,
        Command::AddItem {
            at: Pos::new(5, 5, SURFACE),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        },
    );
    changed.push(
        6,
        Command::AddItem {
            at: Pos::new(5, 5, SURFACE),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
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
    w.submit(Command::AddItem {
        at: Pos::new(1, 1, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 1, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 5, 2), Pos::new(7, 7, 2)),
        order: DigOrder::new(DigKind::Floor),
    });
    let events = run(&mut w, 500);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::JobAssigned { .. }))
    );
    assert!(w.jobs().iter().all(|(_, j)| j.worker.is_none()));
    assert_eq!(w.jobs().len(), 9);
    assert_eq!(w.unreachable_jobs().len(), 9);
}

#[test]
fn digging_a_way_in_makes_jobs_reachable() {
    let mut w = room_with_vein();
    let far = Pos::new(12, 2, 5);
    w.submit(Command::Designate {
        area: Area::single(far),
        order: DigOrder::new(DigKind::Floor),
    });
    w.apply_pending();
    assert_eq!(w.unreachable_jobs().len(), 1);
    assert!(!w.connected(Pos::new(0, 0, 5), Pos::new(11, 2, 5)));

    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 2, 5), Pos::new(11, 2, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 1_500);
    assert!(w.connected(Pos::new(0, 0, 5), Pos::new(11, 2, 5)));
    assert!(
        w.jobs().is_empty(),
        "the far tile was dug once the tunnel reached it"
    );
}

#[test]
fn cancelling_releases_the_worker() {
    let mut w = world(3);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 1, SURFACE),
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 1, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 1, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    let target = Pos::new(12, 12, SURFACE);
    w.submit(Command::Designate {
        area: Area::single(target),
        order: DigOrder::new(DigKind::Stair),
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
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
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
    w.submit(Command::AddItem {
        at: Pos::new(4, 4, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 4, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(5, 4, SURFACE)),
        order: DigOrder::new(DigKind::Stair),
    });
    let assigned = run_until_job(&mut w);
    assert!(!assigned.iter().any(|e| matches!(e, Event::TileDug { .. })));
    // A novice reaches Miner 2 on the 16th point, which takes a tick off.
    let events = run(&mut w, u64::from(DIG_TICKS) - 3);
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
        order: DigOrder::new(DigKind::Floor),
    });
    w.submit(Command::Designate {
        area,
        order: DigOrder::new(DigKind::Floor),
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
    w.submit(Command::AddItem {
        at: Pos::new(4, 4, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 4, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    let hole = Pos::new(6, 4, SURFACE);
    w.submit(Command::Designate {
        area: Area::single(hole),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 200);
    assert_eq!(shape(&w, hole), Shape::Open);
    assert_eq!(shape(&w, hole.down()), Shape::Ramp);

    let tunnel = Pos::new(7, 4, SURFACE - 1);
    w.submit(Command::Designate {
        area: Area::single(tunnel),
        order: DigOrder::new(DigKind::Floor),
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
    w.submit(Command::AddItem {
        at: Pos::new(5, 4, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(5, 4, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::SpawnCitizen { at: hole });
    w.submit(Command::AddItem {
        at: hole,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: hole,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::single(hole),
        order: DigOrder::new(DigKind::Channel),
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
        order: DigOrder::new(DigKind::Ramp),
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(3, 3, SURFACE - 1)),
        order: DigOrder::new(DigKind::Ramp),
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
        order: DigOrder::new(DigKind::Floor),
    };
    a.submit(Command::SpawnCitizen {
        at: Pos::new(2, 3, SURFACE),
    });
    a.submit(Command::AddItem {
        at: Pos::new(2, 3, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    a.submit(Command::AddItem {
        at: Pos::new(2, 3, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    b.submit(Command::SpawnCitizen {
        at: Pos::new(2, 3, SURFACE),
    });
    b.submit(Command::AddItem {
        at: Pos::new(2, 3, SURFACE),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    b.submit(Command::AddItem {
        at: Pos::new(2, 3, SURFACE),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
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

/// Stone with a revealed floor room x 0..4, y 0..4 on level 5 and a line of
/// ore along y 2 from x 5 to x 9, hidden past the first tile. One citizen
/// stands at (0, 4).
fn room_with_vein() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..5 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    for x in 5..10 {
        map.set(Pos::new(x, 2, 5), Tile::new(material::ORE, Shape::Wall));
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 4, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 4, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 4, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w
}

fn dug(events: &[Event]) -> Vec<Pos> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::TileDug { at, .. } => Some(*at),
            _ => None,
        })
        .collect()
}

#[test]
fn higher_priority_jobs_are_taken_first_even_when_farther() {
    let mut w = room_with_vein();
    let near = Pos::new(0, 5, 5);
    let far = Pos::new(4, 5, 5);
    w.submit(Command::Designate {
        area: Area::single(near),
        order: DigOrder::new(DigKind::Floor).priority(Priority::new(6)),
    });
    w.submit(Command::Designate {
        area: Area::single(far),
        order: DigOrder::new(DigKind::Floor).priority(Priority::new(2)),
    });
    let events = run(&mut w, 400);
    assert_eq!(dug(&events), vec![far, near]);
}

#[test]
fn set_priority_reorders_jobs() {
    let mut w = room_with_vein();
    let near = Pos::new(0, 5, 5);
    let far = Pos::new(4, 5, 5);
    let area = Area::new(near, far);
    w.submit(Command::Designate {
        area,
        order: DigOrder::new(DigKind::Floor),
    });
    w.submit(Command::SetPriority {
        area: Area::single(far),
        priority: Priority::HIGHEST,
    });
    let events = run_until_job(&mut w);
    let first = events.iter().find_map(|e| match e {
        Event::JobAssigned { job, .. } => Some(*job),
        _ => None,
    });
    assert_eq!(w.jobs().get(first.unwrap()).unwrap().target, far);
    assert_eq!(w.jobs().len(), 5);
}

#[test]
fn blueprints_wait_until_activated() {
    let mut w = room_with_vein();
    let area = Area::new(Pos::new(0, 5, 5), Pos::new(2, 5, 5));
    w.submit(Command::Designate {
        area,
        order: DigOrder::new(DigKind::Floor).blueprint(true),
    });
    let events = run(&mut w, 300);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::JobAssigned { .. }))
    );
    assert_eq!((w.jobs().len(), w.open_jobs()), (3, 0));

    w.submit(Command::SetBlueprint {
        area,
        blueprint: false,
    });
    run(&mut w, 400);
    assert!(w.jobs().is_empty());
    assert_eq!(shape(&w, Pos::new(2, 5, 5)), Shape::Floor);
}

#[test]
fn blueprinting_a_job_in_progress_frees_the_worker() {
    let mut w = room_with_vein();
    let target = Pos::new(4, 5, 5);
    w.submit(Command::Designate {
        area: Area::single(target),
        order: DigOrder::new(DigKind::Floor),
    });
    run_until_job(&mut w);
    assert!(w.citizens().iter().all(|(_, c)| c.job.is_some()));
    w.submit(Command::SetBlueprint {
        area: Area::single(target),
        blueprint: true,
    });
    run(&mut w, 300);
    assert!(w.citizens().iter().all(|(_, c)| c.job.is_none()));
    assert_eq!(shape(&w, target), Shape::Wall);
    assert!(w.jobs().iter().all(|(_, j)| j.blueprint));
}

#[test]
fn digging_reveals_the_rock_around_it_only() {
    let mut w = room_with_vein();
    let revealed = |w: &World, p| w.map().get(p).unwrap().revealed();
    assert!(revealed(&w, Pos::new(0, 5, 5)));
    assert!(!revealed(&w, Pos::new(0, 6, 5)));
    assert!(!revealed(&w, Pos::new(0, 0, 4)));
    w.submit(Command::Designate {
        area: Area::single(Pos::new(0, 5, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 200);
    assert!(revealed(&w, Pos::new(0, 6, 5)));
    assert!(revealed(&w, Pos::new(1, 6, 4)));
    assert!(!revealed(&w, Pos::new(0, 7, 5)));
}

#[test]
fn ore_select_skips_stone_and_unseen_ore() {
    let mut w = room_with_vein();
    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 0, 5), Pos::new(9, 4, 5)),
        order: DigOrder::new(DigKind::Floor).select(Select::Ore),
    });
    run(&mut w, 1);
    let targets: Vec<Pos> = w.jobs().iter().map(|(_, j)| j.target).collect();
    assert_eq!(targets, vec![Pos::new(5, 2, 5)]);
}

#[test]
fn dig_vein_follows_the_ore_as_it_is_uncovered() {
    let mut w = room_with_vein();
    w.submit(Command::Designate {
        area: Area::single(Pos::new(5, 2, 5)),
        order: DigOrder::new(DigKind::Floor).select(Select::Vein),
    });
    run(&mut w, 1_500);
    assert!(w.jobs().is_empty());
    for x in 5..10 {
        assert_eq!(shape(&w, Pos::new(x, 2, 5)), Shape::Floor, "x {x}");
    }
    assert_eq!(shape(&w, Pos::new(10, 2, 5)), Shape::Wall);
    assert_eq!(shape(&w, Pos::new(6, 1, 5)), Shape::Wall);
}

#[test]
fn removing_stairs_and_ramps_leaves_floor() {
    let mut w = room_with_vein();
    let stair = Pos::new(2, 0, 5);
    let ramp = Pos::new(5, 0, 5);
    w.submit(Command::Designate {
        area: Area::single(stair),
        order: DigOrder::new(DigKind::Stair),
    });
    w.submit(Command::Designate {
        area: Area::single(ramp),
        order: DigOrder::new(DigKind::Ramp),
    });
    run(&mut w, 300);
    assert_eq!(shape(&w, stair), Shape::Stair);
    assert_eq!(shape(&w, ramp), Shape::Ramp);
    w.submit(Command::Designate {
        area: Area::new(Pos::new(0, 0, 5), Pos::new(5, 4, 5)),
        order: DigOrder::new(DigKind::Remove),
    });
    run(&mut w, 1);
    assert_eq!(
        w.jobs().len(),
        2,
        "only the stairs are taken, not plain floor"
    );
    run(&mut w, 300);
    assert!(w.jobs().is_empty());
    assert_eq!(shape(&w, stair), Shape::Floor);
    assert_eq!(shape(&w, ramp), Shape::Floor);
}

fn total_goods(w: &World) -> u32 {
    let piles: u32 = w.piles().values().map(|p| u32::from(p.amount)).sum();
    let carried: u32 = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.haul.filter(|h| h.carrying).map(|h| u32::from(h.amount)))
        .sum();
    piles + carried
}

#[test]
fn digging_rock_leaves_goods_and_haulers_stock_them() {
    let mut w = room_with_vein();
    w.submit(Command::Designate {
        area: Area::new(Pos::new(0, 5, 5), Pos::new(4, 5, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 600);
    assert_eq!(total_goods(&w), 5);
    assert_eq!(w.loose_goods(), 5, "no stockpile yet");

    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(0, 0, 5), Pos::new(1, 0, 5)),
        on: true,
    });
    let events = run(&mut w, 1_500);
    assert!(events.iter().any(|e| matches!(e, Event::Hauled { .. })));
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(total_goods(&w), 5);
    let stocked: u32 = w
        .piles()
        .iter()
        .filter(|(p, _)| w.stockpile().contains(p))
        .map(|(_, p)| u32::from(p.amount))
        .sum();
    assert_eq!(stocked, 5);
}

#[test]
fn layer_stone_digs_to_its_own_stone_and_a_vein_leaves_a_stone_floor() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::GRANITE, Shape::Wall));
    for x in 0..5 {
        map.set(
            Pos::new(x, 0, 5),
            Tile::new(material::GRANITE, Shape::Floor),
        );
    }
    map.set(Pos::new(5, 0, 5), Tile::new(material::GOLD, Shape::Wall));
    map.set(
        Pos::new(6, 0, 5),
        Tile::new(material::IRON_ORE, Shape::Wall),
    );
    map.set(Pos::new(7, 0, 5), Tile::new(material::MARBLE, Shape::Wall));
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 0, 5), Pos::new(8, 0, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 1_500);
    let floor = |x| w.map().get(Pos::new(x, 0, 5)).unwrap();
    assert!((5..9).all(|x| floor(x).shape() == Shape::Floor));
    assert_eq!(
        (5..9).map(|x| floor(x).material()).collect::<Vec<_>>(),
        [
            material::STONE,
            material::STONE,
            material::MARBLE,
            material::GRANITE
        ]
    );
    let mut got: Vec<_> = w.piles().values().map(|p| (p.material, p.amount)).collect();
    got.sort();
    let mut want = vec![
        (material::GRANITE, 1),
        (material::IRON_ORE, 1),
        (material::MARBLE, 1),
        (material::GOLD, 1),
    ];
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn stockpile_tiles_hold_one_material() {
    let mut w = room_with_vein();
    for p in [Pos::new(0, 5, 5), Pos::new(5, 2, 5)] {
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(DigKind::Floor),
        });
    }
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(0, 0, 5), Pos::new(1, 0, 5)),
        on: true,
    });
    run(&mut w, 2_000);
    assert_eq!(w.loose_goods(), 0);
    let materials: Vec<_> = w.piles().values().map(|p| p.material).collect();
    assert_eq!(materials.len(), 2, "stone and ore on separate tiles");
    assert_ne!(materials[0], materials[1]);
}

#[test]
fn citizens_without_hauling_leave_goods_alone() {
    let mut w = room_with_vein();
    run(&mut w, 1);
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(2, 5, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(0, 0, 5)),
        on: true,
    });
    run(&mut w, 1_000);
    assert_eq!(w.loose_goods(), 1);

    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::HAULING,
    });
    w.submit(Command::Designate {
        area: Area::single(Pos::new(3, 5, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 1_000);
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(shape(&w, Pos::new(3, 5, 5)), Shape::Wall, "no mining labor");
}

#[test]
fn removing_a_stockpile_mid_haul_keeps_every_unit() {
    let mut w = room_with_vein();
    w.submit(Command::Designate {
        area: Area::new(Pos::new(0, 5, 5), Pos::new(4, 5, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 600);
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(0, 0, 5)),
        on: true,
    });
    for _ in 0..40 {
        run(&mut w, 7);
        if w.citizens()
            .iter()
            .any(|(_, c)| c.haul.is_some_and(|h| h.carrying))
        {
            break;
        }
    }
    assert!(w.citizens().iter().any(|(_, c)| c.haul.is_some()));
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(0, 0, 5)),
        on: false,
    });
    run(&mut w, 300);
    assert_eq!(total_goods(&w), 5);
    assert!(w.citizens().iter().all(|(_, c)| c.haul.is_none()));
}

#[test]
fn a_flood_of_goods_is_handed_out_over_passes_from_pile_to_hauler() {
    let mut w = world(4);
    for x in 0..30 {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 1, SURFACE),
        });
        w.submit(Command::AddGoods {
            at: Pos::new(x, 20, SURFACE),
            material: material::STONE,
            amount: CARRY,
        });
    }
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(0, 25, SURFACE), Pos::new(29, 26, SURFACE)),
        on: true,
    });
    run(&mut w, 1);
    let hauling = w
        .citizens()
        .iter()
        .filter(|(_, c)| c.haul.is_some())
        .count();
    assert_eq!(
        hauling, HAUL_TRIPS_PER_PASS,
        "one pass hands out its budget"
    );
    let passes = 30_usize.div_ceil(HAUL_TRIPS_PER_PASS) as u64 - 1;
    run(&mut w, sim::ASSIGN_PERIOD * passes);
    for (_, c) in w.citizens().iter() {
        let haul = c.haul.expect("everyone hauls");
        assert_eq!(
            c.path.first(),
            Some(&haul.from),
            "the path ends at the pile"
        );
        let next = *c.path.last().unwrap();
        assert!((next.x - c.pos.x).abs() <= 1 && (next.y - c.pos.y).abs() <= 1);
    }
    run(&mut w, 1_000);
    assert_eq!(w.loose_goods(), 0);
}

#[test]
fn one_pile_sends_haulers_to_the_nearest_tiles_with_room() {
    let mut w = world(4);
    for x in 0..5 {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 1, SURFACE),
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 1, SURFACE),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 1, SURFACE),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
    }
    let from = Pos::new(2, 10, SURFACE);
    w.submit(Command::AddGoods {
        at: from,
        material: material::STONE,
        amount: 50,
    });
    let (near, next) = (Pos::new(2, 12, SURFACE), Pos::new(2, 13, SURFACE));
    w.submit(Command::SetStockpile {
        area: Area::new(near, next),
        on: true,
    });
    run(&mut w, 1);
    let mut trips: Vec<(Pos, u16)> = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.haul)
        .inspect(|h| assert_eq!(h.from, from))
        .map(|h| (h.to, h.amount))
        .collect();
    trips.sort();
    assert_eq!(
        trips,
        [
            (near, CARRY),
            (near, CARRY),
            (near, CARRY),
            (near, CARRY),
            (next, CARRY)
        ],
        "the nearest tile fills before the next"
    );
    run(&mut w, 1_000);
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(w.piles()[&near].amount, 40);
    assert_eq!(w.piles()[&next].amount, 10);
}

#[test]
fn a_hauler_standing_on_goods_takes_them_without_moving() {
    let mut w = world(4);
    let at = Pos::new(3, 3, SURFACE);
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::AddGoods {
        at,
        material: material::STONE,
        amount: 5,
    });
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(8, 3, SURFACE)),
        on: true,
    });
    run(&mut w, 1);
    let c = w.citizens().iter().next().unwrap().1;
    let haul = c.haul.unwrap();
    assert_eq!(
        (haul.from, haul.carrying),
        (at, true),
        "picked up on the spot"
    );
    assert_eq!(c.pos, at);
    run(&mut w, 200);
    assert_eq!(w.loose_goods(), 0);
}

#[test]
fn a_channel_cancels_a_dig_below_that_no_longer_fits() {
    let mut w = room_with_vein();
    let (hole, below) = (Pos::new(2, 2, 5), Pos::new(2, 2, 4));
    for (p, kind) in [(below, DigKind::Floor), (Pos::new(3, 3, 4), DigKind::Floor)] {
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(kind).blueprint(true),
        });
    }
    w.submit(Command::Designate {
        area: Area::single(hole),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 300);
    assert_eq!(shape(&w, below), Shape::Ramp);
    let targets: Vec<Pos> = w.jobs().iter().map(|(_, j)| j.target).collect();
    assert_eq!(
        targets,
        [Pos::new(3, 3, 4)],
        "the ramp lost its dig, the other kept its"
    );
}

/// Every kind of rock, dug every way a citizen digs, leaves one unit of
/// itself (#30); soil leaves nothing.
#[test]
fn every_rock_dug_any_way_drops_one_unit() {
    let z = 5;
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in 0..3 {
        map.set(Pos::new(x, 0, z), Tile::new(material::STONE, Shape::Floor));
    }
    let row = [
        material::SANDSTONE,
        material::OBSIDIAN,
        material::IRON_ORE,
        material::SILVER,
        material::DIAMOND,
        material::SOIL,
    ];
    for (i, &m) in row.iter().enumerate() {
        map.set(Pos::new(3 + i as i32, 0, z), Tile::new(m, Shape::Wall));
    }
    let ways = [
        (DigKind::Stair, material::GRANITE),
        (DigKind::Ramp, material::BASALT),
        (DigKind::Channel, material::LIMESTONE),
    ];
    for (x, &(_, m)) in ways.iter().enumerate() {
        map.set(Pos::new(x as i32, 1, z), Tile::new(m, Shape::Wall));
    }
    map.reveal_from([Pos::new(0, 0, z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Pick,
        material: material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(3, 0, z), Pos::new(8, 0, z)),
        order: DigOrder::new(DigKind::Floor),
    });
    for (x, &(kind, _)) in ways.iter().enumerate() {
        w.submit(Command::Designate {
            area: Area::single(Pos::new(x as i32, 1, z)),
            order: DigOrder::new(kind),
        });
    }
    run(&mut w, 3_000);
    assert!(w.jobs().is_empty(), "every dig done");
    let mut got: Vec<_> = w
        .piles()
        .values()
        .filter(|p| p.amount > 0)
        .map(|p| (p.material, p.amount))
        .collect();
    got.sort();
    let mut want: Vec<_> = row[..5]
        .iter()
        .chain(ways.iter().map(|(_, m)| m))
        .map(|&m| (m, 1))
        .collect();
    want.sort();
    assert_eq!(got, want);
}

fn miners(w: &mut World, n: i32) {
    for i in 0..n {
        let at = Pos::new(2 + i, 2, SURFACE);
        w.submit(Command::SpawnCitizen { at });
        for kind in [sim::ItemKind::Pick, sim::ItemKind::Axe] {
            w.submit(Command::AddItem {
                at,
                kind,
                material: sim::material::STONE,
            });
        }
    }
    w.apply_pending();
}

const HOME: Pos = Pos::new(2, 2, SURFACE);

/// Channels `area` on the surface and returns the tiles left undug, who
/// cannot walk home, and the order tiles were dug in.
fn channel(n: i32, area: Area, skip: &[Pos]) -> (World, Vec<Pos>, Vec<Pos>, Vec<Pos>) {
    let mut w = world(21);
    miners(&mut w, n);
    for p in area.positions().filter(|p| !skip.contains(p)) {
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(DigKind::Channel),
        });
    }
    let events = run(&mut w, 6_000);
    let undug = area
        .positions()
        .filter(|p| !skip.contains(p) && shape(&w, *p) != Shape::Open)
        .collect();
    let stranded = w
        .citizens()
        .iter()
        .filter(|(_, c)| !w.connected(c.pos, HOME))
        .map(|(_, c)| c.pos)
        .collect();
    let order = events
        .iter()
        .filter_map(|e| match e {
            Event::TileDug {
                at,
                kind: DigKind::Channel,
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    (w, undug, stranded, order)
}

/// Channelling digs the floor out from under the tiles beside it, so a
/// 5 by 5 area used to leave every second tile standing with no floor
/// beside it to be worked from (#104).
#[test]
fn a_channelled_box_is_dug_through_whatever_the_number_of_diggers() {
    let area = Area::new(Pos::new(8, 8, SURFACE), Pos::new(12, 12, SURFACE));
    for n in [1, 3] {
        let (w, undug, stranded, _) = channel(n, area, &[]);
        assert!(undug.is_empty(), "{n} miners left {undug:?}");
        assert!(w.jobs().is_empty());
        assert!(stranded.is_empty(), "{n} miners: {stranded:?} stranded");
        for p in area.positions() {
            assert_eq!(shape(&w, p.down()), Shape::Ramp);
        }
    }
}

#[test]
fn a_channelled_box_is_dug_from_the_inside_out() {
    let area = Area::new(Pos::new(8, 8, SURFACE), Pos::new(12, 12, SURFACE));
    let ring = |p: Pos| (p.x - 8).min(12 - p.x).min(p.y - 8).min(12 - p.y);
    for n in [1, 3] {
        let (_, _, _, order) = channel(n, area, &[]);
        assert_eq!(order.len(), 25);
        for (i, &p) in order.iter().enumerate() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = p.offset(dx, dy, 0);
                if area.contains(next) && ring(next) > ring(p) {
                    assert!(
                        order[..i].contains(&next),
                        "{p:?} was dug before {next:?} with {n} miners"
                    );
                }
            }
        }
    }
}

#[test]
fn a_pillar_left_in_a_channelled_area_does_not_stall_the_rest() {
    let area = Area::new(Pos::new(8, 8, SURFACE), Pos::new(12, 12, SURFACE));
    let pillar = Pos::new(10, 10, SURFACE);
    let (w, undug, stranded, _) = channel(2, area, &[pillar]);
    assert!(undug.is_empty(), "left {undug:?}");
    assert_eq!(shape(&w, pillar), Shape::Floor);
    assert!(stranded.is_empty());
    assert!(w.connected(pillar, HOME), "the pillar can be walked off");
}

#[test]
fn a_one_wide_corridor_is_mined_into_a_hill() {
    let z = 5;
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in 0..3 {
        map.set(Pos::new(x, 0, z), Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from([Pos::new(0, 0, z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, z),
        kind: sim::ItemKind::Pick,
        material: material::STONE,
    });
    let corridor = Area::new(Pos::new(3, 0, z), Pos::new(10, 0, z));
    w.submit(Command::Designate {
        area: corridor,
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 3_000);
    assert!(corridor.positions().all(|p| shape(&w, p) == Shape::Floor));
    assert!(w.jobs().is_empty());
}
