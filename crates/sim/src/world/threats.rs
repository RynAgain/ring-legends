//! Thieves, snatchers and ambushes (see 14). A realm with a grudge, or
//! that stands badly with the colony, may send a few people to slip in
//! rather than a band to march: thieves take a stockpiled good or a book,
//! snatchers carry off a child found alone, and an ambush lies at the
//! edge for a day and strikes whoever passes first. They are bands on the
//! map like a raid's, and the colony does not see them until a sharp-eyed
//! citizen or a squad member comes close. Once seen they fight or flee
//! like any raider.

use super::World;
use super::blows::Outcome;
use super::body::random_part;
use super::director::Spend;
use super::raid::{Band, Loot, RAID_STANDING};
use crate::{
    Allegiance, Army, ArmyGoal, ArmyPlan, Attribute, CitizenId, DAY_TICKS, Event, FactionId,
    Happened, Home, ItemKind, LifeStage, Party, PartyId, PersonId, Pos, Purpose, RaiderId, Rng,
    SettlementId, Threat, Wound,
};

const THREAT_SALT: u64 = 0x6a09_e667_f3bc_c908;
/// Seasonal odds that a town with a reason to sends a sneaking party.
pub const THREAT_CHANCE: f32 = 0.15;
/// Tiles within which a citizen with wits above average spots a sneak.
pub const WIT_EYES: i32 = 5;
/// Tiles within which a squad member spots one.
pub const SQUAD_EYES: i32 = 8;
/// Tiles within which a passer-by springs an ambush.
pub const AMBUSH_REACH: i32 = 6;
/// Ticks an ambush waits at the edge before it gives up.
pub const AMBUSH_WAIT: u64 = DAY_TICKS;
/// A child with no adult within this many tiles is alone.
pub const LONE_RANGE: i32 = 6;
/// Units of goods a thief takes.
pub const THIEF_LOAD: u16 = 5;
/// Ticks between looks to see whether a sneak is spotted.
const LOOK_EVERY: u64 = 5;

/// How a sneaking band is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sneak {
    pub threat: Threat,
    /// Not yet seen by the colony.
    pub hidden: bool,
    /// Blows an ambush still lands for certain.
    pub opening: u16,
}

/// A child carried off, to be got back by a mission one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Captive {
    pub person: PersonId,
    /// The town they were taken to.
    pub by: SettlementId,
    pub since: u64,
}

pub(super) fn within(a: Pos, b: Pos, reach: i32) -> bool {
    (a.x - b.x).abs() <= reach && (a.y - b.y).abs() <= reach && (a.z - b.z).abs() <= 2
}

pub(super) fn beside(a: Pos, b: Pos) -> bool {
    a.z == b.z && (a.x - b.x).abs() <= 1 && (a.y - b.y).abs() <= 1
}

impl Band {
    /// A sneaking band the colony has not seen.
    pub fn hidden(&self) -> bool {
        self.sneak.is_some_and(|s| s.hidden)
    }
}

impl World {
    pub fn kidnapped(&self) -> &[Captive] {
        &self.kidnapped
    }

    /// Stands in for a snatching in tests: `person` is held by town `by`.
    pub fn kidnap_for_tests(&mut self, person: crate::PersonId, by: crate::SettlementId) {
        let faction = self.world_map.settlements[usize::from(by)].faction;
        self.people.resettle(
            person,
            crate::Home::Town(by),
            crate::Allegiance::Faction(faction),
        );
        self.kidnapped.push(Captive {
            person,
            by,
            since: self.tick,
        });
    }

    /// Whether this raider is of a band the colony has not seen.
    pub fn raider_hidden(&self, band: PartyId) -> bool {
        self.bands.iter().any(|b| b.party == band && b.hidden())
    }

    /// Towns that reach the colony and have a reason to sneak in: their
    /// realm stands badly with it, or one of theirs holds a grudge.
    fn threat_sources(&self) -> Vec<SettlementId> {
        let map = &self.world_map;
        (0..map.settlements.len() as SettlementId)
            .filter(|&t| {
                let faction = map.settlements[usize::from(t)].faction;
                map.days_away[usize::from(t)].is_some()
                    && map.knows_of_colony(t)
                    && (map.standing[usize::from(faction)] < RAID_STANDING
                        || self.grudge_at(t)
                        || self.ring_wanted_by(faction))
            })
            .collect()
    }

