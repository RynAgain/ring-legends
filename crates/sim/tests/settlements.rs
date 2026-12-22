use sim::{
    ATLAS_SIZES, Atlas, Biome, Command, FOUNDER_GOODWILL, Faction, Home, MAX_FACTIONS, MAX_TOWNS,
    MIN_FACTIONS, MIN_TOWNS, MOST_GOODWILL, Map, Pos, Rng, SettlementKind, TOWN_ROOM, TOWN_SPACING,
    TOWNS_PER_FACTION, World, WorldMap, crossing_days, direction, form_factions, standing,
};

fn atlas(seed: u64) -> Atlas {
    Atlas::generate(seed, ATLAS_SIZES[0])
}

/// Places founded during history; they join the founder's realm and are
/// not placed by the genesis rules.
fn founded(a: &Atlas) -> Vec<u16> {
    a.people
        .history
        .entries()
        .iter()
        .filter_map(|e| match e.what {
            sim::Happened::Founded { place, .. } => Some(place),
            _ => None,
        })
        .collect()
}

#[test]
fn towns_stand_apart_on_open_land() {
    for seed in 0..6 {
        let a = atlas(seed);
        let towns: Vec<_> = a
            .settlements
            .iter()
            .filter(|t| t.kind == SettlementKind::Town)
            .cloned()
            .collect();
        assert!(
            (MIN_TOWNS..=MAX_TOWNS).contains(&towns.len()),
            "{}",
            towns.len()
        );
        for (i, t) in towns.iter().enumerate() {
            let biome = a.get(t.x, t.y).biome;
            assert!(
                !biome.is_water() && !matches!(biome, Biome::Hills | Biome::Mountains),
                "{biome:?}"
            );
            assert!(!t.name.is_empty() && t.name.is_ascii());
            for u in &towns[i + 1..] {
                assert!(t.x.abs_diff(u.x).max(t.y.abs_diff(u.y)) > TOWN_SPACING);
            }
        }
        assert_eq!(a.settlements, atlas(seed).settlements);
    }
    let (small, big) = (atlas(1), Atlas::generate(1, ATLAS_SIZES[1]));
    let count = |a: &Atlas| {
        a.settlements
            .iter()
            .filter(|t| t.kind == SettlementKind::Town)
            .count()
    };
    assert!(count(&big) > count(&small));
}

#[test]
fn every_town_has_people_and_couples_share_a_home() {
    let a = atlas(2);
    let reg = &a.people;
    let towns = a.settlements.len() as u16;
    let mut later = founded(&a);
    later.extend(
        a.settlements
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == SettlementKind::Camp)
            .map(|(i, _)| i as u16),
    );
    for t in 0..towns {
        let n = reg.living_at(Home::Town(t));
        if a.people.lore.is_ruin(t) {
            continue;
        }
        if later.contains(&t) {
            assert!(n <= TOWN_ROOM + 20, "founded town {t}: {n}");
        } else {
            assert!((1..=TOWN_ROOM + 20).contains(&n), "town {t}: {n}");
        }
    }
    assert_eq!(reg.living_at(Home::Colony), 0);
    let mut couples = 0;
    for id in reg.living() {
        let p = reg.get(id);
        assert!(matches!(p.home, Home::Town(t) if t < towns));
        if let Some(q) = p.partner {
            couples += 1;
            assert_eq!(reg.get(q).home, p.home, "{}", p.name());
        }
    }
    assert!(couples > 50, "{couples}");
}

#[test]
fn a_citizen_moves_home_to_the_colony() {
    let a = atlas(2);
    let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    w.set_people(a.people.clone());
    let person = a.people.living()[0];
    assert!(matches!(a.people.get(person).home, Home::Town(_)));
    w.submit(Command::SpawnPerson {
        at: Pos::new(4, 4, 10),
        person,
    });
    w.apply_pending();
    assert_eq!(w.people().get(person).home, Home::Colony);
}

