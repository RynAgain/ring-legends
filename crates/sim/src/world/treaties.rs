//! Envoys and caravans (see 15). An envoy is a citizen who walks to the
//! map edge facing their route, leaves it, walks the world map to a town,
//! and brings the town's answer back when they walk onto the map again. A caravan is a trader from a town
//! the colony trades with, carrying a small load of goods.

use super::{CitizenId, Post, World};
use crate::{
    Event, FactionId, Happened, Home, LifeStage, Party, Pos, Purpose, Rng, SettlementId, Treaty,
    TreatyKind, material,
};

const ENVOY_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
/// Standing gained with a faction when an envoy reaches its town.
pub const ENVOY_GOODWILL: i8 = 2;
/// Standing gained when a caravan brings its goods; less than migrants,
/// as nothing is traded for them yet.
pub const CARAVAN_GOODWILL: i8 = 2;
/// What a caravan carries.
pub const CARAVAN_LOAD: [(crate::MaterialId, u16); 3] = [
    (material::FOOD, 40),
    (material::DRINK, 40),
    (material::WOOD, 20),
];

/// A citizen's order to leave as an envoy: the town, the treaty asked
/// for, and the edge tile they walk to first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvoyOrder {
    pub town: SettlementId,
    pub treaty: TreatyKind,
    pub at: Pos,
}

impl World {
    /// The route an envoy walks (colony to town) and the edge tile they
    /// leave the map from, when there is one.
    pub(super) fn envoy_way(&self, town: SettlementId) -> Option<(Vec<(u32, u32)>, Pos)> {
        let t = self.world_map.settlements.get(usize::from(town))?;
        let route = self.world_map.route(self.world_map.site, (t.x, t.y))?;
        if route.len() < 2 {
            return None;
        }
        let edge = self.welcome_entry(route[1])?;
        Some((route, edge))
    }

