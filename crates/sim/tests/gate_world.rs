//! M4 gate: positions, petitions, religion, arts and wealth.

use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, DAY_TICKS, Event, Furniture, Home, Map, PETITION_DAYS, Pos,
    Post, Purpose, Rng, SEASON_TICKS, TURN_AWAY_STANDING, UNMANAGED_ORDERS, WorkshopKind, World,
    WorldMap, blurred, material,
};

const SURFACE: i32 = 10;

fn atlas() -> Atlas {
    Atlas::generate(3, ATLAS_SIZES[0])
}

fn site(a: &Atlas) -> (u32, u32) {
    let town = &a.settlements[0];
    (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .filter(|&(x, y)| a.can_settle(x, y))
        .find(|&s| {
            let map = WorldMap::new(a, s);
            map.travel_days((town.x, town.y), s)
                .is_some_and(|d| (6..12).contains(&d))
        })
        .expect("a site")
}

fn colony(a: &Atlas, standing: i8, adults: usize) -> World {
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    let mut wm = WorldMap::new(a, site(a));
    wm.standing.iter_mut().for_each(|s| *s = standing);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    for (i, &person) in a
        .people
        .adults_at(Home::Town(1))
        .iter()
        .take(adults)
        .enumerate()
    {
        world.submit(Command::SpawnPerson {
            at: Pos::new(CHUNK / 2 + i as i32, CHUNK / 2, SURFACE),
            person,
        });
    }
    for m in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 2, CHUNK / 2 + 3, SURFACE),
            material: m,
            amount: 3000,
        });
    }
    world.step();
    world
}

fn flat(n: usize) -> World {
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    for i in 0..n {
        world.submit(Command::SpawnCitizen {
            at: Pos::new(3 + i as i32, 3, SURFACE),
        });
    }
    world.step();
    world
}

fn ids(world: &World) -> Vec<sim::CitizenId> {
    world.citizens().iter().map(|(id, _)| id).collect()
}

fn run(world: &mut World, ticks: u64) -> Vec<Event> {
    let mut all = Vec::new();
    for _ in 0..ticks {
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        all.extend_from_slice(world.events());
    }
    all
}

// positions

#[test]
fn appointing_sets_the_holder_and_moves_or_replaces() {
    let mut w = flat(3);
    let c = ids(&w);
    w.submit(Command::Appoint {
        post: Post::Manager,
        citizen: c[0],
    });
    w.step();
    assert_eq!(w.holder(Post::Manager), Some(c[0]));
    w.submit(Command::Appoint {
        post: Post::Broker,
        citizen: c[0],
    });
    w.step();
    assert_eq!(w.holder(Post::Manager), None);
    assert_eq!(w.holder(Post::Broker), Some(c[0]));
    w.submit(Command::Appoint {
        post: Post::Broker,
        citizen: c[1],
    });
    w.step();
    assert_eq!(w.holder(Post::Broker), Some(c[1]));
    assert_eq!(w.post_of(c[0]), None);
    w.submit(Command::Dismiss { post: Post::Broker });
    w.step();
    assert_eq!(w.holder(Post::Broker), None);
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn the_noble_post_is_never_appointed_by_hand() {
    let mut w = flat(2);
    let c = ids(&w);
    w.submit(Command::Appoint {
        post: Post::Noble,
        citizen: c[0],
    });
    w.step();
    assert_eq!(w.holder(Post::Noble), None);
    assert!(!Post::Noble.appointable());
    assert_eq!(Post::ALL.len(), 8);
    let mut codes: Vec<usize> = Post::ALL.iter().map(|p| p.code()).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 8);
}

#[test]
fn a_manager_lifts_the_order_cap() {
    let mut w = flat(2);
    assert_eq!(w.orders_cap(), UNMANAGED_ORDERS);
    assert_eq!(UNMANAGED_ORDERS, 5);
    let c = ids(&w);
    w.submit(Command::Appoint {
        post: Post::Manager,
        citizen: c[0],
    });
    w.step();
    assert!(w.orders_cap() > UNMANAGED_ORDERS);
    w.submit(Command::Dismiss {
        post: Post::Manager,
    });
    w.step();
    assert_eq!(w.orders_cap(), UNMANAGED_ORDERS);
}

#[test]
fn only_a_bookkeeper_counts_exactly() {
    assert_eq!(blurred(7), 7);
    assert_eq!(blurred(14), 10);
    assert_eq!(blurred(15), 20);
    assert_eq!(blurred(0), 0);
    let mut w = flat(1);
    assert_eq!(w.counted(14), 10);
    let c = ids(&w);
    w.submit(Command::Appoint {
        post: Post::Bookkeeper,
        citizen: c[0],
    });
    w.step();
    assert_eq!(w.counted(14), 14);
}

#[test]
fn posts_are_in_the_hash_and_the_save() {
    let mut w = flat(2);
    let c = ids(&w);
    let mut twin = flat(2);
    w.submit(Command::Appoint {
        post: Post::Manager,
        citizen: c[1],
    });
    w.step();
    twin.step();
    assert_ne!(w.state_hash(), twin.state_hash());
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.holder(Post::Manager), Some(c[1]));
    assert_eq!(loaded.state_hash(), w.state_hash());
}

