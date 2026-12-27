//! The lesser rings of the elements: one for fire, water, earth and air,
//! given to the elven princes and princesses (grown elf children of a
//! living elven ruler) and handed to the holder's offspring when the
//! holder dies. Each ring's traits are rolled once when it is first given
//! and stay with the ring. A holder who joins the colony brings the ring
//! as a magic ring item (see `world/ring_world.rs`); the register then
//! marks it as the colony's and history leaves it where it is.

use crate::history::Happened;
use crate::people::{Folk, LifeStage, PersonId, Register};
use crate::settlement::{Faction, FactionId};
use crate::{Magic, Rng};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, PartialOrd, Ord,
)]
pub enum Element {
    Fire,
    Water,
    Earth,
    Air,
}

impl Element {
    pub const ALL: [Element; 4] = [Element::Fire, Element::Water, Element::Earth, Element::Air];

    pub fn name(self) -> &'static str {
        match self {
            Element::Fire => "fire",
            Element::Water => "water",
            Element::Earth => "earth",
            Element::Air => "air",
        }
    }
}

const FORGE_SALT: u64 = 0x1e55_f0a6_3d21_5c49;
/// The lesser rings are forged at tier three: two traits, no spell.
const RING_TIERS: [u8; 3] = [3, 3, 3];

/// What the ring of `element` does when worn: traits rolled from the
/// world seed and the element, the same every time.
pub(crate) fn forge(seed: u64, element: Element) -> Magic {
    Magic::from_tiers(RING_TIERS, seed ^ FORGE_SALT ^ element as u64)
}

const GIVE_SALT: u64 = 0x1e55_e2a1_9b0c_77d3;

/// Hands each ring of a dead holder to their eldest living child, or
/// writes it lost, then gives every ring that has no holder to a prince or
/// princess. Run with the succession, so it is the same in worldgen and play.
pub(crate) fn keep_lesser_rings(people: &mut Register, factions: &[Faction]) {
    let year = people.year;
    for (i, element) in Element::ALL.into_iter().enumerate() {
        let Some(old) = people.lesser_rings[i].filter(|_| !people.lesser_colony[i]) else {
            continue;
        };
        if people.get(old).alive() {
            continue;
        }
        let heir = people
            .children(old)
            .filter(|&c| people.get(c).alive() && !people.get(c).demon)
            .min_by_key(|&c| (people.get(c).born, c));
        people.lesser_rings[i] = heir;
        let what = match heir {
            Some(new) => Happened::LesserRingPassed { element, old, new },
            None => Happened::LesserRingLost { element, old },
        };
        people.history.push(year, what);
    }
    let held = |i: usize| people.lesser_rings[i].is_some() || people.lesser_colony[i];
    if (0..4).all(held) {
        return;
    }
    let mut royals = princes(people, factions);
    for (i, element) in Element::ALL.into_iter().enumerate() {
        if people.lesser_rings[i].is_some() || people.lesser_colony[i] || royals.is_empty() {
            continue;
        }
        let mut rng = Rng::mixed(people.seed ^ GIVE_SALT ^ (year as u64) << 8 ^ i as u64);
        let pick = rng.range_i32(0, royals.len() as i32) as usize;
        let (realm, to) = royals.remove(pick);
        people.lesser_rings[i] = Some(to);
        let magic = *people.lesser_magic[i].get_or_insert_with(|| forge(people.seed, element));
        let traits = magic.traits.map(|t| t.map(|t| t.0));
        people.history.push(
            year,
            Happened::LesserRingGiven {
                element,
                realm,
                to,
                traits,
            },
        );
    }
}

