//! What the colony is worth, as one plain number: goods in piles, items
//! and furniture at a small value each. Each season turn it is written
//! down, and migrants come the more often and in the larger waves the
//! more it has grown over the past year (see 14 and 15).

use super::World;
use crate::{Furniture, MaterialId, Quality, material as m};

/// Wealth records kept: this season and the four before it.
const LOG_LEN: usize = 5;
/// A colony worth less than this counts as worth this when growth is
/// reckoned, so a bare camp is not swamped by a little gain.
const GROWTH_FLOOR: u64 = 200;
/// Wealth that earns one more family per town each season.
pub const WAVE_WEALTH: u64 = 3000;
/// Most families one town sends in a season.
pub const WAVES_MAX: usize = 3;
/// Bounds on the factor wealth growth puts on the migrant odds.
pub const WEALTH_FACTOR_MIN: f32 = 0.5;
pub const WEALTH_FACTOR_MAX: f32 = 3.0;
/// Units of material an item is worth, before its quality.
const ITEM_UNITS: u64 = 10;
const BED_VALUE: u64 = 10;
const WORKSHOP_VALUE: u64 = 30;
const WELL_VALUE: u64 = 20;

/// What an item of a material and quality is worth.
pub fn item_value(material: MaterialId, quality: Quality) -> u64 {
    ITEM_UNITS * unit_value(material) * (quality as u64 + 1)
}

/// What an item is worth, arms by their own share of the usual value.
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
    match material {
        m::FOOD | m::DRINK | m::MEAT | m::CARCASS | m::SUNROOT | m::DIMCAP | m::BERRIES => 1,
        m::APPLES | m::PEARS | m::HAY | m::MILK | m::EGGS => 1,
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
}

impl World {
    /// What wealth is made of, the largest first, ones worth nothing left
    /// out. The values add up to [`World::wealth`].
    pub fn wealth_sources(&self) -> Vec<(WealthSource, u64)> {
        let mut sums: std::collections::BTreeMap<WealthSource, u64> = Default::default();
        for (&at, p) in &self.piles {
            let worth = u64::from(p.amount) * unit_value(p.material);
            let source = if self.in_vault(at) {
                WealthSource::Vault
            } else {
                WealthSource::Goods(p.material)
            };
            *sums.entry(source).or_default() += worth;
        }
        for (_, i) in self.items.iter() {
            let source = if self.in_vault(i.at) {
                WealthSource::Vault
            } else {
                WealthSource::Items
            };
            *sums.entry(source).or_default() += worth_of(i);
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
        let items: u64 = self.items.iter().map(|(_, i)| worth_of(i)).sum();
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
                | Furniture::TrackStop => 0,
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

    /// Wealth now over wealth a year ago (or at founding, before the
    /// colony has a year), clamped. The log holds a record a season, so
    /// its oldest record is a year old.
    pub fn wealth_factor(&self) -> f32 {
        let (Some(&then), Some(&now)) = (self.wealth_log.first(), self.wealth_log.last()) else {
            return 1.0;
        };
        let growth = now as f32 / then.max(GROWTH_FLOOR) as f32;
        growth.clamp(WEALTH_FACTOR_MIN, WEALTH_FACTOR_MAX)
    }

    /// Families a town may send this season: one, and one more for each
    /// [`WAVE_WEALTH`] the colony holds, up to [`WAVES_MAX`].
    pub fn wave_size(&self) -> usize {
        let more = self.wealth_log.last().map_or(0, |&w| w / WAVE_WEALTH);
        (1 + more as usize).min(WAVES_MAX)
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
    fn better_meals_are_worth_more() {
        let worth: Vec<_> = m::MEALS.iter().map(|&g| unit_value(g)).collect();
        assert_eq!(worth, [2, 3, 4, 6]);
    }
}
