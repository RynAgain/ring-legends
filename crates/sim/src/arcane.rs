//! Arcane aptitude, the four schools and the check for whether a person
//! can cast, and the five spells of each school (see 05).

use crate::{Labors, PersonId, Rng, Skills};

const APTITUDE_SALT: u64 = 0x3c6e_f372_fe94_f82b;
/// One person in this many has aptitude.
pub const APTITUDE_ONE_IN: u64 = 30;
/// The foundation skill level every school asks for.
pub const FOUNDATION_LEVEL: u8 = 10;

/// A school's def id, an index into [`SCHOOLS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SchoolId(pub u8);

pub const EMBERS: SchoolId = SchoolId(0);
pub const DEEPSTONE: SchoolId = SchoolId(1);
pub const WARDINGS: SchoolId = SchoolId(2);
pub const ROT: SchoolId = SchoolId(3);

pub struct SchoolDef {
    /// Casting needs the foundation level in any one of these labors.
    pub foundations: &'static [Labors],
    pub level: u8,
}

/// The labors that are each school's foundation: smithing, mining or
/// building, medicine or writing, and hunting (butchery) or medicine.
pub const SCHOOLS: [SchoolDef; 4] = [
    SchoolDef {
        foundations: &[Labors::SMITHING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::MINING, Labors::BUILDING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::MEDICINE, Labors::WRITING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::HUNTING, Labors::MEDICINE],
        level: FOUNDATION_LEVEL,
    },
];

impl SchoolId {
    pub const ALL: [SchoolId; 4] = [EMBERS, DEEPSTONE, WARDINGS, ROT];

    pub fn def(self) -> &'static SchoolDef {
        &SCHOOLS[usize::from(self.0)]
    }
}

/// Why a person cannot cast a school's magic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastBlock {
    NoAptitude,
    /// Arcane skill is still 0.
    NoArcaneSkill,
    /// No foundation labor of the school is at the level it asks for.
    Foundation {
        best: Labors,
        have: u8,
        need: u8,
    },
    /// The region's charge is spent.
    NoCharge,
    /// Strain is at its top.
    TooStrained,
    /// The caster has not learned the spell.
    NotLearned,
    /// No grave in reach to raise.
    NoGrave,
}

/// Whether a person has aptitude: drawn from the person and the world
/// seed alone, so the same for colonists, migrants and history figures.
pub fn has_aptitude(world_seed: u64, person: PersonId) -> bool {
    let mut rng = Rng::mixed(world_seed ^ u64::from(person).rotate_left(33) ^ APTITUDE_SALT);
    rng.next_u64().is_multiple_of(APTITUDE_ONE_IN)
}

/// Every reason `skills` cannot cast `school`; empty means it can.
pub fn cast_blocks(skills: &Skills, aptitude: bool, school: SchoolId) -> Vec<CastBlock> {
    let mut blocks = Vec::new();
    if !aptitude {
        blocks.push(CastBlock::NoAptitude);
    }
    if skills.arcane() == 0 {
        blocks.push(CastBlock::NoArcaneSkill);
    }
    let def = school.def();
    let (best, have) = def
        .foundations
        .iter()
        .map(|&l| (l, skills.level(l)))
        .max_by_key(|&(_, level)| level)
        .unwrap_or((Labors::SMITHING, 0));
    if have < def.level {
        blocks.push(CastBlock::Foundation {
            best,
            have,
            need: def.level,
        });
    }
    blocks
}

/// A spell's def id, an index into [`SPELLS`]: its school's five in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SpellId(pub u8);

pub const SPELLS_PER_SCHOOL: u8 = 5;
pub const SPELL_COUNT: usize = 20;

/// What a spell does. Every effect is on the tiles around the caster and
/// is carried out by an existing system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Citizens within `radius` feel warmed.
    Warm(i32),
    /// Citizens within `radius` feel safe under a warding.
    Ward(i32),
    /// Injuries within `radius` stop bleeding and are treated.
    Bind(i32),
    /// Injuries within `radius` mend a point; only broken bones when
    /// `breaks`.
    Mend { radius: i32, breaks: bool },
    /// The caster studies a trade.
    Practice(Labors),
    /// Wall within `radius` is ordered dug.
    Delve(i32),
    /// Fire within `radius` goes out.
    Quench(i32),
    /// Raiders within `radius` take `points` of `wound`.
    Smite {
        radius: i32,
        wound: crate::Wound,
        points: u8,
    },
    /// Plants within `radius` die, and the region takes `taint`.
    Wither { radius: i32, taint: u8 },
    /// The nearest grave within `radius` is raised as a thrall; the caster
    /// and the land take `taint`.
    Raise { radius: i32, taint: u8 },
    /// The region's corruption falls by this much.
    Cleanse(u8),
    /// Other citizens within `radius` shed this much strain.
    Ease { radius: i32, strain: u8 },
}

