//! Trading at the depot (see 14 and 15). A caravan walks to the depot and
//! waits there a few days. While the broker holds the post, the colony
//! may swap goods with it by value: your side must be worth at least
//! what you ask, less the broker's edge. Coins are goods like any other
//! here, worth much for the room they take; nothing has a price in them.
//!
//! There is no hauling to furniture yet, so the colony's side is taken
//! straight from its piles wherever they lie.

use super::{Post, World};
use crate::atlas::Biome;
use crate::{Attribute, Event, MaterialId, Party, Pos, material as m, unit_value};

/// Days a caravan waits at the depot.
pub const CARAVAN_STAY_DAYS: u8 = 3;
/// Units one click moves into or out of an offer.
pub const TRADE_LOT: u16 = 5;
/// Standing gained with the town for each trade.
pub const TRADE_GOODWILL: i8 = 1;
/// Most percent the broker can take off the price.
pub const MOST_EDGE: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TradeSide {
    /// Goods asked of the caravan.
    Ask,
    /// Goods the colony gives.
    Give,
}

/// A caravan waiting at the depot, and the offer on the table.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Visit {
    pub party: Party,
    pub depot: Pos,
    /// What the caravan still has to trade.
    pub goods: Vec<(MaterialId, u16)>,
    pub days_left: u8,
    pub ask: Vec<(MaterialId, u16)>,
    pub give: Vec<(MaterialId, u16)>,
}

/// Silkcap spores each caravan carries: a fort without them has no other
/// way to start the crop.
const SPORES: u16 = 10;

/// What a town of this biome sends to trade.
pub fn biome_goods(biome: Biome) -> Vec<(MaterialId, u16)> {
    match biome {
        Biome::Meadow => vec![(m::FOOD, 40), (m::WOOL, 10), (m::EGGS, 10)],
        Biome::Forest => vec![(m::WOOD, 40), (m::HIDE, 10), (m::APPLES, 10)],
        Biome::Wetland => vec![(m::DRINK, 30), (m::EGGS, 10), (m::HAY, 10)],
        Biome::Steppe => vec![(m::HIDE, 10), (m::LEATHER, 5), (m::MEAT, 20)],
        Biome::Desert => vec![(m::COPPER_ORE, 10), (m::CLOTH, 5), (m::DRINK, 10)],
        Biome::Tundra => vec![(m::HIDE, 10), (m::CURED, 20), (m::LEATHER, 5)],
        Biome::Hills => vec![(m::IRON_ORE, 15), (m::STONE, 20), (m::WOOL, 10)],
        Biome::Mountains => vec![(m::TIN_ORE, 10), (m::IRON_BAR, 5), (m::STONE, 20)],
        Biome::Ocean | Biome::Lake => vec![(m::FOOD, 30), (m::CURED, 10), (m::DRINK, 10)],
    }
}

/// What a list of goods is worth.
pub fn goods_value(list: &[(MaterialId, u16)]) -> u64 {
    list.iter()
        .map(|&(material, n)| u64::from(n) * unit_value(material))
        .sum()
}

fn amount_in(list: &[(MaterialId, u16)], material: MaterialId) -> u16 {
    list.iter()
        .find(|(x, _)| *x == material)
        .map_or(0, |&(_, n)| n)
}

fn change(list: &mut Vec<(MaterialId, u16)>, material: MaterialId, by: i32) {
    match list.iter().position(|(x, _)| *x == material) {
        Some(i) => {
            let now = (i32::from(list[i].1) + by).max(0) as u16;
            if now == 0 {
                list.remove(i);
            } else {
                list[i].1 = now;
            }
        }
        None if by > 0 => list.push((material, by as u16)),
        None => {}
    }
}

impl Visit {
    pub fn ask_value(&self) -> u64 {
        goods_value(&self.ask)
    }

    pub fn give_value(&self) -> u64 {
        goods_value(&self.give)
    }
}

impl World {
    /// The caravan waiting at the depot, if one is.
    pub fn visit(&self) -> Option<&Visit> {
        self.visit.as_ref()
    }

    /// Whether the trade screen has something to show: a caravan waits
    /// and a broker is appointed.
    pub fn trade_open(&self) -> bool {
        self.visit.is_some() && self.has_post(Post::Broker)
    }

    /// The first depot, in map order.
    pub(super) fn depot(&self) -> Option<Pos> {
        self.furniture
            .iter()
            .find(|(_, f)| **f == super::Furniture::Depot)
            .map(|(&p, _)| p)
    }

    /// Percent the broker takes off what the caravan's goods cost, from
    /// their presence over 10.
    pub fn broker_edge(&self) -> u32 {
        let Some(c) = self.holder(Post::Broker).and_then(|b| self.citizens.get(b)) else {
            return 0;
        };
        (c.mind.attribute(Attribute::Presence) - 10).clamp(0, MOST_EDGE) as u32
    }

    /// What the goods asked cost the colony, after the broker's edge.
    pub fn trade_price(&self) -> u64 {
        let ask = self.visit.as_ref().map_or(0, Visit::ask_value);
        (ask * u64::from(100 - self.broker_edge())).div_ceil(100)
    }

    /// Goods of the colony free to trade, by material.
    pub fn trade_stock(&self) -> Vec<(MaterialId, u32)> {
        let mut out: Vec<(MaterialId, u32)> = Vec::new();
        for pile in self.piles.values() {
            let free = u32::from(pile.amount.saturating_sub(pile.reserved));
            if free == 0 || unit_value(pile.material) == 0 {
                continue;
            }
            match out.iter_mut().find(|(x, _)| *x == pile.material) {
                Some(slot) => slot.1 += free,
                None => out.push((pile.material, free)),
            }
        }
        out.sort();
        out
    }

