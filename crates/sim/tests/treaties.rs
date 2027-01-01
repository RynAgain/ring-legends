use sim::{
    ATLAS_SIZES, Atlas, CARAVAN_GOODWILL, CARAVAN_LOAD, CHUNK, Command, DAY_TICKS, ENVOY_GOODWILL,
    Event, Home, Map, Pos, Purpose, Rng, SEASON_TICKS, SettlementId, Shape, Tile, Treaty,
    TreatyKind, World, WorldMap, YEAR_TICKS, material,
};

const SURFACE: i32 = 10;

fn atlas(seed: u64) -> Atlas {
    Atlas::generate(seed, ATLAS_SIZES[0])
}

/// A land site several days from the first town.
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

/// A colony of two adults, with stores to outlast long walks.
fn colony(a: &Atlas, standing: i8, treaties: Vec<Treaty>) -> World {
    colony_on(
        a,
        standing,
        treaties,
        Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)),
    )
}

fn colony_on(a: &Atlas, standing: i8, treaties: Vec<Treaty>, map: Map) -> World {
    let mut world = World::new(map);
    world.set_migration(false);
    let mut wm = WorldMap::new(a, site(a));
    wm.standing.iter_mut().for_each(|s| *s = standing);
    wm.treaties = treaties;
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    let at = Pos::new(CHUNK / 2, CHUNK / 2, SURFACE);
    let adults = a.people.adults_at(Home::Town(1));
    for (i, &person) in adults.iter().take(2).enumerate() {
        world.submit(Command::SpawnPerson {
            at: Pos::new(at.x + i as i32, at.y, at.z),
            person,
        });
    }
    for m in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(at.x + 3, at.y, at.z),
            material: m,
            amount: 4000,
        });
    }
    world.step();
    assert_eq!(world.citizens().len(), 2);
    world
}

fn stock(world: &World, material: sim::MaterialId) -> u32 {
    world
        .piles()
        .values()
        .filter(|p| p.material == material)
        .map(|p| u32::from(p.amount))
        .sum()
}

/// A town the colony can walk to.
fn town(world: &World) -> SettlementId {
    let map = world.world_map();
    (0..map.settlements.len() as SettlementId)
        .find(|&t| {
            map.days_away[usize::from(t)].is_some()
                && !map.factions[usize::from(map.settlements[usize::from(t)].faction)].is_warren()
        })
        .unwrap()
}

#[test]
fn no_envoy_goes_to_a_warren() {
    let a = (0..40)
        .map(|seed| Atlas::generate(seed, ATLAS_SIZES[1]))
        .find(|a| a.factions.iter().any(|f| f.is_warren()))
        .expect("a world with warrens");
    let world = colony(&a, 60, vec![]);
    let map = world.world_map();
    let warren = (0..map.settlements.len() as SettlementId)
        .find(|&t| map.factions[usize::from(map.settlements[usize::from(t)].faction)].is_warren())
        .unwrap();
    let (cid, _) = world.citizens().iter().next().unwrap();
    assert_eq!(
        world.envoy_blocked(cid, warren),
        Some("Goblins do not treat")
    );
    assert_eq!(world.envoy_blocked(cid, town(&world)), None);
}

fn send(world: &mut World, town: SettlementId, treaty: TreatyKind) -> u32 {
    let (citizen, _) = world.citizens().iter().next().unwrap();
    assert_eq!(world.envoy_blocked(citizen, town), None);
    world.submit(Command::SendEnvoy {
        citizen,
        town,
        treaty,
    });
    for _ in 0..2000 {
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        let out = world.events().iter().find_map(|e| match *e {
            Event::PartySetOut {
                party,
                purpose: Purpose::Envoy,
                ..
            } => Some(party),
            _ => None,
        });
        if let Some(party) = out {
            return party;
        }
    }
    panic!("the envoy never set out");
}

/// Steps until the envoy is back; returns the tick and the answer.
fn answer(world: &mut World) -> (u64, bool) {
    for _ in 0..SEASON_TICKS * 8 {
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        for e in world.events() {
            if let Event::EnvoyReturned { agreed, .. } = *e {
                return (world.tick(), agreed);
            }
        }
    }
    panic!("the envoy never came back");
}

