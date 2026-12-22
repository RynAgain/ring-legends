use sim::{Command, Event, Map, MaterialId, Pos, Shape, Species, Tile, World, material};

const Z: i32 = 5;

fn open_room() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let floor: Vec<Pos> = (0..16)
        .flat_map(|y| (0..16).map(move |x| Pos::new(x, y, Z)))
        .collect();
    for &p in &floor {
        map.set(p, Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from(floor);
    let mut w = World::new(map);
    for (at, m) in [
        (Pos::new(0, 15, Z), material::FOOD),
        (Pos::new(1, 15, Z), material::DRINK),
    ] {
        goods(&mut w, at, m, 100);
    }
    w
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn wolf_pos(w: &World) -> Option<Pos> {
    w.animals()
        .iter()
        .find(|(_, a)| a.species == Species::DireWolf)
        .map(|(_, a)| a.pos)
}

#[test]
fn citizens_who_match_a_dire_wolf_fight_it_and_kill_it_without_hunting() {
    let mut w = open_room();
    for x in 2..5 {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 4, Z),
        });
    }
    w.submit(Command::SpawnAnimal {
        at: Pos::new(9, 4, Z),
        species: Species::DireWolf,
    });
    w.apply_pending();
    let mut killed = false;
    for _ in 0..3000 {
        w.step();
        w.check_invariants().unwrap();
        killed |= w.events().iter().any(|e| {
            matches!(
                e,
                Event::AnimalKilled {
                    species: Species::DireWolf,
                    ..
                }
            )
        });
        if killed {
            break;
        }
    }
    assert!(killed, "the citizens never killed the wolf");
    assert!(wolf_pos(&w).is_none());
}

#[test]
fn a_lone_citizen_runs_from_a_cave_bear() {
    let mut w = open_room();
    let start = Pos::new(7, 7, Z);
    w.submit(Command::SpawnCitizen { at: start });
    let bear = Pos::new(11, 7, Z);
    w.submit(Command::SpawnAnimal {
        at: bear,
        species: Species::CaveBear,
    });
    w.apply_pending();
    let mut farthest = 0;
    for _ in 0..30 {
        w.step();
        w.check_invariants().unwrap();
        let (_, c) = w.citizens().iter().next().unwrap();
        let b = w
            .animals()
            .iter()
            .find(|(_, a)| a.species == Species::CaveBear)
            .map(|(_, a)| a.pos)
            .unwrap();
        farthest = farthest.max(chebyshev(c.pos, b) - chebyshev(start, bear));
        assert!(
            !w.events()
                .iter()
                .any(|e| matches!(e, Event::AnimalKilled { .. })),
            "one citizen took on a bear"
        );
    }
    assert!(farthest > 0, "the citizen never moved away from the bear");
}
