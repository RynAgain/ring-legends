//! Worldgen's two seeds, the history that runs year by year, towns founded
//! over the years and the ring called the First Star.

use sim::{
    ATLAS_SIZES, Atlas, HISTORY_LENGTHS, Happened, Home, SettlementKind, TOWN_SPACING, Worldgen,
};

const SIZE: u32 = ATLAS_SIZES[0];

fn world(land: u64, history: u64, years: i32) -> Atlas {
    Atlas::generate_with(land, history, SIZE, years)
}

#[test]
fn the_history_seed_never_touches_the_land() {
    for land in 1..=6 {
        let a = world(land, 10, 125);
        let b = world(land, 99, 125);
        assert_eq!(a.regions(), b.regions(), "land seed {land}");
        assert_eq!(Atlas::generate_land(land, SIZE).regions(), a.regions());
        assert_ne!(a.people.history, b.people.history, "land seed {land}");
        let start = |w: &Atlas| {
            w.settlements
                .iter()
                .take(w.settlements.len())
                .filter(|s| w.people.history.entries().iter().any(|e| {
                    e.year == 0 && matches!(e.what, Happened::Settled { place } if w.settlements[usize::from(place)] == **s)
                }))
                .map(|s| (s.x, s.y))
                .collect::<Vec<_>>()
        };
        assert_eq!(start(&a), start(&b), "the towns of year 0 are land");
    }
}

#[test]
fn the_land_seed_never_touches_who_lived() {
    let a = world(3, 5, 50);
    let b = world(4, 5, 50);
    assert_ne!(a.regions(), b.regions());
}

#[test]
fn stopping_at_a_year_gives_the_world_of_that_length() {
    for seed in [2, 5] {
        let land = Atlas::generate_land(seed, SIZE);
        let mut run = Worldgen::start(land, 77);
        let mut seen = Vec::new();
        for year in 1..=500 {
            run.step();
            if HISTORY_LENGTHS.contains(&year) {
                seen.push((year, run.settled()));
            }
        }
        assert_eq!(seen.len(), 4);
        for (year, stopped) in seen {
            assert_eq!(stopped, world(seed, 77, year), "seed {seed} year {year}");
            assert_eq!(stopped.years, year);
            assert_eq!(stopped.people.year, year);
        }
    }
}

#[test]
fn a_world_remembers_its_seeds_and_length() {
    let a = world(4, 8, 125);
    assert_eq!((a.seed, a.history_seed, a.years), (4, 8, 125));
    let back = Atlas::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(back, a);
    assert_eq!(Atlas::generate(9, SIZE).years, 250);
}

fn founded(a: &Atlas) -> Vec<(i32, u16, u16)> {
    a.people
        .history
        .entries()
        .iter()
        .filter_map(|e| match e.what {
            Happened::Founded { place, from, .. } => Some((e.year, place, from)),
            _ => None,
        })
        .collect()
}

fn towns(a: &Atlas) -> usize {
    a.settlements
        .iter()
        .filter(|s| s.kind == SettlementKind::Town)
        .count()
}

