//! Gate M3b: the ring in the history of every generated world.

use sim::{Atlas, Happened, Names, Subject, plain};

fn names(a: &Atlas) -> Names<'_> {
    Names {
        people: &a.people,
        settlements: &a.settlements,
        factions: &a.factions,
        first_king: a.first_elven_king,
        length: a.years,
        history_seed: a.history_seed,
    }
}

#[test]
fn every_world_places_the_ring_at_year_zero() {
    for seed in 0..20 {
        let a = Atlas::generate(seed, 65);
        let held: Vec<_> = a
            .people
            .history
            .entries()
            .iter()
            .filter(|e| matches!(e.what, Happened::RingHeld { .. }))
            .collect();
        assert_eq!(held.len(), 1, "seed {seed}: one first holder");
        assert_eq!(held[0].year, 0, "seed {seed}: held from year 0");
        let Happened::RingHeld { holder, .. } = held[0].what else {
            unreachable!()
        };
        if let Some(king) = a.first_elven_king {
            assert_eq!(holder, king, "seed {seed}: the first elven king holds it");
        }
        assert!(a.people.ring.is_some(), "seed {seed}");
    }
}

#[test]
fn the_ring_page_lists_its_records_in_order_in_ascii() {
    for seed in 0..8 {
        let a = Atlas::generate(seed, 65);
        let n = names(&a);
        let about = a.people.history.about(Subject::Ring, |p| n.faction_of(p));
        assert!(!about.is_empty(), "seed {seed}");
        assert!(about.windows(2).all(|w| w[0].year <= w[1].year));
        assert!(matches!(about[0].what, Happened::RingHeld { .. }));
        for e in a.people.history.entries() {
            let text = plain(&e.sentence(&n));
            assert!(text.is_ascii(), "seed {seed}: {text}");
        }
    }
}

#[test]
fn the_same_seed_gives_the_same_history() {
    let a = Atlas::generate(3, 65);
    let b = Atlas::generate(3, 65);
    assert_eq!(
        a.people.history.fingerprint(),
        b.people.history.fingerprint()
    );
    assert_eq!(a.people.ring_lost, b.people.ring_lost);
    assert_eq!(a.people.ring, b.people.ring);
}
