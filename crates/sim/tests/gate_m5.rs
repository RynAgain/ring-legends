//! Milestone-gate checks for M5 tail, M6 and M7.
use sim::{Atlas, Home, SIEGE_MIN_ADULTS};

#[test]
fn some_town_can_field_a_siege_army_in_most_worlds() {
    let mut reaching = 0;
    let mut best = 0;
    for seed in 1..=20u64 {
        let a = Atlas::generate(seed, 65);
        let most = (0..a.settlements.len() as u16)
            .map(|t| a.people.adults_at(Home::Town(t)).len())
            .max()
            .unwrap();
        best = best.max(most);
        if most >= SIEGE_MIN_ADULTS {
            reaching += 1;
        }
    }
    assert!(
        reaching >= 10,
        "no town reaches {SIEGE_MIN_ADULTS} adults; best {best}"
    );
}
