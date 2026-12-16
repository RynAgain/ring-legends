use sim::{
    ATLAS_SIZES, Atlas, CHUNK, Command, Event, Home, MIGRANT_GOODWILL, MIGRANT_MAX,
    MIGRANT_STANDING, Map, Party, Pos, Purpose, Rng, SEASON_TICKS, Shape, Tile, World, WorldMap,
    material,
};

const SURFACE: i32 = 10;

fn atlas() -> Atlas {
    Atlas::generate(3, ATLAS_SIZES[0])
}

/// A land site several days from the nearest town.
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

fn colony(map: Map, a: &Atlas, standing: i8) -> World {
    let mut world = World::new(map);
    world.set_migration(false);
    let mut wm = WorldMap::new(a, site(a));
    wm.standing.iter_mut().for_each(|s| *s = standing);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    let person = a.people.adults_at(Home::Town(1))[0];
    world.submit(Command::SpawnPerson {
        at: Pos::new(CHUNK / 2, CHUNK / 2, SURFACE),
        person,
    });
    supply(&mut world, Pos::new(CHUNK / 2 + 2, CHUNK / 2, SURFACE));
    world.step();
    world
}

/// Enough to eat and drink that the colony outlives the wait for a party.
fn supply(world: &mut World, at: Pos) {
    for material in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at,
            material,
            amount: 2000,
        });
    }
}

fn open_map() -> Map {
    Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1))
}

#[test]
fn a_route_steps_between_neighbours_and_costs_the_travel_days() {
    let a = atlas();
    let s = site(&a);
    let map = WorldMap::new(&a, s);
    for town in &a.settlements {
        let from = (town.x, town.y);
        let Some(route) = map.route(from, s) else {
            assert_eq!(map.travel_days(from, s), None);
            continue;
        };
        assert_eq!(route[0], from);
        assert_eq!(*route.last().unwrap(), s);
        for w in route.windows(2) {
            assert_eq!(w[0].0.abs_diff(w[1].0).max(w[0].1.abs_diff(w[1].1)), 1);
            assert!(map.crossing(w[1].0, w[1].1) > 0);
        }
        let cost: u32 = route[1..]
            .iter()
            .map(|&(x, y)| u32::from(map.crossing(x, y)))
            .sum();
        assert_eq!(map.travel_days(from, s), Some(cost));
    }
    assert_eq!(map.route(s, s), Some(vec![s]));
}

#[test]
fn a_party_is_a_day_nearer_every_day_and_arrives_on_time() {
    let a = atlas();
    let s = site(&a);
    let map = WorldMap::new(&a, s);
    let town = &a.settlements[0];
    let days = map.travel_days((town.x, town.y), s).unwrap();
    let route = map.route((town.x, town.y), s).unwrap();
    let mut party = Party::new(0, Purpose::Migrants, vec![1], 0, route, &map);
    for left in (1..=days).rev() {
        assert!(!party.arrived());
        assert!(party.moving(&map));
        assert_eq!(party.days_to_go(&map), left);
        party.walk(&map);
    }
    assert!(party.arrived());
    assert_eq!(party.days_to_go(&map), 0);
    party.turn_back(&map);
    assert!(party.homeward);
    assert_eq!(
        party.days_to_go(&map),
        days - map.crossing(s.0, s.1) as u32 + {
            let (x, y) = (town.x, town.y);
            u32::from(map.crossing(x, y))
        }
    );
    assert_eq!(party.route[0], s);
}

/// Runs until the first party sets out and returns its id, members and
/// the tick it left.
fn first_party(world: &mut World) -> (u32, Vec<u32>, sim::SettlementId) {
    for _ in 0..SEASON_TICKS * 16 {
        world.step();
        for e in world.events() {
            if let Event::PartySetOut {
                party,
                purpose: Purpose::Migrants,
                from,
                count,
            } = *e
            {
                let p = world.parties().iter().find(|p| p.id == party).unwrap();
                assert_eq!(p.members.len(), usize::from(count));
                return (party, p.members.clone(), from);
            }
        }
    }
    panic!("no migrants in four years");
}

