use sim::{
    ATLAS_SIZES, Atlas, Biome, Command, Home, MAX_TOWNS, MIN_TOWNS, Map, Pos, Rng, TOWN_ROOM,
    TOWN_SPACING, World, WorldMap, crossing_days, direction,
};

fn atlas(seed: u64) -> Atlas {
    Atlas::generate(seed, ATLAS_SIZES[0])
}

#[test]
fn towns_stand_apart_on_open_land() {
    for seed in 0..6 {
        let a = atlas(seed);
        let towns = &a.settlements;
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
    assert!(Atlas::generate(1, ATLAS_SIZES[1]).settlements.len() > atlas(1).settlements.len());
}

#[test]
fn every_town_has_people_and_couples_share_a_home() {
    let a = atlas(2);
    let reg = &a.people;
    let towns = a.settlements.len() as u16;
    for t in 0..towns {
        let n = reg.living_at(Home::Town(t));
        assert!((10..=TOWN_ROOM + 20).contains(&n), "town {t}: {n}");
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