#[test]
fn households_found_towns_in_the_year_they_leave_within_the_cap() {
    let mut total = 0;
    for seed in 1..=12 {
        let a = world(seed, seed + 50, 500);
        // A town that dug too deep is a warren now, and its room may be
        // taken by a new town.
        let dug: Vec<u16> = (a.people.history.entries().iter())
            .filter_map(|e| match e.what {
                Happened::DugTooDeep { place, .. } => Some(place),
                _ => None,
            })
            .collect();
        let start = a
            .people
            .history
            .entries()
            .iter()
            .filter(|e| e.year == 0 && matches!(e.what, Happened::Settled { place } | Happened::Founded { place, .. } if a.settlements[usize::from(place)].kind == SettlementKind::Town || dug.contains(&place)))
            .count();
        let new: Vec<_> = (founded(&a).into_iter())
            .filter(|&(year, ..)| year > 0)
            .collect();
        total += new.len();
        assert_eq!(towns(&a) + dug.len(), start + new.len());
        assert!(towns(&a) <= start * 3 / 2, "seed {seed}: cap broken");
        for (year, place, from) in new {
            let s = &a.settlements[usize::from(place)];
            let origin = &a.settlements[usize::from(from)];
            assert!((1..=500).contains(&year));
            let changed = a.people.history.entries().iter().any(|e| {
                matches!(e.what, Happened::Ruined { place: p, .. } | Happened::Reclaimed { place: p, .. } | Happened::DugTooDeep { place: p, .. } if p == place || p == from)
            });
            if !changed {
                assert_eq!(s.faction, origin.faction, "joins the realm it left");
                assert!(a.factions[usize::from(s.faction)].towns.contains(&place));
            }
            assert!(a.can_settle(s.x, s.y), "founded on land");
            for (i, other) in a.settlements.iter().enumerate() {
                let near = other.x.abs_diff(s.x).max(other.y.abs_diff(s.y));
                assert!(
                    i == usize::from(place) || near > TOWN_SPACING,
                    "seed {seed}: town {place} is {near} from {i}"
                );
            }
        }
    }
    assert!(total >= 6, "only {total} towns founded in 12 worlds");
}

#[test]
fn every_new_town_has_people_living_in_it() {
    for seed in 1..=6 {
        let a = world(seed, seed, 250);
        for (_, place, _) in founded(&a) {
            let home = Home::Town(place);
            let ever = (0..a.people.len() as u32).any(|p| a.people.get(p).home == home);
            assert!(ever || a.people.living_at(home) > 0, "seed {seed}");
        }
    }
}

#[test]
fn the_ring_goes_to_the_next_ruler_of_the_kings_realm() {
    let mut passed = 0;
    for seed in 1..=12 {
        let a = world(seed, seed, 500);
        let Some(king) = a.first_elven_king else {
            continue;
        };
        assert!(
            a.people
                .history
                .entries()
                .iter()
                .any(|e| { matches!(e.what, Happened::Crowned { person, .. } if person == king) })
        );
        let mut realm = a
            .factions
            .iter()
            .position(|f| f.ruler.is_some() && a.people.history.entries().iter().any(|e| {
                matches!(e.what, Happened::Crowned { realm, person, .. } if person == king && usize::from(realm) < a.factions.len() && a.factions[usize::from(realm)].name == f.name)
            }))
            .expect("the king's realm");
        let mut holder = king;
        let mut owed = None;
        for e in a.people.history.entries() {
            // A holder who falls in battle may be looted by the winner.
            if let Happened::StarTaken {
                old, new, realm: r, ..
            } = e.what
            {
                assert_eq!(old, holder, "only the holder is looted");
                holder = new;
                realm = usize::from(r);
            }
            if !matches!(e.what, Happened::RingPassed { .. }) && owed.is_some() {
                panic!("a ruler held the ring and it was not passed on");
            }
            if let Happened::RingPassed { realm: r, old, new } = e.what {
                assert_eq!(old, holder, "only the holder passes it on");
                assert_eq!(owed.take(), Some(new), "passed to the one who succeeded");
                assert_eq!(usize::from(r), realm);
                assert!(!a.people.get(old).alive() || e.year == a.people.year);
                holder = new;
                passed += 1;
            }
            if let Happened::Succeeded {
                old, new, realm: r, ..
            } = e.what
                && old == holder
            {
                assert_eq!(usize::from(r), realm);
                owed = Some(new);
            }
        }
        assert_eq!(a.people.ring, Some(holder));
        assert_eq!(a.factions[realm].ruler, Some(holder));
    }
    assert!(passed >= 4, "only {passed} passings in 12 worlds");
}