    fn grudge_at(&self, town: SettlementId) -> bool {
        self.people.lore.grudges.iter().any(|g| {
            let holder = self.people.get(g.holder);
            holder.alive()
                && holder.home == Home::Town(town)
                && self.people.get(g.against).allegiance == Allegiance::Colony
        })
    }

    /// With the seasonal raid roll, one town may send thieves, snatchers
    /// or an ambush, never in the first year and never while a raid or
    /// another sneak is out.
    pub(super) fn send_threats(&mut self) {
        if self.in_grace_year() || self.lost || self.citizens.is_empty() || self.raid_out() {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ THREAT_SALT);
        for from in self.threat_sources() {
            if self.raid_rest.get(&from).is_some_and(|&t| t > self.tick)
                || !rng.chance(THREAT_CHANCE)
            {
                continue;
            }
            let faction = self.world_map.settlements[usize::from(from)].faction;
            let (threat, least, most) = if self.ring_wanted_by(faction) && rng.chance(0.7) {
                (Threat::RingThief, 1, 3)
            } else {
                match rng.range_i32(0, 3) {
                    0 => (Threat::Thief, 1, 3),
                    1 => (Threat::Snatcher, 1, 2),
                    _ => (Threat::Ambush, 3, 8),
                }
            };
            let mut adults = self.people.adults_at(Home::Town(from));
            let size = (rng.range_i32(least, most + 1) as usize).min(adults.len() / 2);
            if size < least as usize {
                continue;
            }
            let town = &self.world_map.settlements[usize::from(from)];
            let Some(route) = self.world_map.route((town.x, town.y), self.world_map.site) else {
                continue;
            };
            if route.len() < 2 {
                continue;
            }
            if !self.director_allows(Spend::Sneak(size), Some(from)) {
                return;
            }
            let mut band = Vec::with_capacity(size);
            while band.len() < size {
                band.push(adults.swap_remove(rng.range_i32(0, adults.len() as i32) as usize));
            }
            self.director_spend(Spend::Sneak(size), Some(from));
            self.set_out(Purpose::Sneak(threat), band, from, route);
            self.raid_rest
                .insert(from, self.tick + super::raid::RAID_REST);
            return;
        }
    }

    /// A sneaking party at the end of its road walks onto the map at the
    /// edge facing home, or turns back if there is nothing to do.
    pub(super) fn sneak_arrives(&mut self, mut party: Party, threat: Threat) {
        if party.homeward {
            self.settle_raid(&party);
            return;
        }
        if !self.lost
            && !self.citizens.is_empty()
            && let Some(at) = self.entry(party.last_step())
        {
            self.begin_sneak(party, threat, at);
            return;
        }
        party.turn_back(&self.world_map);
        self.events.push(Event::PartyTurnedBack { party: party.id });
        self.world_map.parties.push(party);
    }

    fn begin_sneak(&mut self, party: Party, threat: Threat, at: Pos) {
        for &person in &party.members {
            self.put_raider(person, party.id, at);
        }
        let size = party.members.len() as u16;
        let goal = if threat == Threat::Snatcher {
            ArmyGoal::Capture
        } else {
            ArmyGoal::Loot
        };
        self.bands.push(Band {
            party: party.id,
            from: party.from,
            route: party.route,
            size,
            army: Army::new(goal, usize::from(size)),
            gone: Vec::new(),
            loot: 0,
            routed: false,
            hazards: Vec::new(),
            siege: None,
            reserve: Vec::new(),
            sneak: Some(Sneak {
                threat,
                hidden: true,
                opening: 0,
            }),
        });
    }

