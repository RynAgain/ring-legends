//! Megabeasts and titans: a few great creatures, each alone in a lair far
//! from any town (see 10). One that comes to the colony is fought as a
//! monster (see `world/monster.rs`).

use crate::atlas::Biome;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum BeastKind {
    Wyrm,
    Giant,
    Roc,
    Hydra,
    Titan,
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
}

impl Megabeast {
    /// "Gharrow the Wyrm".
    pub fn title(&self) -> String {
        format!("{} the {}", self.name, self.kind.def().name)
    }
}