#[test]
fn post_text_is_ascii() {
    for p in Post::ALL {
        assert!(!p.name().is_empty() && p.name().is_ascii());
        assert!(!p.unlocks().is_empty() && p.unlocks().is_ascii());
    }
}

// petitions

fn petition(a: &Atlas) -> (World, u32) {
    let mut world = colony(a, 60, 1);
    for _ in 0..SEASON_TICKS * 64 {
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        for e in world.events() {
            if let Event::PetitionRaised { party, .. } = *e {
                return (world, party);
            }
        }
    }
    panic!("no petition in sixty-four seasons");
}

fn faction_of(w: &World) -> usize {
    usize::from(w.world_map().settlements[usize::from(w.petitions()[0].party.from)].faction)
}

#[test]
fn migrants_at_the_edge_petition_and_nobody_is_spawned_yet() {
    let a = atlas();
    let (world, id) = petition(&a);
    let p = &world.petitions()[0];
    assert_eq!(p.party.id, id);
    assert_eq!(p.days_left, PETITION_DAYS);
    assert_eq!(world.citizens().len(), 1);
    for &m in &p.party.members {
        assert_eq!(world.people().get(m).home, Home::Road);
        assert!(!world.citizens().iter().any(|(_, c)| c.person == Some(m)));
    }
    assert_eq!(p.party.purpose, Purpose::Migrants);
}

#[test]
fn accepting_spawns_them_and_raises_standing() {
    let a = atlas();
    let (mut w, id) = petition(&a);
    let n = w.petitions()[0].party.members.len();
    let faction = faction_of(&w);
    let before = w.world_map().standing[faction];
    w.submit(Command::AnswerPetition {
        party: id,
        accept: true,
    });
    let ev = run(&mut w, 2);
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::MigrantsArrived { count, .. } if usize::from(*count) == n))
    );
    assert!(w.petitions().iter().all(|p| p.party.id != id));
    assert_eq!(w.citizens().len(), 1 + n);
    assert!(w.world_map().standing[faction] > before);
}

#[test]
fn turning_them_away_costs_standing_and_sends_them_home() {
    let a = atlas();
    let (mut w, id) = petition(&a);
    let members = w.petitions()[0].party.members.clone();
    let faction = faction_of(&w);
    let before = w.world_map().standing[faction];
    w.submit(Command::AnswerPetition {
        party: id,
        accept: false,
    });
    let ev = run(&mut w, 2);
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::MigrantsTurnedAway { .. }))
    );
    assert_eq!(w.world_map().standing[faction], before - TURN_AWAY_STANDING);
    assert_eq!(w.citizens().len(), 1);
    assert!(
        w.parties()
            .iter()
            .any(|p| p.id == id && p.homeward && p.members == members)
    );
}

#[test]
fn standing_never_falls_below_the_floor_when_turned_away() {
    let a = atlas();
    let (mut w, id) = petition(&a);
    let faction = faction_of(&w);
    let mut wm = w.world_map().clone();
    wm.standing[faction] = -100;
    w.set_world_map(wm);
    w.submit(Command::AnswerPetition {
        party: id,
        accept: false,
    });
    run(&mut w, 2);
    assert_eq!(w.world_map().standing[faction], -100);
}

#[test]
fn an_unanswered_petition_lapses_after_its_days_with_no_loss() {
    let a = atlas();
    let (mut w, _) = petition(&a);
    let members = w.petitions()[0].party.members.clone();
    let faction = faction_of(&w);
    // Asked on the last day of a season: let the season turn, and standing
    // ease toward neutral, before taking the measure.
    run(&mut w, DAY_TICKS);
    let before = w.world_map().standing[faction];
    let mut lapsed = false;
    for _ in 0..u64::from(PETITION_DAYS + 1) * DAY_TICKS {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
        if w.events()
            .iter()
            .any(|e| matches!(e, Event::PetitionLapsed { .. }))
        {
            lapsed = true;
            break;
        }
    }
    assert!(lapsed);
    assert!(
        w.petitions().iter().all(|p| p.party.members != members),
        "the unanswered petition is gone"
    );
    assert_eq!(w.world_map().standing[faction], before);
    assert_eq!(w.citizens().len(), 1);
    for m in members {
        assert_ne!(w.people().get(m).home, Home::Colony);
    }
}

#[test]
fn answering_an_unknown_party_changes_nothing() {
    let a = atlas();
    let (mut w, id) = petition(&a);
    let waiting = w.petitions().len();
    w.submit(Command::AnswerPetition {
        party: id + 1000,
        accept: true,
    });
    run(&mut w, 2);
    assert_eq!(w.petitions().len(), waiting);
    assert_eq!(w.citizens().len(), 1);
}

