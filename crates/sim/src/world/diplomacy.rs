//! Hostility, peace and export requests (see 15). Declaring a realm
//! Hostile ends its treaties, holds its standing low and draws more raids
//! from it; it sends no caravans or migrants. Peace ends the hostility and
//! leaves it wary. A town with a trade treaty now and then asks for goods
//! it lacks; a trade that gives them meets the request.

use super::World;
use crate::grievance::Grievance;
use crate::{
    DAY_TICKS, Event, ExportRequest, FactionId, Happened, MaterialId, Rng, SettlementId,
    TreatyKind, material as m,
};

const REQUEST_SALT: u64 = 0x5be0_cd19_137e_2179;
/// Days a town gives the colony to send what it asked for.
pub const REQUEST_DAYS: u64 = 30;
/// Standing gained when a request is met.
pub const REQUEST_MET_STANDING: i8 = 5;
/// Standing lost when a request runs out unmet.
pub const REQUEST_MISSED_STANDING: i8 = 2;
/// Where a declared realm's standing is held.
pub const HOSTILE_STANDING: i8 = -60;
/// Where a realm's standing is set when peace is made: wary, not hostile.
pub const PEACE_STANDING: i8 = -15;
/// Daily odds that a town without a request asks for one.
const REQUEST_CHANCE: f32 = 1.0 / 60.0;
/// What a town may ask for, when its biome does not send it.
const WANTED: [MaterialId; 10] = [
    m::FOOD,
    m::DRINK,
    m::WOOD,
    m::STONE,
    m::WOOL,
    m::HIDE,
    m::LEATHER,
    m::CLOTH,
    m::METAL,
    m::MEAT,
];

impl World {
    /// Days left on a request, counting today.
    pub fn request_days_left(&self, request: &ExportRequest) -> u64 {
        request.due.saturating_sub(self.tick).div_ceil(DAY_TICKS)
    }

