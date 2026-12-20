//! M9 gate checks that need only the public interface: the warrens after
//! the hunts of history.
use sim::{ATLAS_SIZES, Atlas, Home, SettlementKind, WorldMap};

fn atlases() -> Vec<Atlas> {
    (1..=12)
        .map(|s| Atlas::generate(s, ATLAS_SIZES[0]))
        .collect()
}

fn warren_realms(a: &Atlas) -> Vec<Vec<u16>> {
    let map = WorldMap::new(a, (0, 0));
    map.factions
        .iter()
        .filter(|f| f.is_warren())
        .map(|f| f.towns.clone())
        .collect()
}

#[test]
fn hunts_never_leave_a_warren_realm_without_warrens_or_adults() {
    let mut seen = 0;
    for a in atlases() {
        for towns in warren_realms(&a) {
            seen += 1;
            assert!(
                !towns.is_empty(),
                "seed {}: a realm with no warrens",
                a.seed
            );
            let adults: usize = towns
                .iter()
                .map(|&t| a.people.adults_at(Home::Town(t)).len())
                .sum();
            assert!(adults > 0, "seed {}: a warren realm with no adults", a.seed);
            for &t in &towns {
                assert!(matches!(
                    a.settlements[usize::from(t)].kind,
                    SettlementKind::Warren | SettlementKind::Camp
                ));
            }
        }
    }
    assert!(seen >= 12, "{seen} warren realms over twelve worlds");
}

#[test]
fn camps_are_never_more_than_warrens_and_the_world_is_the_same_twice() {
    for a in atlases() {
        let count = |kind| a.settlements.iter().filter(|s| s.kind == kind).count();
        assert!(
            count(SettlementKind::Camp) <= count(SettlementKind::Warren),
            "seed {}",
            a.seed
        );
        let again = Atlas::generate(a.seed, a.size);
        assert_eq!(a.settlements.len(), again.settlements.len());
        assert_eq!(
            a.people.history.entries().len(),
            again.people.history.entries().len()
        );
        for t in 0..a.settlements.len() as u16 {
            assert_eq!(
                a.people.adults_at(Home::Town(t)),
                again.people.adults_at(Home::Town(t))
            );
        }
    }
}
