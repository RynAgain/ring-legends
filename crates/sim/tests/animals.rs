use sim::{
    Area, Command, DigKind, DigOrder, Event, Map, Pos, Rng, Shape, Species, THINK_PERIOD, Tile,
    World, material,
};

const Z: i32 = 10;

/// A 16 by 16 soil surface at z 10.
fn surface() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.set_migration(false);
    w
}

fn spawn(w: &mut World, at: Pos, species: Species) {
    w.submit(Command::SpawnAnimal { at, species });
    w.apply_pending();
}

fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
    }
    events
}

fn only_animal(w: &World) -> &sim::Animal {
    assert_eq!(w.animals().len(), 1);
    w.animals().iter().next().unwrap().1
}

fn distance(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[test]
fn animals_spawn_only_on_walkable_tiles() {
    let mut w = surface();
    w.submit(Command::SpawnAnimal {
        at: Pos::new(3, 3, Z),
        species: Species::Fernstag,
    });
    w.submit(Command::SpawnAnimal {
        at: Pos::new(3, 3, Z - 2),
        species: Species::Fernstag,
    });
    w.step();
    assert!(matches!(w.events()[0], Event::AnimalSpawned { at, .. } if at == Pos::new(3, 3, Z)));
    assert_eq!(
        w.events()[1],
        Event::SpawnRejected {
            at: Pos::new(3, 3, Z - 2)
        }
    );
    assert_eq!(w.animals().len(), 1);
}

#[test]
fn a_wandering_animal_rests_between_walks_and_keeps_its_level() {
    let mut w = surface();
    let start = Pos::new(8, 8, Z);
    spawn(&mut w, start, Species::Tuskhog);
    let mut moved = false;
    let mut rested = false;
    let mut last = start;
    for _ in 0..3_000 {
        w.step();
        w.check_invariants().unwrap();
        let a = only_animal(&w);
        assert_eq!(a.pos.z, Z);
        assert!(distance(a.pos, last) <= 1, "one step at a time");
        assert!(!a.fleeing);
        moved |= a.pos != start;
        rested |= a.path.is_empty() && a.rest > 0;
        last = a.pos;
    }
    assert!(moved && rested);
}

#[test]
fn a_shy_animal_runs_from_a_citizen_and_a_bold_one_does_not() {
    for (species, runs) in [
        (Species::Burrowhop, true),
        (Species::Fernstag, true),
        (Species::Tuskhog, false),
    ] {
        let mut w = surface();
        let citizen = Pos::new(8, 8, Z);
        w.submit(Command::SpawnCitizen { at: citizen });
        w.submit(Command::AddItem {
            at: citizen,
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: citizen,
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
        spawn(&mut w, Pos::new(9, 8, Z), species);
        run(&mut w, THINK_PERIOD);
        let a = only_animal(&w);
        assert_eq!(a.fleeing, runs, "{species:?}");
        if runs {
            run(&mut w, 30);
            let a = only_animal(&w);
            assert!(distance(a.pos, citizen) >= 4, "{species:?} at {:?}", a.pos);
        }
    }
}

#[test]
fn a_channel_under_an_animal_moves_it_down_the_new_ramp() {
    let wall = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
    let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
    let mut map = Map::new(1, 1, 1, wall);
    // Two floor tiles touching only at a corner: the citizen can dig the
    // animal's tile, and the animal cannot step off it.
    let (pen, dig_from) = (Pos::new(5, 5, Z), Pos::new(6, 6, Z));
    map.set(pen, floor);
    map.set(dig_from, floor);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen { at: dig_from });
    w.submit(Command::AddItem {
        at: dig_from,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: dig_from,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    spawn(&mut w, pen, Species::Tuskhog);
    w.submit(Command::Designate {
        area: Area::single(pen),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 200);
    assert_eq!(w.map().get(pen).unwrap().shape(), Shape::Open);
    let a = only_animal(&w);
    assert_eq!(a.pos, pen.down());
    assert_eq!(w.map().get(pen.down()).unwrap().shape(), Shape::Ramp);
}

#[test]
fn animals_are_deterministic() {
    let hash = || {
        let mut w = surface();
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, Z),
        });
        w.submit(Command::AddItem {
            at: Pos::new(2, 2, Z),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(2, 2, Z),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
        for (i, species) in Species::ALL.into_iter().cycle().take(9).enumerate() {
            spawn(&mut w, Pos::new(3 + i as i32, 10, Z), species);
        }
        run(&mut w, 2_000);
        w.state_hash()
    };
    assert_eq!(hash(), hash());
}

#[test]
fn animals_climb_ramps_but_never_take_stairs() {
    let wall = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
    let tile = |shape| Tile::new(material::STONE, shape).with_revealed(true);
    let mut map = Map::new(1, 1, 1, wall);
    for x in 2..8 {
        map.set(Pos::new(x, 5, Z), tile(Shape::Floor));
    }
    map.set(Pos::new(8, 5, Z), tile(Shape::Ramp));
    map.set(Pos::new(8, 5, Z + 1), tile(Shape::Open));
    for x in 9..14 {
        map.set(Pos::new(x, 5, Z + 1), tile(Shape::Floor));
    }
    map.set(Pos::new(3, 5, Z), tile(Shape::Stair));
    map.set(Pos::new(3, 5, Z - 1), tile(Shape::Stair));
    for x in 1..6 {
        if x != 3 {
            map.set(Pos::new(x, 5, Z - 1), tile(Shape::Floor));
        }
    }
    let mut w = World::new(map);
    w.set_migration(false);
    spawn(&mut w, Pos::new(5, 5, Z), Species::Tuskhog);
    let mut climbed = false;
    for _ in 0..20_000 {
        w.step();
        let a = only_animal(&w);
        assert!(a.pos.z >= Z, "took the stairs to {:?}", a.pos);
        climbed |= a.pos.z == Z + 1;
    }
    assert!(climbed, "never went up the ramp");
}