#[test]
fn towns_are_founded_over_the_years_not_as_soon_as_a_town_fills() {
    let mut all = 0;
    for seed in 2..=9 {
        for (year, _, _) in founded(&world(seed, seed, 250)) {
            if year == 0 {
                continue;
            }
            all += 1;
            assert!(year > 15, "seed {seed}: a town founded in year {year}");
        }
    }
    assert!(all >= 8, "{all} founded in 8 worlds");
}

#[test]
fn towns_and_realms_are_named_in_their_folks_tongue() {
    let mut other_folk = 0;
    for land in 1..=6 {
        let a = world(land, 10, 0);
        for town in a
            .settlements
            .iter()
            .filter(|t| t.kind == SettlementKind::Town)
        {
            let faction = &a.factions[usize::from(town.faction)];
            let tongue = faction.folk.tongue();
            if tongue != sim::names::Tongue::Goblin {
                let says = sim::names::meaning(tongue, sim::names::Role::Place, &town.name);
                assert!(says.is_some(), "{} of {:?}", town.name, faction.folk);
                other_folk += usize::from(tongue != sim::names::Tongue::Men);
            }
        }
    }
    assert!(other_folk > 0);
}

fn assert_names_unique(a: &Atlas) {
    let mut realms: Vec<&str> = a.factions.iter().map(|f| f.name.as_str()).collect();
    realms.sort_unstable();
    let count = realms.len();
    realms.dedup();
    assert_eq!(realms.len(), count, "two realms share a name");
    let mut places: Vec<&str> = a.settlements.iter().map(|s| s.name.as_str()).collect();
    places.sort_unstable();
    let count = places.len();
    places.dedup();
    assert_eq!(places.len(), count, "two places share a name");
}

#[test]
fn no_two_realms_or_places_of_a_world_share_a_name() {
    for size in ATLAS_SIZES {
        let seeds = if size == ATLAS_SIZES[0] { 40 } else { 6 };
        for seed in 1..=seeds {
            let years = HISTORY_LENGTHS[0];
            let a = Atlas::generate_with(seed, seed * 7 + 1, size, years);
            assert_names_unique(&a);
            assert_eq!(
                a.factions.iter().map(|f| &f.name).collect::<Vec<_>>(),
                Atlas::generate_with(seed, seed * 7 + 1, size, years)
                    .factions
                    .iter()
                    .map(|f| &f.name)
                    .collect::<Vec<_>>(),
                "the same seeds give the same names"
            );
        }
    }
}

#[test]
fn names_stay_unique_through_a_long_history() {
    for seed in 1..=4 {
        let a = world(seed, seed + 100, *HISTORY_LENGTHS.last().unwrap());
        assert_names_unique(&a);
    }
}

#[test]
fn names_are_unique_as_the_land_is_first_settled() {
    for seed in 1..=300 {
        assert_names_unique(&Atlas::generate_land(seed, SIZE));
    }
}

#[test]
fn the_wildblood_stocks_share_one_turn_of_realms_with_the_other_folk() {
    let mut stocks = Vec::new();
    for seed in 1..=12 {
        let run = Worldgen::start(Atlas::generate_land(seed, ATLAS_SIZES[1]), seed);
        let realms: Vec<sim::Folk> = (run.atlas().factions.iter())
            .filter(|f| !f.is_warren())
            .map(|f| f.folk)
            .collect();
        let count = |pick: fn(&sim::Folk) -> bool| realms.iter().filter(|f| pick(f)).count();
        let wild = count(|f| f.is_wildblood());
        let dwarf = count(|f| *f == sim::Folk::Dwarf);
        let orc = count(|f| *f == sim::Folk::Orc);
        assert!(wild <= dwarf.min(orc) + 1, "seed {seed}: {realms:?}");
        stocks.extend(realms.iter().filter(|f| f.is_wildblood()).copied());
    }
    stocks.sort_by_key(|f| f.name());
    stocks.dedup();
    assert_eq!(stocks.len(), 3, "every stock turns up: {stocks:?}");
}