#[test]
fn an_envoy_walks_there_and_back_and_the_answer_is_known_on_return() {
    let a = atlas(1);
    let mut world = colony(&a, 60, vec![]);
    let t = town(&world);
    let faction = usize::from(world.world_map().settlements[usize::from(t)].faction);
    let before = world.world_map().standing[faction];
    let id = send(&mut world, t, TreatyKind::Trade);
    let sent = world.tick();
    assert_eq!(world.citizens().len(), 1, "the envoy left the map");
    let party = world.parties().iter().find(|p| p.id == id).unwrap().clone();
    assert_eq!(party.purpose, Purpose::Envoy);
    let person = party.members[0];
    assert_eq!(world.people().get(person).home, Home::Road);
    let map = world.world_map().clone();
    let town_at = (
        map.settlements[usize::from(t)].x,
        map.settlements[usize::from(t)].y,
    );
    let out = map.travel_days(map.site, town_at).unwrap();
    let back = map.travel_days(town_at, map.site).unwrap();
    assert_eq!(party.days_to_go(&map), out);
    let mut prev = before;
    let mut turned = false;
    while !turned {
        world.step();
        assert!(
            world.tick() < sent + (u64::from(out) + 2) * DAY_TICKS,
            "the envoy never turned home"
        );
        let standing = world.world_map().standing[faction];
        turned = world.parties().iter().any(|p| p.id == id && p.homeward);
        if turned {
            assert!(standing >= prev + ENVOY_GOODWILL, "{standing} after {prev}");
        }
        prev = standing;
    }
    let (tick, agreed) = answer(&mut world);
    assert!(agreed);
    let first_day = (sent / DAY_TICKS + 1) * DAY_TICKS;
    assert_eq!(tick, first_day + u64::from(out + back - 1) * DAY_TICKS);
    assert!(world.citizens().len() >= 2);
    assert!(
        world
            .citizens()
            .iter()
            .any(|(_, c)| c.person == Some(person))
    );
    assert_eq!(world.people().get(person).home, Home::Colony);
    assert!(world.parties().iter().all(|p| p.purpose != Purpose::Envoy));
    assert!(world.world_map().standing[faction] >= before + ENVOY_GOODWILL - 1);
    let treaty = world.world_map().treaties[0];
    assert_eq!(treaty.faction, map.settlements[usize::from(t)].faction);
    assert_eq!(treaty.kind, TreatyKind::Trade);
    assert_eq!(treaty.ends, tick + 2 * YEAR_TICKS);
}

#[test]
fn nobody_knows_the_answer_while_the_envoy_is_still_away() {
    let a = atlas(3);
    let mut world = colony(&a, 60, vec![]);
    let t = town(&world);
    send(&mut world, t, TreatyKind::Migration);
    let map = world.world_map().clone();
    let town_at = (
        map.settlements[usize::from(t)].x,
        map.settlements[usize::from(t)].y,
    );
    let out = map.travel_days(map.site, town_at).unwrap();
    for _ in 0..u64::from(out) * DAY_TICKS + DAY_TICKS {
        world.step();
        assert!(world.world_map().treaties.is_empty());
        assert!(
            world
                .events()
                .iter()
                .all(|e| !matches!(e, Event::EnvoyReturned { .. }))
        );
    }
    assert_eq!(world.parties().len(), 1);
    assert!(world.parties()[0].homeward);
}

#[test]
fn the_answer_follows_standing() {
    let a = atlas(3);
    for (standing, kind, want) in [
        (100, TreatyKind::Alliance, true),
        (60, TreatyKind::Trade, true),
        (11 + 20, TreatyKind::Migration, true),
        (50, TreatyKind::Alliance, false),
        (0, TreatyKind::Trade, false),
        (-60, TreatyKind::Migration, false),
    ] {
        let mut world = colony(&a, standing, vec![]);
        let t = town(&world);
        send(&mut world, t, kind);
        let (_, agreed) = answer(&mut world);
        assert_eq!(agreed, want, "{kind:?} at {standing}");
        assert_eq!(world.world_map().treaties.len(), usize::from(want));
    }
}

#[test]
fn odds_rise_with_standing_and_are_nil_below_the_need() {
    for kind in TreatyKind::ALL {
        assert_eq!(kind.odds(kind.need() - 1), 0.0);
        assert!(kind.odds(kind.need()) > 0.0);
        assert!(kind.odds(kind.need() + 5) > kind.odds(kind.need()));
        assert_eq!(kind.odds(100), 1.0);
    }
    assert_eq!(TreatyKind::Trade.need(), 11);
    assert_eq!(TreatyKind::Alliance.need(), 51);
    assert_eq!(TreatyKind::Alliance.lasts(), 5 * YEAR_TICKS);
}