    /// Each few ticks a hidden band may be spotted, or an ambush sprung;
    /// an ambush that waits a day for nobody gives up.
    pub(super) fn sneak_tick(&mut self) {
        for i in 0..self.bands.len() {
            let Some(sneak) = self.bands[i].sneak.filter(|s| s.hidden) else {
                continue;
            };
            let waiting = self.bands[i].army.plan == ArmyPlan::March;
            if sneak.threat == Threat::Ambush && waiting && self.bands[i].army.age >= AMBUSH_WAIT {
                self.sneak_retreat(i);
            }
            if !self.tick.is_multiple_of(LOOK_EVERY) {
                continue;
            }
            let id = self.bands[i].party;
            let spots: Vec<Pos> = self
                .raiders
                .iter()
                .filter(|(_, r)| r.band == id)
                .map(|(_, r)| r.pos)
                .collect();
            let Some(&at) = spots.first() else {
                continue;
            };
            let sprung = sneak.threat == Threat::Ambush
                && waiting
                && self
                    .citizens
                    .iter()
                    .any(|(_, c)| spots.iter().any(|&p| within(p, c.pos, AMBUSH_REACH)));
            if sprung {
                self.reveal(i, at, spots.len() as u16);
            } else if self.spotted(&spots) {
                self.reveal(i, at, 0);
            }
        }
    }

    /// A citizen with wits above average within [`WIT_EYES`], or a squad
    /// member within [`SQUAD_EYES`], of any of `spots`.
    fn spotted(&self, spots: &[Pos]) -> bool {
        self.citizens.iter().any(|(cid, c)| {
            let sharp = c.mind.attribute(Attribute::Wits) > 10;
            spots.iter().any(|&p| {
                (sharp && within(p, c.pos, WIT_EYES))
                    || (self.squad_of(cid).is_some() && within(p, c.pos, SQUAD_EYES))
            })
        })
    }

    /// The colony sees the band: it is a plain hostile band from now on.
    /// An ambush that strikes first lands a blow for each of its people.
    pub(super) fn reveal(&mut self, i: usize, at: Pos, opening: u16) {
        let band = &mut self.bands[i];
        let Some(sneak) = band.sneak.as_mut() else {
            return;
        };
        sneak.hidden = false;
        sneak.opening = opening;
        let (threat, from) = (sneak.threat, band.from);
        if band.army.plan != ArmyPlan::Retreat {
            band.army.set_plan(ArmyPlan::Assault);
        }
        let count = band.size;
        self.chronicle(Happened::SneakSeen {
            from,
            threat,
            count,
        });
        self.events.push(Event::SneakSeen {
            from,
            at,
            threat,
            count,
        });
    }

    /// The band has what it came for (or has waited in vain): everyone
    /// heads for the edge.
    pub(super) fn sneak_retreat(&mut self, i: usize) {
        self.bands[i].routed = true;
        self.bands[i].army.set_plan(ArmyPlan::Retreat);
    }

    /// An ambusher's first blow lands for certain, with the `wound` their
    /// weapon leaves.
    pub(super) fn opening_blow(
        &mut self,
        band: PartyId,
        result: Outcome,
        wound: Wound,
        rng: &mut Rng,
    ) -> Outcome {
        let Some(sneak) = self
            .bands
            .iter_mut()
            .find(|b| b.party == band)
            .and_then(|b| b.sneak.as_mut())
            .filter(|s| s.opening > 0)
        else {
            return result;
        };
        sneak.opening -= 1;
        if matches!(result, Outcome::Hurt(..)) {
            return result;
        }
        Outcome::Hurt(random_part(rng), wound, 1)
    }

    /// What a sneaking raider does when not leaving.
    pub(super) fn sneak_hunt(&mut self, id: RaiderId, threat: Threat) {
        match threat {
            Threat::Thief => self.thief_hunt(id),
            Threat::RingThief => self.ring_thief_hunt(id),
            Threat::Snatcher => self.snatcher_hunt(id),
            Threat::Ambush => {
                if self.raiders.get(id).expect("live").path.is_empty() {
                    self.walk_to_citizens(id);
                }
            }
        }
    }

    pub(super) fn band_index(&self, id: RaiderId) -> usize {
        let band = self.raiders.get(id).expect("live").band;
        self.bands
            .iter()
            .position(|b| b.party == band)
            .expect("raiders belong to a band")
    }

