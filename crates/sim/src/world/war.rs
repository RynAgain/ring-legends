//! The colony's wars (see 14). A war starts when the colony declares a
//! realm Hostile, or when a strong realm that stands badly with the colony
//! declares on it. Each band that comes and goes tires both sides. A tired
//! realm, or one whose band broke, offers tribute to end it; the colony may
//! also buy peace. A war nobody fights for a year dies away.

use super::World;
use super::diplomacy::{HOSTILE_STANDING, PEACE_STANDING};
use super::posts::Post;
use super::wealth::unit_value;
use crate::grievance::Grievance;
use crate::{
    ColonyWar, DAY_TICKS, Event, FactionId, Happened, Home, MaterialId, Rng, SEASON_TICKS,
    SettlementId, TermsReply, Tributary, YEAR_TICKS, material as m,
};

const WAR_SALT: u64 = 0x6a09_e667_f3bc_c908;
/// Exhaustion at which a realm asks for terms though no band broke.
const TIRED: u8 = 60;
/// Daily odds that a realm able to ask for terms does.
const TERMS_CHANCE: f32 = 0.2;
/// Exhaustion a band that came and went adds, and what its dead add more.
const BATTLE_TIRES: u32 = 10;
const FALLEN_TIRES: u32 = 40;
/// Exhaustion the colony's realm adds by sending its army.
const RELIEF_TIRES: u8 = 15;
/// What a conquered town sends each year, by value.
const TRIBUTE_VALUE: u32 = 150;
/// What tribute and prices are measured against, by value.
const PRICE_LEAST: u64 = 100;
const PRICE_MOST: u64 = 3000;
/// What the goods of tribute are, in thirds.
const TRIBUTE_GOODS: [MaterialId; 3] = [m::CLOTH, m::IRON_BAR, m::FOOD];
const HOLDS_STANDING: i8 = -50;

impl World {
    /// The colony is at war with the realm.
    pub fn at_war_with(&self, faction: FactionId) -> bool {
        self.world_map.war_with(faction).is_some()
    }

    /// A sum that tribute and prices are scaled from: a tenth of what the
    /// colony is worth, within bounds.
    pub(super) fn war_base(&self) -> u64 {
        (self.wealth() / 10).clamp(PRICE_LEAST, PRICE_MOST)
    }

    /// Percent: how strong the realm's people are, by its adults.
    fn realm_strength(&self, faction: FactionId) -> u64 {
        let adults: usize = self.world_map.factions[usize::from(faction)]
            .towns
            .iter()
            .map(|&t| self.people.adults_at(Home::Town(t)).len())
            .sum();
        (adults as u64 * 2).clamp(50, 200)
    }

    /// What the colony pays in goods to end a war or a feud with the realm
    /// by peace: nothing when it stands better than [`HOLDS_STANDING`]. A
    /// tired realm asks less; a strong one asks more.
    pub fn peace_price(&self, faction: FactionId) -> u64 {
        if self.world_map.standing[usize::from(faction)] > HOLDS_STANDING {
            return 0;
        }
        let tired = self
            .world_map
            .war_with(faction)
            .map_or(0, |w| u64::from(w.exhaustion));
        let price = self.war_base() * (150 - tired) / 100 * self.realm_strength(faction) / 100;
        price.max(PRICE_LEAST / 2)
    }

    /// Takes goods worth `value` out of the piles, the cheapest first.
    pub(super) fn pay_goods(&mut self, value: u64) {
        let mut owed = value;
        let mut stock = self.trade_stock();
        stock.sort_by_key(|&(material, _)| (unit_value(material), material));
        for (material, n) in stock {
            let unit = unit_value(material).max(1);
            let take = owed.div_ceil(unit).min(u64::from(n));
            self.take_goods(material, take as u16);
            owed = owed.saturating_sub(take * unit);
            if owed == 0 {
                break;
            }
        }
        self.goods_version += 1;
    }

    /// Goods worth `value` arrive at the depot; with none, at the first
    /// stockpile tile, and with neither, at the map's entry tile.
    pub(super) fn receive_goods(&mut self, value: u64) {
        let Some(depot) = self
            .depot()
            .or_else(|| self.stockpile.iter().next().copied())
            .or_else(|| self.welcome_entry(self.world_map.site))
        else {
            return;
        };
        for material in TRIBUTE_GOODS {
            let n = (value / 3 / unit_value(material).max(1)).min(u64::from(u16::MAX));
            if n > 0 {
                self.drop_goods(depot, material, n as u16);
            }
        }
        self.goods_version += 1;
    }

