use sim::{ATLAS_SIZES, Atlas, Happened, SettlementKind, WorldMap};
use std::collections::HashSet;

fn worlds() -> Vec<Atlas> {
    let mut v: Vec<Atlas> = (0..8).map(|s| Atlas::generate(s, ATLAS_SIZES[0])).collect();
    v.extend((0..3).map(|s| Atlas::generate(s, ATLAS_SIZES[1])));
    v
}

/// A place that was ruined or reclaimed may belong to another realm now.
fn changed_hands(a: &Atlas, place: u16) -> bool {
    a.people.history.entries().iter().any(|e| {
        matches!(e.what, Happened::Ruined { place: p, .. } | Happened::Reclaimed { place: p, .. } | Happened::DugTooDeep { place: p, .. } if p == place)
    })
}

/// Every place `realm` holds or has lost: its ruins, and towns it dug too
/// deep in, which belong to the demon's warren from then on.
fn ever_held(a: &Atlas, realm: u16) -> Vec<u16> {
    let dug = a
        .people
        .history
        .entries()
        .iter()
        .filter_map(|e| match e.what {
            Happened::DugTooDeep { place, from, .. } if from == realm => Some(place),
            _ => None,
        });
    (0..a.settlements.len() as u16)
        .filter(|&p| a.settlements[usize::from(p)].faction == realm)
        .chain(dug)
        .collect()
}

fn camps(a: &Atlas) -> Vec<usize> {
    (0..a.settlements.len())
        .filter(|&i| a.settlements[i].kind == SettlementKind::Camp)
        .collect()
}

#[test]
fn camps_are_founded_by_warrens_and_capped() {
    let mut total = 0;
    for a in worlds() {
        let found: Vec<_> = a
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::CampFounded {
                    place,
                    from,
                    people,
                } => Some((place, from, people)),
                _ => None,
            })
            .collect();
        let cs = camps(&a);
        assert_eq!(found.len(), cs.len());
        let warrens = a
            .settlements
            .iter()
            .filter(|s| s.kind == SettlementKind::Warren)
            .count();
        assert!(cs.len() <= warrens, "{} camps, {warrens} warrens", cs.len());
        total += cs.len();
        for (place, from, people) in found {
            let (camp, warren) = (
                &a.settlements[usize::from(place)],
                &a.settlements[usize::from(from)],
            );
            assert_eq!(camp.kind, SettlementKind::Camp);
            assert_eq!(warren.kind, SettlementKind::Warren);
            if !changed_hands(&a, place) && !changed_hands(&a, from) {
                assert_eq!(
                    camp.faction, warren.faction,
                    "a camp keeps its warren's realm"
                );
                assert!(a.factions[usize::from(camp.faction)].is_warren());
            }
            assert!(
                a.factions[usize::from(camp.faction)].towns.contains(&place)
                    || a.people.lore.is_ruin(place),
                "a camp is its realm's or a ruin"
            );
            assert!(people > 0);
            assert!(!a.get(camp.x, camp.y).biome.is_water());
        }
    }
    assert!(total > 0, "no world founded a camp");
}

#[test]
fn every_place_has_its_own_name_and_camps_are_hostile_raid_sources() {
    for a in worlds() {
        let names: HashSet<_> = a.settlements.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names.len(), a.settlements.len());
        let map = WorldMap::new(&a, (0, 0));
        for &c in &camps(&a) {
            assert!(map.hostile(a.settlements[c].faction));
        }
    }
}

#[test]
fn roads_join_a_realms_towns_over_land_with_bridges_at_rivers() {
    let (mut roads, mut bridged) = (0, 0);
    for a in worlds() {
        let built: Vec<_> = a
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::RoadBuilt {
                    from,
                    to,
                    regions,
                    bridges,
                } => Some((from, to, regions, bridges, e.year)),
                _ => None,
            })
            .collect();
        assert_eq!(built.len(), a.roads.len());
        for (road, (from, to, regions, bridges, year)) in a.roads.iter().zip(built) {
            roads += 1;
            assert_eq!((road.from, road.to, road.year), (from, to, year));
            assert_eq!(
                road.cells.len() - 1,
                usize::from(regions),
                "steps from end to end"
            );
            assert_eq!(road.bridges(&a).len(), usize::from(bridges));
            bridged += usize::from(bridges > 0);
            let (f, t) = (
                &a.settlements[usize::from(from)],
                &a.settlements[usize::from(to)],
            );
            assert_eq!(road.cells.first(), Some(&(f.x, f.y)));
            assert_eq!(road.cells.last(), Some(&(t.x, t.y)));
            if !changed_hands(&a, from) {
                assert_ne!(f.kind, SettlementKind::Warren);
            }
            assert_ne!(f.kind, SettlementKind::Camp);
            for w in road.cells.windows(2) {
                assert!(w[0].0.abs_diff(w[1].0) <= 1 && w[0].1.abs_diff(w[1].1) <= 1);
                assert_ne!(w[0], w[1]);
            }
            for &(x, y) in &road.cells {
                assert!(
                    !a.get(x, y).biome.is_water(),
                    "a road crosses water at {x},{y}"
                );
            }
            for b in road.bridges(&a) {
                assert!(a.get(b.0, b.1).river);
            }
        }
        for f in 0..a.factions.len() {
            let inside = a.roads.iter().filter(|r| {
                let held = |t: u16| a.settlements[usize::from(t)].faction as usize == f;
                // A town taken in a war keeps the road its old realm built.
                held(r.from) || held(r.to)
            });
            let towns = &a.factions[f].towns;
            let map = WorldMap::new(&a, (0, 0));
            let seat = &a.settlements[usize::from(towns[0])];
            let by_land = towns[1..].iter().any(|&t| {
                let t = &a.settlements[usize::from(t)];
                map.travel_days((seat.x, seat.y), (t.x, t.y))
                    .is_some_and(|d| d <= sim::ROAD_REACH / 2)
            });
            if !a.factions[f].is_warren() && by_land {
                let n = inside.count();
                assert!(n > 0, "realm {f} built no road");
            }
        }
    }
    assert!(roads > 10);
    assert!(bridged > 0, "no road crossed a river");
}