#[test]
fn an_envoy_cannot_be_sent_by_a_child_or_across_water_or_alone() {
    let a = atlas(3);
    let mut world = colony(&a, 60, vec![]);
    let (cid, _) = world.citizens().iter().next().unwrap();
    assert_eq!(world.envoy_blocked(cid, 9999), Some("Across water"));
    let t = town(&world);
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: 9999,
        treaty: TreatyKind::Trade,
    });
    world.step();
    assert_eq!(world.citizens().len(), 2);
    send(&mut world, t, TreatyKind::Trade);
    let (last, _) = world.citizens().iter().next().unwrap();
    assert_eq!(
        world.envoy_blocked(last, t),
        Some("Needs another citizen to stay")
    );
}

#[test]
fn a_treaty_expires_on_its_day_with_an_event() {
    let a = atlas(3);
    let ends = 5 * DAY_TICKS;
    let treaty = Treaty {
        faction: 0,
        kind: TreatyKind::Alliance,
        ends,
    };
    let mut world = colony(&a, 60, vec![treaty]);
    while world.tick() < ends {
        assert_eq!(world.world_map().treaties, vec![treaty]);
        world.step();
        let ended = world
            .events()
            .iter()
            .any(|e| matches!(e, Event::TreatyEnded { .. }));
        assert_eq!(ended, world.tick() == ends);
    }
    assert!(world.world_map().treaties.is_empty());
}

#[test]
fn an_alliance_stops_standing_drifting() {
    let a = atlas(3);
    let mut map = WorldMap::new(&a, site(&a));
    map.standing[0] = 60;
    map.standing[1] = 60;
    map.sign(0, TreatyKind::Alliance, 1);
    map.drift();
    assert_eq!(map.standing[0], 60);
    assert_eq!(map.standing[1], 59);
    map.sign(0, TreatyKind::Alliance, 2);
    assert_eq!(map.treaties.len(), 1, "a new treaty replaces the old");
}

/// Families sent off by towns over eight seasons in a handful of worlds.
fn families(treaty: bool) -> usize {
    (1..=6)
        .map(|seed| {
            let a = atlas(seed);
            let faction_count = a.factions.len() as u16;
            let treaties = (0..faction_count)
                .filter(|_| treaty)
                .map(|faction| Treaty {
                    faction,
                    kind: TreatyKind::Migration,
                    ends: u64::MAX,
                })
                .collect();
            let mut world = colony(&a, 60, treaties);
            let mut sent = 0;
            for _ in 0..SEASON_TICKS * 8 {
                world.step();
                sent += world
                    .events()
                    .iter()
                    .filter(|e| {
                        matches!(
                            e,
                            Event::PartySetOut {
                                purpose: Purpose::Migrants,
                                ..
                            }
                        )
                    })
                    .count();
            }
            sent
        })
        .sum()
}

#[test]
fn a_migration_treaty_doubles_the_migrants() {
    let (without, with) = (families(false), families(true));
    assert!(without >= 5, "{without} families without a treaty");
    assert!(
        with * 10 >= without * 16 && with * 10 <= without * 26,
        "{with} with, {without} without"
    );
}

