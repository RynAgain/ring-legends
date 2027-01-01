//! Megabeasts and titans: a few great creatures, each alone in a lair far
//! from any town (see 10). One that comes to the colony is fought as a
//! monster (see `world/monster.rs`).

use crate::atlas::Biome;
use crate::worldgen::deeds::BEAST_REACH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum BeastKind {
    Wyrm,
    Giant,
    Roc,
    Hydra,
    Titan,
    /// Comes up only where a town digs too deep, so not in [`BeastKind::ALL`].
    Demon,
}

/// What a kind of beast is: where it makes a lair and how often it
/// ravages a town (out of 10 for a typical one).
pub struct BeastDef {
    pub name: &'static str,
    pub lairs: &'static [Biome],
    pub menace: u8,
}

impl BeastKind {
    pub const ALL: [BeastKind; 5] = [
        BeastKind::Wyrm,
        BeastKind::Giant,
        BeastKind::Roc,
        BeastKind::Hydra,
        BeastKind::Titan,
    ];

    /// Fights with its fists and not its teeth.
    pub fn has_fists(self) -> bool {
        matches!(self, BeastKind::Giant | BeastKind::Titan)
    }

    pub fn def(self) -> BeastDef {
        match self {
            BeastKind::Wyrm => BeastDef {
                name: "Wyrm",
                lairs: &[Biome::Mountains, Biome::Hills],
                menace: 8,
            },
            BeastKind::Giant => BeastDef {
                name: "Giant",
                lairs: &[Biome::Hills, Biome::Tundra, Biome::Steppe],
                menace: 6,
            },
            BeastKind::Roc => BeastDef {
                name: "Roc",
                lairs: &[Biome::Mountains, Biome::Desert],
                menace: 5,
            },
            BeastKind::Hydra => BeastDef {
                name: "Hydra",
                lairs: &[Biome::Wetland, Biome::Forest],
                menace: 7,
            },
            BeastKind::Titan => BeastDef {
                name: "Titan",
                lairs: &[Biome::Mountains, Biome::Desert, Biome::Tundra],
                menace: 10,
            },
            BeastKind::Demon => BeastDef {
                name: "Demon",
                lairs: &[Biome::Mountains, Biome::Hills],
                menace: 9,
            },
        }
    }
}

/// Names for the beasts of one world, each used once.
pub const BEAST_NAMES: [&str; 12] = [
    "Gharrow", "Skarn", "Vorm", "Ulthek", "Brakka", "Moldrun", "Haskul", "Nagrath", "Dunmaw",
    "Karrok", "Sythra", "Orrum",
];

/// A beast that woke in `woke` and lives in the region `lair`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Megabeast {
    pub name: String,
    pub kind: BeastKind,
    pub lair: (u32, u32),
    pub woke: i32,
    /// People it has killed so far.
    pub kills: u16,
    /// The year the colony slew it, if it did.
    pub slain: Option<i32>,
    /// How deep it is bound: 0 roams the surface, 2 or 3 lies sealed in
    /// the second or third cavern layer under its lair.
    #[serde(default)]
    pub layer: u8,
    /// The year it broke out of its cavern, if it did.
    #[serde(default)]
    pub freed: Option<i32>,
}

impl Megabeast {
    /// Whether it can walk the surface: never bound, or broken out.
    pub fn loose(&self) -> bool {
        self.layer == 0 || self.freed.is_some()
    }

    /// Whether digging down to cavern `layer` (0 is the first) at a site
    /// `apart` regions from its lair lets it out.
    pub fn freed_by(&self, layer: usize, apart: u32) -> bool {
        !self.loose()
            && self.slain.is_none()
            && apart <= BEAST_REACH
            && layer + 1 >= self.layer.into()
    }

    /// "Gharrow the Wyrm".
    pub fn title(&self) -> String {
        format!("{} the {}", self.name, self.kind.def().name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beast(layer: u8) -> Megabeast {
        Megabeast {
            name: "Gharrow".to_owned(),
            kind: BeastKind::Wyrm,
            lair: (10, 10),
            woke: 5,
            kills: 0,
            slain: None,
            layer,
            freed: None,
        }
    }

    #[test]
    fn a_surface_beast_is_loose_and_a_bound_one_is_not() {
        assert!(beast(0).loose());
        assert!(!beast(2).loose());
        let mut out = beast(3);
        out.freed = Some(40);
        assert!(out.loose());
    }

    #[test]
    fn digging_down_to_its_cavern_near_its_lair_frees_a_bound_beast() {
        let b = beast(2);
        assert!(!b.freed_by(0, 5), "the first cavern is above it");
        assert!(b.freed_by(1, 5));
        assert!(b.freed_by(2, 5), "a deeper cavern frees it too");
        assert!(b.freed_by(1, BEAST_REACH));
        assert!(!b.freed_by(1, BEAST_REACH + 1), "too far away");
        let deep = beast(3);
        assert!(!deep.freed_by(1, 5));
        assert!(deep.freed_by(2, 5));
    }

    #[test]
    fn a_loose_slain_or_freed_beast_is_not_freed_again() {
        assert!(!beast(0).freed_by(2, 0));
        let mut slain = beast(2);
        slain.slain = Some(9);
        assert!(!slain.freed_by(2, 0));
        let mut out = beast(2);
        out.freed = Some(9);
        assert!(!out.freed_by(2, 0));
    }
}
