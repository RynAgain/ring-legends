//! What a person is made of: eight attributes, six personality facets and
//! the foods and drinks they like (see 12 and 13).
//!
//! Nothing here is stored in the register. Each part is worked out from the
//! world seed, the person, their folk and their parents' own rolls, so the
//! same person always has the same mind. A citizen keeps a copy.
//!
//! Attributes and facets sit around 10, from 1 to 20. A folk shifts the
//! attributes by its steps (see 12). Half of each roll is the person's own
//! luck and half is the average of the parents' own luck.

use crate::{Folk, MaterialId, PersonId, Register, Rng, material};

const MIND_SALT: u64 = 0x5851_f42d_4c95_7f2d;
const MIDDLE: i32 = 10;
/// A word is told for a value this far or further from the middle.
const WORD_GAP: i32 = 4;
/// Own luck on an attribute, from minus this to this.
const ATTRIBUTE_LUCK: i32 = 4;
/// Own luck on a facet, from minus this to this.
const FACET_LUCK: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Attribute {
    Strength,
    Agility,
    Toughness,
    Endurance,
    Focus,
    Wits,
    Will,
    Presence,
}

impl Attribute {
    pub const ALL: [Attribute; 8] = [
        Attribute::Strength,
        Attribute::Agility,
        Attribute::Toughness,
        Attribute::Endurance,
        Attribute::Focus,
        Attribute::Wits,
        Attribute::Will,
        Attribute::Presence,
    ];

    /// The word for a low and a high value.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Attribute::Strength => ("weak", "strong"),
            Attribute::Agility => ("clumsy", "quick"),
            Attribute::Toughness => ("frail", "tough"),
            Attribute::Endurance => ("easily tired", "tireless"),
            Attribute::Focus => ("scatterbrained", "focused"),
            Attribute::Wits => ("slow-witted", "sharp"),
            Attribute::Will => ("weak-willed", "strong-willed"),
            Attribute::Presence => ("easy to overlook", "commanding"),
        }
    }
}

/// The folk's steps on each attribute, in [`Attribute::ALL`] order.
fn folk_steps(folk: Folk) -> [i32; 8] {
    match folk {
        Folk::Dwarf => [1, -2, 2, 1, 0, 0, 0, -2],
        Folk::Elf => [-2, 2, -2, 0, 2, 0, 0, 0],
        Folk::HalfElf => [-1, 1, -1, 0, 1, 0, 0, 0],
        Folk::Orc => [2, 0, 1, 2, -2, -2, 0, -1],
        Folk::Goblin => [-2, 2, -1, 0, 0, 2, -1, 0],
        _ => [0; 8],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Facet {
    Temper,
    Courage,
    Sociability,
    Diligence,
    Greed,
    Curiosity,
}

impl Facet {
    pub const ALL: [Facet; 6] = [
        Facet::Temper,
        Facet::Courage,
        Facet::Sociability,
        Facet::Diligence,
        Facet::Greed,
        Facet::Curiosity,
    ];

    /// The word for a low and a high value.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Facet::Temper => ("slow to anger", "quick to anger"),
            Facet::Courage => ("easily scared", "bold"),
            Facet::Sociability => ("keeps to themselves", "outgoing"),
            Facet::Diligence => ("idle", "hard-working"),
            Facet::Greed => ("generous", "greedy"),
            Facet::Curiosity => ("set in their ways", "curious"),
        }
    }
}

/// The folk's leanings on each facet (see 12, Temperament).
fn folk_leanings(folk: Folk) -> [i32; 6] {
    match folk {
        Folk::Dwarf => [2, 0, -1, 3, 1, -2],
        Folk::Elf => [-2, 0, -3, 0, -1, 2],
        Folk::HalfElf => [-1, 0, -1, 0, 0, 1],
        Folk::Orc => [4, 3, 0, 0, 0, -1],
        Folk::Goblin => [0, -3, 0, 0, 3, 3],
        _ => [0; 6],
    }
}

/// Foods and drinks a person may like.
pub const TASTES: [MaterialId; 10] = [
    material::MEAL,
    material::CURED,
    material::MEAT,
    material::SUNROOT,
    material::DIMCAP,
    material::BERRIES,
    material::APPLES,
    material::PEARS,
    material::BREW,
    material::WATER,
];