#[test]
fn friendly_towns_send_families_who_walk_in_from_their_side() {
    let a = atlas();
    let mut world = colony(open_map(), &a, 60);
    let (id, members, from) = first_party(&mut world);
    assert!(!members.is_empty() && members.len() <= MIGRANT_MAX);
    for &m in &members {
        assert_eq!(world.people().get(m).home, Home::Road);
    }
    let first = members[0];
    let partner = world.people().get(first).partner;
    if let Some(p) = partner
        && world.people().get(p).alive()
        && members.len() < MIGRANT_MAX
    {
        assert!(members.contains(&p), "partners travel together");
    }
    let map = world.world_map().clone();
    let party = world.parties().iter().find(|p| p.id == id).unwrap().clone();
    let days = party.days_to_go(&map);
    let town = &map.settlements[usize::from(from)];
    assert_eq!(days, map.travel_days((town.x, town.y), map.site).unwrap());
    let faction = usize::from(town.faction);
    let mut arrived = None;
    let mut before = 0;
    for _ in 0..(u64::from(days) + 1) * sim::DAY_TICKS {
        before = world.world_map().standing[faction];
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        if let Some(Event::MigrantsArrived { at, count, from: f }) = world
            .events()
            .iter()
            .find(|e| matches!(e, Event::MigrantsArrived { .. }))
        {
            assert_eq!(*f, from);
            assert_eq!(usize::from(*count), members.len());
            arrived = Some((*at, world.tick()));
            break;
        }
    }
    let (at, tick) = arrived.expect("they arrive");
    assert!(world.parties().iter().all(|p| p.id != id));
    assert!(tick.div_ceil(sim::DAY_TICKS) >= u64::from(days));
    for &m in &members {
        assert_eq!(world.people().get(m).home, Home::Colony);
        assert!(world.citizens().iter().any(|(_, c)| c.person == Some(m)));
    }
    assert!(world.world_map().standing[faction] >= before + MIGRANT_GOODWILL - 1);
    let (sx, sy, _) = world.map().size();
    let last = party.last_step();
    let want_x = match last.0.cmp(&map.site.0) {
        std::cmp::Ordering::Less => Some(0),
        std::cmp::Ordering::Greater => Some(sx - 1),
        std::cmp::Ordering::Equal => None,
    };
    let want_y = match last.1.cmp(&map.site.1) {
        std::cmp::Ordering::Less => Some(0),
        std::cmp::Ordering::Greater => Some(sy - 1),
        std::cmp::Ordering::Equal => None,
    };
    assert!(
        want_x == Some(at.x) || want_y == Some(at.y),
        "came from {last:?} to {:?}, entered at {at:?}",
        map.site
    );
}

#[test]
fn towns_send_no_faction_migrants_while_the_colony_is_not_friends_with_them() {
    let a = atlas();
    let mut world = colony(open_map(), &a, MIGRANT_STANDING - 1);
    for _ in 0..SEASON_TICKS * 8 {
        world.step();
        assert!(
            world
                .parties()
                .iter()
                .all(|p| p.purpose != Purpose::Migrants)
        );
    }
}

#[test]
fn a_party_with_no_edge_to_walk_onto_goes_home() {
    let a = atlas();
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let top = CHUNK - 1;
    for x in 1..CHUNK - 1 {
        for y in 1..CHUNK - 1 {
            map.set(
                Pos::new(x, y, top),
                Tile::new(material::STONE, Shape::Floor),
            );
        }
    }
    let mut world = World::new(map);
    world.set_migration(false);
    let mut wm = WorldMap::new(&a, site(&a));
    wm.standing.iter_mut().for_each(|s| *s = 100);
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    world.submit(Command::SpawnPerson {
        at: Pos::new(CHUNK / 2, CHUNK / 2, top),
        person: a.people.adults_at(Home::Town(1))[0],
    });
    supply(&mut world, Pos::new(CHUNK / 2 + 2, CHUNK / 2, top));
    world.step();
    assert_eq!(world.citizens().len(), 1);
    let (id, members, from) = first_party(&mut world);
    let mut turned = false;
    let mut home = false;
    for _ in 0..SEASON_TICKS * 4 {
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        for e in world.events() {
            match *e {
                Event::PartyTurnedBack { party } if party == id => turned = true,
                Event::PartyHome { party, from: f } if party == id => {
                    assert!(turned);
                    assert_eq!(f, from);
                    home = true;
                }
                Event::MigrantsArrived { .. } => panic!("nowhere to arrive"),
                _ => {}
            }
        }
        if home {
            break;
        }
    }
    assert!(home, "they walk back");
    for &m in &members {
        assert_eq!(world.people().get(m).home, Home::Town(from));
    }
}

