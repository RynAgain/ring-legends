//! Arms and armour (see 14 and 15). Swords, spears, war hammers, bows, shields, helms,
//! mail and greaves are finished items made of a material; arrows and
//! bolts are ammunition, one item each. This holds the stat table the
//! army and combat streams read, and the loadout a raider of a given
//! wealth would carry. Nothing here fights: damage and cover are numbers
//! for them to use.

use super::{Item, ItemKind};
use crate::{MaterialId, Quality, Wound, material as m};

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
        ItemKind::Sword | ItemKind::Hammer | ItemKind::Mail => 150,
        // A quarter for each bar it takes.
        ItemKind::PlainRing => 25,
        ItemKind::PlainAmulet => 50,
        ItemKind::Crown => 75,
        _ => 100,
    }
}

/// Hardness of a material as arms: 1 wood, leather and bone, 2 soft metals
/// and great beasts' bones, 3 iron and bronze, 4 steel, 5 syluvel. Anything
/// else is a poor material.
pub fn tier(material: MaterialId) -> u16 {
    match material {
        _ if m::class(material) == m::WOOD => 1,
        m::LEATHER | m::CLOTH | m::BONE => 1,
        _ if m::class(material) == m::BEAST_BONE => 2,
        m::SILVER | m::GOLD | m::COPPER_BAR | m::TIN_BAR => 2,
        m::METAL | m::IRON_BAR | m::BRONZE_BAR => 3,
        m::STEEL_BAR => 4,
        m::SYLUVEL => 5,
        _ => 1,
    }
}