/// Grown elves who are children of a living elven ruler and hold no
/// lesser ring, with the realm, in a fixed order.
fn princes(people: &Register, factions: &[Faction]) -> Vec<(FactionId, PersonId)> {
    let year = people.year;
    let mut out = Vec::new();
    for (f, faction) in factions.iter().enumerate() {
        let Some(ruler) = faction.ruler.filter(|&r| (r as usize) < people.len()) else {
            continue;
        };
        let king = people.get(ruler);
        if faction.folk != Folk::Elf || !king.alive() || king.demon {
            continue;
        }
        for child in people.children(ruler) {
            let c = people.get(child);
            if c.alive()
                && c.folk == Folk::Elf
                && c.stage(year) >= LifeStage::Adult
                && !people.lesser_rings.contains(&Some(child))
            {
                out.push((f as FactionId, child));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{Allegiance, Gone, Home, Person, Sex};
    use crate::settlement::SuccessionLaw;

    fn elf(born: i32, mother: Option<PersonId>) -> Person {
        Person {
            given: "T".into(),
            family: "T".into(),
            sex: Sex::Female,
            folk: Folk::Elf,
            allegiance: Allegiance::Faction(0),
            born,
            gone: None,
            cause: None,
            mother,
            father: None,
            partner: None,
            home: Home::Town(0),
            demon: false,
            warren: None,
        }
    }

    fn realm(ruler: PersonId) -> Faction {
        Faction {
            name: "Realm".into(),
            folk: Folk::Elf,
            towns: vec![0],
            ruler: Some(ruler),
            law: SuccessionLaw::Bloodline,
            named_heir: None,
        }
    }

    fn court() -> (Register, Vec<Faction>) {
        let mut people = vec![elf(-2000, None)];
        for _ in 0..5 {
            people.push(elf(-500, Some(0)));
        }
        people.push(elf(-400, Some(1)));
        let mut r = Register::of_people(people);
        r.year = 0;
        r.seed = 11;
        (r, vec![realm(0)])
    }

    #[test]
    fn each_ring_is_given_to_a_different_prince_and_written() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        let held: Vec<PersonId> = r.lesser_rings.iter().map(|h| h.unwrap()).collect();
        for (i, a) in held.iter().enumerate() {
            assert!((1..=5).contains(a));
            assert!(!held[..i].contains(a));
        }
        let given = r
            .history
            .entries()
            .iter()
            .filter(|e| matches!(e.what, Happened::LesserRingGiven { .. }))
            .count();
        assert_eq!(given, 4);
        let before = r.history.len();
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.history.len(), before, "nothing more to give or pass");
    }

    #[test]
    fn giving_and_forging_are_the_same_every_time() {
        let (mut a, f) = court();
        let (mut b, _) = court();
        keep_lesser_rings(&mut a, &f);
        keep_lesser_rings(&mut b, &f);
        assert_eq!(a.lesser_rings, b.lesser_rings);
        assert_eq!(a.lesser_magic, b.lesser_magic);
        assert!(
            a.lesser_magic
                .iter()
                .all(|m| m.is_some_and(|m| m.traits[1].is_some()))
        );
        assert_eq!(forge(5, Element::Fire), forge(5, Element::Fire));
    }

    #[test]
    fn different_rings_and_worlds_roll_different_traits() {
        let rolls = |seed| Element::ALL.map(|e| forge(seed, e).traits);
        let a = rolls(1);
        assert!(a.iter().any(|t| *t != a[0]), "four rings, one roll");
        assert!((2..40).any(|s| rolls(s) != a));
    }

    #[test]
    fn a_ring_keeps_its_traits_when_its_holder_dies() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        let magic = r.lesser_magic;
        let holder = r.lesser_rings[0].unwrap();
        r.end(holder, Gone::Died);
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.lesser_magic, magic, "the roll is fixed for life");
        assert!(r.history.entries().iter().any(|e| matches!(
            e.what,
            Happened::LesserRingLost { element: Element::Fire, old }
                | Happened::LesserRingPassed { element: Element::Fire, old, .. } if old == holder
        )));
        assert_ne!(r.lesser_rings[0], Some(holder));
    }

    #[test]
    fn an_heir_gets_the_ring_when_the_holder_dies() {
        let (mut r, f) = court();
        r.lesser_rings = [Some(1), Some(2), Some(3), Some(4)];
        r.end(1, Gone::Died);
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.lesser_rings[0], Some(6));
        assert_eq!(&r.lesser_rings[1..], &[Some(2), Some(3), Some(4)]);
        assert!(r.history.entries().iter().any(|e| matches!(
            e.what,
            Happened::LesserRingPassed {
                element: Element::Fire,
                old: 1,
                new: 6
            }
        )));
    }

    #[test]
    fn a_ring_the_colony_has_is_not_given_again() {
        let (mut r, f) = court();
        r.lesser_colony[0] = true;
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.lesser_rings[0], None);
        assert!(r.lesser_rings[1..].iter().all(Option::is_some));
        r.lesser_rings[1] = Some(2);
        r.end(2, Gone::Died);
        r.lesser_colony[1] = true;
        keep_lesser_rings(&mut r, &f);
        assert_eq!(
            r.lesser_rings[1],
            Some(2),
            "no heir takes the colony's ring"
        );
    }

    #[test]
    fn no_elven_ruler_means_no_prince_to_give_to() {
        let (mut r, mut f) = court();
        f[0].folk = Folk::Men;
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.lesser_rings, [None; 4]);
    }
}
