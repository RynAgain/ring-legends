//! What the colony is worth, as one plain number: goods in piles, items
//! and furniture at a small value each. Each season turn it is written
//! down, and migrants come the more often and in the larger waves the
//! more it has grown over the past year (see 14 and 15).

use super::World;
use crate::{Furniture, MaterialId, Quality, material as m};

/// Wealth records kept: this season and the four before it.
const LOG_LEN: usize = 5;
/// A step of wealth, that raids and the storyteller count in.
pub const WAVE_WEALTH: u64 = 3000;
/// Units of material an item is worth, before its quality.
const ITEM_UNITS: u64 = 10;
const BED_VALUE: u64 = 10;
const WORKSHOP_VALUE: u64 = 30;
const WELL_VALUE: u64 = 20;

/// What coins are worth, in percent of the bar they are struck from.
pub const COIN_PERCENT: u64 = 200;
/// What a cut gem is worth, in percent of the rough one, by its cut.
pub const CUT_PERCENT: [u64; m::CUTS as usize] = [150, 200, 300];

/// What an item of a material and quality is worth.
pub fn item_value(material: MaterialId, quality: Quality) -> u64 {
    ITEM_UNITS * unit_value(material) * (quality as u64 + 1)
}

/// What an item is worth, arms and jewellery by their own share of the
/// usual value.
fn worth_of(i: &super::Item) -> u64 {
    item_value(i.material, i.quality) * super::arms::value_percent(i.kind) / 100
}

/// What one unit of a material is worth.
pub fn unit_value(material: MaterialId) -> u64 {
    // Every kind of wood or planks is worth the same as plain.
    let material = match m::wood_kind(material) {
        Some(_) => m::class(material),
        None => material,
    };
    if let Some(metal) = m::coin_metal(material) {
        return unit_value(metal) * COIN_PERCENT / 100;
    }
    if let Some((rough, cut)) = m::cut_gem(material) {
        return unit_value(rough) * CUT_PERCENT[usize::from(cut)] / 100;
    }
    match material {
        _ if m::class(material) == m::DEMON_ASH => 300,
        m::FOOD | m::DRINK | m::MEAT | m::CARCASS | m::SUNROOT | m::DIMCAP | m::BERRIES => 1,
        m::APPLES | m::PEARS | m::HAY | m::MILK | m::EGGS => 1,
        m::BONE => 1,
        m::BONE_CARVING => 5,
        m::BEAST_CARVING => 30,
        _ if m::class(material) == m::BEAST_BONE => 15,
        m::WOOL | m::HIDE => 2,
        m::CLOTH | m::LEATHER => 4,
        m::PAPER | m::INK => 3,
        m::FLOUR | m::PLANKS | m::CHARCOAL => 2,
        m::PARCHMENT | m::BINDING => 4,
        m::SUNROOT_SEED | m::DIMCAP_SEED | m::WOOD => 1,
        m::GOLDGRAIN | m::HOPVINE | m::MIRECAP | m::PALEMALT => 1,
        m::FLAX | m::SILKCAP => 2,
        m::GOLDGRAIN_SEED | m::FLAX_SEED | m::HOPVINE_SEED => 1,
        m::MIRECAP_SEED | m::PALEMALT_SEED | m::SILKCAP_SEED => 1,
        m::CURED | m::MEAL | m::BREW => 2,
        m::GOOD_MEAL => 3,
        m::FINE_MEAL => 4,
        m::EXTRAVAGANT_MEAL => 6,
        m::STONE | m::SANDSTONE | m::LIMESTONE | m::SHALE | m::SLATE => 1,
        m::QUARTZITE | m::GRANITE | m::BASALT => 1,
        m::COPPER_ORE | m::TIN_ORE | m::IRON_ORE | m::ORE => 2,
        m::BLOCK => 3,
        m::ALABASTER | m::MARBLE | m::OBSIDIAN => 6,
        m::METAL => 8,
        m::COPPER_BAR | m::TIN_BAR => 6,
        m::IRON_BAR => 7,
        m::BRONZE_BAR => 8,
        m::STEEL_BAR => 10,
        _ if m::block_stone(material).is_some() => {
            unit_value(m::block_stone(material).unwrap()).max(3)
        }
        m::SILVER => 20,
        m::AMETHYST | m::GARNET | m::GOLD => 40,
        m::SAPPHIRE | m::RUBY => 60,
        m::DIAMOND => 80,
        m::SYLUVEL => 100,
        _ => 0,
    }
}

/// A kind of thing that counts toward wealth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WealthSource {
    Goods(MaterialId),
    Items,
    /// Piles and items in vault zones, kept apart from the rest.
    Vault,
    Beds,
    Workshops,
    Wells,
    Books,
}

impl World {
    /// What the item is worth to the colony, a book by
    /// [`World::book_worth`].
    pub fn item_worth(&self, item: super::ItemId) -> u64 {
        let gem = self
            .gem_in(item)
            .map_or(0, |g| unit_value(g) * super::jewels::SET_PERCENT / 100);
        let book = u64::from(self.book_worth(item));
        self.items.get(item).map_or(0, |i| worth_of(i) + gem + book)
    }