    fn thief_hunt(&mut self, id: RaiderId) {
        if self.thief_takes(id) {
            let i = self.band_index(id);
            self.sneak_retreat(i);
            return;
        }
        if self.raiders.get(id).expect("live").path.is_empty() {
            self.thief_target(id);
        }
    }

    /// A thing worth taking at `p`: stock in a stockpile or a loose book,
    /// outside any vault.
    fn thief_item_at(&self, p: Pos) -> Option<crate::ItemId> {
        let used = self.items_in_use();
        self.items_at(p).iter().copied().find(|i| {
            self.items.get(*i).is_some_and(|it| {
                it.carrier.is_none() && (it.kind == ItemKind::Book || self.stockpile.contains(&p))
            }) && !used.contains(i)
        })
    }

    fn thief_goods_at(&self, p: Pos) -> bool {
        self.stockpile.contains(&p)
            && self.piles.get(&p).is_some_and(|pile| {
                pile.amount > pile.reserved && super::wealth::unit_value(pile.material) > 0
            })
    }

    fn thief_takes(&mut self, id: RaiderId) -> bool {
        let r = self.raiders.get(id).expect("live");
        let pos = r.pos;
        if r.loot.is_some() || self.in_vault(pos) {
            return false;
        }
        let loot = if self.thief_goods_at(pos) {
            let pile = self.piles.get_mut(&pos).expect("checked");
            let amount = (pile.amount - pile.reserved).min(THIEF_LOAD);
            pile.amount -= amount;
            let material = pile.material;
            self.prune(pos);
            self.goods_version += 1;
            Loot::Goods { material, amount }
        } else if let Some(item) = self.thief_item_at(pos) {
            let i = *self.items.get(item).expect("live");
            if let Some(book) = i.book {
                self.lose_book(book, crate::LossReason::Theft);
            } else {
                self.lift_item(item);
                self.items.remove(item);
            }
            Loot::Piece {
                kind: i.kind,
                material: i.material,
                quality: i.quality,
            }
        } else if let Some(material) = self.rob_chest(pos) {
            Loot::Goods {
                material,
                amount: 1,
            }
        } else {
            return false;
        };
        let r = self.raiders.get_mut(id).expect("live");
        r.loot = Some(loot);
        r.leaving = true;
        r.path.clear();
        true
    }

    fn thief_target(&mut self, id: RaiderId) {
        let pos = self.raiders.get(id).expect("live").pos;
        let mut spots: std::collections::BTreeSet<Pos> = self
            .piles
            .keys()
            .copied()
            .filter(|&p| self.thief_goods_at(p) && !self.in_vault(p))
            .collect();
        spots.extend(
            self.items
                .iter()
                .map(|(_, it)| it.at)
                .filter(|&p| !self.in_vault(p) && self.thief_item_at(p).is_some()),
        );
        spots.extend(
            self.chests_to_rob()
                .into_iter()
                .filter(|&p| !self.in_vault(p)),
        );
        let mut path = Vec::new();
        self.search.best(&self.map, pos, &mut path, 0, |p| {
            spots.contains(&p).then_some((0, ()))
        });
        self.raiders.get_mut(id).expect("live").path = path;
    }

    fn snatcher_hunt(&mut self, id: RaiderId) {
        let pos = self.raiders.get(id).expect("live").pos;
        let near = self
            .citizens
            .iter()
            .map(|(cid, c)| (cid, c.pos))
            .find(|&(cid, p)| beside(pos, p) && self.is_lone_child(cid));
        if let Some((cid, _)) = near {
            self.snatch(id, cid);
            return;
        }
        if self.raiders.get(id).expect("live").path.is_empty() {
            self.walk_to_citizens(id);
        }
    }

    fn is_lone_child(&self, cid: CitizenId) -> bool {
        let Some(child) = self.citizens.get(cid) else {
            return false;
        };
        self.stage_of(cid) == LifeStage::Child
            && !self.citizens.iter().any(|(other, c)| {
                other != cid
                    && self.stage_of(other) == LifeStage::Adult
                    && within(child.pos, c.pos, LONE_RANGE)
            })
    }