#[test]
fn parties_survive_a_save() {
    let a = atlas();
    let mut world = colony(open_map(), &a, 60);
    first_party(&mut world);
    let bytes = world.save_bytes();
    let mut back = World::load_bytes(&bytes).unwrap();
    assert_eq!(back.parties(), world.parties());
    assert_eq!(back.state_hash(), world.state_hash());
    for _ in 0..sim::DAY_TICKS * 3 {
        world.step();
        back.step();
    }
    assert_eq!(back.state_hash(), world.state_hash());
}

#[test]
fn defectors_keep_their_ancestry_and_join_the_colony_or_another_faction() {
    use sim::{Allegiance, Folk, Shelter};

    let a = atlas();
    let mut world = World::new(open_map());
    world.set_migration(false);
    world.set_world_map(WorldMap::new(&a, site(&a)));
    world.set_people(a.people.clone());
    let founder = a
        .people
        .adults_at(Home::Town(0))
        .into_iter()
        .find(|&id| a.people.get(id).folk == Folk::Men)
        .unwrap();
    let camp = Pos::new(CHUNK / 2, CHUNK / 2, SURFACE);
    world.submit(Command::SpawnPerson {
        at: camp,
        person: founder,
    });
    supply(&mut world, camp);
    let mut travelers = std::collections::BTreeMap::new();
    let mut mixed_colony = false;
    let mut another_faction = false;
    let mut saved_on_road = false;

    for _ in 0..SEASON_TICKS * 24 {
        world.step();
        for event in world.events().to_vec() {
            match event {
                Event::PartySetOut {
                    party,
                    purpose: Purpose::Defectors(Shelter::Wandering),
                    from,
                    ..
                } => {
                    let party = world.parties().iter().find(|p| p.id == party).unwrap();
                    for &member in &party.members {
                        let person = world.people().get(member);
                        assert_eq!(person.home, Home::Road);
                        assert_eq!(person.allegiance, Allegiance::Independent);
                        travelers.insert(member, (from, person.folk, person.mother, person.father));
                    }
                    if !saved_on_road {
                        let snapshot = World::load_bytes(&world.save_bytes()).unwrap();
                        assert_eq!(world.state_hash(), snapshot.state_hash());
                        assert_eq!(world.parties(), snapshot.parties());
                        world = snapshot;
                        saved_on_road = true;
                    }
                }
                Event::DefectorsArrived { from, count, .. } => {
                    assert!(count > 0);
                    for (_, citizen) in world.citizens().iter() {
                        let Some(person) = citizen.person else {
                            continue;
                        };
                        let Some(&(source, folk, mother, father)) = travelers.get(&person) else {
                            continue;
                        };
                        if source != from {
                            continue;
                        }
                        let p = world.people().get(person);
                        assert_eq!(p.allegiance, Allegiance::Colony);
                        assert_eq!((p.folk, p.mother, p.father), (folk, mother, father));
                        mixed_colony |= folk != Folk::Men;
                    }
                }
                Event::DefectorsSettled { from, town, count } => {
                    let faction = a.settlements[usize::from(town)].faction;
                    assert_ne!(a.settlements[usize::from(from)].faction, faction);
                    let arrived = travelers.iter().filter(|(id, (source, ..))| {
                        *source == from && world.people().get(**id).home == Home::Town(town)
                    });
                    assert!(arrived.count() >= usize::from(count));
                    for (&id, &(source, folk, mother, father)) in &travelers {
                        let p = world.people().get(id);
                        if source == from && p.home == Home::Town(town) {
                            assert_eq!(p.allegiance, Allegiance::Faction(faction));
                            assert_eq!((p.folk, p.mother, p.father), (folk, mother, father));
                            another_faction = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if mixed_colony && another_faction {
            assert!(saved_on_road);
            return;
        }
    }
    panic!("outcomes: mixed colony {mixed_colony}, another faction {another_faction}");
}