    /// What wealth is made of, the largest first, ones worth nothing left
    /// out. The values add up to [`World::wealth`].
    pub fn wealth_sources(&self) -> Vec<(WealthSource, u64)> {
        let mut sums: std::collections::BTreeMap<WealthSource, u64> = Default::default();
        for (&at, p) in &self.piles {
            let worth = u64::from(p.amount) * unit_value(p.material);
            let source = if self.in_vault(at) {
                WealthSource::Vault
            } else {
                // Coins of every stamp on one line, every cut gem, every ash.
                let class = m::class(p.material);
                let one_line =
                    m::is_coins(p.material) || [m::CUT_GEM, m::DEMON_ASH].contains(&class);
                WealthSource::Goods(if one_line { class } else { p.material })
            };
            *sums.entry(source).or_default() += worth;
        }
        for (id, i) in self.items.iter() {
            let source = if self.in_vault(i.at) {
                WealthSource::Vault
            } else if i.book.is_some() {
                WealthSource::Books
            } else {
                WealthSource::Items
            };
            *sums.entry(source).or_default() += self.item_worth(id);
        }
        for f in self.furniture.values() {
            match f {
                Furniture::Bed => *sums.entry(WealthSource::Beds).or_default() += BED_VALUE,
                Furniture::Workshop(_) => {
                    *sums.entry(WealthSource::Workshops).or_default() += WORKSHOP_VALUE
                }
                Furniture::Well => *sums.entry(WealthSource::Wells).or_default() += WELL_VALUE,
                _ => {}
            }
        }
        let mut list: Vec<_> = sums.into_iter().filter(|&(_, v)| v > 0).collect();
        list.sort_by_key(|&(s, v)| (std::cmp::Reverse(v), s));
        list
    }

    /// Goods in piles, every item (placed furniture made from an item
    /// among them, worth its material times its quality) and furniture
    /// that was built rather than made.
    pub fn wealth(&self) -> u64 {
        let goods: u64 = self
            .piles
            .values()
            .map(|p| u64::from(p.amount) * unit_value(p.material))
            .sum();
        let items: u64 = self.items.iter().map(|(id, _)| self.item_worth(id)).sum();
        let built: u64 = self
            .furniture
            .values()
            .map(|f| match f {
                Furniture::Bed => BED_VALUE,
                Furniture::Workshop(_) => WORKSHOP_VALUE,
                Furniture::Well => WELL_VALUE,
                Furniture::Chair
                | Furniture::Table
                | Furniture::CompostBin
                | Furniture::Annex
                | Furniture::Depot
                | Furniture::OfferingPlace
                | Furniture::Bookcase
                | Furniture::WeaponRack
                | Furniture::ArmorStand
                | Furniture::ArcheryTarget
                | Furniture::Ballista
                | Furniture::Catapult
                | Furniture::Axle
                | Furniture::Gear
                | Furniture::WaterWheel
                | Furniture::Windmill
                | Furniture::Treadmill
                | Furniture::Motor
                | Furniture::Pump
                | Furniture::ScrewPump
                | Furniture::Cistern => 0,
                Furniture::Bellows | Furniture::Belt(_) | Furniture::Chute => 0,
                Furniture::Lift
                | Furniture::Track
                | Furniture::MotorTrack
                | Furniture::TrackStop
                | Furniture::Coffin
                | Furniture::Statue
                | Furniture::Chest
                | Furniture::Wardrobe => 0,
            })
            .sum();
        goods + items + built
    }

    /// Wealth at each of the last season turns, oldest first.
    pub fn wealth_log(&self) -> &[u64] {
        &self.wealth_log
    }

    /// Writes down this season's wealth.
    pub(super) fn record_wealth(&mut self) {
        self.wealth_log.push(self.wealth());
        if self.wealth_log.len() > LOG_LEN {
            self.wealth_log.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_material_has_its_own_unit_value() {
        for good in [m::APPLES, m::PEARS, m::HAY, m::MILK, m::EGGS] {
            assert_eq!(unit_value(good), 1);
        }
        for good in [m::WOOL, m::HIDE] {
            assert_eq!(unit_value(good), 2);
        }
        for good in [m::CLOTH, m::LEATHER] {
            assert_eq!(unit_value(good), 4);
        }
    }

    #[test]
    fn a_beasts_bones_and_carvings_are_worth_more_than_plain_ones() {
        assert_eq!(
            [m::WOOD, m::BONE, m::BONE_CARVING].map(unit_value),
            [1, 1, 5]
        );
        assert_eq!(m::BEAST_BONES.map(unit_value), [15; 6]);
        assert_eq!(unit_value(m::BEAST_CARVING), 30);
    }

    #[test]
    fn better_meals_are_worth_more() {
        let worth: Vec<_> = m::MEALS.iter().map(|&g| unit_value(g)).collect();
        assert_eq!(worth, [2, 3, 4, 6]);
    }
}