/// A taste in words, such as "likes brew".
fn taste_word(m: MaterialId) -> &'static str {
    match m {
        material::MEAL => "cooked meals",
        material::CURED => "cured meat",
        material::MEAT => "fresh meat",
        material::SUNROOT => "sunroot",
        material::DIMCAP => "dimcap",
        material::BERRIES => "berries",
        material::APPLES => "apples",
        material::PEARS => "pears",
        material::BREW => "brew",
        _ => "cool water",
    }
}

/// A person's own luck, before folk and parents are counted in.
struct Luck {
    attributes: [i32; 8],
    facets: [i32; 6],
    likes: [Option<usize>; 2],
}

impl Luck {
    fn of(seed: u64, person: PersonId) -> Luck {
        let mut rng = Rng::mixed(seed ^ u64::from(person).rotate_left(29) ^ MIND_SALT);
        let attributes = [(); 8].map(|_| rng.range_i32(-ATTRIBUTE_LUCK, ATTRIBUTE_LUCK + 1));
        let facets = [(); 6].map(|_| rng.range_i32(-FACET_LUCK, FACET_LUCK + 1));
        let first = rng.next_u64() as usize % TASTES.len();
        let second = (first + 1 + rng.next_u64() as usize % (TASTES.len() - 1)) % TASTES.len();
        let two = rng.chance(0.5);
        Luck {
            attributes,
            facets,
            likes: [Some(first), two.then_some(second)],
        }
    }
}

