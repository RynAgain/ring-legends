//! Arcane aptitude, the four schools and the check for whether a person
//! can cast. There are no spells yet: this is who may learn magic (see 05).

use crate::{Labors, PersonId, Rng, Skills};

const APTITUDE_SALT: u64 = 0x3c6e_f372_fe94_f82b;
/// One person in this many has aptitude.
pub const APTITUDE_ONE_IN: u64 = 30;
/// The foundation skill level every school asks for.
pub const FOUNDATION_LEVEL: u8 = 8;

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

/// The labor list has no Smithing, Masonry, Scholarship or Medicine, so
/// each is the labor that does that work: crafting, building, writing and
/// hunting (butchery).
pub const SCHOOLS: [SchoolDef; 4] = [
    SchoolDef {
        foundations: &[Labors::CRAFTING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::MINING, Labors::BUILDING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::WRITING, Labors::BUILDING],
        level: FOUNDATION_LEVEL,
    },
    SchoolDef {
        foundations: &[Labors::HUNTING],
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
}

/// Whether a person has aptitude: drawn from the person and the world
/// seed alone, so the same for colonists, migrants and history figures.
pub fn has_aptitude(world_seed: u64, person: PersonId) -> bool {
    let mut rng = Rng::mixed(world_seed ^ u64::from(person).rotate_left(33) ^ APTITUDE_SALT);
    rng.next_u64() % APTITUDE_ONE_IN == 0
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
        .unwrap_or((Labors::CRAFTING, 0));
    if have < def.level {
        blocks.push(CastBlock::Foundation {
            best,
            have,
            need: def.level,
        });
    }
    blocks
}
