//! Magic items: the material tier table, the twelve traits, and the rule
//! that an item's power is the lowest of its material, its maker's craft
//! and its maker's arcane skill (see 05).

use crate::{Labors, MaterialId, Rng, SchoolId, material as m};

const IMBUE_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

/// The most magic an item can hold. Tier 5 is held back for history.
pub const MAX_POWER: u8 = 4;

/// How much magic a material can hold, 0 for one that holds none.
pub fn material_tier(material: MaterialId) -> u8 {
    match material {
        _ if m::class(material) == m::WOOD => 1,
        m::COPPER_ORE | m::COPPER_BAR | m::TIN_BAR | m::BONE => 1,
        _ if m::class(material) == m::BEAST_BONE => 2,
        m::IRON_BAR | m::BRONZE_BAR | m::STEEL_BAR => 3,
        m::SILVER | m::AMETHYST | m::GARNET => 2,
        m::GOLD | m::METAL | m::SAPPHIRE | m::RUBY | m::DIAMOND => 3,
        _ if m::class(material) == m::DEMON_ASH => 3,
        m::SYLUVEL => 4,
        _ => 0,
    }
}

/// A craft skill level as a tier: 1-6 is 1, 7-11 is 2, 12-15 is 3, 16 and up
/// is 4.
pub fn craft_tier(level: u8) -> u8 {
    match level {
        0 => 0,
        1..7 => 1,
        7..12 => 2,
        12..16 => 3,
        _ => 4,
    }
}

/// An arcane skill level as a tier: 1-4 is 1, 5-9 is 2, 10-14 is 3, 15 and up
/// is 4.
pub fn arcane_tier(level: u8) -> u8 {
    match level {
        0 => 0,
        1..5 => 1,
        5..10 => 2,
        10..15 => 3,
        _ => 4,
    }
}

/// What holds an item's power down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Limiter {
    Material,
    Craft,
    Arcane,
}

impl Limiter {
    pub fn name(self) -> &'static str {
        match self {
            Limiter::Material => "material",
            Limiter::Craft => "craft skill",
            Limiter::Arcane => "arcane skill",
        }
    }
}

/// What a trait does for the one who wears the item, by the item's power.
/// What each does in the sim is in `world/charms.rs`; this is the def.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitEffect {
    /// Raises a labor skill.
    Skill(Labors),
    /// Raises fighting, which is no labor.
    Fighting,
    ResistCold,
    ResistFire,
    ResistRot,
    Mood,
    StrainRelief,
    Carry,
    Speed,
    Warding,
}

pub struct TraitDef {
    pub name: &'static str,
    pub effect: TraitEffect,
}

/// The twelve traits. A trait's strength is the item's power.
pub const TRAITS: [TraitDef; 12] = [
    TraitDef {
        name: "Smithing",
        effect: TraitEffect::Skill(Labors::SMITHING),
    },
    TraitDef {
        name: "Fighting",
        effect: TraitEffect::Fighting,
    },
    TraitDef {
        name: "Mining",
        effect: TraitEffect::Skill(Labors::MINING),
    },
    TraitDef {
        name: "Building",
        effect: TraitEffect::Skill(Labors::BUILDING),
    },
    TraitDef {
        name: "Cold ward",
        effect: TraitEffect::ResistCold,
    },
    TraitDef {
        name: "Fire ward",
        effect: TraitEffect::ResistFire,
    },
    TraitDef {
        name: "Rot ward",
        effect: TraitEffect::ResistRot,
    },
    TraitDef {
        name: "Cheer",
        effect: TraitEffect::Mood,
    },
    TraitDef {
        name: "Strain relief",
        effect: TraitEffect::StrainRelief,
    },
    TraitDef {
        name: "Carrying",
        effect: TraitEffect::Carry,
    },
    TraitDef {
        name: "Swiftness",
        effect: TraitEffect::Speed,
    },
    TraitDef {
        name: "Warding",
        effect: TraitEffect::Warding,
    },
];

