//! Coins: a bar struck at the forge into goods worth more in the same
//! room. They are traded by value like all goods. Each pile says who
//! struck it, by a stamp numbered in the goods' material id.

use super::trade::goods_value;
use super::{Fnv, World};
use crate::{MaterialId, SettlementId, SettlementKind, material as m, unit_value};

/// The most of its load's worth a caravan brings in coins, in percent: a
/// realm's seat, and any other town.
pub const SEAT_COIN_PERCENT: u64 = 60;
pub const TOWN_COIN_PERCENT: u64 = 40;
/// The coins a realm's seat and any other town strike, the dearest first.
const SEAT_COINS: &[MaterialId] = &[m::SILVER_COINS, m::COPPER_COINS];
const TOWN_COINS: &[MaterialId] = &[m::COPPER_COINS];

/// Who struck a coin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mint {
    /// This fort, in a year.
    Fort(i32),
    Town(SettlementId),
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Coinage {
    /// The fort's name, as the player gave it. Only words, so not hashed.
    fort: String,
    /// Stamp `n` on coins is `mints[n - 1]`.
    mints: Vec<Mint>,
}

impl Coinage {
    pub(super) fn hash_into(&self, h: &mut Fnv) {
        for mint in &self.mints {
            h.write(match *mint {
                Mint::Fort(year) => year as u64,
                Mint::Town(town) => 1 << 32 | u64::from(town),
            });
        }
    }
}

impl World {
    /// Names the fort, for the stamp on its coins.
    pub fn name_fort(&mut self, name: &str) {
        self.coinage.fort = name.to_owned();
    }

    pub fn fort_name(&self) -> &str {
        &self.coinage.fort
    }

    /// Who struck coins `m`, if they bear a stamp.
    pub fn mint_of(&self, m: MaterialId) -> Option<Mint> {
        let stamp = usize::from(m::coin_stamp(m));
        self.coinage.mints.get(stamp.checked_sub(1)?).copied()
    }

    /// What the stamp on coins `m` says: "Kelmor, 252" or "Oakhill".
    pub fn coin_stamp(&self, m: MaterialId) -> Option<String> {
        Some(match self.mint_of(m)? {
            Mint::Fort(year) if self.coinage.fort.is_empty() => year.to_string(),
            Mint::Fort(year) => format!("{}, {year}", self.coinage.fort),
            Mint::Town(town) => self
                .world_map
                .settlements
                .get(usize::from(town))?
                .name
                .clone(),
        })
    }

    fn minted(&mut self, coins: MaterialId, mint: Mint) -> MaterialId {
        let mints = &mut self.coinage.mints;
        let at = mints.iter().position(|&x| x == mint).unwrap_or_else(|| {
            mints.push(mint);
            mints.len() - 1
        });
        m::stamped(coins, at as u16 + 1)
    }

    /// `material`, with this fort's stamp of this year on plain coins.
    pub(super) fn strike(&mut self, material: MaterialId) -> MaterialId {
        if m::is_coins(material) && m::coin_stamp(material) == 0 {
            self.minted(material, Mint::Fort(self.people.year))
        } else {
            material
        }
    }

    /// Copper coins `town` struck.
    pub(super) fn town_coin(&mut self, town: SettlementId) -> MaterialId {
        self.minted(m::COPPER_COINS, Mint::Town(town))
    }

    /// Puts a town's own coins in its caravan's load, in place of its
    /// cheapest goods worth at least as much.
    pub(super) fn pack_coins(&mut self, town: SettlementId, goods: &mut Vec<(MaterialId, u16)>) {
        let map = &self.world_map;
        let t = &map.settlements[usize::from(town)];
        if t.kind != SettlementKind::Town {
            return;
        }
        let seat = map
            .factions
            .get(usize::from(t.faction))
            .is_some_and(|f| f.towns.first() == Some(&town));
        let (percent, kinds) = if seat {
            (SEAT_COIN_PERCENT, SEAT_COINS)
        } else {
            (TOWN_COIN_PERCENT, TOWN_COINS)
        };
        let share = goods_value(goods) * percent / 100;
        let Some(&coins) = kinds.iter().find(|&&c| unit_value(c) <= share) else {
            return;
        };
        let n = share / unit_value(coins);
        let mut owed = n * unit_value(coins);
        let mut cheapest: Vec<usize> = (0..goods.len())
            .filter(|&i| goods[i].0 != m::SILKCAP_SEED)
            .collect();
        cheapest.sort_by_key(|&i| unit_value(goods[i].0));
        for i in cheapest {
            let each = unit_value(goods[i].0);
            let out = owed.div_ceil(each).min(u64::from(goods[i].1));
            goods[i].1 -= out as u16;
            owed = owed.saturating_sub(out * each);
        }
        goods.retain(|&(_, n)| n > 0);
        let coins = self.minted(coins, Mint::Town(town));
        goods.push((coins, n as u16));
    }
}

#[cfg(test)]
mod tests;