    /// Why the colony cannot declare the realm Hostile, if so.
    pub fn declare_blocked(&self, faction: FactionId) -> Option<&'static str> {
        let map = &self.world_map;
        match map.factions.get(usize::from(faction)) {
            None => Some("No such realm"),
            Some(f) if f.is_warren() => Some("Goblins are hostile already"),
            Some(_) if map.hostile(faction) => Some("Hostile already"),
            Some(_) => None,
        }
    }

    /// Why the colony cannot make peace with the realm, if so.
    pub fn peace_blocked(&self, faction: FactionId) -> Option<&'static str> {
        let map = &self.world_map;
        match map.factions.get(usize::from(faction)) {
            None => Some("No such realm"),
            Some(f) if f.is_warren() => Some("Goblins keep no peace"),
            Some(_) if !map.hostile(faction) => Some("Not hostile"),
            Some(_) if !self.can_pay(self.peace_price(faction)) => Some("Cannot pay the price"),
            Some(_) => None,
        }
    }

    pub(super) fn declare_hostile(&mut self, faction: FactionId) {
        if self.declare_blocked(faction).is_some() {
            return;
        }
        let f = usize::from(faction);
        self.world_map
            .declared
            .resize(self.world_map.factions.len(), false);
        self.world_map.declared[f] = true;
        let standing = &mut self.world_map.standing[f];
        *standing = (*standing).min(HOSTILE_STANDING);
        if self.world_map.treaties.iter().any(|t| t.faction == faction) {
            self.wronged(faction, Grievance::Treaty);
        }
        self.end_treaties_with(faction);
        self.start_war(faction);
        self.chronicle(Happened::ColonyHostile { realm: faction });
    }

    pub(super) fn end_treaties_with(&mut self, faction: FactionId) {
        let (ended, kept) = std::mem::take(&mut self.world_map.treaties)
            .into_iter()
            .partition(|t| t.faction == faction);
        self.world_map.treaties = kept;
        for t in ended {
            self.chronicle(Happened::TreatyEnded {
                realm: faction,
                kind: t.kind,
            });
            self.events.push(Event::TreatyEnded {
                faction,
                kind: t.kind,
            });
        }
    }

    pub(super) fn make_peace(&mut self, faction: FactionId) {
        if self.peace_blocked(faction).is_some() {
            return;
        }
        self.pay_for_peace(faction);
        self.end_war(faction);
        self.chronicle(Happened::ColonyPeace { realm: faction });
    }

    /// A declared realm's standing cannot climb out of hostility.
    pub(super) fn keep_hostile(&mut self) {
        let map = &mut self.world_map;
        for (f, &declared) in map.declared.iter().enumerate() {
            if declared {
                map.standing[f] = map.standing[f].min(HOSTILE_STANDING);
            }
        }
        for (f, faction) in map.factions.iter().enumerate() {
            if faction.is_warren() {
                map.standing[f] = map.standing[f].min(HOSTILE_STANDING);
            }
        }
        for w in &map.wars {
            let s = &mut map.standing[usize::from(w.faction)];
            *s = (*s).min(HOSTILE_STANDING);
        }
    }

    /// Open requests that ran out are missed; each town with a trade
    /// treaty may ask for something new.
    pub(super) fn run_requests(&mut self) {
        let tick = self.tick;
        let trading: Vec<FactionId> = self
            .world_map
            .treaties
            .iter()
            .filter(|t| t.kind == TreatyKind::Trade)
            .map(|t| t.faction)
            .collect();
        let town_faction =
            |w: &World, town: SettlementId| w.world_map.settlements[usize::from(town)].faction;
        let (dropped, mut kept): (Vec<ExportRequest>, Vec<ExportRequest>) =
            std::mem::take(&mut self.world_map.requests)
                .into_iter()
                .partition(|r| !trading.contains(&town_faction(self, r.town)));
        drop(dropped);
        let (missed, open): (Vec<ExportRequest>, Vec<ExportRequest>) =
            kept.drain(..).partition(|r| r.due <= tick);
        self.world_map.requests = open;
        for r in missed {
            let faction = town_faction(self, r.town);
            self.add_standing(faction, -REQUEST_MISSED_STANDING);
            self.events.push(Event::ExportMissed { town: r.town });
        }
        for faction in trading {
            for t in self.world_map.factions[usize::from(faction)].towns.clone() {
                self.maybe_ask(t);
            }
        }
    }

    fn maybe_ask(&mut self, town: SettlementId) {
        if self.world_map.request_of(town).is_some() {
            return;
        }
        let mut rng =
            Rng::mixed(self.tick ^ REQUEST_SALT ^ u64::from(town).wrapping_mul(0x9E37_79B9));
        if !rng.chance(REQUEST_CHANCE) {
            return;
        }
        let t = &self.world_map.settlements[usize::from(town)];
        let Some(biome) = self.world_map.biome(t.x, t.y) else {
            return;
        };
        let sends = super::biome_goods(biome);
        let lacks: Vec<MaterialId> = WANTED
            .into_iter()
            .filter(|&w| sends.iter().all(|&(x, _)| m::class(x) != w))
            .collect();
        let material = lacks[rng.range_i32(0, lacks.len() as i32) as usize];
        let amount = 5 * rng.range_i32(2, 7) as u16;
        self.world_map.requests.push(ExportRequest {
            town,
            material,
            amount,
            due: self.tick + REQUEST_DAYS * DAY_TICKS,
        });
        self.events.push(Event::ExportAsked { town });
    }

    /// A trade with the town's caravan gave goods: a request they cover
    /// is met.
    pub(super) fn meet_request(&mut self, town: SettlementId, give: &[(MaterialId, u16)]) {
        let Some(r) = self.world_map.request_of(town).copied() else {
            return;
        };
        let given: u32 = give
            .iter()
            .filter(|&&(x, _)| super::nobles::covers(r.material, x))
            .map(|&(_, n)| u32::from(n))
            .sum();
        if given < u32::from(r.amount) {
            return;
        }
        self.world_map.requests.retain(|x| x.town != town);
        let faction = self.world_map.settlements[usize::from(town)].faction;
        self.add_standing(faction, REQUEST_MET_STANDING);
        self.events.push(Event::ExportMet { town });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::hostile_colony;

    #[test]
    fn named_bars_meet_a_request_for_metal() {
        let mut w = hostile_colony(0, 0);
        w.world_map.requests.push(ExportRequest {
            town: 0,
            material: m::METAL,
            amount: 10,
            due: 1_000_000,
        });
        w.meet_request(0, &[(m::WOOD, 10), (m::TIN_BAR, 4)]);
        assert!(w.world_map.request_of(0).is_some(), "4 of 10");
        w.meet_request(0, &[(m::TIN_BAR, 4), (m::IRON_BAR, 6)]);
        assert!(w.world_map.request_of(0).is_none());
    }

    #[test]
    fn any_kind_of_wood_or_planks_meets_a_request_for_them() {
        for (asked, give) in [
            (m::WOOD, [(m::OAK, 4), (m::PINE, 6)]),
            (
                m::PLANKS,
                [(m::planks_of(m::OAK), 4), (m::planks_of(m::PINE), 6)],
            ),
        ] {
            let mut w = hostile_colony(0, 0);
            w.world_map.requests.push(ExportRequest {
                town: 0,
                material: asked,
                amount: 10,
                due: 1_000_000,
            });
            w.meet_request(0, &give);
            assert!(w.world_map.request_of(0).is_none(), "{asked}");
        }
    }
}