#[test]
fn a_trade_treaty_brings_a_caravan_each_season_that_leaves_goods_and_goes_home() {
    let a = atlas(3);
    let treaty = Treaty {
        faction: a.settlements[0].faction,
        kind: TreatyKind::Trade,
        ends: u64::MAX,
    };
    let mut world = colony(&a, 20, vec![treaty]);
    let broker = world.citizens().iter().next().expect("a citizen").0;
    world.submit(Command::Appoint {
        post: sim::Post::Broker,
        citizen: broker,
    });
    let faction = usize::from(treaty.faction);
    let wood = stock(&world, material::WOOD);
    let mut set_out = None;
    let mut arrived = false;
    let mut home = false;
    for _ in 0..SEASON_TICKS * 3 {
        let prev = world.world_map().standing[faction];
        world.step();
        assert_eq!(world.check_invariants(), Ok(()));
        // An elected broker leaves the post, so another is appointed.
        let elected = (world.events().iter()).find_map(|e| match *e {
            Event::LeaderElected { citizen, .. } => Some(citizen),
            _ => None,
        });
        if elected == Some(broker) {
            let other = (world.citizens().iter().map(|c| c.0))
                .find(|&c| c != broker)
                .expect("a second citizen");
            world.submit(Command::Appoint {
                post: sim::Post::Broker,
                citizen: other,
            });
        }
        for e in world.events() {
            match *e {
                Event::PartySetOut {
                    party,
                    purpose: Purpose::Caravan,
                    from,
                    count,
                } => {
                    assert_eq!(count, 1);
                    assert!(set_out.is_none());
                    set_out = Some((party, from));
                }
                Event::CaravanArrived { .. } => {
                    assert!(set_out.is_some() && !arrived);
                    arrived = true;
                    let migrants = world
                        .events()
                        .iter()
                        .filter(|e| {
                            matches!(e, Event::MigrantsArrived { from, .. }
                                if world.world_map().settlements[usize::from(*from)].faction == faction as u16)
                        })
                        .count() as i8;
                    assert!(
                        world.world_map().standing[faction] - migrants * sim::MIGRANT_GOODWILL
                            >= prev + CARAVAN_GOODWILL,
                        "{} after {prev}",
                        world.world_map().standing[faction]
                    );
                }
                Event::PartyHome { party, from } => {
                    assert_eq!(Some((party, from)), set_out);
                    assert!(arrived);
                    home = true;
                }
                _ => {}
            }
        }
        if home {
            break;
        }
    }
    assert!(home, "the caravan went home");
    assert_eq!(
        stock(&world, material::WOOD) - wood,
        u32::from(CARAVAN_LOAD[2].1)
    );
    let (_, from) = set_out.unwrap();
    assert_eq!(
        world.world_map().settlements[usize::from(from)].faction,
        treaty.faction
    );
    let walking: Vec<u32> = (world.parties().iter())
        .chain(world.petitions().iter().map(|p| &p.party))
        .flat_map(|p| p.members.clone())
        .collect();
    for id in 0..world.people().len() as u32 {
        if world.people().get(id).home == Home::Road {
            assert!(walking.contains(&id), "person {id} is lost on the road");
        }
    }
}

#[test]
fn a_journey_in_progress_survives_a_save() {
    let a = atlas(3);
    let mut world = colony(&a, 60, vec![]);
    let t = town(&world);
    send(&mut world, t, TreatyKind::Trade);
    for _ in 0..DAY_TICKS * 3 {
        world.step();
    }
    let mut back = World::load_bytes(&world.save_bytes()).unwrap();
    assert_eq!(back.parties(), world.parties());
    assert_eq!(back.state_hash(), world.state_hash());
    let (t1, a1) = answer(&mut world);
    let (t2, a2) = answer(&mut back);
    assert_eq!((t1, a1), (t2, a2));
    assert_eq!(back.world_map().treaties, world.world_map().treaties);
    assert_eq!(back.state_hash(), world.state_hash());
}

/// A colony with the citizen who will go placed far from the edge.
fn envoy_world() -> (World, sim::CitizenId, SettlementId) {
    let a = atlas(3);
    let world = colony(&a, 60, vec![]);
    let t = town(&world);
    let (cid, _) = world.citizens().iter().next().unwrap();
    (world, cid, t)
}

#[test]
fn an_envoy_walks_to_the_edge_first_and_stays_a_citizen_on_the_way() {
    let (mut world, cid, t) = envoy_world();
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: t,
        treaty: TreatyKind::Trade,
    });
    world.step();
    let c = world.citizens().get(cid).unwrap();
    let order = c.envoy.expect("the order is given");
    assert_eq!(order.town, t);
    assert!(world.parties().is_empty(), "not a party yet");
    assert_ne!(c.pos, order.at, "not at the edge yet");
    let start = world.tick();
    let mut set_out = None;
    let mut hunger = 0;
    let mut last = c.pos;
    for _ in 0..2000 {
        let before = world.citizens().get(cid).map(|c| c.needs);
        world.step();
        if let (Some(b), Some(c)) = (before, world.citizens().get(cid)) {
            hunger = hunger.max(c.needs.get(sim::Need::Hunger));
            assert!(
                c.needs.get(sim::Need::Hunger) >= b.get(sim::Need::Hunger) || c.errand.is_some()
            );
        }
        if !world.parties().is_empty() {
            set_out = Some(world.tick());
            break;
        }
        let here = world.citizens().get(cid).expect("still a citizen").pos;
        last = here;
    }
    let set_out = set_out.expect("they reach the edge and leave");
    assert!(set_out - start > 3, "the walk took time");
    assert!(hunger > 0, "needs ran on the way");
    let near = (last.x - order.at.x).abs().max((last.y - order.at.y).abs());
    assert!(
        near <= 1,
        "they left from the edge, not before it: {last:?} {:?}",
        order.at
    );
    assert!(world.citizens().get(cid).is_none());
    assert_eq!(world.parties()[0].treaty, Some(TreatyKind::Trade));
    assert_eq!(world.check_invariants(), Ok(()));
}

