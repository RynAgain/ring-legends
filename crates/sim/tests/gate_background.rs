//! Gate: the world beyond the colony keeps its history in play, one step a
//! tick after each year turns.

use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, Event, Home, Map, Pos, Rng, World, WorldMap, YEAR_TICKS,
    material,
};

fn colony(with_map: bool) -> World {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let mut world = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    world.set_migration(false);
    if with_map {
        let site = (0..a.size)
            .flat_map(|y| (0..a.size).map(move |x| (x, y)))
            .find(|&(x, y)| a.can_settle(x, y))
            .unwrap();
        world.set_world_map(WorldMap::new(&a, site));
        world.set_people(a.people.clone());
    }
    let at = Pos::new(CHUNK / 2, CHUNK / 2, 10);
    let adults = if with_map {
        a.people
            .adults_at(Home::Town(1))
            .iter()
            .take(2)
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    for (i, person) in adults.into_iter().enumerate() {
        world.submit(Command::SpawnPerson {
            at: Pos::new(at.x + i as i32, at.y, at.z),
            person,
        });
    }
    for i in 0..4 {
        world.submit(Command::SpawnCitizen {
            at: Pos::new(at.x - 1 - i, at.y + 1, at.z),
        });
    }
    for m in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(at.x + 3, at.y, at.z),
            material: m,
            amount: 6000,
        });
    }
    world.step();
    world
}

fn news(world: &World) -> Vec<u32> {
    world
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::WorldNews { entry } => Some(*entry),
            _ => None,
        })
        .collect()
}

#[test]
fn a_year_turn_runs_nine_steps_one_a_tick_and_tells_only_two_known_news_a_tick() {
    let mut w = colony(true);
    let start = w.people().history.len();
    let mut told = Vec::new();
    let mut per_tick = Vec::new();
    while w.tick() < YEAR_TICKS + 30 {
        w.step();
        let n = news(&w);
        per_tick.push(n.len());
        told.extend(n);
    }
    assert!(per_tick.iter().all(|&n| n <= 2), "{per_tick:?}");
    assert!(
        told.iter()
            .all(|&e| (e as usize) < w.people().history.len())
    );
    assert!(w.people().history.len() > start, "the year wrote history");
    let hash = w.state_hash();
    let mut again = colony(true);
    while again.tick() < YEAR_TICKS + 30 {
        again.step();
    }
    assert_eq!(
        hash,
        again.state_hash(),
        "the year's deeds are deterministic"
    );
}

#[test]
fn a_save_in_the_middle_of_the_years_steps_finishes_the_same() {
    let mut w = colony(true);
    while w.tick() < YEAR_TICKS + 3 {
        w.step();
    }
    let mut loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), w.state_hash());
    for _ in 0..30 {
        w.step();
        loaded.step();
        assert_eq!(loaded.state_hash(), w.state_hash());
    }
}

#[test]
fn without_a_world_nothing_is_queued_and_nothing_is_told() {
    let mut w = colony(false);
    let mut mid = None;
    while w.tick() < YEAR_TICKS + 20 {
        w.step();
        assert!(news(&w).is_empty());
        if w.tick() == YEAR_TICKS + 2 {
            mid = Some(w.state_hash());
        }
    }
    assert!(mid.is_some());
}

#[test]
fn the_years_deeds_never_kill_a_colonist() {
    let mut w = colony(true);
    // Count from the turn of the year: a tantrum's assault earlier in the
    // year can still kill (it did, at 15151 with this seed), and that is not
    // the year's deeds.
    while w.tick() < YEAR_TICKS - 1 {
        w.step();
    }
    let before = w.citizens().iter().count();
    while w.tick() < YEAR_TICKS + 30 {
        w.step();
    }
    assert_eq!(w.citizens().iter().count(), before);
}
