use sim::AnimalOrder::{Slaughter, Tame};
use sim::{
    Area, BREED_PERIOD, Command, Event, HERD_CAP, Labors, MIGRATE_PERIOD, Map, PASTURE_RANGE, Pos,
    Rng, Shape, Species, Tile, WILD_CAP, World, material,
};

const Z: i32 = 5;

/// A 16 by 16 stone floor at z 5 under rock, so no herd can wander in.
fn open_room() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let floor: Vec<Pos> = (0..16)
        .flat_map(|y| (0..16).map(move |x| Pos::new(x, y, Z)))
        .collect();
    for &p in &floor {
        map.set(p, Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from(floor);
    World::new(map)
}

fn citizen(w: &mut World, at: Pos, labors: Labors) {
    w.submit(Command::SpawnCitizen { at });
    w.apply_pending();
    let citizen = w.citizens().iter().last().unwrap().0;
    w.submit(Command::SetLabors { citizen, labors });
}

fn animal(w: &mut World, at: Pos, species: Species) {
    w.submit(Command::SpawnAnimal { at, species });
    w.apply_pending();
}

fn mark(w: &mut World, order: Option<sim::AnimalOrder>) {
    w.submit(Command::MarkAnimals {
        area: Area::new(Pos::new(0, 0, Z), Pos::new(15, 15, Z)),
        order,
    });
}

/// Runs until `done` or `ticks` run out, returning every event.
fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&Event) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        let stop = w.events().iter().any(&mut done);
        events.extend_from_slice(w.events());
        if stop {
            break;
        }
    }
    events
}

fn tamed(e: &Event) -> bool {
    matches!(e, Event::AnimalTamed { .. })
}

fn killed(e: &Event) -> bool {
    matches!(e, Event::AnimalKilled { .. })
}

fn distance(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[test]
fn a_tamer_walks_up_to_a_marked_animal_and_tames_it() {
    let mut w = open_room();
    citizen(&mut w, Pos::new(0, 0, Z), Labors::TAMING);
    animal(&mut w, Pos::new(12, 12, Z), Species::Fernstag);
    let unmarked = run(&mut w, 500, tamed);
    assert!(!unmarked.iter().any(tamed), "tamed without an order");
    mark(&mut w, Some(Tame));
    let events = run(&mut w, 3_000, tamed);
    let Some(&Event::AnimalTamed { species, at, .. }) = events.iter().find(|e| tamed(e)) else {
        panic!("never tamed");
    };
    assert_eq!(species, Species::Fernstag);
    let a = w.animals().iter().next().unwrap().1;
    assert_eq!(a.home, Some(at));
    assert_eq!(a.order, None);
    assert!(a.hunter.is_none());
    let c = w.citizens().iter().next().unwrap().1;
    assert!(c.hunt.is_none());
    assert!(distance(c.pos, at) <= 1);
}

#[test]
fn hunters_leave_animals_marked_for_taming_and_never_tame_them() {
    let mut w = open_room();
    citizen(&mut w, Pos::new(0, 0, Z), Labors::HUNTING);
    animal(&mut w, Pos::new(10, 10, Z), Species::Tuskhog);
    mark(&mut w, Some(Tame));
    let events = run(&mut w, 2_000, |e| killed(e) || tamed(e));
    assert!(!events.iter().any(|e| killed(e) || tamed(e)));
    assert_eq!(w.animals().len(), 1);
}

#[test]
fn a_tame_animal_is_hunted_only_once_marked_for_slaughter() {
    let mut w = open_room();
    citizen(
        &mut w,
        Pos::new(0, 0, Z),
        Labors::HUNTING.with(Labors::TAMING),
    );
    animal(&mut w, Pos::new(12, 12, Z), Species::Tuskhog);
    mark(&mut w, Some(Tame));
    assert!(run(&mut w, 3_000, tamed).iter().any(tamed));
    let spared = run(&mut w, 2_000, killed);
    assert!(!spared.iter().any(killed), "hunted a tame animal");
    mark(&mut w, Some(Slaughter));
    let events = run(&mut w, 2_000, killed);
    assert!(events.iter().any(killed), "slaughter order ignored");
    assert!(w.animals().is_empty());
}

#[test]
fn a_slaughter_order_does_not_stick_to_wild_animals() {
    let mut w = open_room();
    animal(&mut w, Pos::new(5, 5, Z), Species::Tuskhog);
    mark(&mut w, Some(Slaughter));
    w.apply_pending();
    assert_eq!(w.animals().iter().next().unwrap().1.order, None);
}

#[test]
fn herds_wander_in_at_the_map_edge_while_wild_animals_are_few() {
    let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    let events = run(&mut w, MIGRATE_PERIOD, |_| false);
    let arrived: Vec<_> = events
        .iter()
        .filter_map(|e| match *e {
            Event::AnimalsArrived { at, count, .. } => Some((at, count)),
            _ => None,
        })
        .collect();
    assert_eq!(arrived.len(), 1);
    let (at, count) = arrived[0];
    assert!((2..=4).contains(&count));
    assert!(at.x == 0 || at.y == 0 || at.x == 15 || at.y == 15);
    assert_eq!(w.animals().len(), usize::from(count));

    let mut full = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    for i in 0..WILD_CAP as i32 {
        animal(
            &mut full,
            Pos::new(i % 16, i / 16 + 4, 10),
            Species::Tuskhog,
        );
    }
    let events = run(&mut full, MIGRATE_PERIOD, |_| false);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::AnimalsArrived { .. }))
    );

    let mut off = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    off.set_migration(false);
    run(&mut off, MIGRATE_PERIOD, |_| false);
    assert!(off.animals().is_empty());
}

/// Tame animals starve, so a herd that breeds for a long time needs hay,
/// laid at each one's home so going to eat never takes it out of range.
fn feed_with_hay(w: &mut World) {
    let homes: Vec<Pos> = w.animals().iter().filter_map(|(_, a)| a.home).collect();
    for at in homes {
        hay_at(w, at);
    }
}

fn hay_at(w: &mut World, at: Pos) {
    w.submit(Command::SetStockpile {
        area: Area::single(at),
        on: true,
    });
    w.submit(Command::AddGoods {
        at,
        material: material::HAY,
        amount: 200,
    });
    w.apply_pending();
}

#[test]
fn a_tame_pair_breeds_up_to_the_herd_cap_and_stays_in_its_pasture() {
    let mut w = open_room();
    citizen(&mut w, Pos::new(0, 0, Z), Labors::TAMING);
    animal(&mut w, Pos::new(2, 2, Z), Species::Burrowhop);
    animal(&mut w, Pos::new(3, 2, Z), Species::Burrowhop);
    mark(&mut w, Some(Tame));
    let mut tamings = 0;
    run(&mut w, 4_000, |e| {
        tamings += usize::from(tamed(e));
        tamings == 2
    });
    assert_eq!(tamings, 2);
    feed_with_hay(&mut w);
    let mut born = 0;
    for _ in 0..BREED_PERIOD * (HERD_CAP as u64 + 1) {
        w.step();
        born += w
            .events()
            .iter()
            .filter(|e| matches!(e, Event::AnimalBorn { .. }))
            .count();
        for (_, a) in w.animals().iter() {
            let home = a.home.expect("all tame");
            assert!(distance(home, a.pos) <= PASTURE_RANGE, "strayed");
        }
    }
    w.check_invariants().unwrap();
    assert_eq!(born, HERD_CAP - 2);
    assert_eq!(w.animals().len(), HERD_CAP);
}