#[test]
fn an_envoy_is_refused_when_no_edge_can_be_reached() {
    let a = atlas(3);
    let mut map = Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1));
    let (sx, sy, _) = map.size();
    for x in 0..sx {
        for y in 0..sy {
            if [x, y].iter().any(|&c| c == 2 || c == sx - 3) {
                map.set(
                    Pos::new(x, y, SURFACE),
                    Tile::new(material::STONE, Shape::Wall),
                );
            }
        }
    }
    let mut world = colony_on(&a, 60, vec![], map);
    let t = town(&world);
    let (cid, _) = world.citizens().iter().next().unwrap();
    assert_eq!(world.envoy_blocked(cid, t), Some("No way to the edge"));
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: t,
        treaty: TreatyKind::Trade,
    });
    world.step();
    assert!(world.citizens().get(cid).unwrap().envoy.is_none());
    assert!(world.parties().is_empty());
}

#[test]
fn an_envoy_who_loses_the_way_is_dropped_with_an_event() {
    let (mut world, cid, t) = envoy_world();
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: t,
        treaty: TreatyKind::Trade,
    });
    world.step();
    let c = world.citizens().get(cid).unwrap();
    assert!(c.envoy.is_some_and(|o| o.at != c.pos));
    let mut map = world.world_map().clone();
    let town = &map.settlements[usize::from(t)];
    map.site = (town.x, town.y);
    world.set_world_map(map);
    let mut stopped = false;
    for _ in 0..200 {
        world.step();
        stopped |= world.events().iter().any(
            |e| matches!(e, Event::EnvoyStopped { citizen, town } if *citizen == cid && *town == t),
        );
    }
    assert!(stopped);
    assert!(world.citizens().get(cid).unwrap().envoy.is_none());
    assert!(world.parties().is_empty());
}

#[test]
fn an_envoy_on_the_way_cannot_be_sent_again() {
    let (mut world, cid, t) = envoy_world();
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: t,
        treaty: TreatyKind::Trade,
    });
    world.step();
    assert_eq!(world.envoy_blocked(cid, t), Some("Already on the way"));
}

#[test]
fn no_caravan_sets_out_under_a_raid() {
    let a = atlas(3);
    let faction = a.settlements[town_of(&a)].faction;
    let treaty = Treaty {
        faction,
        kind: TreatyKind::Trade,
        ends: u64::MAX,
    };
    let mut world = colony(&a, 60, vec![treaty]);
    world.set_raid_for_tests(true);
    for _ in 0..SEASON_TICKS * 3 {
        world.step();
        assert!(!world.events().iter().any(|e| matches!(
            e,
            Event::PartySetOut {
                purpose: Purpose::Caravan,
                ..
            }
        )));
    }
}

fn town_of(a: &Atlas) -> usize {
    let map = WorldMap::new(a, site(a));
    (0..map.settlements.len())
        .find(|&t| map.days_away[t].is_some())
        .unwrap()
}

#[test]
fn the_caravan_load_is_forty_food_forty_drink_twenty_wood() {
    assert_eq!(
        CARAVAN_LOAD,
        [
            (material::FOOD, 40),
            (material::DRINK, 40),
            (material::WOOD, 20)
        ]
    );
}

#[test]
fn an_envoy_is_not_idle_and_treaties_are_in_the_hash() {
    let a = atlas(3);
    let treaty = |ends| Treaty {
        faction: 0,
        kind: TreatyKind::Trade,
        ends,
    };
    let x = colony(&a, 60, vec![treaty(100)]);
    let y = colony(&a, 60, vec![treaty(200)]);
    assert_ne!(x.state_hash(), y.state_hash());
    let (mut world, cid, t) = envoy_world();
    world.submit(Command::SendEnvoy {
        citizen: cid,
        town: t,
        treaty: TreatyKind::Trade,
    });
    world.step();
    assert!(!world.citizens().get(cid).unwrap().idle());
}

#[test]
fn an_envoy_comes_home_even_under_a_raid() {
    let (mut world, _, t) = envoy_world();
    let id = send(&mut world, t, TreatyKind::Trade);
    world.set_raid_for_tests(true);
    let (_, _) = answer(&mut world);
    assert!(world.parties().iter().all(|p| p.id != id));
}