    /// Why `cid` cannot be sent to `town` as an envoy, if so.
    pub fn envoy_blocked(&self, cid: CitizenId, town: SettlementId) -> Option<&'static str> {
        let person = self.citizens.get(cid).and_then(|c| c.person);
        if person.is_none() || self.stage_of(cid) != LifeStage::Adult {
            return Some("Needs an adult citizen");
        }
        if self.citizens.len() < 2 {
            return Some("Needs another citizen to stay");
        }
        let map = &self.world_map;
        if map
            .settlements
            .get(usize::from(town))
            .is_some_and(|s| map.factions[usize::from(s.faction)].is_warren())
        {
            return Some("Goblins do not treat");
        }
        if map
            .settlements
            .get(usize::from(town))
            .is_some_and(|s| map.declared(s.faction))
        {
            return Some("Declared Hostile");
        }
        match self.world_map.days_away.get(usize::from(town)) {
            Some(Some(_)) => {}
            _ => return Some("Across water"),
        }
        let c = self.citizens.get(cid)?;
        if c.envoy.is_some() {
            return Some("Already on the way");
        }
        let reachable = self.envoy_way(town).is_some_and(|(_, edge)| {
            let from = self.reach.region(&self.map, c.pos);
            from.is_some() && from == self.reach.region(&self.map, edge)
        });
        (!reachable).then_some("No way to the edge")
    }

    /// The citizen is told to walk to the edge; they leave when they get
    /// there. Until then they are a citizen like any other.
    pub(super) fn send_envoy(&mut self, cid: CitizenId, town: SettlementId, kind: TreatyKind) {
        if self.lost || self.envoy_blocked(cid, town).is_some() {
            return;
        }
        let (_, at) = self.envoy_way(town).expect("not blocked");
        self.abandon(cid);
        self.citizens.get_mut(cid).expect("live").envoy = Some(EnvoyOrder {
            town,
            treaty: kind,
            at,
        });
    }

    /// An envoy with no errand: walk on towards the edge, or leave from it.
    pub(super) fn work_envoy(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let order = c.envoy.expect("called for envoys");
        if c.pos == order.at {
            self.envoy_leaves(cid, order);
            return;
        }
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let start = self.citizens.get(cid).expect("live").pos;
        let found = self
            .search
            .best(&self.map, start, &mut path, 0, |p| {
                (p == order.at).then_some((0, ()))
            })
            .is_some();
        if found {
            self.citizens.get_mut(cid).expect("live").path = path;
        } else {
            self.stop_envoy(cid, order);
        }
    }

    fn stop_envoy(&mut self, cid: CitizenId, order: EnvoyOrder) {
        self.citizens.get_mut(cid).expect("live").envoy = None;
        self.events.push(Event::EnvoyStopped {
            citizen: cid,
            town: order.town,
        });
    }

    /// The envoy is at the edge: they leave the map as a party of one.
    fn envoy_leaves(&mut self, cid: CitizenId, order: EnvoyOrder) {
        let person = self.citizens.get(cid).and_then(|c| c.person);
        let way = self.envoy_way(order.town);
        let (Some(person), Some((route, _)), false) = (person, way, self.citizens.len() < 2) else {
            self.stop_envoy(cid, order);
            return;
        };
        self.set_out(Purpose::Envoy, vec![person], order.town, route);
        self.world_map
            .parties
            .last_mut()
            .expect("just set out")
            .treaty = Some(order.treaty);
        self.abandon(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        self.unpack(cid);
        self.citizens.remove(cid);
        self.reach_version += 1;
    }

    /// An envoy has reached the town: the faction answers, but nobody
    /// at home knows until the envoy walks back in.
    pub(super) fn envoy_at_town(&mut self, party: &mut Party) {
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        if party.agreed.is_none() {
            let kind = party.treaty.expect("envoys ask for a treaty");
            let standing = self.world_map.standing[usize::from(faction)];
            let mut rng =
                Rng::mixed(self.tick ^ ENVOY_SALT ^ u64::from(party.id).wrapping_mul(0x9E37_79B9));
            let odds = kind.odds(standing);
            let pull = if odds > 0.0 { self.envoy_pull() } else { 0.0 };
            let hostile = self.world_map.declared(faction);
            party.agreed = Some(!hostile && rng.chance((odds + pull).min(1.0)));
            self.add_standing(faction, ENVOY_GOODWILL);
        }
        party.turn_back(&self.world_map);
    }

    /// The envoy walks onto the map; a treaty agreed is signed today.
    pub(super) fn envoy_returns(&mut self, party: &Party, at: Pos) {
        let kind = party.treaty.expect("envoys ask for a treaty");
        let agreed = party.agreed == Some(true);
        if agreed {
            let faction = self.world_map.settlements[usize::from(party.from)].faction;
            self.world_map.sign(faction, kind, self.tick + kind.lasts());
            self.chronicle(Happened::TreatySigned {
                realm: faction,
                kind,
            });
        }
        for &p in &party.members {
            self.spawn_person(at, p);
        }
        self.events.push(Event::EnvoyReturned {
            from: party.from,
            kind,
            agreed,
            at,
        });
    }

    /// A caravan with a broker to meet and a depot to go to waits there
    /// (and true is returned: it has not turned back). Otherwise it
    /// drops its goods where it walked on, and starts home.
    pub(super) fn caravan_arrives(&mut self, party: &mut Party, at: Pos) -> bool {
        let traded = self.has_post(Post::Broker);
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        if self.world_map.declared(faction) {
            party.turn_back(&self.world_map);
            return false;
        }
        if let (true, None, Some(depot)) = (traded, &self.visit, self.depot()) {
            self.add_standing(faction, CARAVAN_GOODWILL);
            self.begin_visit(party, depot);
            return true;
        }
        for (material, amount) in CARAVAN_LOAD.into_iter().filter(|_| traded) {
            self.goods_version += 1;
            self.drop_goods(at, material, amount);
        }
        self.add_standing(faction, CARAVAN_GOODWILL);
        self.events.push(if traded {
            Event::CaravanArrived {
                from: party.from,
                at,
            }
        } else {
            Event::CaravanTurnedAway {
                from: party.from,
                at,
            }
        });
        party.turn_back(&self.world_map);
        false
    }

    pub(super) fn add_standing(&mut self, faction: FactionId, by: i8) {
        if self.world_map.factions[usize::from(faction)].is_warren() {
            return;
        }
        let s = &mut self.world_map.standing[usize::from(faction)];
        *s = s.saturating_add(by).min(100);
    }

    /// Each faction the colony trades with sends a trader from its
    /// nearest town.
    pub(super) fn send_caravans(&mut self) {
        if self.lost || self.citizens.is_empty() || self.under_raid() {
            return;
        }
        let trading: Vec<FactionId> = self
            .world_map
            .treaties
            .iter()
            .filter(|t| t.kind == TreatyKind::Trade)
            .map(|t| t.faction)
            .collect();
        for faction in trading {
            let nearest = self.world_map.factions[usize::from(faction)]
                .towns
                .iter()
                .filter_map(|&t| Some((self.world_map.days_away[usize::from(t)]?, t)))
                .min();
            let Some((_, town)) = nearest else { continue };
            let adults = self.people.adults_at(Home::Town(town));
            let t = &self.world_map.settlements[usize::from(town)];
            let route = self.world_map.route((t.x, t.y), self.world_map.site);
            if let (Some(&trader), Some(route)) = (adults.first(), route)
                && route.len() >= 2
            {
                self.set_out(Purpose::Caravan, vec![trader], town, route);
            }
        }
    }

    /// Treaties run out on their end day.
    pub(super) fn expire_treaties(&mut self) {
        let tick = self.tick;
        let (ended, kept): (Vec<Treaty>, Vec<Treaty>) =
            std::mem::take(&mut self.world_map.treaties)
                .into_iter()
                .partition(|t| t.ends <= tick);
        self.world_map.treaties = kept;
        for t in ended {
            self.chronicle(Happened::TreatyEnded {
                realm: t.faction,
                kind: t.kind,
            });
            self.events.push(Event::TreatyEnded {
                faction: t.faction,
                kind: t.kind,
            });
        }
    }
}