    /// The colony is at war with the faction from now on.
    pub(super) fn start_war(&mut self, faction: FactionId) {
        if self.at_war_with(faction) {
            return;
        }
        self.world_map.wars.push(ColonyWar {
            faction,
            since: self.tick,
            battles: 0,
            colony_losses: 0,
            enemy_losses: 0,
            exhaustion: 0,
            last_battle: self.tick,
            relief_sent: false,
            terms: None,
            no_terms_before: 0,
        });
    }

    /// The war is over: the realm is wary, not hostile.
    pub(super) fn end_war(&mut self, faction: FactionId) {
        self.world_map.wars.retain(|w| w.faction != faction);
        self.forget_colony_war(faction);
        self.world_map
            .declared
            .resize(self.world_map.factions.len(), false);
        self.world_map.declared[usize::from(faction)] = false;
        self.world_map.standing[usize::from(faction)] = PEACE_STANDING;
        self.events.push(Event::WarEnded { faction });
    }

    /// A band of the town's realm came and went: both sides are the more
    /// tired for its dead.
    pub(super) fn war_battle(&mut self, from: SettlementId, size: u16, survivors: u16, loot: u64) {
        let faction = self.world_map.settlements[usize::from(from)].faction;
        let Some(w) = self
            .world_map
            .wars
            .iter_mut()
            .find(|w| w.faction == faction)
        else {
            return;
        };
        let fallen = size.saturating_sub(survivors);
        w.battles += 1;
        w.enemy_losses += u32::from(fallen);
        w.colony_losses = w
            .colony_losses
            .saturating_add(loot.min(u64::from(u32::MAX)) as u32);
        let tires = BATTLE_TIRES + FALLEN_TIRES * u32::from(fallen) / u32::from(size.max(1));
        w.exhaustion = (u32::from(w.exhaustion) + tires).min(100) as u8;
        w.last_battle = self.tick;
    }

    fn band_of(&self, faction: FactionId) -> bool {
        self.bands
            .iter()
            .any(|b| self.world_map.settlements[usize::from(b.from)].faction == faction)
    }

    /// A strong realm that stands as badly as a declared one goes to war.
    pub(super) fn realms_declare(&mut self) {
        for f in 0..self.world_map.factions.len() as FactionId {
            let map = &self.world_map;
            let faction = &map.factions[usize::from(f)];
            if faction.is_warren()
                || self.capital_of == Some(f)
                || self.at_war_with(f)
                || map.standing[usize::from(f)] > HOSTILE_STANDING
                || !faction.towns.iter().any(|&t| map.knows_of_colony(t))
            {
                continue;
            }
            let strong = faction.towns.iter().any(|&t| {
                self.siege_size(self.people.adults_at(Home::Town(t)).len())
                    .is_some()
            });
            if strong {
                self.start_war(f);
                let (why, since) = self.colony_grievance(f);
                self.people.feuds.colony_war(f, why);
                self.end_treaties_with(f);
                self.chronicle(Happened::ColonyWarFor {
                    realm: f,
                    why,
                    since,
                });
                self.events.push(Event::WarBegun { faction: f });
            }
        }
    }