#[test]
fn a_petition_and_its_countdown_are_in_the_hash_and_the_save() {
    let a = atlas();
    let (mut w, _) = petition(&a);
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), w.state_hash());
    assert_eq!(loaded.petitions(), w.petitions());
    let h = w.state_hash();
    let mut twin = World::load_bytes(&loaded.save_bytes()).unwrap();
    run(&mut w, DAY_TICKS);
    run(&mut twin, DAY_TICKS);
    assert_ne!(w.state_hash(), h);
    assert!(w.petitions()[0].days_left < PETITION_DAYS);
    assert_eq!(twin.state_hash(), w.state_hash());
}

// wealth

#[test]
fn wealth_sources_sum_to_wealth_sorted_and_without_zeros() {
    let mut w = flat(3);
    w.submit(Command::AddGoods {
        at: Pos::new(8, 8, SURFACE),
        material: material::WOOD,
        amount: 40,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(9, 8, SURFACE),
        material: material::FOOD,
        amount: 30,
    });
    w.step();
    let sources = w.wealth_sources();
    assert!(!sources.is_empty());
    assert_eq!(sources.iter().map(|s| s.1).sum::<u64>(), w.wealth());
    assert!(sources.iter().all(|s| s.1 > 0));
    assert!(sources.windows(2).all(|p| p[0].1 >= p[1].1));
}

// religion and arts

#[test]
fn every_furniture_code_is_unique() {
    let mut all = vec![
        Furniture::Bed,
        Furniture::Chair,
        Furniture::Table,
        Furniture::Well,
        Furniture::CompostBin,
        Furniture::OfferingPlace,
        Furniture::Annex,
        Furniture::Depot,
        Furniture::Bookcase,
        Furniture::WeaponRack,
        Furniture::ArmorStand,
        Furniture::ArcheryTarget,
        Furniture::Ballista,
        Furniture::Catapult,
        Furniture::Axle,
        Furniture::Gear,
        Furniture::WaterWheel,
        Furniture::Windmill,
        Furniture::Treadmill,
        Furniture::Motor,
        Furniture::Pump,
        Furniture::ScrewPump,
        Furniture::Cistern,
        Furniture::Bellows,
        Furniture::Coffin,
        Furniture::Statue,
        Furniture::Chest,
        Furniture::Wardrobe,
    ];
    for kind in [
        WorkshopKind::Stonecutter,
        WorkshopKind::Smelter,
        WorkshopKind::Carpenter,
        WorkshopKind::Forge,
        WorkshopKind::Butcher,
        WorkshopKind::Smokehouse,
        WorkshopKind::Kitchen,
        WorkshopKind::Brewery,
        WorkshopKind::Mechanic,
        WorkshopKind::Loom,
        WorkshopKind::Tannery,
        WorkshopKind::Scriptorium,
        WorkshopKind::Quern,
        WorkshopKind::Millstone,
        WorkshopKind::Saw,
        WorkshopKind::TripHammer,
        WorkshopKind::Jeweler,
        WorkshopKind::MagmaForge,
        WorkshopKind::MagmaSmelter,
    ] {
        all.push(Furniture::Workshop(kind));
    }
    let mut codes: Vec<u64> = all.iter().map(|f| f.code()).collect();
    let n = codes.len();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), n);
    assert_eq!(Furniture::OfferingPlace.code(), 106);
    assert_eq!(Furniture::Depot.code(), 105);
}

#[test]
fn the_pantheon_is_deterministic_and_each_folk_has_gods() {
    let a = Atlas::generate(5, ATLAS_SIZES[0]);
    let b = Atlas::generate(5, ATLAS_SIZES[0]);
    assert_eq!(a.people.pantheon, b.people.pantheon);
    assert!(!a.people.pantheon.is_empty());
    for g in &a.people.pantheon {
        assert!(g.title().is_ascii() && !g.title().trim().is_empty());
    }
    for folk in sim::Folk::ALL {
        let gods = a.people.gods_of(folk);
        assert!((2..=4).contains(&gods.len()), "{folk:?} has {}", gods.len());
    }
    let c = Atlas::generate(6, ATLAS_SIZES[0]);
    assert_ne!(a.people.pantheon, c.people.pantheon);
}

#[test]
fn arts_are_deterministic_and_each_folk_has_three() {
    let a = Atlas::generate(5, ATLAS_SIZES[0]);
    let b = Atlas::generate(5, ATLAS_SIZES[0]);
    assert_eq!(a.people.arts, b.people.arts);
    for folk in sim::Folk::ALL {
        assert_eq!(a.people.arts_of(folk).len(), 3, "{folk:?}");
    }
    for art in &a.people.arts {
        assert!(art.title().is_ascii());
    }
}

#[test]
fn a_save_keeps_the_pantheon_and_arts() {
    let a = atlas();
    let w = colony(&a, 20, 2);
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), w.state_hash());
    assert_eq!(loaded.people().pantheon, a.people.pantheon);
    assert_eq!(loaded.people().arts, a.people.arts);
    let back = Atlas::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(back.people.pantheon, a.people.pantheon);
    assert_eq!(back.people.arts, a.people.arts);
}
