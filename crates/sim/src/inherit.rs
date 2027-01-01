//! Who comes after someone, by Ryan's rule: the eldest child; else the next
//! of kin; else, in time, an orphan is adopted or another house is raised.
//! Used for the rings of the elements, and meant for seats too (#241). The
//! caller says who fits, such as "has no ring yet".

use crate::Rng;
use crate::people::{Allegiance, Folk, Home, LifeStage, PersonId, Register};
use crate::settlement::FactionId;

/// Years with no kin before anyone from outside the family is looked for.
pub(crate) const RAISE_AFTER: i32 = 10;

/// Everyone's children, read from the register in one pass.
pub(crate) struct Kin {
    children: Vec<Vec<PersonId>>,
}

impl Kin {
    pub(crate) fn of(people: &Register) -> Kin {
        let mut children = vec![Vec::new(); people.len()];
        for id in 0..people.len() as PersonId {
            for parent in people.get(id).parents() {
                children[parent as usize].push(id);
            }
        }
        Kin { children }
    }

    fn of_all<'a>(&'a self, of: &'a [PersonId]) -> impl Iterator<Item = PersonId> + 'a {
        of.iter()
            .flat_map(|&p| self.children[p as usize].iter().copied())
    }

    /// Nearest kin of `dead` who lives and `fits`: children, brothers and
    /// sisters, their children, parents, cousins; the eldest of the first
    /// of these that has anyone.
    pub(crate) fn nearest(
        &self,
        people: &Register,
        dead: PersonId,
        fits: &impl Fn(PersonId) -> bool,
    ) -> Option<PersonId> {
        let eldest = |kin: Vec<PersonId>| {
            kin.into_iter()
                .filter(|&c| {
                    let p = people.get(c);
                    c != dead && p.alive() && !p.demon && fits(c)
                })
                .min_by_key(|&c| (people.get(c).born, c))
        };
        let parents: Vec<PersonId> = people.get(dead).parents().collect();
        let siblings: Vec<PersonId> = self.of_all(&parents).filter(|&c| c != dead).collect();
        let cousins = || {
            let grandparents: Vec<PersonId> = parents
                .iter()
                .flat_map(|&p| people.get(p).parents())
                .collect();
            let uncles: Vec<PersonId> = self
                .of_all(&grandparents)
                .filter(|c| !parents.contains(c))
                .collect();
            self.of_all(&uncles).collect()
        };
        eldest(self.children[dead as usize].clone())
            .or_else(|| eldest(siblings.clone()))
            .or_else(|| eldest(self.of_all(&siblings).collect()))
            .or_else(|| eldest(parents.clone()))
            .or_else(|| eldest(cousins()))
    }
}

/// Who comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Successor {
    Kin(PersonId),
    /// An elven orphan of no kin, adopted.
    Adopted(PersonId),
    /// A grown elf of no kin, whose house is raised to nobility.
    Raised(PersonId),
    /// Nobody yet.
    Wait,
}