    /// Once a day: realms ask for terms, the colony's realm may send its
    /// army, quiet wars die away, and conquered towns pay each year.
    pub(super) fn run_wars(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ WAR_SALT);
        for i in 0..self.world_map.wars.len() {
            let w = self.world_map.wars[i];
            let out = self.band_of(w.faction);
            if !out && self.tick >= w.last_battle + YEAR_TICKS {
                self.chronicle(Happened::WarLapsed { realm: w.faction });
                self.end_war(w.faction);
                return;
            }
            let beaten = self.bands.iter().any(|b| {
                self.world_map.settlements[usize::from(b.from)].faction == w.faction
                    && b.army.broken()
            });
            if w.terms.is_none()
                && self.tick >= w.no_terms_before
                && (beaten || w.exhaustion >= TIRED)
                && rng.chance(TERMS_CHANCE)
            {
                let tribute =
                    (self.war_base() * u64::from(w.exhaustion) / 100).max(PRICE_LEAST / 2);
                self.world_map.wars[i].terms = Some(tribute as u32);
                self.events.push(Event::TermsOffered {
                    faction: w.faction,
                    tribute: tribute as u32,
                });
            }
            if out && !w.relief_sent && self.relief_comes(w.faction) {
                let war = &mut self.world_map.wars[i];
                war.relief_sent = true;
                war.exhaustion = war.exhaustion.saturating_add(RELIEF_TIRES).min(100);
            }
        }
        if self.tick.is_multiple_of(YEAR_TICKS) {
            self.pay_tributaries();
        }
    }

    /// The colony's realm, with a noble in the colony, sends its army
    /// against a realm at war with the colony. The army is not drawn on
    /// the map: it is written in the chronicle and tires the enemy.
    fn relief_comes(&mut self, enemy: FactionId) -> bool {
        if !self.has_post(Post::Noble) {
            return false;
        }
        let Some((_, realm)) = self.ruling_realm() else {
            return false;
        };
        if realm == enemy || self.world_map.hostile(realm) {
            return false;
        }
        self.chronicle(Happened::ReliefCame { realm, enemy });
        self.events.push(Event::ReliefCame { faction: realm });
        true
    }

    /// The colony's answer to the terms a realm offered.
    pub(super) fn answer_terms(&mut self, faction: FactionId, reply: TermsReply) {
        let Some(i) = self
            .world_map
            .wars
            .iter()
            .position(|w| w.faction == faction && w.terms.is_some())
        else {
            return;
        };
        let w = self.world_map.wars[i];
        let offer = w.terms.unwrap_or(0);
        let mut rng = Rng::mixed(self.tick ^ WAR_SALT ^ u64::from(faction));
        match reply {
            TermsReply::Accept => self.settle_terms(faction, offer),
            TermsReply::Demand if rng.chance(f32::from(w.exhaustion) / 100.0) => {
                self.settle_terms(faction, offer.saturating_mul(2));
            }
            TermsReply::Refuse | TermsReply::Demand => {
                let war = &mut self.world_map.wars[i];
                war.terms = None;
                war.no_terms_before = self.tick + SEASON_TICKS;
            }
        }
    }

    fn settle_terms(&mut self, faction: FactionId, value: u32) {
        self.receive_goods(u64::from(value));
        self.chronicle(Happened::WarTribute {
            realm: faction,
            value,
            by_realm: true,
        });
        self.end_war(faction);
    }

    /// The colony pays for peace in goods, as the price asks.
    pub(super) fn pay_for_peace(&mut self, faction: FactionId) {
        let price = self.peace_price(faction);
        if price == 0 {
            return;
        }
        self.pay_goods(price);
        self.chronicle(Happened::WarTribute {
            realm: faction,
            value: price.min(u64::from(u32::MAX)) as u32,
            by_realm: false,
        });
    }

    /// The colony conquered `town`: it is part of the colony's realm now,
    /// pays tribute each year, and the realms' deeds leave its people be.
    pub fn mark_tributary(&mut self, town: SettlementId) {
        let faction = self.world_map.settlements[usize::from(town)].faction;
        self.wronged(faction, Grievance::Town { place: town });
        if self.world_map.tributaries.iter().all(|t| t.town != town) {
            self.world_map.tributaries.push(Tributary {
                town,
                since: self.tick,
            });
        }
    }

    fn pay_tributaries(&mut self) {
        for _ in 0..self.world_map.tributaries.len() {
            self.receive_goods(u64::from(TRIBUTE_VALUE));
        }
    }

    /// Days since the war's last battle, for the war page.
    pub fn quiet_days(&self, w: &ColonyWar) -> u64 {
        self.tick.saturating_sub(w.last_battle) / DAY_TICKS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Map, Pos, Rng};

    fn world() -> World {
        World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)))
    }

    fn goods_at(w: &World, p: Pos) -> u32 {
        w.piles.get(&p).map_or(0, |pile| u32::from(pile.amount))
    }

    #[test]
    fn no_tribute_is_nameless_metal() {
        assert!(!TRIBUTE_GOODS.contains(&m::METAL));
        assert!(TRIBUTE_GOODS.contains(&m::IRON_BAR));
    }

    #[test]
    fn goods_go_to_the_depot_when_there_is_one() {
        let mut w = world();
        let (depot, stock) = (Pos::new(3, 3, 10), Pos::new(5, 5, 10));
        w.furniture.insert(depot, super::super::Furniture::Depot);
        w.stockpile.insert(stock);
        w.receive_goods(3000);
        assert!(goods_at(&w, depot) > 0);
        assert_eq!(goods_at(&w, stock), 0);
    }

    #[test]
    fn with_no_depot_goods_go_to_the_first_stockpile_tile() {
        let mut w = world();
        let (a, b) = (Pos::new(5, 5, 10), Pos::new(6, 6, 10));
        w.stockpile.insert(b);
        w.stockpile.insert(a);
        w.receive_goods(3000);
        assert!(goods_at(&w, a) > 0);
        assert_eq!(goods_at(&w, b), 0);
    }

    #[test]
    fn with_neither_goods_land_loose_by_the_entry_tile() {
        let mut w = world();
        assert!(w.loose_goods() == 0);
        w.receive_goods(3000);
        assert!(w.loose_goods() > 0, "not lost");
    }
}