/// 1 or -1 for a value far enough above or below the middle to be told.
fn gap(value: i32) -> i8 {
    i8::from(value >= MIDDLE + WORD_GAP) - i8::from(value <= MIDDLE - WORD_GAP)
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Mind {
    attributes: [u8; 8],
    facets: [u8; 6],
    /// Indexes into [`TASTES`], plus one; 0 for none.
    likes: [u8; 2],
}

impl Mind {
    /// Everything in the middle and no tastes, for citizens off the register.
    pub fn plain() -> Mind {
        Mind {
            attributes: [MIDDLE as u8; 8],
            facets: [MIDDLE as u8; 6],
            likes: [0; 2],
        }
    }

    /// The mind of a person in the register.
    pub fn of(people: &Register, person: PersonId) -> Mind {
        let seed = people.seed;
        let p = people.get(person);
        let own = Luck::of(seed, person);
        let parents: Vec<Luck> = [p.mother, p.father]
            .into_iter()
            .flatten()
            .map(|id| Luck::of(seed, id))
            .collect();
        let inherit = |mine: i32, of: &dyn Fn(&Luck) -> i32| {
            if parents.is_empty() {
                return mine;
            }
            let theirs: i32 = parents.iter().map(of).sum::<i32>() / parents.len() as i32;
            (mine + theirs) / 2
        };
        let steps = folk_steps(p.folk);
        let attributes = std::array::from_fn(|i| {
            let luck = inherit(own.attributes[i], &|l| l.attributes[i]);
            (MIDDLE + steps[i] + luck).clamp(1, 20) as u8
        });
        let leanings = folk_leanings(p.folk);
        let facets = std::array::from_fn(|i| {
            let luck = inherit(own.facets[i], &|l| l.facets[i]);
            (MIDDLE + leanings[i] + luck).clamp(1, 20) as u8
        });
        let mut likes = own.likes;
        // Half of those with a parent like what the first parent likes.
        if let Some(parent) = parents.first()
            && own.attributes[0] % 2 == 0
        {
            likes[0] = parent.likes[0];
        }
        Mind {
            attributes,
            facets,
            likes: likes.map(|l| l.map_or(0, |i| i as u8 + 1)),
        }
    }

    #[cfg(test)]
    pub(crate) fn set_for_tests(&mut self, attribute: Attribute, to: u8) {
        self.attributes[attribute as usize] = to;
    }

    pub fn attribute(&self, attribute: Attribute) -> i32 {
        i32::from(self.attributes[attribute as usize])
    }

    pub fn facet(&self, facet: Facet) -> i32 {
        i32::from(self.facets[facet as usize])
    }

    /// Percent of the usual speed for work that leans on `attribute`: 2%
    /// for each point from the middle.
    pub fn speed(&self, attribute: Attribute) -> u32 {
        (100 + 2 * (self.attribute(attribute) - MIDDLE)) as u32
    }

    /// Damage after toughness: 4% less for each point above the middle,
    /// 4% more for each below, never less than 1.
    pub fn soften(&self, damage: u8) -> u8 {
        let scale = 100 - 4 * (self.attribute(Attribute::Toughness) - MIDDLE);
        (i32::from(damage) * scale / 100).clamp(1, 255) as u8
    }

    /// One tick in twenty a step takes a tick more or less, by agility.
    pub fn step_shift(&self, tick: u64) -> i32 {
        let agility = self.attribute(Attribute::Agility) - MIDDLE;
        let slot = (tick % 20) as i32;
        if slot < agility {
            -1
        } else if slot < -agility {
            1
        } else {
            0
        }
    }

    /// 1 or -1 when [`Mind::words`] tells of a high or a low `attribute`,
    /// otherwise 0.
    pub fn stands_out(&self, attribute: Attribute) -> i8 {
        gap(self.attribute(attribute))
    }

    /// The goods they like.
    pub fn likes(&self) -> impl Iterator<Item = MaterialId> + '_ {
        self.likes
            .iter()
            .filter(|&&l| l > 0)
            .map(|&l| TASTES[usize::from(l) - 1])
    }

    pub fn likes_good(&self, m: MaterialId) -> bool {
        // Every tier of meal is a cooked meal.
        let m = if material::meal_tier(m) > 0 {
            material::MEAL
        } else {
            m
        };
        self.likes().any(|l| l == m)
    }

    /// The marked attributes and facets in words, such as "strong, quick
    /// to anger", one line each for body, temper and tastes ("likes brew and
    /// pears"). Empty when nothing stands out.
    pub fn words(&self) -> String {
        let pick = |value: i32, (low, high): (&'static str, &'static str)| match gap(value) {
            1 => Some(high),
            -1 => Some(low),
            _ => None,
        };
        let body = Attribute::ALL
            .iter()
            .filter_map(|&a| pick(self.attribute(a), a.words()));
        let mood = Facet::ALL
            .iter()
            .filter_map(|&f| pick(self.facet(f), f.words()));
        let mut tastes: Vec<&str> = self.likes().map(taste_word).collect();
        // A parent's taste may be the one they had already.
        tastes.dedup();
        let likes = if tastes.is_empty() {
            String::new()
        } else {
            format!("likes {}", tastes.join(" and "))
        };
        let lines = [
            body.collect::<Vec<_>>().join(", "),
            mood.collect::<Vec<_>>().join(", "),
            likes,
        ];
        lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Mixes into the state hash.
    pub fn hash_word(&self) -> u64 {
        let mut h = 0u64;
        for &v in self
            .attributes
            .iter()
            .chain(&self.facets)
            .chain(&self.likes)
        {
            h = h.rotate_left(5) ^ u64::from(v);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_attribute_and_facet_has_its_words() {
        let attributes = [
            ("weak", "strong"),
            ("clumsy", "quick"),
            ("frail", "tough"),
            ("easily tired", "tireless"),
            ("scatterbrained", "focused"),
            ("slow-witted", "sharp"),
            ("weak-willed", "strong-willed"),
            ("easy to overlook", "commanding"),
        ];
        for (a, w) in Attribute::ALL.into_iter().zip(attributes) {
            assert_eq!(a.words(), w);
        }
        let facets = [
            ("slow to anger", "quick to anger"),
            ("easily scared", "bold"),
            ("keeps to themselves", "outgoing"),
            ("idle", "hard-working"),
            ("generous", "greedy"),
            ("set in their ways", "curious"),
        ];
        for (f, w) in Facet::ALL.into_iter().zip(facets) {
            assert_eq!(f.words(), w);
        }
    }

    #[test]
    fn folks_lean_their_own_way() {
        assert_eq!(folk_steps(Folk::Dwarf), [1, -2, 2, 1, 0, 0, 0, -2]);
        assert_eq!(folk_steps(Folk::Elf), [-2, 2, -2, 0, 2, 0, 0, 0]);
        assert_eq!(folk_steps(Folk::Orc), [2, 0, 1, 2, -2, -2, 0, -1]);
        assert_eq!(folk_steps(Folk::Goblin), [-2, 2, -1, 0, 0, 2, -1, 0]);
        assert_eq!(folk_steps(Folk::Men), [0; 8]);
        assert_eq!(folk_leanings(Folk::Dwarf), [2, 0, -1, 3, 1, -2]);
        assert_eq!(folk_leanings(Folk::Elf), [-2, 0, -3, 0, -1, 2]);
        assert_eq!(folk_leanings(Folk::Orc), [4, 3, 0, 0, 0, -1]);
        assert_eq!(folk_leanings(Folk::Goblin), [0, -3, 0, 0, 3, 3]);
        assert_eq!(folk_leanings(Folk::Men), [0; 6]);
    }

    #[test]
    fn every_taste_has_its_words() {
        let words = [
            "cooked meals",
            "cured meat",
            "fresh meat",
            "sunroot",
            "dimcap",
            "berries",
            "apples",
            "pears",
            "brew",
            "cool water",
        ];
        for (m, w) in TASTES.into_iter().zip(words) {
            assert_eq!(taste_word(m), w);
        }
    }

    type LuckRow = (Vec<i32>, Vec<i32>, [Option<usize>; 2]);

    fn golden_luck() -> Vec<LuckRow> {
        vec![
            (
                vec![4, 0, -4, -3, 2, 4, -1, 2],
                vec![-6, -2, 4, 0, 2, -2],
                [Some(1), None],
            ),
            (
                vec![4, 0, 3, -2, -1, 3, 1, 4],
                vec![-5, 5, -2, 3, 6, 2],
                [Some(9), Some(6)],
            ),
            (
                vec![2, -1, 3, 3, -2, 3, 0, -4],
                vec![-2, -1, -5, -3, -1, -6],
                [Some(6), Some(4)],
            ),
            (
                vec![-4, 2, 3, 4, -3, -2, -1, -1],
                vec![-4, 6, 2, -1, 3, -3],
                [Some(1), None],
            ),
            (
                vec![-4, -4, -3, 3, 4, -1, 0, 0],
                vec![5, -1, 5, -6, 2, 3],
                [Some(4), Some(1)],
            ),
            (
                vec![3, 4, 0, 4, -4, 2, 2, -3],
                vec![-4, -5, -5, -1, -1, 2],
                [Some(2), Some(5)],
            ),
        ]
    }

    const GOLDEN_MINDS: u64 = 13055116864254457851;

    fn luck_digest(l: &Luck) -> (Vec<i32>, Vec<i32>, [Option<usize>; 2]) {
        (l.attributes.to_vec(), l.facets.to_vec(), l.likes)
    }

    #[test]
    fn luck_is_fixed_by_seed_and_person() {
        let got: Vec<_> = [(7, 0), (7, 1), (7, 2), (99, 0), (99, 31), (1 << 40, 5)]
            .into_iter()
            .map(|(s, p)| luck_digest(&Luck::of(s, p)))
            .collect();
        assert_eq!(got, golden_luck());
    }

    #[test]
    fn luck_stays_in_range() {
        for p in 0..200 {
            let l = Luck::of(3, p);
            assert!(l.attributes.iter().all(|a| (-4..=4).contains(a)));
            assert!(l.facets.iter().all(|f| (-6..=6).contains(f)));
            let [first, second] = l.likes;
            assert_ne!(first, second);
        }
    }

    #[test]
    fn minds_are_fixed_by_the_register() {
        let reg = Register::lineage(7, 6);
        let mut sum = 0u64;
        for p in 0..reg.len().min(300) as PersonId {
            let m = Mind::of(&reg, p);
            assert!((1..=20).contains(&m.attribute(Attribute::Strength)));
            sum = sum.rotate_left(7) ^ m.hash_word();
        }
        assert_eq!(sum, GOLDEN_MINDS);
    }

    fn mind_with(attributes: [u8; 8], facets: [u8; 6], likes: [u8; 2]) -> Mind {
        Mind {
            attributes,
            facets,
            likes,
        }
    }

    #[test]
    fn a_folk_shifts_the_rolls_of_its_people() {
        for folk in [Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin] {
            let (reg, _) = Register::genesis(11, &[(folk, crate::Allegiance::Independent)]);
            for person in 0..8 {
                let mind = Mind::of(&reg, person);
                let luck = Luck::of(11, person);
                let (steps, leanings) = (folk_steps(folk), folk_leanings(folk));
                for (i, a) in Attribute::ALL.into_iter().enumerate() {
                    let want = (MIDDLE + steps[i] + luck.attributes[i]).clamp(1, 20);
                    assert_eq!(mind.attribute(a), want, "{folk:?} {person} {a:?}");
                }
                for (i, f) in Facet::ALL.into_iter().enumerate() {
                    let want = (MIDDLE + leanings[i] + luck.facets[i]).clamp(1, 20);
                    assert_eq!(mind.facet(f), want, "{folk:?} {person} {f:?}");
                }
            }
        }
    }

    #[test]
    fn toughness_softens_damage_four_percent_a_point() {
        let with = |toughness: u8| {
            let mut attributes = [10; 8];
            attributes[Attribute::Toughness as usize] = toughness;
            mind_with(attributes, [10; 6], [0; 2])
        };
        assert_eq!(with(10).soften(100), 100);
        assert_eq!(with(14).soften(100), 84);
        assert_eq!(with(6).soften(100), 116);
        assert_eq!(with(20).soften(2), 1, "never less than 1");
    }

    #[test]
    fn agility_shifts_some_steps_in_twenty() {
        let with = |agility: u8| {
            let mut attributes = [10; 8];
            attributes[Attribute::Agility as usize] = agility;
            mind_with(attributes, [10; 6], [0; 2])
        };
        for tick in 0..60u64 {
            let slot = tick % 20;
            assert_eq!(with(10).step_shift(tick), 0);
            assert_eq!(
                with(14).step_shift(tick),
                if slot < 4 { -1 } else { 0 },
                "{tick}"
            );
            assert_eq!(
                with(7).step_shift(tick),
                if slot < 3 { 1 } else { 0 },
                "{tick}"
            );
            assert_eq!(
                with(20).step_shift(tick),
                if slot < 10 { -1 } else { 0 },
                "{tick}"
            );
            assert_eq!(
                with(1).step_shift(tick),
                if slot < 9 { 1 } else { 0 },
                "{tick}"
            );
        }
    }

    #[test]
    fn likes_list_the_tastes_that_are_set() {
        let none = Mind::plain();
        assert_eq!(none.likes().count(), 0);
        let one = mind_with([10; 8], [10; 6], [0, 10]);
        assert_eq!(one.likes().collect::<Vec<_>>(), [material::WATER]);
        let two = mind_with([10; 8], [10; 6], [1, 10]);
        assert_eq!(
            two.likes().collect::<Vec<_>>(),
            [material::MEAL, material::WATER]
        );
        assert!(two.likes_good(material::MEAL));
        assert!(two.likes_good(material::WATER));
        assert!(!two.likes_good(material::BREW));
        assert!(!none.likes_good(material::MEAL));
    }

    #[test]
    fn words_tell_what_stands_out() {
        assert_eq!(Mind::plain().words(), "");
        let mut attributes = [10; 8];
        attributes[0] = 14;
        attributes[1] = 6;
        attributes[2] = 13;
        attributes[3] = 7;
        let mut facets = [10; 6];
        facets[0] = 14;
        facets[1] = 6;
        facets[2] = 13;
        facets[3] = 7;
        let mind = mind_with(attributes, facets, [1, 10]);
        assert_eq!(
            mind.words(),
            "strong, clumsy\nquick to anger, easily scared\nlikes cooked meals and cool water"
        );
        let only_body = mind_with(attributes, [10; 6], [0; 2]);
        assert_eq!(only_body.words(), "strong, clumsy");
        let only_likes = mind_with([10; 8], [10; 6], [3, 0]);
        assert_eq!(only_likes.words(), "likes fresh meat");
        let only_mood = mind_with([10; 8], facets, [0; 2]);
        assert_eq!(only_mood.words(), "quick to anger, easily scared");
    }

    #[test]
    fn every_meal_tier_is_a_cooked_meal_to_a_mind_that_likes_them() {
        let fan = mind_with([10; 8], [10; 6], [1, 10]);
        for m in material::MEALS {
            assert!(fan.likes_good(m), "{m}");
        }
        assert!(!fan.likes_good(material::MEAT));
        assert!(!fan.likes_good(material::BASE_FOOD));
        let other = mind_with([10; 8], [10; 6], [0, 10]);
        for m in material::MEALS {
            assert!(!other.likes_good(m), "{m}");
        }
        assert!(other.likes_good(material::WATER));
    }
}
