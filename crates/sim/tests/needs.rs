use sim::{
    Area, Command, Death, DigKind, DigOrder, Event, Map, NEEDS, Need, Pos, Shape, Stage, Tile,
    World, material,
};

/// A walled-in floor room 5 by 5 at z 5 with one citizen at the origin.
fn room() -> World {
    room_and_pocket(None)
}

/// [`room`], plus an optional sealed floor tile elsewhere on z 5.
fn room_and_pocket(pocket: Option<Pos>) -> World {
    let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..5 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    if let Some(p) = pocket {
        map.set(p, Tile::new(material::STONE, Shape::Floor));
    }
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
    w
}

fn supply(w: &mut World, at: Pos, material: u16, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

fn run(w: &mut World, ticks: u64) -> Vec<(u64, Event)> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend(w.events().iter().map(|e| (w.tick(), e.clone())));
        if w.tick().is_multiple_of(10) {
            w.check_invariants().unwrap();
        }
    }
    events
}

fn met(events: &[(u64, Event)], need: Need) -> Vec<u64> {
    events
        .iter()
        .filter(|(_, e)| matches!(e, Event::NeedMet { need: n, .. } if *n == need))
        .map(|(t, _)| *t)
        .collect()
}

fn citizen(w: &World) -> &sim::Citizen {
    w.citizens().iter().next().unwrap().1
}

#[test]
fn idle_citizens_eat_drink_and_sleep_once_past_seek() {
    let mut w = room();
    supply(&mut w, Pos::new(4, 4, 5), material::FOOD, 5);
    supply(&mut w, Pos::new(4, 0, 5), material::DRINK, 5);
    let events = run(&mut w, 5_000);
    let drank = met(&events, Need::Thirst);
    assert!(!drank.is_empty());
    let seek = u64::from(NEEDS[Need::Thirst as usize].seek);
    assert!(
        (seek..seek + 40).contains(&drank[0]),
        "drank at {}",
        drank[0]
    );
    assert_eq!(met(&events, Need::Hunger).len(), 1);
    assert_eq!(met(&events, Need::Sleep).len(), 1);
    assert_eq!(w.stock(material::DRINK), 5 - drank.len() as u32);
    assert_eq!(w.stock(material::FOOD), 4);
}

#[test]
fn citizens_without_drink_die_of_thirst() {
    let mut w = room();
    w.submit(Command::Designate {
        area: Area::new(Pos::new(0, 6, 5), Pos::new(4, 6, 5)),
        order: DigOrder::new(DigKind::Floor).blueprint(true),
    });
    supply(&mut w, Pos::new(2, 2, 5), material::FOOD, 10);
    let limit = u64::from(NEEDS[Need::Thirst as usize].limit);
    let events = run(&mut w, limit + 5);
    assert!(events.iter().any(|(t, e)| matches!(
        e,
        Event::CitizenDied {
            cause: Death::Need(Need::Thirst),
            ..
        }
    ) && *t <= limit + 1));
    assert!(w.citizens().is_empty());
    assert!(w.unreachable_jobs().len() == 5, "nobody is left to dig");
    w.check_invariants().unwrap();
}

/// Digs most of the map outside the room, enough work to outlast a test.
fn big_dig(w: &mut World) {
    w.submit(Command::Designate {
        area: Area::new(Pos::new(5, 0, 5), Pos::new(31, 31, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(0, 5, 5), Pos::new(4, 31, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
}

#[test]
fn busy_citizens_leave_work_only_when_urgent_and_relief_is_reachable() {
    let mut w = room();
    supply(&mut w, Pos::new(4, 4, 5), material::FOOD, 50);
    supply(&mut w, Pos::new(4, 0, 5), material::DRINK, 50);
    big_dig(&mut w);
    let events = run(&mut w, 4_500);
    let drank = met(&events, Need::Thirst);
    assert_eq!(drank.len(), 1);
    let urgent = u64::from(NEEDS[Need::Thirst as usize].urgent);
    assert!(drank[0] >= urgent, "drank at {} before urgent", drank[0]);
    assert!(!w.jobs().is_empty(), "work remains");
    assert!(citizen(&w).needs.stage(Need::Thirst) < Stage::Urgent);
}

#[test]
fn walled_off_relief_is_never_sought() {
    let pocket = Pos::new(10, 10, 5);
    let mut w = room_and_pocket(Some(pocket));
    supply(&mut w, pocket, material::DRINK, 5);
    supply(&mut w, Pos::new(12, 12, 5), material::DRINK, 5);
    let seek = u64::from(NEEDS[Need::Thirst as usize].seek);
    run(&mut w, 1);
    assert_eq!(w.stock(material::DRINK), 5, "goods only land on floor");
    run(&mut w, seek + 100);
    assert_eq!(citizen(&w).errand, None);
    assert_eq!(citizen(&w).needs.stage(Need::Thirst), Stage::Seek);
    assert_eq!(w.stock(material::DRINK), 5);
}

#[test]
fn the_exhausted_sleep_mid_job_and_wake_rested() {
    let mut w = room();
    supply(&mut w, Pos::new(4, 4, 5), material::FOOD, 50);
    supply(&mut w, Pos::new(4, 0, 5), material::DRINK, 50);
    big_dig(&mut w);
    let urgent = u64::from(NEEDS[Need::Sleep as usize].urgent);
    let mut events = run(&mut w, urgent + 20);
    let id = w.citizens().iter().next().unwrap().0;
    assert!(w.asleep(id), "asleep once urgent despite work");
    assert!(met(&events, Need::Sleep).is_empty());
    assert!(!w.jobs().is_empty());
    let nap = urgent / u64::from(sim::REST_PER_TICK) + 20;
    events.extend(run(&mut w, nap));
    assert_eq!(met(&events, Need::Sleep).len(), 1);
    assert!(!w.asleep(id));
    assert_eq!(citizen(&w).needs.stage(Need::Sleep), Stage::Fine);
}