#[test]
fn a_road_is_walked_faster_than_the_land_beside_it() {
    let mut quicker = 0;
    for a in worlds() {
        let mut bare = a.clone();
        bare.roads.clear();
        let (with, without) = (WorldMap::new(&a, (0, 0)), WorldMap::new(&bare, (0, 0)));
        for r in &a.roads {
            let (from, to) = (r.cells[0], *r.cells.last().unwrap());
            let (fast, slow) = (
                with.travel_days(from, to).unwrap(),
                without.travel_days(from, to).unwrap(),
            );
            assert!(fast <= slow);
            quicker += usize::from(fast < slow);
            let route = with.route(from, to).unwrap();
            assert!(route.len() <= without.route(from, to).unwrap().len() + 40);
        }
    }
    assert!(quicker > 0, "no road saved a day");
}

#[test]
fn roads_change_the_map_stamp_and_state() {
    let a = Atlas::generate(3, ATLAS_SIZES[1]);
    assert!(!a.roads.is_empty());
    let mut bare = a.clone();
    bare.roads.pop();
    assert_ne!(a.map_stamp(), bare.map_stamp());
    let mut moved = a.clone();
    moved.settlements[0].x ^= 1;
    assert_ne!(a.map_stamp(), moved.map_stamp());
    assert_eq!(a.map_stamp(), a.clone().map_stamp());
}

#[test]
fn the_same_seeds_make_the_same_camps_and_roads() {
    for seed in 0..3 {
        let (a, b) = (Atlas::generate(seed, 65), Atlas::generate(seed, 65));
        assert_eq!(a, b);
        assert_eq!(a.map_stamp(), b.map_stamp());
        assert_eq!(Atlas::load_bytes(&a.save_bytes()), Ok(a));
    }
}

#[test]
fn a_road_region_costs_half_the_days_rounded_up_and_a_bridge_adds_nothing() {
    use sim::{Biome, crossing_days, road_days};
    for b in [
        Biome::Forest,
        Biome::Hills,
        Biome::Mountains,
        Biome::Wetland,
    ] {
        assert_eq!(road_days(b), crossing_days(b, false).div_ceil(2));
        assert!(road_days(b) < crossing_days(b, false));
    }
    assert_eq!(road_days(Biome::Meadow), 1);
    assert_eq!(road_days(Biome::Ocean), 0);
    let mut bridges = 0;
    for a in worlds() {
        let map = WorldMap::new(&a, (0, 0));
        for r in &a.roads {
            for &(x, y) in &r.cells {
                let here = a.get(x, y);
                assert_eq!(map.crossing(x, y), road_days(here.biome), "{x},{y}");
                bridges += usize::from(here.river);
            }
        }
    }
    assert!(bridges > 0);
}

#[test]
fn roads_between_realms_join_seats_at_peace_whose_towns_are_close() {
    let mut crossing = 0;
    for a in worlds() {
        for r in &a.roads {
            let (f, t) = (
                &a.settlements[usize::from(r.from)],
                &a.settlements[usize::from(r.to)],
            );
            if f.faction == t.faction || changed_hands(&a, r.from) || changed_hands(&a, r.to) {
                continue;
            }
            crossing += 1;
            assert!(a.relations.get(f.faction, t.faction) >= 0);
            for (realm, seat) in [(f.faction, r.from), (t.faction, r.to)] {
                let faction = &a.factions[usize::from(realm)];
                assert!(
                    faction.towns.contains(&seat) || a.people.lore.is_ruin(seat),
                    "a road joins what were seats"
                );
            }
            let theirs = ever_held(&a, t.faction);
            let close = ever_held(&a, f.faction).iter().any(|&p| {
                theirs.iter().any(|&q| {
                    let (p, q) = (
                        &a.settlements[usize::from(p)],
                        &a.settlements[usize::from(q)],
                    );
                    p.x.abs_diff(q.x).max(p.y.abs_diff(q.y)) <= sim::TOUCH_REACH
                })
            });
            assert!(close);
        }
    }
    assert!(crossing > 0);
}
