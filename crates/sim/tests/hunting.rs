use sim::{
    AIM_TICKS, Area, Command, Event, Furniture, Labors, Map, MaterialId, Need, Pos, ROT_PERIOD,
    Shape, Species, Tile, WorkshopKind, World, material,
};

const Z: i32 = 5;

/// Stone walls with floor on the given tiles of z 5.
fn rooms(floor: impl IntoIterator<Item = (i32, i32)>) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let floor: Vec<Pos> = floor.into_iter().map(|(x, y)| Pos::new(x, y, Z)).collect();
    for &p in &floor {
        map.set(p, Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from(floor);
    World::new(map)
}

fn open_room() -> World {
    rooms((0..16).flat_map(|y| (0..16).map(move |x| (x, y))))
}

fn hunter(w: &mut World, at: Pos) {
    w.submit(Command::SpawnCitizen { at });
    w.apply_pending();
    let citizen = w.citizens().iter().last().unwrap().0;
    w.submit(Command::SetLabors {
        citizen,
        labors: Labors::ALL,
    });
}

fn animal(w: &mut World, at: Pos, species: Species) {
    w.submit(Command::SpawnAnimal { at, species });
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

/// Runs until `done` or `ticks` run out, returning the tick it stopped
/// and every event.
fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&Event) -> bool) -> (u64, Vec<Event>) {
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
    (w.tick(), events)
}

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn killed(e: &Event) -> bool {
    matches!(e, Event::AnimalKilled { .. })
}

#[test]
fn a_hunter_shoots_an_animal_and_leaves_its_carcass() {
    let mut w = open_room();
    hunter(&mut w, Pos::new(0, 0, Z));
    animal(&mut w, Pos::new(15, 15, Z), Species::Tuskhog);
    let (_, events) = run(&mut w, 2_000, killed);
    let Some(&Event::AnimalKilled { species, at, .. }) = events.iter().find(|e| killed(e)) else {
        panic!("no kill");
    };
    assert_eq!(species, Species::Tuskhog);
    assert!(w.animals().is_empty());
    assert_eq!(on_ground(&w, material::CARCASS), 4);
    assert_eq!(w.piles()[&at].material, material::CARCASS);
    let c = w.citizens().iter().next().unwrap().1;
    assert!(c.hunt.is_none());
    assert!((c.pos.x - at.x).abs().max((c.pos.y - at.y).abs()) <= sim::SHOT_RANGE);
}

#[test]
fn citizens_do_not_hunt_unless_told_to() {
    let mut w = open_room();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    animal(&mut w, Pos::new(5, 5, Z), Species::Tuskhog);
    let (_, events) = run(&mut w, 1_000, killed);
    assert!(!events.iter().any(killed));
    assert_eq!(w.animals().len(), 1);
}

#[test]
fn a_wall_between_spoils_the_shot() {
    // Two pockets joined by a corridor below; the wall at x 4 stands
    // between the hunter's tile and the animal's.
    let mut floor = vec![(2, 5), (3, 5), (5, 5), (6, 5), (2, 6), (6, 6)];
    floor.extend((2..=6).map(|x| (x, 7)));
    let mut w = rooms(floor);
    let start = Pos::new(2, 5, Z);
    hunter(&mut w, start);
    animal(&mut w, Pos::new(6, 5, Z), Species::Tuskhog);
    let (tick, _) = run(&mut w, 2_000, killed);
    assert!(w.animals().is_empty());
    assert!(tick > u64::from(AIM_TICKS) + 5, "killed at {tick}");
}

#[test]
fn shy_prey_flees_a_hunter_who_walks_up_but_is_shot_from_range() {
    let mut w = open_room();
    hunter(&mut w, Pos::new(0, 8, Z));
    animal(&mut w, Pos::new(14, 8, Z), Species::Fernstag);
    let (_, events) = run(&mut w, 3_000, killed);
    assert!(events.iter().any(killed));
    assert_eq!(on_ground(&w, material::CARCASS), 3);
}

#[test]
fn raw_meat_and_carcasses_rot_and_cured_meat_keeps() {
    let mut w = open_room();
    goods(&mut w, Pos::new(1, 1, Z), material::MEAT, 40);
    goods(&mut w, Pos::new(3, 1, Z), material::CARCASS, 5);
    goods(&mut w, Pos::new(5, 1, Z), material::CURED, 40);
    run(&mut w, ROT_PERIOD * 2, |_| false);
    assert_eq!(on_ground(&w, material::MEAT), 40, "fresh at first");
    run(&mut w, ROT_PERIOD * 6, |_| false);
    assert!(on_ground(&w, material::MEAT) < 30);
    assert_eq!(on_ground(&w, material::CARCASS), 0);
    assert_eq!(on_ground(&w, material::BONE), 5, "its bones are left");
    assert_eq!(on_ground(&w, material::CURED), 40);
}

#[test]
fn a_butcher_cuts_carcasses_into_meat_and_a_smokehouse_cures_it() {
    let mut w = open_room();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    let (butcher, smokehouse) = (Pos::new(4, 4, Z), Pos::new(8, 4, Z));
    for (at, kind) in [
        (butcher, WorkshopKind::Butcher),
        (smokehouse, WorkshopKind::Smokehouse),
    ] {
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(kind),
        });
    }
    goods(&mut w, Pos::new(2, 2, Z), material::CARCASS, 1);
    w.submit(Command::QueueAdd {
        at: butcher,
        recipe: 0,
        count: 1,
    });
    let crafted = |e: &Event| matches!(e, Event::Crafted { .. });
    run(&mut w, 1_000, crafted);
    assert_eq!(on_ground(&w, material::MEAT), 3);
    assert_eq!(on_ground(&w, material::CARCASS), 0);
    assert_eq!(on_ground(&w, material::BONE), 1);
    w.submit(Command::QueueAdd {
        at: smokehouse,
        recipe: 0,
        count: 1,
    });
    run(&mut w, 1_000, crafted);
    assert_eq!(on_ground(&w, material::CURED), 3);
    assert_eq!(on_ground(&w, material::MEAT), 0);
}

#[test]
fn hungry_citizens_eat_cured_meat() {
    let mut w = open_room();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    goods(&mut w, Pos::new(9, 9, Z), material::CURED, 5);
    goods(&mut w, Pos::new(9, 0, Z), material::DRINK, 20);
    let ate = |e: &Event| {
        matches!(
            e,
            Event::NeedMet {
                need: Need::Hunger,
                ..
            }
        )
    };
    let (_, events) = run(&mut w, 5_000, ate);
    assert!(events.iter().any(ate));
    assert_eq!(on_ground(&w, material::CURED), 4);
}