    /// Carries a child off: they leave the colony for the snatchers'
    /// town and the band makes for the edge.
    fn snatch(&mut self, id: RaiderId, cid: CitizenId) {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        self.abandon(cid);
        self.shed(cid, |_| false);
        self.leave_squad(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        self.unpack(cid);
        let at = self.citizens.remove(cid).expect("live").pos;
        let i = self.band_index(id);
        let from = self.bands[i].from;
        let faction: FactionId = self.world_map.settlements[usize::from(from)].faction;
        self.people
            .resettle(person, Home::Town(from), Allegiance::Faction(faction));
        self.kidnapped.push(Captive {
            person,
            by: from,
            since: self.tick,
        });
        self.chronicle(Happened::ChildTaken {
            person,
            realm: faction,
        });
        self.events.push(Event::ChildTaken { person, from, at });
        if let Some(s) = self.bands[i].sneak.as_mut() {
            s.hidden = false;
        }
        self.sneak_retreat(i);
        self.reach_version += 1;
        self.note_death();
    }

    /// Walks the raider to the nearest citizen: a lone child for
    /// snatchers, anyone for an ambush.
    fn walk_to_citizens(&mut self, id: RaiderId) {
        let snatcher = self.bands[self.band_index(id)]
            .sneak
            .is_some_and(|s| s.threat == Threat::Snatcher);
        let pos = self.raiders.get(id).expect("live").pos;
        let folk: std::collections::BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter(|&(cid, _)| !snatcher || self.is_lone_child(cid))
            .filter(|(_, c)| !c.perch.is_some_and(|p| p.out_of_reach()))
            .map(|(_, c)| c.pos)
            .collect();
        let mut path = Vec::new();
        let found = self
            .search
            .best(&self.map, pos, &mut path, 0, |p| {
                folk.contains(&p).then_some((0, ()))
            })
            .is_some();
        if found && !path.is_empty() {
            path.remove(0);
        }
        self.raiders.get_mut(id).expect("live").path = path;
    }

    pub(super) fn hash_threats(&self, h: &mut super::Fnv) {
        for c in &self.kidnapped {
            h.write(u64::from(c.person));
            h.write(u64::from(c.by));
            h.write(c.since);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::YEAR_TICKS;
    use crate::world::testkit;

    /// The tick of the first `send_threats` among `ticks`, each of which
    /// seeds the odds differently, that sets a sneaking party out.
    fn sent_on(w: &mut World, ticks: impl Iterator<Item = u64>) -> Option<u64> {
        for tick in ticks {
            w.tick = tick;
            w.send_threats();
            if w.raid_out() {
                return Some(tick);
            }
        }
        None
    }

    fn sneaking_world() -> World {
        let mut w = testkit::hostile_colony(RAID_STANDING - 30, 8);
        w.set_threat_budget_for_tests(10_000);
        w
    }

    #[test]
    fn a_sneak_is_sent_only_after_the_first_year_to_a_colony_that_stands_with_none_out() {
        let after = YEAR_TICKS..YEAR_TICKS + 4000;
        let mut w = sneaking_world();
        let tick = sent_on(&mut w, after.clone()).expect("a sneak comes");
        assert!(
            w.world_map
                .parties
                .iter()
                .any(|p| matches!(p.purpose, Purpose::Sneak(_)))
        );
        let mut w = sneaking_world();
        assert!(sent_on(&mut w, 0..4000).is_none(), "grace year");
        let mut w = sneaking_world();
        w.lost = true;
        assert!(sent_on(&mut w, tick..tick + 1).is_none(), "lost");
        let mut w = sneaking_world();
        let folk: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        for id in folk {
            w.citizens.remove(id);
        }
        assert!(sent_on(&mut w, tick..tick + 1).is_none(), "no one left");
        let mut w = sneaking_world();
        let from = w.raid_sources()[0];
        assert!(w.send_raid_for_tests(from));
        let parties = w.world_map.parties.len();
        for t in after {
            w.tick = t;
            w.send_threats();
        }
        assert_eq!(w.world_map.parties.len(), parties, "one threat at a time");
    }
}
