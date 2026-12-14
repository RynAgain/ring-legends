use sim::{Command, Event, Map, NEEDS, Need, Pos, Rng, World, material};

const Z: i32 = 10;

/// A 16 by 16 soil surface at z 10 with no animals wandering in.
fn surface() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.set_migration(false);
    w
}

fn run(w: &mut World, ticks: u64) -> Vec<(u64, Event)> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        events.extend(w.events().iter().map(|e| (w.tick(), e.clone())));
    }
    events
}

fn thirst_limit() -> u64 {
    u64::from(NEEDS[Need::Thirst as usize].limit)
}

fn settlers(count: u16) -> Command {
    Command::SendSettlers {
        count,
        provisions: vec![(material::FOOD, 30), (material::DRINK, 30)],
    }
}

#[test]
fn the_colony_is_lost_with_its_last_citizen_and_only_then() {
    let mut w = surface();
    for x in [3, 9] {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 8, Z),
        });
    }
    w.apply_pending();
    assert!(!w.lost());
    let events = run(&mut w, thirst_limit() + 50);
    let deaths: Vec<u64> = events
        .iter()
        .filter(|(_, e)| matches!(e, Event::CitizenDied { .. }))
        .map(|&(t, _)| t)
        .collect();
    let lost: Vec<u64> = events
        .iter()
        .filter(|(_, e)| *e == Event::ColonyLost)
        .map(|&(t, _)| t)
        .collect();
    assert_eq!(deaths.len(), 2);
    assert_eq!(
        lost,
        vec![*deaths.last().unwrap()],
        "lost once, at the last death"
    );
    assert!(w.lost());
    assert!(w.citizens().is_empty());
}

#[test]
fn settlers_reclaim_a_lost_colony_from_the_map_edge() {
    let mut w = surface();
    w.submit(Command::SpawnCitizen {
        at: Pos::new(8, 8, Z),
    });
    w.apply_pending();
    run(&mut w, thirst_limit() + 50);
    assert!(w.lost());
    w.submit(settlers(4));
    let events = run(&mut w, 1);
    let Some(&(_, Event::SettlersArrived { at, count })) = events
        .iter()
        .find(|(_, e)| matches!(e, Event::SettlersArrived { .. }))
    else {
        panic!("no settlers arrived");
    };
    assert_eq!(count, 4);
    assert!(at.x == 0 || at.y == 0 || at.x == 15 || at.y == 15, "{at:?}");
    assert!(!w.lost());
    assert_eq!(w.citizens().len(), 4);
    assert_eq!(w.stock(material::FOOD), 30);
    assert_eq!(w.stock(material::DRINK), 30);
    // With provisions they live past the point the first colony died.
    let events = run(&mut w, thirst_limit() + 50);
    assert!(
        !events
            .iter()
            .any(|(_, e)| matches!(e, Event::CitizenDied { .. }))
    );
}

#[test]
fn settlers_reach_more_than_one_side_of_the_map() {
    let mut sides = std::collections::BTreeSet::new();
    for wait in 0..12 {
        let mut w = surface();
        run(&mut w, wait * 97);
        w.submit(settlers(1));
        for (_, e) in run(&mut w, 1) {
            if let Event::SettlersArrived { at, .. } = e {
                sides.insert((at.y == 0, at.x == 15, at.y == 15, at.x == 0));
            }
        }
    }
    assert!(sides.len() >= 3, "{sides:?}");
}