pub struct SpellDef {
    pub school: SchoolId,
    /// Charge it takes from the region's pool.
    pub charge: u16,
    /// Strain it builds in the caster.
    pub strain: u8,
    pub effect: Effect,
}

const fn spell(school: SchoolId, charge: u16, strain: u8, effect: Effect) -> SpellDef {
    SpellDef {
        school,
        charge,
        strain,
        effect,
    }
}

const fn smite(radius: i32, wound: crate::Wound, points: u8) -> Effect {
    Effect::Smite {
        radius,
        wound,
        points,
    }
}

pub const SPELLS: [SpellDef; SPELL_COUNT] = [
    spell(EMBERS, 1, 4, Effect::Warm(4)),
    spell(EMBERS, 1, 5, Effect::Bind(2)),
    spell(EMBERS, 1, 6, Effect::Practice(Labors::SMITHING)),
    spell(EMBERS, 2, 6, Effect::Quench(5)),
    spell(EMBERS, 2, 10, smite(3, crate::Wound::Burn, 2)),
    spell(DEEPSTONE, 1, 5, Effect::Delve(2)),
    spell(
        DEEPSTONE,
        1,
        6,
        Effect::Mend {
            radius: 3,
            breaks: true,
        },
    ),
    spell(DEEPSTONE, 1, 6, Effect::Practice(Labors::MINING)),
    spell(DEEPSTONE, 1, 6, Effect::Practice(Labors::BUILDING)),
    spell(DEEPSTONE, 2, 10, smite(3, crate::Wound::Break, 2)),
    spell(WARDINGS, 1, 4, Effect::Bind(3)),
    spell(
        WARDINGS,
        2,
        8,
        Effect::Mend {
            radius: 3,
            breaks: false,
        },
    ),
    spell(WARDINGS, 1, 5, Effect::Ward(6)),
    spell(WARDINGS, 2, 8, Effect::Cleanse(5)),
    spell(
        WARDINGS,
        2,
        6,
        Effect::Ease {
            radius: 3,
            strain: 5,
        },
    ),
    spell(
        ROT,
        1,
        5,
        Effect::Wither {
            radius: 3,
            taint: 0,
        },
    ),
    spell(ROT, 1, 8, smite(2, crate::Wound::Cut, 2)),
    spell(
        ROT,
        2,
        12,
        Effect::Raise {
            radius: 3,
            taint: 3,
        },
    ),
    spell(
        ROT,
        2,
        12,
        Effect::Wither {
            radius: 6,
            taint: 3,
        },
    ),
    spell(ROT, 2, 10, smite(5, crate::Wound::Cut, 1)),
];

impl SpellId {
    pub fn all() -> impl Iterator<Item = SpellId> {
        (0..SPELL_COUNT as u8).map(SpellId)
    }

    /// The `n`th spell of `school`, 0 to 4.
    pub fn of(school: SchoolId, n: u8) -> SpellId {
        SpellId(school.0 * SPELLS_PER_SCHOOL + n)
    }

    pub fn def(self) -> &'static SpellDef {
        &SPELLS[usize::from(self.0)]
    }

    pub fn school(self) -> SchoolId {
        self.def().school
    }
}

/// The spells a citizen has learned, one bit each.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Spells(u32);

impl Spells {
    pub fn knows(self, spell: SpellId) -> bool {
        self.0 >> spell.0 & 1 == 1
    }

    pub(crate) fn learn(&mut self, spell: SpellId) {
        self.0 |= 1 << spell.0;
    }

    /// The learned spells in def order.
    pub fn list(self) -> Vec<SpellId> {
        SpellId::all().filter(|&s| self.knows(s)).collect()
    }

    pub fn bits(self) -> u32 {
        self.0
    }
}
