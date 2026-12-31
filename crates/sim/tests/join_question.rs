//! One question a season about joining, however many towns are friendly.

use std::collections::BTreeSet;

use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, Event, Home, Map, Pos, Purpose, Rng, SEASON_TICKS, World,
    WorldMap, material,
};

const SURFACE: i32 = 10;
const TOWNS: usize = 13;

/// A colony of one with thirteen friendly towns that can reach it, and
/// food enough for all who come in a year.
fn colony(seed: u64) -> World {
    let a = Atlas::generate(seed, ATLAS_SIZES[0]);
    // The site nearest to its thirteenth town, of every fifth that will do,
    // so families have time to walk in within the year.
    let site = (0..a.size * a.size)
        .step_by(5)
        .map(|i| (i % a.size, i / a.size))
        .filter(|&(x, y)| a.can_settle(x, y))
        .filter_map(|s| {
            let mut days: Vec<_> = WorldMap::new(&a, s)
                .days_away
                .into_iter()
                .flatten()
                .collect();
            days.sort_unstable();
            days.get(TOWNS - 1).map(|&d| (d, s))
        })
        .min()
        .expect("a site thirteen towns can reach")
        .1;
    let mut wm = WorldMap::new(&a, site);
    let reach: Vec<usize> = (0..wm.days_away.len())
        .filter(|&t| wm.days_away[t].is_some())
        .collect();
    let mut by_days = reach.clone();
    by_days.sort_by_key(|&t| wm.days_away[t]);
    for &t in &by_days[TOWNS..] {
        wm.days_away[t] = None;
    }
    wm.standing.iter_mut().for_each(|s| *s = 60);
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    world.submit(Command::SpawnPerson {
        at: Pos::new(CHUNK / 2, CHUNK / 2, SURFACE),
        person: a.people.adults_at(Home::Town(by_days[0] as u16))[0],
    });
    for material in [material::FOOD, material::DRINK] {
        for i in 0..4 {
            world.submit(Command::AddGoods {
                at: Pos::new(CHUNK / 2 + 2 + i, CHUNK / 2 + 3, SURFACE),
                material,
                amount: 8000,
            });
        }
    }
    world.submit(Command::PauseThreats { on: true });
    world.step();
    let days: Vec<_> = by_days[..TOWNS]
        .iter()
        .map(|&t| world.world_map().days_away[t])
        .collect();
    println!("seed {seed}: days away {days:?}");
    world
}

/// Every person who has set out for the colony or to find a home.
fn watch(world: &World, sent: &mut BTreeSet<u32>) {
    for p in world.parties() {
        if matches!(p.purpose, Purpose::Migrants | Purpose::Defectors(_)) {
            sent.extend(&p.members);
        }
    }
}

#[test]
fn a_year_with_thirteen_friendly_towns_asks_once_a_season_at_most() {
    for seed in [1, 2, 3] {
        let mut world = colony(seed);
        let mut sent = BTreeSet::new();
        let mut said_yes = BTreeSet::new();
        let (mut questions, mut families) = ([0u32; 4], 0);
        let start = world.tick() / SEASON_TICKS;
        for _ in 0..SEASON_TICKS * 4 - 2 {
            world.step();
            assert_eq!(world.check_invariants(), Ok(()));
            watch(&world, &mut sent);
            let asked: Vec<u32> = world
                .events()
                .iter()
                .filter_map(|e| match e {
                    Event::PetitionRaised { party, .. } => Some(*party),
                    _ => None,
                })
                .collect();
            if !asked.is_empty() {
                questions[(world.tick() / SEASON_TICKS - start) as usize] += 1;
                families += asked.len();
                // The first family of each question is left unanswered and
                // the rest are let in.
                for &party in &asked[1..] {
                    let p = world.petitions().iter().find(|p| p.party.id == party);
                    said_yes.extend(p.expect("asked").party.members.clone());
                    world.submit(Command::AnswerPetition {
                        party,
                        accept: true,
                    });
                }
            }
        }
        let asked: u32 = questions.iter().sum();
        println!("seed {seed}: {asked} questions, {families} families, by season {questions:?}");
        assert!(families > 4, "seed {seed}: enough families to tell");
        assert!(questions.iter().all(|&q| q <= 1), "seed {seed}");
        let citizens: BTreeSet<u32> = world
            .citizens()
            .iter()
            .filter_map(|(_, c)| c.person)
            .collect();
        let waiting: BTreeSet<u32> = world
            .parties()
            .iter()
            .chain(world.petitions().iter().map(|p| &p.party))
            .flat_map(|p| p.members.clone())
            .collect();
        for &m in &sent {
            let person = world.people().get(m);
            if citizens.contains(&m) || person.home == Home::Colony {
                assert!(said_yes.contains(&m), "seed {seed}: {m} joined unasked");
            } else if person.home == Home::Road {
                assert!(waiting.contains(&m) || !person.alive(), "seed {seed}: {m}");
            } else {
                assert!(matches!(person.home, Home::Town(_)), "seed {seed}: {m}");
            }
        }
        assert!(said_yes.iter().all(|m| sent.contains(m)));
    }
}