/// An index into [`TRAITS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TraitId(pub u8);

impl TraitId {
    pub fn def(self) -> &'static TraitDef {
        &TRAITS[usize::from(self.0)]
    }
}

/// The magic in one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Magic {
    /// Material, craft and arcane tiers at the forging, in that order.
    pub tiers: [u8; 3],
    pub traits: [Option<TraitId>; 2],
    /// Tier 4 only: a school spell the item holds.
    pub active: Option<SchoolId>,
}

impl Magic {
    /// Forges the magic of an item made of `material` by someone with
    /// `craft` and `arcane` skill levels, drawing the traits from `seed`.
    pub fn forge(material: MaterialId, craft: u8, arcane: u8, seed: u64) -> Magic {
        let tiers = [
            material_tier(material),
            craft_tier(craft),
            arcane_tier(arcane),
        ];
        Magic::from_tiers(tiers, seed)
    }

    /// The magic of three tiers, the traits drawn from `seed`.
    pub fn from_tiers(tiers: [u8; 3], seed: u64) -> Magic {
        let mut magic = Magic {
            tiers,
            traits: [None; 2],
            active: None,
        };
        let power = magic.power();
        let mut rng = Rng::new(seed ^ IMBUE_SALT);
        let first = rng.next_u64() % TRAITS.len() as u64;
        let step = 1 + rng.next_u64() % (TRAITS.len() as u64 - 1);
        let second = (first + step) % TRAITS.len() as u64;
        if power >= 1 {
            magic.traits[0] = Some(TraitId(first as u8));
        }
        if power >= 3 {
            magic.traits[1] = Some(TraitId(second as u8));
        }
        if power >= MAX_POWER {
            let open = [crate::EMBERS, crate::DEEPSTONE, crate::WARDINGS];
            magic.active = Some(open[(rng.next_u64() % open.len() as u64) as usize]);
        }
        magic
    }

    /// The lowest of the three tiers.
    pub fn power(&self) -> u8 {
        self.tiers.into_iter().min().unwrap_or(0).min(MAX_POWER)
    }

    /// What holds the power down: the first of material, craft and arcane
    /// that sits at the lowest tier.
    pub fn limiter(&self) -> Limiter {
        let low = self.power();
        match self.tiers.iter().position(|&t| t == low) {
            Some(0) | None => Limiter::Material,
            Some(1) => Limiter::Craft,
            _ => Limiter::Arcane,
        }
    }

    /// Hash word for the state hash.
    pub fn hash_word(&self) -> u64 {
        let [a, b, c] = self.tiers;
        let t = |i: usize| self.traits[i].map_or(0xff, |t| u64::from(t.0));
        let active = self.active.map_or(0xff, |s| u64::from(s.0));
        u64::from(a)
            | u64::from(b) << 4
            | u64::from(c) << 8
            | t(0) << 12
            | t(1) << 20
            | active << 28
    }

    /// What the item adds for `effect`: the item's power for each of its
    /// traits that does it.
    pub fn power_of(&self, effect: TraitEffect) -> u8 {
        let hits = self
            .traits
            .iter()
            .flatten()
            .filter(|t| t.def().effect == effect)
            .count() as u8;
        hits * self.power()
    }

    /// The tooltip: power, traits, the active spell, and the limiter.
    pub fn describe(&self) -> String {
        let power = self.power();
        let mut text = format!("power {power}");
        for t in self.traits.iter().flatten() {
            text.push_str(&format!(", {} +{power}", t.def().name));
        }
        if let Some(school) = self.active {
            text.push_str(&format!(", holds {}", school_name(school)));
        }
        if power < MAX_POWER {
            text.push_str(&format!(", held back by {}", self.limiter().name()));
        }
        text
    }
}

fn school_name(school: SchoolId) -> &'static str {
    ["Embers", "Deepstone", "Wardings", "Rot"][usize::from(school.0)]
}
