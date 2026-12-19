//! Arms and armour (see 14 and 15). Swords, spears, bows, shields, helms,
//! mail and greaves are finished items made of a material; arrows and
//! bolts are ammunition, one item each. This holds the stat table the
//! army and combat streams read, and the loadout a raider of a given
//! wealth would carry. Nothing here fights: damage and cover are numbers
//! for them to use.

use super::{Item, ItemKind};
use crate::{MaterialId, Quality, material as m};

/// Where on the body a piece is carried.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Slot {
    Hand,
    OffHand,
    Head,
    Body,
    Legs,
}

/// The groups the stocks panel counts arms in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArmsCategory {
    Weapons,
    Armour,
    Ammo,
}

impl ArmsCategory {
    pub const ALL: [ArmsCategory; 3] = [
        ArmsCategory::Weapons,
        ArmsCategory::Armour,
        ArmsCategory::Ammo,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ArmsCategory::Weapons => "Weapons",
            ArmsCategory::Armour => "Armour",
            ArmsCategory::Ammo => "Ammo",
        }
    }
}

/// What a piece does: weapons deal damage, armour gives cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Damage(u16),
    Cover(u16),
}

/// What a kind is worth in wealth, in percent of an item's usual value,
/// so a pile of arrows does not outweigh a sword.
pub fn value_percent(kind: ItemKind) -> u64 {
    match kind {
        ItemKind::Arrow | ItemKind::Bolt | ItemKind::BallistaBolt => 10,
        ItemKind::Sword | ItemKind::Mail => 150,
        _ => 100,
    }
}

/// Hardness of a material as arms: 1 wood and leather, 2 soft metals,
/// 3 metal, 5 mythril. Anything else is a poor material.
pub fn tier(material: MaterialId) -> u16 {
    match material {
        m::WOOD | m::LEATHER | m::CLOTH => 1,
        m::SILVER | m::GOLD => 2,
        m::METAL => 3,
        m::MYTHRIL => 5,
        _ => 1,
    }
}

/// Stat per tier for each kind, before quality.
fn base(kind: ItemKind) -> Option<Effect> {
    match kind {
        ItemKind::Sword => Some(Effect::Damage(6)),
        ItemKind::Spear => Some(Effect::Damage(5)),
        ItemKind::Bow => Some(Effect::Damage(4)),
        ItemKind::Arrow => Some(Effect::Damage(2)),
        ItemKind::Bolt => Some(Effect::Damage(3)),
        ItemKind::Shield => Some(Effect::Cover(3)),
        ItemKind::Helm => Some(Effect::Cover(2)),
        ItemKind::Mail => Some(Effect::Cover(5)),
        ItemKind::Greaves => Some(Effect::Cover(2)),
        _ => None,
    }
}

impl ItemKind {
    /// Where the piece is carried; `None` for anything that is not worn
    /// or wielded. Ammunition sits with the weapon hand.
    pub fn slot(self) -> Option<Slot> {
        match self {
            ItemKind::Sword
            | ItemKind::Spear
            | ItemKind::Bow
            | ItemKind::Arrow
            | ItemKind::Bolt => Some(Slot::Hand),
            ItemKind::Shield => Some(Slot::OffHand),
            ItemKind::Helm => Some(Slot::Head),
            ItemKind::Mail => Some(Slot::Body),
            ItemKind::Greaves => Some(Slot::Legs),
            _ => None,
        }
    }

    /// The stocks group the kind is counted in, if it is arms.
    pub fn arms_category(self) -> Option<ArmsCategory> {
        match self {
            ItemKind::Sword | ItemKind::Spear | ItemKind::Bow => Some(ArmsCategory::Weapons),
            ItemKind::Shield | ItemKind::Helm | ItemKind::Mail | ItemKind::Greaves => {
                Some(ArmsCategory::Armour)
            }
            ItemKind::Arrow | ItemKind::Bolt | ItemKind::BallistaBolt => Some(ArmsCategory::Ammo),
            _ => None,
        }
    }
}

/// Damage or cover of a piece of a material and quality: the kind's base
/// times the material's tier, and a fifth more for each quality step.
pub fn stat(kind: ItemKind, material: MaterialId, quality: Quality) -> Option<Effect> {
    let scale = |base: u16| base * tier(material) * (5 + quality as u16) / 5;
    Some(match base(kind)? {
        Effect::Damage(d) => Effect::Damage(scale(d)),
        Effect::Cover(c) => Effect::Cover(scale(c)),
    })
}

impl Item {
    /// The item's damage or cover, `None` for goods that are not arms.
    pub fn arms_stat(&self) -> Option<Effect> {
        stat(self.kind, self.material, self.quality)
    }
}

/// One piece a raider carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Gear {
    pub kind: ItemKind,
    pub material: MaterialId,
}

/// A material as an adjective for a weapon, as the combat log says it.
pub fn gear_word(material: MaterialId) -> &'static str {
    match material {
        m::WOOD => "wooden",
        m::LEATHER => "leather",
        m::CLOTH => "cloth",
        m::SILVER => "silver",
        m::GOLD => "gold",
        m::METAL => "metal",
        m::MYTHRIL => "mythril",
        _ => "plain",
    }
}

/// What a raider carries when the colony it comes against is worth
/// `wealth`. Raiders carry nothing yet; the combat and army streams call
/// this to arm them. Poor colonies meet wooden spears, richer ones metal
/// swords, shields and armour.
pub fn loadout_for_wealth(wealth: u64) -> Vec<Gear> {
    let gear = |kind, material| Gear { kind, material };
    match wealth {
        0..2000 => vec![gear(ItemKind::Spear, m::WOOD)],
        2000..6000 => vec![
            gear(ItemKind::Sword, m::METAL),
            gear(ItemKind::Shield, m::WOOD),
        ],
        6000..15000 => vec![
            gear(ItemKind::Sword, m::METAL),
            gear(ItemKind::Shield, m::METAL),
            gear(ItemKind::Helm, m::METAL),
        ],
        _ => vec![
            gear(ItemKind::Sword, m::METAL),
            gear(ItemKind::Shield, m::METAL),
            gear(ItemKind::Helm, m::METAL),
            gear(ItemKind::Mail, m::METAL),
            gear(ItemKind::Greaves, m::METAL),
        ],
    }
}

impl Gear {
    pub fn slot(&self) -> Option<Slot> {
        self.kind.slot()
    }
}

impl super::World {
    /// Arms lying about, by group, items in use as furniture left out.
    pub fn arms_count(&self, category: ArmsCategory) -> usize {
        let used = self.items_in_use();
        self.items
            .iter()
            .filter(|(id, i)| i.kind.arms_category() == Some(category) && !used.contains(id))
            .count()
    }
}
