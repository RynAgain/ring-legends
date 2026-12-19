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
        if agility > 0 && slot < agility {
            -1
        } else if agility < 0 && slot < -agility {
            1
        } else {
            0
        }
    }

    /// The goods they like.
    pub fn likes(&self) -> impl Iterator<Item = MaterialId> + '_ {
        self.likes
            .iter()
            .filter(|&&l| l > 0)
            .map(|&l| TASTES[usize::from(l) - 1])
    }

    pub fn likes_good(&self, m: MaterialId) -> bool {
        self.likes().any(|l| l == m)
    }

    /// The marked attributes and facets in words, such as "strong, quick
    /// to anger", one line each for body, temper and tastes ("likes brew and
    /// pears"). Empty when nothing stands out.
    pub fn words(&self) -> String {
        let pick = |value: i32, (low, high): (&'static str, &'static str)| {
            if value >= MIDDLE + WORD_GAP {
                Some(high)
            } else if value <= MIDDLE - WORD_GAP {
                Some(low)
            } else {
                None
            }
        };
        let body = Attribute::ALL
            .iter()
            .filter_map(|&a| pick(self.attribute(a), a.words()));
        let mood = Facet::ALL
            .iter()
            .filter_map(|&f| pick(self.facet(f), f.words()));
        let tastes: Vec<&str> = self.likes().map(taste_word).collect();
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