#[test]
fn travel_takes_a_day_or_more_a_region_and_never_crosses_water() {
    let a = atlas(3);
    let site = (a.settlements[0].x, a.settlements[0].y);
    let map = WorldMap::new(&a, site);
    assert_eq!(map.settlements, a.settlements);
    assert_eq!(map.travel_days(site, site), Some(0));
    let mut reached = 0;
    for t in &a.settlements[1..] {
        let to = (t.x, t.y);
        if let Some(days) = map.travel_days(site, to) {
            reached += 1;
            let regions = site.0.abs_diff(to.0).max(site.1.abs_diff(to.1));
            assert!(
                days >= regions && days <= regions * 5,
                "{days} for {regions}"
            );
        }
    }
    assert!(reached > 0);
    for (t, &days) in a.settlements.iter().zip(&map.days_away) {
        assert_eq!(days, map.travel_days(site, (t.x, t.y)));
    }
    assert_eq!(map.days_away.len(), a.settlements.len());
    let sea = (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .find(|&(x, y)| a.get(x, y).biome == Biome::Ocean)
        .unwrap();
    assert_eq!(map.crossing(sea.0, sea.1), 0);
    assert_eq!(map.travel_days(site, sea), None);
    assert_eq!(WorldMap::default().travel_days((0, 0), (0, 0)), None);
}

#[test]
fn crossing_days_follow_the_biome_and_rivers() {
    assert_eq!(crossing_days(Biome::Meadow, false), 1);
    assert_eq!(crossing_days(Biome::Forest, false), 2);
    assert_eq!(crossing_days(Biome::Hills, false), 3);
    assert_eq!(crossing_days(Biome::Mountains, true), 5);
    assert_eq!(crossing_days(Biome::Lake, false), 0);
}

#[test]
fn directions_read_north_up() {
    let c = (10, 10);
    assert_eq!(direction(c, c), "here");
    assert_eq!(direction(c, (10, 2)), "north");
    assert_eq!(direction(c, (10, 20)), "south");
    assert_eq!(direction(c, (20, 11)), "east");
    assert_eq!(direction(c, (1, 9)), "west");
    assert_eq!(direction(c, (15, 5)), "north-east");
    assert_eq!(direction(c, (4, 4)), "north-west");
    assert_eq!(direction(c, (16, 17)), "south-east");
    assert_eq!(direction(c, (3, 18)), "south-west");
}

#[test]
fn every_town_belongs_to_the_faction_with_the_nearest_seat() {
    for seed in 0..6 {
        let a = atlas(seed);
        let later = founded(&a);
        // A town that dug too deep is a warren now and has left its realm.
        let dug: Vec<u16> = (a.people.history.entries().iter())
            .filter_map(|e| match e.what {
                sim::Happened::DugTooDeep { place, .. } => Some(place),
                _ => None,
            })
            .collect();
        let towns = (0..a.settlements.len() as u16)
            .filter(|t| !later.contains(t))
            .filter(|&t| {
                a.settlements[usize::from(t)].kind == SettlementKind::Town || dug.contains(&t)
            })
            .count();
        let want = towns
            .div_ceil(TOWNS_PER_FACTION)
            .clamp(MIN_FACTIONS, MAX_FACTIONS)
            .min(towns);
        let realms: Vec<_> = a.factions.iter().filter(|f| !f.is_warren()).collect();
        assert_eq!(realms.len(), want);
        let seat = |f: &Faction| &a.settlements[usize::from(f.towns[0])];
        let apart =
            |s: &sim::Settlement, t: &sim::Settlement| s.x.abs_diff(t.x).max(s.y.abs_diff(t.y));
        let mut seen = 0;
        for (f, faction) in realms.iter().enumerate() {
            assert!(faction.name.starts_with("Realm of "));
            assert_eq!(seat(faction), &a.settlements[f], "seats are the best towns");
            for &t in &faction.towns {
                let town = &a.settlements[usize::from(t)];
                assert_eq!(usize::from(town.faction), f);
                if !later.contains(&t) {
                    let mine = apart(seat(faction), town);
                    assert!(realms.iter().all(|g| apart(seat(g), town) >= mine));
                    seen += 1;
                }
            }
        }
        let ruined = (0..a.settlements.len() as u16)
            .filter(|&t| {
                let ruin = a.settlements[usize::from(t)].kind == SettlementKind::Town
                    && a.people.lore.is_ruin(t);
                !later.contains(&t) && (ruin || dug.contains(&t))
            })
            .count();
        assert_eq!(
            seen + ruined,
            towns,
            "a ruin leaves its realm, the rest stay"
        );
        for x in 0..a.factions.len() as u16 {
            assert_eq!(a.relations.get(x, x), 0);
            for y in 0..a.factions.len() as u16 {
                assert_eq!(a.relations.get(x, y), a.relations.get(y, x));
            }
        }
    }
}

#[test]
fn near_neighbours_feel_more_strongly_than_far_ones() {
    let feeling = |apart: u32| -> i32 {
        let mut towns: Vec<sim::Settlement> = [0, apart]
            .into_iter()
            .map(|x| sim::Settlement {
                name: String::new(),
                kind: sim::SettlementKind::Town,
                x,
                y: 0,
                faction: 0,
            })
            .collect();
        (0..200)
            .map(|seed| {
                let (factions, relations) = form_factions(seed, &mut towns);
                assert_eq!(factions.len(), 2);
                i32::from(relations.get(0, 1)).abs()
            })
            .sum()
    };
    let (near, far) = (feeling(6), feeling(200));
    assert!(far > 0, "far factions still have feelings");
    assert!(near > far * 5, "{near} {far}");
}

#[test]
fn standing_reads_in_words_at_the_bounds() {
    for (score, word) in [
        (-100, "hostile"),
        (-51, "hostile"),
        (-50, "wary"),
        (-11, "wary"),
        (-10, "neutral"),
        (10, "neutral"),
        (11, "friendly"),
        (50, "friendly"),
        (51, "warm"),
        (100, "warm"),
    ] {
        assert_eq!(standing(score), word, "{score}");
    }
}

#[test]
fn founders_bring_goodwill_up_to_a_cap_and_it_fades_each_season() {
    let a = atlas(3);
    let mut map = WorldMap::new(&a, (a.settlements[0].x, a.settlements[0].y));
    let calm = |f: &Faction| {
        if f.is_warren() {
            sim::WARREN_STANDING
        } else {
            0
        }
    };
    assert_eq!(
        map.standing,
        a.factions.iter().map(calm).collect::<Vec<_>>()
    );
    let first = a.factions[0].towns[0];
    map.welcome([Home::Town(first), Home::Town(first), Home::Colony]);
    assert_eq!(map.standing[0], 2 * FOUNDER_GOODWILL);
    map.welcome((0..10).map(|_| Home::Town(first)));
    assert_eq!(map.standing[0], MOST_GOODWILL);
    assert!(
        map.standing[1..]
            .iter()
            .zip(&a.factions[1..])
            .all(|(&s, f)| s == calm(f))
    );
    map.standing[1] = -3;
    map.drift();
    assert_eq!(map.standing[0], MOST_GOODWILL - 1);
    assert_eq!(map.standing[1], -2);

    let mut world = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    world.set_world_map(map.clone());
    for _ in 0..sim::SEASON_TICKS {
        world.step();
    }
    assert_eq!(world.world_map().standing[0], MOST_GOODWILL - 2);
    assert_eq!(world.world_map().standing[1], -1);
}

#[test]
fn about_one_faction_for_every_three_towns() {
    for (n, want) in [(1, 1), (2, 2), (6, 2), (7, 3), (12, 4), (24, 8), (30, 8)] {
        let mut towns: Vec<sim::Settlement> = (0..n)
            .map(|i| sim::Settlement {
                name: String::new(),
                kind: sim::SettlementKind::Town,
                x: i * 10,
                y: 0,
                faction: 0,
            })
            .collect();
        let (factions, _) = form_factions(1, &mut towns);
        assert_eq!(factions.len(), want, "{n} towns");
    }
}

#[test]
fn standing_is_part_of_the_world_state() {
    let a = atlas(3);
    let site = (0..a.size * a.size)
        .map(|i| (i % a.size, i / a.size))
        .find(|&(x, y)| a.can_settle(x, y))
        .unwrap();
    let mut world = World::new(sim::Map::layered(1, 1, 1, 10, &mut sim::Rng::new(1)));
    world.set_world_map(WorldMap::new(&a, site));
    let before = world.state_hash();
    let mut map = world.world_map().clone();
    map.standing[0] += 1;
    world.set_world_map(map);
    assert_ne!(world.state_hash(), before);
}