    /// Why the offer cannot be accepted, if so.
    pub fn trade_blocked(&self) -> Option<&'static str> {
        let visit = self.visit.as_ref()?;
        if !self.has_post(Post::Broker) {
            return Some("No broker");
        }
        if visit.ask.is_empty() {
            return Some("Nothing asked");
        }
        if visit.give_value() < self.trade_price() {
            return Some("Too little offered");
        }
        let short = visit.give.iter().any(|&(material, n)| {
            self.trade_stock()
                .iter()
                .find(|(x, _)| *x == material)
                .is_none_or(|&(_, have)| have < u32::from(n))
        });
        short.then_some("Not in stock")
    }

    /// A caravan has reached the edge and a depot stands: it goes there
    /// and waits.
    pub(super) fn begin_visit(&mut self, party: &Party, depot: Pos) {
        let town = &self.world_map.settlements[usize::from(party.from)];
        let (x, y) = (town.x, town.y);
        let mut goods = self
            .world_map
            .biome(x, y)
            .map_or_else(|| super::CARAVAN_LOAD.to_vec(), biome_goods);
        goods.push((m::SILKCAP_SEED, SPORES));
        self.pack_coins(party.from, &mut goods);
        self.visit = Some(Visit {
            party: party.clone(),
            depot,
            goods,
            days_left: CARAVAN_STAY_DAYS,
            ask: Vec::new(),
            give: Vec::new(),
        });
        self.events.push(Event::CaravanAtDepot {
            from: party.from,
            at: depot,
        });
    }

    /// Stands a caravan at the depot, for tests of what lists the units.
    pub fn begin_visit_for_tests(&mut self, party: &Party, depot: Pos) {
        self.begin_visit(party, depot);
    }

    /// A day passes at the depot; the caravan goes home when its days
    /// are up.
    pub(super) fn visit_day(&mut self) {
        let Some(visit) = self.visit.as_mut() else {
            return;
        };
        visit.days_left = visit.days_left.saturating_sub(1);
        if visit.days_left > 0 {
            return;
        }
        let mut party = self.visit.take().expect("checked").party;
        party.turn_back(&self.world_map);
        self.events.push(Event::CaravanLeft { from: party.from });
        self.world_map.parties.push(party);
    }

    /// Moves a lot of one material into or out of the offer.
    pub(super) fn trade_lot(&mut self, side: TradeSide, material: MaterialId, add: bool) {
        if !self.trade_open() {
            return;
        }
        let stock = self.trade_stock();
        let visit = self.visit.as_mut().expect("open");
        let (offer, room) = match side {
            TradeSide::Ask => (&mut visit.ask, amount_in(&visit.goods, material)),
            TradeSide::Give => {
                let have = stock.iter().find(|(x, _)| *x == material);
                (
                    &mut visit.give,
                    have.map_or(0, |&(_, n)| n.min(65535) as u16),
                )
            }
        };
        let left = room.saturating_sub(amount_in(offer, material));
        let lot = i32::from(TRADE_LOT.min(left));
        change(
            offer,
            material,
            if add { lot } else { -i32::from(TRADE_LOT) },
        );
    }

    pub(super) fn trade_clear(&mut self) {
        if let Some(visit) = self.visit.as_mut() {
            visit.ask.clear();
            visit.give.clear();
        }
    }

    /// Swaps the goods when the offer is fair.
    pub(super) fn trade_accept(&mut self) {
        if !self.trade_open() || self.trade_blocked().is_some() {
            return;
        }
        let visit = self.visit.as_mut().expect("open");
        let ask = std::mem::take(&mut visit.ask);
        let give = std::mem::take(&mut visit.give);
        let depot = visit.depot;
        let from = visit.party.from;
        for &(material, n) in &ask {
            change(&mut visit.goods, material, -i32::from(n));
        }
        for &(material, n) in &give {
            self.note_export(material);
            self.take_goods(material, n);
        }
        for &(material, n) in &ask {
            self.drop_goods(depot, material, n);
        }
        self.goods_version += 1;
        let faction = self.world_map.settlements[usize::from(from)].faction;
        self.add_standing(faction, TRADE_GOODWILL);
        self.meet_request(from, &give);
        self.events.push(Event::Traded { from });
    }

    /// Takes units of a material out of the piles, the fullest first.
    pub(super) fn take_goods(&mut self, material: MaterialId, mut amount: u16) {
        let mut tiles: Vec<Pos> = self
            .piles
            .iter()
            .filter(|(_, p)| m::matches(material, p.material))
            .map(|(&at, _)| at)
            .collect();
        tiles.sort_by_key(|at| (std::cmp::Reverse(self.piles[at].amount), *at));
        for at in tiles {
            let pile = self.piles.get_mut(&at).expect("listed");
            let take = amount.min(pile.amount.saturating_sub(pile.reserved));
            pile.amount -= take;
            amount -= take;
            self.prune(at);
            if amount == 0 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountain_caravans_carry_iron_and_no_town_sends_nameless_metal() {
        for biome in Biome::ALL {
            assert!(
                biome_goods(biome).iter().all(|&(x, _)| x != m::METAL),
                "{biome:?}"
            );
        }
        let mountain = biome_goods(Biome::Mountains);
        assert!(mountain.iter().any(|&(x, _)| x == m::IRON_BAR));
    }
}