/// Who comes after `dead`, gone `years` ago. Someone from outside the
/// family is an elf of `realm` when it has one who fits, else of anywhere.
pub(crate) fn successor(
    people: &Register,
    kin: &Kin,
    dead: PersonId,
    years: i32,
    realm: Option<FactionId>,
    fits: impl Fn(PersonId) -> bool,
    rng: &mut Rng,
) -> Successor {
    if let Some(next) = kin.nearest(people, dead, &fits) {
        return Successor::Kin(next);
    }
    if years < RAISE_AFTER {
        return Successor::Wait;
    }
    let year = people.year;
    let mut orphans = Vec::new();
    let mut grown = Vec::new();
    for id in 0..people.len() as PersonId {
        let p = people.get(id);
        let elvish = matches!(p.folk, Folk::Elf | Folk::HalfElf);
        if !elvish || !p.alive() || p.demon || p.home == Home::Colony || !fits(id) {
            continue;
        }
        let child = p.stage(year) < LifeStage::Adult;
        if child && p.parents().next().is_some() && p.parents().all(|q| !people.get(q).alive()) {
            orphans.push(id);
        } else if !child && p.folk == Folk::Elf {
            grown.push(id);
        }
    }
    for from in [&mut orphans, &mut grown] {
        let of_realm: Vec<PersonId> = from
            .iter()
            .copied()
            .filter(|&id| {
                realm.is_some_and(|f| people.get(id).allegiance == Allegiance::Faction(f))
            })
            .collect();
        if !of_realm.is_empty() {
            *from = of_realm;
        }
    }
    let mut pick = |from: &[PersonId]| from[rng.range_i32(0, from.len() as i32) as usize];
    match (orphans.is_empty(), grown.is_empty()) {
        (false, _) => Successor::Adopted(pick(&orphans)),
        (true, false) => Successor::Raised(pick(&grown)),
        (true, true) => Successor::Wait,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::{Gone, Person, Sex};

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

    /// 0 has children 1 and 2; 1 is the dead one, with children 3 and 4; 2
    /// has child 5; 6 is a sister of 0 with child 7; 8 is no kin.
    fn family() -> Register {
        let elf = |born, mother| person(Folk::Elf, born, mother);
        let mut r = Register::of_people(vec![
            elf(-900, Some(9)),
            elf(-600, Some(0)),
            elf(-590, Some(0)),
            elf(-300, Some(1)),
            elf(-310, Some(1)),
            elf(-400, Some(2)),
            elf(-880, Some(9)),
            elf(-500, Some(6)),
            elf(-700, None),
            elf(-1500, None),
        ]);
        r.year = 0;
        for gone in [9, 1] {
            r.end(gone, Gone::Died);
        }
        r
    }

    fn next(r: &Register, years: i32, taken: &[PersonId]) -> Successor {
        let kin = Kin::of(r);
        let fits = |p| !taken.contains(&p);
        successor(r, &kin, 1, years, Some(0), fits, &mut Rng::new(1))
    }

    #[test]
    fn the_eldest_child_then_the_kin_in_turn() {
        let r = family();
        let mut taken = Vec::new();
        // Children by age, brother, brother's child, parent, cousin.
        for want in [4, 3, 2, 5, 0, 7] {
            assert_eq!(next(&r, 0, &taken), Successor::Kin(want), "after {taken:?}");
            taken.push(want);
        }
        assert_eq!(next(&r, 0, &taken), Successor::Wait);
    }

    #[test]
    fn with_no_kin_someone_else_is_taken_only_after_some_years() {
        let mut r = family();
        let kin = [4, 3, 2, 5, 0, 7];
        for id in kin {
            r.end(id, Gone::Died);
        }
        assert_eq!(next(&r, RAISE_AFTER - 1, &[]), Successor::Wait);
        // 6 and 8 are grown elves who are not kin (6 is only an aunt).
        let raised = next(&r, RAISE_AFTER, &[]);
        assert!(matches!(raised, Successor::Raised(6 | 8)), "{raised:?}");
        assert_eq!(next(&r, RAISE_AFTER, &[6]), Successor::Raised(8));
        assert_eq!(next(&r, RAISE_AFTER, &[6, 8]), Successor::Wait);
    }

    #[test]
    fn an_orphan_is_adopted_before_a_house_is_raised() {
        let mut r = family();
        for id in [4, 3, 2, 5, 0, 7] {
            r.end(id, Gone::Died);
        }
        // A child of the dead cousin line's stranger: no living parent, no kin.
        let mut people: Vec<Person> = (0..r.len() as PersonId).map(|i| r.get(i).clone()).collect();
        people.push(person(Folk::Elf, -2000, None));
        people.push(person(Folk::Elf, -5, Some(10)));
        let mut r = Register::of_people(people);
        r.year = 0;
        r.end(10, Gone::Died);
        assert_eq!(next(&r, RAISE_AFTER, &[]), Successor::Adopted(11));
    }
}
