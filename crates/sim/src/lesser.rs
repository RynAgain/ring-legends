//! The lesser rings of the elements (see 05). Every child of a living elven
//! ruler has one of fire, water, earth or air made for them, at birth or
//! when the parent is crowned. It is kept for them until they are grown and
//! goes by Ryan's rule when they die (see `inherit.rs`). A holder who falls
//! in battle may be robbed of it by the winners. A holder who joins the
//! colony brings it as a magic ring item (see `world/ring_world.rs`); the
//! register then marks it as the colony's and history leaves it where it is.

use std::collections::BTreeSet;

use crate::grievance::Grievance;
use crate::history::Happened;
use crate::inherit::{Kin, RAISE_AFTER, Successor, successor};
use crate::people::{Allegiance, Folk, Home, PersonId, Register};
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

/// Where a ring is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RingHands {
    Held(PersonId),
    /// Its last holder left no kin to take it.
    Waiting {
        last: PersonId,
        since: i32,
    },
    /// The colony has it as an item; this is who brought it.
    Colony(PersonId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LesserRing {
    pub element: Element,
    /// What it does when worn, rolled when it was made.
    pub magic: Magic,
    pub made_for: PersonId,
    pub made: i32,
    pub hands: RingHands,
    /// The realm it was taken from in battle, until that realm wins it back.
    pub taken_from: Option<FactionId>,
}

impl LesserRing {
    pub fn holder(&self) -> Option<PersonId> {
        match self.hands {
            RingHands::Held(p) => Some(p),
            _ => None,
        }
    }
}

/// The lesser rings are forged at tier three: two traits, no spell.
const RING_TIERS: [u8; 3] = [3, 3, 3];

const MAKE_SALT: u64 = 0x1e55_e2a1_9b0c_77d3;
const NEXT_SALT: u64 = 0x1e55_70ad_0f7e_2b85;
const LOOT_SALT: u64 = 0x1e55_1007_ba77_1e5d;
/// The chance a ring, a lesser one or the First Star, is taken from a holder
/// who falls on the losing side of a battle.
pub(crate) const LOOT_ODDS: f32 = 0.5;

/// What the last look at the rings saw: the year, how many are in the
/// register, the rulers and where each ring was. Not saved, and no part of
/// the register's value.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seen(Option<(i32, usize, Vec<PersonId>, Vec<RingHands>)>);

impl PartialEq for Seen {
    fn eq(&self, _: &Seen) -> bool {
        true
    }
}

impl Eq for Seen {}

impl std::hash::Hash for Seen {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

fn seen(people: &Register, factions: &[Faction]) -> Seen {
    Seen(Some((
        people.year,
        people.len(),
        crate::rule::rulers(factions),
        people.rings.iter().map(|r| r.hands).collect(),
    )))
}

/// Makes the rings that are due, then passes on those whose holders are
/// gone. Run with the succession, so it is the same in worldgen and play.
/// Most days nothing can have changed, and it stops early: a ring comes due,
/// and an heir to a waiting one appears, only with a birth, a crowning, a new
/// year or a ring changing hands.
pub(crate) fn keep_lesser_rings(people: &mut Register, factions: &[Faction]) {
    // A dead holder is seen to at once. Past the wait, any death may leave
    // an orphan to adopt, so that ring is looked at every time.
    let loose = people.rings.iter().any(|r| match r.hands {
        RingHands::Held(h) => !people.get(h).alive(),
        RingHands::Waiting { since, .. } => people.year - since >= RAISE_AFTER,
        RingHands::Colony(_) => false,
    });
    let now = seen(people, factions);
    if !loose && people.rings_seen.0 == now.0 {
        return;
    }
    make_rings(people, factions);
    pass_rings(people);
    people.rings_seen = seen(people, factions);
}

/// A ring for every child of a living elven ruler who never had one made.
fn make_rings(people: &mut Register, factions: &[Faction]) {
    let rulers: Vec<(FactionId, PersonId)> = (0..)
        .zip(factions)
        .filter(|(_, f)| f.folk == Folk::Elf)
        .filter_map(|(id, f)| Some((id, f.ruler?)))
        .filter(|&(_, r)| {
            (r as usize) < people.len() && people.get(r).alive() && !people.get(r).demon
        })
        .collect();
    if rulers.is_empty() {
        return;
    }
    let made: BTreeSet<PersonId> = people.rings.iter().map(|r| r.made_for).collect();
    let year = people.year;
    let mut due = Vec::new();
    for child in 0..people.len() as PersonId {
        let c = people.get(child);
        if !c.alive() || c.demon || !matches!(c.folk, Folk::Elf | Folk::HalfElf) {
            continue;
        }
        let parent = c
            .parents()
            .find_map(|p| rulers.iter().find(|&&(_, r)| r == p));
        if let Some(&(realm, _)) = parent
            && !made.contains(&child)
        {
            due.push((realm, child));
        }
    }
    for (realm, child) in due {
        let mut rng = Rng::mixed(people.seed ^ MAKE_SALT ^ u64::from(child).rotate_left(24));
        let element = Element::ALL[rng.range_i32(0, 4) as usize];
        let magic = Magic::from_tiers(RING_TIERS, rng.next_u64());
        let ring = people.rings.len() as u32;
        people.rings.push(LesserRing {
            element,
            magic,
            made_for: child,
            made: year,
            hands: RingHands::Held(child),
            taken_from: None,
        });
        let traits = magic.traits.map(|t| t.map(|t| t.0));
        people.history.push(
            year,
            Happened::RingForged {
                ring,
                element,
                realm,
                child,
                traits,
            },
        );
    }
}

/// Gives each ring of a dead holder to the next of kin who has none, and one
/// long without kin to an orphan or a new house.
fn pass_rings(people: &mut Register) {
    let year = people.year;
    let loose = |people: &Register, r: &LesserRing| match r.hands {
        RingHands::Held(h) => !people.get(h).alive(),
        RingHands::Waiting { .. } => true,
        RingHands::Colony(_) => false,
    };
    let due: Vec<usize> = (0..people.rings.len())
        .filter(|&i| loose(people, &people.rings[i]))
        .collect();
    if due.is_empty() {
        return;
    }
    let kin = Kin::of(people);
    let mut holding: BTreeSet<PersonId> = people
        .rings
        .iter()
        .filter_map(|r| match r.hands {
            RingHands::Held(h) | RingHands::Colony(h) => Some(h),
            RingHands::Waiting { .. } => None,
        })
        .collect();
    for i in due {
        let was = people.rings[i];
        let (old, since) = match was.hands {
            RingHands::Held(h) => (h, year),
            RingHands::Waiting { last, since } => (last, since),
            RingHands::Colony(_) => continue,
        };
        let realm_of = |p: PersonId| match people.get(p).allegiance {
            Allegiance::Faction(f) => Some(f),
            _ => None,
        };
        let realm = realm_of(old).or_else(|| realm_of(was.made_for));
        let mut rng = Rng::mixed(people.seed ^ NEXT_SALT ^ (year as u64) << 24 ^ i as u64);
        let next = successor(
            people,
            &kin,
            old,
            year - since,
            realm,
            |p| !holding.contains(&p),
            &mut rng,
        );
        let (ring, element, made_for) = (i as u32, was.element, was.made_for);
        let waited = matches!(was.hands, RingHands::Waiting { .. });
        let (new, what) = match next {
            Successor::Kin(new) => (
                Some(new),
                Some(Happened::RingHandedDown {
                    ring,
                    element,
                    made_for,
                    old,
                    new,
                }),
            ),
            Successor::Adopted(new) | Successor::Raised(new) => (
                Some(new),
                Some(Happened::RingTakenUp {
                    ring,
                    element,
                    made_for,
                    old,
                    new,
                    adopted: matches!(next, Successor::Adopted(_)),
                }),
            ),
            Successor::Wait => (
                None,
                (!waited).then_some(Happened::RingWithoutHeir {
                    ring,
                    element,
                    made_for,
                    old,
                }),
            ),
        };
        people.rings[i].hands = match new {
            Some(new) => RingHands::Held(new),
            None => RingHands::Waiting { last: old, since },
        };
        holding.extend(new);
        if let Some(what) = what {
            people.history.push(year, what);
        }
    }
}

/// After a battle: each ring of a holder who fell on the losing side, the
/// First Star too, may go to the winners' ruler. Called before the dead
/// ruler's heir is seated, who would else take the Star.
pub(crate) fn loot(
    people: &mut Register,
    factions: &[Faction],
    fallen: &[PersonId],
    winner: FactionId,
    loser: FactionId,
) {
    let Some(taker) = factions[usize::from(winner)].ruler.filter(|&r| {
        (r as usize) < people.len()
            && people.get(r).alive()
            && people.get(r).home != Home::Colony
            && !fallen.contains(&r)
    }) else {
        return;
    };
    let year = people.year;
    let seed = people.seed;
    let taken =
        |what: u64| Rng::mixed(seed ^ LOOT_SALT ^ (year as u64) << 24 ^ what).chance(LOOT_ODDS);
    for i in 0..people.rings.len() {
        let was = people.rings[i];
        let Some(old) = was.holder().filter(|h| fallen.contains(h)) else {
            continue;
        };
        if !taken(i as u64 + 1) {
            continue;
        }
        let won_back = was.taken_from == Some(winner);
        people.rings[i].hands = RingHands::Held(taker);
        // The realm it was first taken from, until that realm has it back.
        people.rings[i].taken_from = (!won_back).then_some(was.taken_from.unwrap_or(loser));
        if !won_back {
            let what = Grievance::Ring { ring: i as u32 };
            people.feuds.note(loser, Some(winner), what, year);
        }
        people.history.push(
            year,
            Happened::RingLooted {
                ring: i as u32,
                element: was.element,
                made_for: was.made_for,
                old,
                new: taker,
                realm: winner,
                won_back,
            },
        );
    }
    let Some(old) = people
        .ring
        .filter(|h| fallen.contains(h) && !people.ring_lost && !people.ring_colony)
    else {
        return;
    };
    if !taken(0) {
        return;
    }
    // Taken from the winner, if the first taking since it was last won
    // back was from them.
    let won_back = people
        .history
        .entries()
        .iter()
        .rev()
        .filter_map(|e| match e.what {
            Happened::StarTaken { from, won_back, .. } => Some((from, won_back)),
            _ => None,
        })
        .take_while(|&(_, back)| !back)
        .last()
        .is_some_and(|(from, _)| from == winner);
    people.ring = Some(taker);
    if !won_back {
        people
            .feuds
            .note(loser, Some(winner), Grievance::Star, year);
    }
    people.history.push(
        year,
        Happened::StarTaken {
            old,
            new: taker,
            realm: winner,
            from: loser,
            won_back,
        },
    );
}

impl Register {
    /// The four single rings of saves before the list become its first
    /// rings, at the index of their element, each where it was.
    pub(crate) fn adopt_old_rings(&mut self) {
        for (i, element) in Element::ALL.into_iter().enumerate() {
            let Some(magic) = self.old_magic[i] else {
                continue;
            };
            if self.rings.len() != i {
                continue;
            }
            let given = self.history.entries().iter().find_map(|e| match e.what {
                Happened::LesserRingGiven { element: g, to, .. } if g == element => {
                    Some((to, e.year))
                }
                _ => None,
            });
            let lost = self
                .history
                .entries()
                .iter()
                .rev()
                .find_map(|e| match e.what {
                    Happened::LesserRingLost { element: g, old } if g == element => Some(old),
                    _ => None,
                });
            let holder = self.old_rings[i];
            let Some((made_for, made)) = given.or(holder.or(lost).map(|p| (p, self.year))) else {
                continue;
            };
            let hands = match holder {
                Some(h) if self.old_colony[i] => RingHands::Colony(h),
                Some(h) => RingHands::Held(h),
                None => RingHands::Waiting {
                    last: lost.unwrap_or(made_for),
                    since: self.year,
                },
            };
            self.rings.push(LesserRing {
                element,
                magic,
                made_for,
                made,
                hands,
                taken_from: None,
            });
        }
        self.old_rings = [None; 4];
        self.old_magic = [None; 4];
        self.old_colony = [false; 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{Gone, Person, Sex};
    use crate::settlement::SuccessionLaw;

    fn person(folk: Folk, born: i32, mother: Option<PersonId>) -> Person {
        Person {
            given: "T".into(),
            family: "T".into(),
            sex: Sex::Female,
            folk,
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

    fn realm(folk: Folk, ruler: PersonId) -> Faction {
        Faction {
            name: "Realm".into(),
            folk,
            towns: vec![0],
            ruler: Some(ruler),
            law: SuccessionLaw::Bloodline,
            named_heir: None,
        }
    }

    /// 0 rules the elves, with grown children 1 and 2, a baby 3 and a
    /// half-elf 4; 5 is a child of 1; 6 rules the men.
    fn court() -> (Register, Vec<Faction>) {
        let mut r = Register::of_people(vec![
            person(Folk::Elf, -2000, None),
            person(Folk::Elf, -500, Some(0)),
            person(Folk::Elf, -490, Some(0)),
            person(Folk::Elf, 0, Some(0)),
            person(Folk::HalfElf, -40, Some(0)),
            person(Folk::Elf, -100, Some(1)),
            person(Folk::Men, -30, None),
        ]);
        r.year = 0;
        r.seed = 11;
        (r, vec![realm(Folk::Elf, 0), realm(Folk::Men, 6)])
    }

    fn holders(r: &Register) -> Vec<Option<PersonId>> {
        r.rings.iter().map(LesserRing::holder).collect()
    }

    fn said(r: &Register, is: impl Fn(&Happened) -> bool) -> usize {
        r.history.entries().iter().filter(|e| is(&e.what)).count()
    }

    #[test]
    fn every_child_of_an_elven_ruler_has_a_ring_made_once() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        assert_eq!(holders(&r), [Some(1), Some(2), Some(3), Some(4)]);
        assert!(r.rings.iter().all(|ring| ring.magic.traits[1].is_some()));
        assert_eq!(said(&r, |h| matches!(h, Happened::RingForged { .. })), 4);
        let before = r.history.len();
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.history.len(), before);
        let child = r.birth(0, None, &mut Rng::new(1));
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.rings[4].made_for, child, "at birth");
    }

    #[test]
    fn a_parent_crowned_later_has_rings_made_for_the_children_then() {
        let (mut r, mut f) = court();
        keep_lesser_rings(&mut r, &f);
        f[0].ruler = Some(1);
        r.year = 30;
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.rings.len(), 5);
        assert_eq!((r.rings[4].made_for, r.rings[4].made), (5, 30));
    }

    #[test]
    fn a_ring_goes_to_a_child_then_to_kin_who_has_none() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        let magic = r.rings[0].magic;
        r.end(1, Gone::Died);
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.rings[0].holder(), Some(5), "the child");
        assert_eq!(r.rings[0].magic, magic);
        r.end(5, Gone::Died);
        keep_lesser_rings(&mut r, &f);
        // 5 has no kin by the rule: a grandparent is not among them.
        assert_eq!(r.rings[0].holder(), None);
        assert_eq!(
            said(&r, |h| matches!(h, Happened::RingHandedDown { .. })),
            1
        );
        assert_eq!(
            said(&r, |h| matches!(h, Happened::RingWithoutHeir { .. })),
            1
        );
    }

    #[test]
    fn a_ring_with_no_kin_waits_and_is_then_taken_up() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        for id in [0, 2, 3, 4, 5, 1] {
            r.end(id, Gone::Died);
        }
        let mut people: Vec<Person> = (0..r.len() as PersonId).map(|i| r.get(i).clone()).collect();
        people.push(person(Folk::Elf, -300, None));
        let rings = r.rings.clone();
        let mut r = Register::of_people(people);
        r.year = 0;
        r.rings = rings;
        for year in 0..RAISE_AFTER {
            r.year = year;
            keep_lesser_rings(&mut r, &f);
        }
        assert!(holders(&r).iter().all(Option::is_none));
        assert_eq!(
            said(&r, |h| matches!(h, Happened::RingWithoutHeir { .. })),
            4
        );
        r.year = RAISE_AFTER;
        keep_lesser_rings(&mut r, &f);
        // One new house takes one ring: it then has one.
        assert_eq!(holders(&r).iter().flatten().count(), 1);
        assert_eq!(
            said(&r, |h| matches!(
                h,
                Happened::RingTakenUp {
                    new: 7,
                    adopted: false,
                    ..
                }
            )),
            1
        );
    }

    #[test]
    fn the_colony_keeps_a_ring_whose_bringer_dies() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        r.rings[0].hands = RingHands::Colony(1);
        r.end(1, Gone::Died);
        keep_lesser_rings(&mut r, &f);
        assert_eq!(r.rings[0].hands, RingHands::Colony(1));
    }

    /// A year in which the winners do, or do not, take a holder's ring.
    fn year_of(r: &Register, what: u64, takes: bool) -> i32 {
        (1..200)
            .find(|&y| {
                Rng::mixed(r.seed ^ LOOT_SALT ^ (y as u64) << 24 ^ what).chance(LOOT_ODDS) == takes
            })
            .expect("some year of each")
    }

    #[test]
    fn a_ring_taken_in_battle_goes_to_the_winning_ruler_and_can_be_won_back() {
        let (mut r, f) = court();
        keep_lesser_rings(&mut r, &f);
        r.year = year_of(&r, 1, false);
        loot(&mut r, &f, &[1], 1, 0);
        assert_eq!(r.rings[0].holder(), Some(1), "not this time");
        r.year = year_of(&r, 1, true);
        loot(&mut r, &f, &[1], 1, 0);
        assert_eq!(r.rings[0].holder(), Some(6));
        assert_eq!(r.rings[0].taken_from, Some(0));
        r.year = year_of(&r, 1, true);
        loot(&mut r, &f, &[6], 0, 1);
        assert_eq!(r.rings[0].holder(), Some(0));
        assert_eq!(r.rings[0].taken_from, None);
        assert_eq!(
            said(&r, |h| matches!(
                h,
                Happened::RingLooted { won_back: true, .. }
            )),
            1
        );
    }

    #[test]
    fn a_ring_taken_twice_still_goes_back_to_the_first_realm() {
        let (mut r, mut f) = court();
        f.push(realm(Folk::Men, 5));
        keep_lesser_rings(&mut r, &f);
        r.ring = Some(0);
        for (fallen, winner, loser, holder) in [([1, 0], 1, 0, 6), ([6, 6], 2, 1, 5)] {
            r.year = year_of(&r, 1, true);
            loot(&mut r, &f, &fallen[..1], winner, loser);
            assert_eq!(r.rings[0].holder(), Some(holder));
            assert_eq!(r.rings[0].taken_from, Some(0));
            r.year = year_of(&r, 0, true);
            loot(&mut r, &f, &fallen[1..], winner, loser);
            assert_eq!(r.ring, Some(holder));
        }
        r.year = year_of(&r, 1, true);
        loot(&mut r, &f, &[5], 0, 2);
        r.year = year_of(&r, 0, true);
        loot(&mut r, &f, &[5], 0, 2);
        assert_eq!(r.rings[0].taken_from, None);
        let back = |h: &Happened| {
            matches!(
                h,
                Happened::RingLooted { won_back: true, .. }
                    | Happened::StarTaken { won_back: true, .. }
            )
        };
        assert_eq!(said(&r, back), 2, "the ring and the Star");
    }

    #[test]
    fn the_first_star_is_taken_the_same_way() {
        let (mut r, f) = court();
        r.ring = Some(0);
        r.weigh_star(&f);
        r.year = year_of(&r, 0, true);
        loot(&mut r, &f, &[3], 1, 0);
        assert_eq!(r.ring, Some(0), "its holder did not fall");
        loot(&mut r, &f, &[0], 1, 0);
        assert_eq!(r.ring, Some(6));
        r.weigh_star(&f);
        r.weigh_star(&f);
        r.year = year_of(&r, 0, true);
        loot(&mut r, &f, &[6], 0, 1);
        assert_eq!(r.ring, Some(0));
        r.weigh_star(&f);
        r.weigh_star(&f);
        assert_eq!(said(&r, |h| matches!(h, Happened::BlessingLost { .. })), 1);
        assert_eq!(said(&r, |h| matches!(h, Happened::BlessingBack { .. })), 1);
        assert_eq!(
            said(&r, |h| matches!(
                h,
                Happened::StarTaken { won_back: true, .. }
            )),
            1
        );
    }
}