/// Stat per tier for each kind, before quality.
fn base(kind: ItemKind) -> Option<Effect> {
    match kind {
        ItemKind::Sword | ItemKind::Hammer => Some(Effect::Damage(6)),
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

/// How a blow lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blow {
    Cut,
    Pierce,
    Crush,
}

impl Blow {
    /// The injury it leaves: a stab bleeds as a cut does.
    pub fn wound(self) -> Wound {
        match self {
            Blow::Cut | Blow::Pierce => Wound::Cut,
            Blow::Crush => Wound::Break,
        }
    }
}

impl ItemKind {
    /// The blow it deals as a weapon; anything with no edge or point crushes.
    pub fn blow(self) -> Blow {
        match self {
            ItemKind::Sword => Blow::Cut,
            ItemKind::Spear
            | ItemKind::Bow
            | ItemKind::Arrow
            | ItemKind::Bolt
            | ItemKind::BallistaBolt => Blow::Pierce,
            _ => Blow::Crush,
        }
    }

    /// Where the piece is carried; `None` for anything that is not worn
    /// or wielded. Ammunition sits with the weapon hand.
    pub fn slot(self) -> Option<Slot> {
        match self {
            ItemKind::Sword
            | ItemKind::Hammer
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
            ItemKind::Sword | ItemKind::Hammer | ItemKind::Spear | ItemKind::Bow => {
                Some(ArmsCategory::Weapons)
            }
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
        m::OAK => "oak",
        m::BIRCH => "birch",
        m::PINE => "pine",
        m::WILLOW => "willow",
        m::FUNGUS_WOOD => "fungus wood",
        m::APPLEWOOD => "applewood",
        m::PEARWOOD => "pearwood",
        m::LEATHER => "leather",
        m::CLOTH => "cloth",
        m::SILVER => "silver",
        m::GOLD => "gold",
        m::METAL => "metal",
        m::COPPER_BAR => "copper",
        m::TIN_BAR => "tin",
        m::IRON_BAR => "iron",
        m::BRONZE_BAR => "bronze",
        m::STEEL_BAR => "steel",
        m::SYLUVEL => "syluvel",
        m::BONE => "bone",
        m::BEAST_BONE => "beast bone",
        m::WYRM_BONE => "wyrm bone",
        m::GIANT_BONE => "giant bone",
        m::ROC_BONE => "roc bone",
        m::HYDRA_BONE => "hydra bone",
        m::TITAN_BONE => "titan bone",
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
            gear(ItemKind::Sword, m::IRON_BAR),
            gear(ItemKind::Shield, m::WOOD),
        ],
        6000..15000 => vec![
            gear(ItemKind::Sword, m::IRON_BAR),
            gear(ItemKind::Shield, m::IRON_BAR),
            gear(ItemKind::Helm, m::IRON_BAR),
        ],
        _ => vec![
            gear(ItemKind::Sword, m::IRON_BAR),
            gear(ItemKind::Shield, m::IRON_BAR),
            gear(ItemKind::Helm, m::IRON_BAR),
            gear(ItemKind::Mail, m::IRON_BAR),
            gear(ItemKind::Greaves, m::IRON_BAR),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Quality;

    #[test]
    fn steel_is_stronger_than_iron_and_weaker_than_syluvel() {
        let steel = tier(crate::material::STEEL_BAR);
        assert!(steel > tier(crate::material::IRON_BAR));
        assert!(steel < tier(crate::material::SYLUVEL));
    }

    #[test]
    fn no_raider_carries_gear_of_nameless_metal() {
        for wealth in (0..100_000).step_by(100) {
            let gear = loadout_for_wealth(wealth);
            assert!(gear.iter().all(|g| g.material != m::METAL), "{wealth}");
        }
    }

    #[test]
    fn a_stat_is_the_base_times_the_tier_and_a_fifth_more_per_quality_step() {
        let dmg = |k, m, q| match stat(k, m, q) {
            Some(Effect::Damage(d)) => d,
            other => panic!("{other:?}"),
        };
        assert_eq!(dmg(ItemKind::Sword, m::WOOD, Quality::Plain), 6);
        assert_eq!(dmg(ItemKind::Sword, m::METAL, Quality::Plain), 18);
        assert_eq!(dmg(ItemKind::Sword, m::SYLUVEL, Quality::Plain), 30);
        assert_eq!(dmg(ItemKind::Sword, m::METAL, Quality::Masterwork), 32);
        assert_eq!(
            stat(ItemKind::Shield, m::METAL, Quality::Plain),
            Some(Effect::Cover(9))
        );
        assert_eq!(
            stat(ItemKind::Mail, m::SILVER, Quality::Plain),
            Some(Effect::Cover(10))
        );
        assert_eq!(stat(ItemKind::Table, m::METAL, Quality::Plain), None);
        let mut last = 0;
        for q in Quality::ALL {
            let d = dmg(ItemKind::Spear, m::METAL, q);
            assert!(d > last, "{q:?}");
            last = d;
        }
    }

    #[test]
    fn tiers_rank_the_materials() {
        assert!(tier(m::WOOD) < tier(m::SILVER));
        assert_eq!(tier(m::SILVER), tier(m::GOLD));
        assert!(tier(m::GOLD) < tier(m::METAL));
        assert!(tier(m::METAL) < tier(m::SYLUVEL));
        assert_eq!(tier(m::STONE), 1);
    }

    #[test]
    fn ammunition_is_worth_a_tenth_and_swords_half_as_much_again() {
        for k in [ItemKind::Arrow, ItemKind::Bolt, ItemKind::BallistaBolt] {
            assert_eq!(value_percent(k), 10);
        }
        assert_eq!(value_percent(ItemKind::Sword), 150);
        assert_eq!(value_percent(ItemKind::Mail), 150);
        assert_eq!(value_percent(ItemKind::Table), 100);
    }

    #[test]
    fn slots_and_groups_cover_every_piece_of_arms() {
        for (k, slot, cat) in [
            (ItemKind::Sword, Slot::Hand, ArmsCategory::Weapons),
            (ItemKind::Hammer, Slot::Hand, ArmsCategory::Weapons),
            (ItemKind::Bow, Slot::Hand, ArmsCategory::Weapons),
            (ItemKind::Arrow, Slot::Hand, ArmsCategory::Ammo),
            (ItemKind::Shield, Slot::OffHand, ArmsCategory::Armour),
            (ItemKind::Helm, Slot::Head, ArmsCategory::Armour),
            (ItemKind::Mail, Slot::Body, ArmsCategory::Armour),
            (ItemKind::Greaves, Slot::Legs, ArmsCategory::Armour),
        ] {
            assert_eq!(k.slot(), Some(slot), "{k:?}");
            assert_eq!(k.arms_category(), Some(cat), "{k:?}");
        }
        assert_eq!(ItemKind::Table.slot(), None);
        assert_eq!(ItemKind::BallistaBolt.slot(), None);
    }

    #[test]
    fn a_richer_colony_meets_better_armed_raiders() {
        let sizes: Vec<usize> = [0, 1999, 2000, 5999, 6000, 14999, 15000]
            .into_iter()
            .map(|w| loadout_for_wealth(w).len())
            .collect();
        assert_eq!(sizes, vec![1, 1, 2, 2, 3, 3, 5]);
        assert_eq!(loadout_for_wealth(0)[0].material, m::WOOD);
        assert!(loadout_for_wealth(20000).iter().all(|g| g.slot().is_some()));
        let slots: std::collections::BTreeSet<_> =
            loadout_for_wealth(20000).iter().map(|g| g.slot()).collect();
        assert_eq!(slots.len(), 5, "no two pieces compete for a slot");
    }
}
