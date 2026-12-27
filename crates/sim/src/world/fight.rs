//! Fighting on the map, kept simple (see 14). Raiders and citizens each
//! have [`HEALTH`]; a blow lands now and then on someone beside them for
//! a point or three, and a wounded fighter walks slower. A citizen who
//! sees raiders close by fights back when they are an adult in good
//! health and there are at least as many defenders as raiders near;
//! everyone else runs from the nearest raider. Raiders go for the
//! nearest loot they can reach, or failing that for a citizen; they leave
//! for the map edge once loaded, hurt, outnumbered, routed or out of
//! time. A raider who dies drops what they carried.

use std::collections::BTreeSet;

use super::blows::{BOW_RANGE, DOWN_AT, Stats, Strike, Who, resolve};
use super::raid::{LORE_DREAD, Loot, RAID_GRACE, RAID_LOAD};
use super::{AlertLevel, CitizenId, LIFT_TICKS, MOVE_TICKS, RaiderId, World};
use crate::atlas::hash;
use crate::lore::Cause;
use crate::path::for_each_step;
use crate::people::{Allegiance, DeathCause, Home, PersonId};
use crate::worldgen::deeds;
use crate::{ArmyPlan, Map};
use crate::{Event, Item, ItemKind, LifeStage, Pos, Quality, Rng, Threat};

/// Health of a citizen or raider.
pub const HEALTH: u8 = 10;
/// A fighter with this much health or less is wounded: slower, and a
/// citizen this hurt no longer fights.
pub const HURT_AT: u8 = 5;
/// Tiles across on a level within which fighters see each other, and
/// levels up or down.
pub const SIGHT: i32 = 8;
const SIGHT_LEVELS: i32 = 2;
/// Ticks between one fighter's blows.
pub const STRIKE_TICKS: u64 = 8;
/// Ticks between a raider's decisions.
const RAIDER_THINK: u64 = 5;
/// What a realm thinks less of the colony for each of its raiders slain.
const RAIDER_SLAIN_STANDING: i8 = 1;
/// An unsquadded citizen with this much harm runs rather than fights.
const LIGHT_WOUND: u8 = 2;
const BOOK_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
const BLOW_SALT: u64 = 0x5be0_cd19_137e_2179;

/// A raider's search: the plain one, unless their faction remembers
/// tiles that hurt, which cost them [`LORE_DREAD`] steps each.
pub(super) fn route_search(
    search: &mut crate::path::Search,
    map: &crate::Map,
    from: Pos,
    path: &mut Vec<Pos>,
    dread: &BTreeSet<Pos>,
    mut goal: impl FnMut(Pos) -> bool,
) -> bool {
    if dread.is_empty() {
        return search
            .best(map, from, path, 0, |p| goal(p).then_some((0, ())))
            .is_some();
    }
    let extra = |p: Pos| if dread.contains(&p) { LORE_DREAD } else { 0 };
    search.cheapest(map, from, path, extra, goal).is_some()
}

pub(super) fn near(a: Pos, b: Pos) -> bool {
    (a.x - b.x).abs() <= SIGHT && (a.y - b.y).abs() <= SIGHT && (a.z - b.z).abs() <= SIGHT_LEVELS
}

/// Melee reach: the eight neighbours, but a diagonal needs both tiles beside
/// the corner open, the same rule `for_each_step` applies to walking.
pub(super) fn beside(map: &Map, a: Pos, b: Pos) -> bool {
    if a.z != b.z || (a.x - b.x).abs() > 1 || (a.y - b.y).abs() > 1 {
        return false;
    }
    a.x == b.x
        || a.y == b.y
        || (map.walkable(a.offset(b.x - a.x, 0, 0)) && map.walkable(a.offset(0, b.y - a.y, 0)))
}

pub(super) fn distance(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).pow(2) + (a.y - b.y).pow(2)
}

impl World {
    /// One tick of fighting, when raiders are on the map.
    pub(super) fn fight(&mut self) {
        self.siege_tick();
        if self.raiders.is_empty() {
            return;
        }
        self.sneak_tick();
        let foes: Vec<(RaiderId, Pos)> = self
            .raiders
            .iter()
            .filter(|(_, r)| !self.raider_hidden(r.band))
            .map(|(id, r)| (id, r.pos))
            .collect();
        let fighters = self.citizens_react(&foes);
        self.war_animals_bite(&foes);
        self.trade_blows(&foes, &fighters);
        self.raiders_decide();
        self.raiders_move();
        self.spring_traps();
        for band in &mut self.bands {
            band.army.tick();
        }
        self.rout_bands();
        self.finish_bands();
    }

    /// Whether a citizen can fight: grown, not too old and not hurt.
    pub(super) fn can_fight(&self, cid: CitizenId) -> bool {
        self.stage_of(cid) == LifeStage::Adult
            && self.citizens.get(cid).is_some_and(|c| c.body.can_fight())
    }

    /// Citizens with raiders in sight fight or run. Returns those who
    /// fight.
    fn citizens_react(&mut self, foes: &[(RaiderId, Pos)]) -> Vec<CitizenId> {
        let ranks = self.squad_ranks();
        let defenders: Vec<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, _)| self.can_fight(id) || ranks.contains_key(&id))
            .map(|(_, c)| c.pos)
            .collect();
        let mut fighting = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let at = self.citizens.get(cid).expect("live").pos;
            let close: Vec<Pos> = foes
                .iter()
                .map(|&(_, p)| p)
                .filter(|&p| near(at, p))
                .collect();
            let squad = ranks.get(&cid).copied();
            let hunted: Vec<(RaiderId, Pos)> = squad
                .flatten()
                .and_then(|r| foes.iter().find(|&&(id, _)| id == r))
                .into_iter()
                .copied()
                .collect();
            if (close.is_empty() && hunted.is_empty()) || self.stage_of(cid) == LifeStage::Baby {
                continue;
            }
            let friends = defenders.iter().filter(|&&p| near(at, p)).count();
            let able = if squad.is_some() {
                self.squad_can_fight(cid)
            } else {
                self.can_fight(cid)
                    && self.citizens.get(cid).expect("live").body.harm() < LIGHT_WOUND
            };
            let down = squad.is_some() && self.stands_down(cid);
            let fights = able
                && !down
                && (squad.is_some()
                    || friends >= close.len()
                    || self.alert.level == AlertLevel::Fight);
            if !fights && self.holds_still(cid, able) {
                continue;
            }
            if !fights && self.citizens.get(cid).expect("live").perch.is_some() {
                self.stay_up(cid);
                continue;
            }
            let c = self.citizens.get(cid).expect("live");
            if !c.idle() || c.errand.is_some() {
                self.abandon(cid);
            }
            if fights {
                fighting.push(cid);
                self.close_in(cid, if hunted.is_empty() { foes } else { &hunted });
            } else if self.tree_at(at) {
                self.citizens.get_mut(cid).expect("live").path.clear();
                self.reach_up(cid);
            } else if !self.flee_to_tree(cid, &close) {
                self.run_from(cid, &close);
            }
        }
        fighting
    }

    /// Whether a held citizen shelters with the rest at level Off, so a
    /// squad member of theirs does not go out to the fight.
    pub(super) fn stands_down(&self, cid: CitizenId) -> bool {
        self.alert.level == AlertLevel::Off && self.sheltered(cid)
    }

    /// Whether the alert has this citizen stay where they are rather than
    /// flee: able adults at Ready, and civilians already in the shelter.
    pub(super) fn holds_still(&self, cid: CitizenId, able: bool) -> bool {
        if able && self.alert.level == AlertLevel::Ready {
            return true;
        }
        let Some(shelter) = self.alert.hold_of(cid).and_then(|b| self.burrows.get(&b)) else {
            return false;
        };
        let at = self.citizens.get(cid).expect("live").pos;
        shelter.tiles.contains(&at)
    }

    /// Whether any raider is in sight of `at`.
    pub(super) fn raider_near(&self, at: Pos) -> bool {
        self.raiders
            .iter()
            .any(|(_, r)| !self.raider_hidden(r.band) && near(at, r.pos))
    }

    /// A citizen up a tree stays there while raiders are about, leaving
    /// the work they were at.
    fn stay_up(&mut self, cid: CitizenId) {
        self.drop_forage(cid);
        self.drop_fell(cid);
        self.drop_climb(cid);
        if let Some(c) = self.citizens.get_mut(cid) {
            c.path.clear();
            if let Some(perch) = &mut c.perch {
                perch.down = false;
            }
        }
    }

    /// Walks a fighting citizen to the nearest raider.
    fn close_in(&mut self, cid: CitizenId, foes: &[(RaiderId, Pos)]) {
        let at = self.citizens.get(cid).expect("live").pos;
        let shooting = self.citizen_kit(cid).shoots()
            && foes.iter().any(|&(_, p)| self.clear_line(at, p, BOW_RANGE));
        let c = self.citizens.get_mut(cid).expect("live");
        if shooting || foes.iter().any(|&(_, p)| beside(&self.map, at, p)) {
            c.path.clear();
            return;
        }
        if !c.path.is_empty() && !(self.tick + u64::from(cid.index())).is_multiple_of(RAIDER_THINK)
        {
            return;
        }
        let mut path = std::mem::take(&mut c.path);
        self.search.best(&self.map, at, &mut path, 0, |p| {
            foes.iter().any(|&(_, f)| f == p).then_some((0, ()))
        });
        // The path ends on the raider's tile: stop beside it.
        if !path.is_empty() {
            path.remove(0);
        }
        self.citizens.get_mut(cid).expect("live").path = path;
    }

    /// A step away from the nearest raider.
    pub(super) fn run_from(&mut self, cid: CitizenId, close: &[Pos]) {
        let c = self.citizens.get_mut(cid).expect("live");
        if !c.path.is_empty() {
            return;
        }
        let at = c.pos;
        let nearest = *close
            .iter()
            .min_by_key(|&&p| distance(at, p))
            .expect("some");
        let mut best: Option<(i32, Pos)> = None;
        for_each_step(&self.map, at, |n| {
            let d = distance(n, nearest);
            if best.is_none_or(|(b, _)| d > b) {
                best = Some((d, n));
            }
        });
        if let Some((d, step)) = best
            && d > distance(at, nearest)
        {
            self.citizens.get_mut(cid).expect("live").path = vec![step];
        }
    }

    /// Everyone beside a foe may land a blow, each on their own beat, and
    /// a raider with a bow and arrows shoots from afar.
    fn trade_blows(&mut self, foes: &[(RaiderId, Pos)], fighters: &[CitizenId]) {
        let mut rng = Rng::mixed(self.tick ^ BLOW_SALT);
        let mut strikes = Vec::new();
        let targets: Vec<(CitizenId, Pos)> = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                self.stage_of(id) != LifeStage::Baby && !c.perch.is_some_and(|p| p.out_of_reach())
            })
            .map(|(id, c)| (id, c.pos))
            .collect();
        for (i, &(id, at)) in foes.iter().enumerate() {
            if !(self.tick + i as u64).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            let r = self.raiders.get(id).expect("live");
            if r.body.harm() >= DOWN_AT || !r.body.hands_free() {
                continue;
            }
            let kit = self.raider_kit(id);
            let band = r.band;
            let target = if kit.shoots() {
                self.shot_at(at, &targets)
            } else {
                targets
                    .iter()
                    .find(|&&(_, p)| beside(&self.map, at, p))
                    .map(|&(c, _)| c)
            };
            if let Some(cid) = target {
                let against = self.citizen_kit(cid);
                let result = resolve(&mut rng, Stats::RAIDER, &kit, &against);
                let result = self.opening_blow(band, result, &mut rng);
                strikes.push(Strike {
                    by: Who::Raider(id),
                    at: Who::Citizen(cid),
                    result,
                    weapon: kit.weapon,
                    shot: kit.shoots(),
                });
            }
        }
        for &cid in fighters {
            if !(self.tick + u64::from(cid.index())).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            let at = self.citizens.get(cid).expect("live").pos;
            let kit = self.citizen_kit(cid);
            let shot = kit.shoots();
            let ordered = self.kill_order_of(cid);
            let hit = |&&(id, p): &&(RaiderId, Pos)| {
                if shot {
                    self.clear_line(at, p, BOW_RANGE)
                } else {
                    beside(&self.map, at, p)
                }
                .then_some(id)
            };
            let target = foes
                .iter()
                .find(|&&(id, p)| Some(id) == ordered && hit(&&(id, p)).is_some())
                .map(|&(id, _)| id)
                .or_else(|| foes.iter().find_map(|f| hit(&f)));
            if let Some(id) = target {
                let against = self.raider_kit(id);
                strikes.push(Strike {
                    by: Who::Citizen(cid),
                    at: Who::Raider(id),
                    result: resolve(&mut rng, self.citizen_stats(cid), &kit, &against),
                    weapon: kit.weapon,
                    shot,
                });
            }
        }
        self.deal_blows(strikes);
    }

    pub(super) fn slay_raider(&mut self, id: RaiderId) {
        let r = self.raiders.remove(id).expect("live");
        self.people.die(r.person, DeathCause::Raiding);
        self.raider_kin_remember(r.person);
        self.drop_belongings(&r);
        self.loot_artifacts(r.person, r.pos);
        self.events.push(Event::RaiderSlain { at: r.pos });
    }

    /// A raider's loot and gear fall where they stood.
    pub(super) fn drop_belongings(&mut self, r: &super::Raider) {
        match r.loot {
            Some(Loot::Goods { material, amount }) => self.drop_goods(r.pos, material, amount),
            Some(Loot::Piece {
                kind,
                material,
                quality,
            }) => {
                let item = self.items.insert(Item {
                    kind,
                    material,
                    quality,
                    brew: 0,
                    maker: None,
                    book: None,
                    magic: None,
                    artifact: None,
                    at: r.pos,
                    carrier: None,
                });
                self.place_item(item, r.pos);
            }
            Some(Loot::TheOne) => {
                self.place_the_one(r.pos);
            }
            None => {}
        }
        for g in &r.gear {
            let item = self.items.insert(Item {
                kind: g.kind,
                material: g.material,
                quality: Quality::Plain,
                brew: 0,
                maker: None,
                book: None,
                magic: None,
                artifact: None,
                at: r.pos,
                carrier: None,
            });
            self.place_item(item, r.pos);
        }
    }

    /// An adult of a slain raider's kin holds the colony to blame, and the
    /// raider's realm thinks a little less of it.
    fn raider_kin_remember(&mut self, raider: PersonId) {
        let Allegiance::Faction(realm) = self.people.get(raider).allegiance else {
            return;
        };
        self.add_standing(realm, -RAIDER_SLAIN_STANDING);
        let year = self.people.year;
        let kin = self.people.family(raider).into_iter().find(|&k| {
            let p = self.people.get(k);
            k != raider
                && p.alive()
                && p.home != Home::Colony
                && p.allegiance != Allegiance::Colony
                && p.stage(year) >= LifeStage::Adult
        });
        let colony = self
            .people
            .living()
            .into_iter()
            .find(|&p| self.people.get(p).allegiance == Allegiance::Colony);
        if let (Some(kin), Some(colony)) = (kin, colony) {
            deeds::note_grudge(&mut self.people, kin, colony, Cause::KinSlain);
        }
    }

    /// A band that has lost half its people breaks, and everyone runs.
    fn rout_bands(&mut self) {
        for i in 0..self.bands.len() {
            let band = &self.bands[i];
            let present = self
                .raiders
                .iter()
                .filter(|(_, r)| r.band == band.party)
                .count() as u16;
            let lost = band.size - present - band.gone.len() as u16;
            self.bands[i].army.set_losses(lost);
            let band = &self.bands[i];
            if !band.routed && band.army.broken() {
                self.bands[i].routed = true;
                self.bands[i].army.set_plan(ArmyPlan::Retreat);
                self.events.push(Event::RaidFled {
                    from: self.bands[i].from,
                });
            }
        }
    }

    fn on_edge(&self, p: Pos) -> bool {
        let (sx, sy, _) = self.map.size();
        p.x == 0 || p.y == 0 || p.x == sx - 1 || p.y == sy - 1
    }

    /// Raiders choose where to go every few ticks: home, to loot, or
    /// at the citizens.
    fn raiders_decide(&mut self) {
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            if !(self.tick + u64::from(id.index())).is_multiple_of(RAIDER_THINK) {
                continue;
            }
            let r = self.raiders.get(id).expect("live");
            let (pos, band) = (r.pos, r.band);
            let (age, stay, routed) =
                self.bands
                    .iter()
                    .find(|b| b.party == band)
                    .map_or((u64::MAX, 0, true), |b| {
                        let done = b.routed || b.army.plan == ArmyPlan::Retreat;
                        (b.army.age, b.stay(), done)
                    });
            let sneak = self
                .bands
                .iter()
                .find(|b| b.party == band)
                .and_then(|b| b.sneak);
            let hidden = sneak.is_some_and(|s| s.hidden);
            if hidden && !routed && sneak.is_some_and(|s| s.threat == Threat::Ambush) {
                continue;
            }
            let leaving = r.loot.is_some()
                || r.down()
                || routed
                || age >= stay
                || (!hidden && self.outnumbered(pos));
            let r = self.raiders.get_mut(id).expect("live");
            if leaving && !r.leaving {
                r.path.clear();
            }
            r.leaving = leaving;
            if leaving {
                self.head_for_edge(id, age >= stay + RAID_GRACE);
            } else if let Some(s) = sneak {
                self.sneak_hunt(id, s.threat);
            } else if !self.take_loot(id) && self.raiders.get(id).expect("live").path.is_empty() {
                self.pick_target(id);
                if self.raiders.get(id).expect("live").path.is_empty() {
                    self.siege_raider_pulls(id);
                }
            }
        }
    }

    /// More than twice as many defenders as raiders in sight.
    fn outnumbered(&self, at: Pos) -> bool {
        let raiders = self
            .raiders
            .iter()
            .filter(|(_, r)| !self.raider_hidden(r.band) && near(at, r.pos))
            .count();
        let defenders = self
            .citizens
            .iter()
            .filter(|&(id, c)| near(at, c.pos) && self.can_fight(id))
            .count();
        defenders > 2 * raiders
    }

    fn head_for_edge(&mut self, id: RaiderId, out_of_time: bool) {
        let r = self.raiders.get(id).expect("live");
        let pos = r.pos;
        if self.on_edge(pos) {
            self.raider_leaves(id);
            return;
        }
        if !r.path.is_empty() {
            return;
        }
        let mut path = Vec::new();
        let (map, size) = (&self.map, self.map.size());
        let edge = |p: Pos| p.x == 0 || p.y == 0 || p.x == size.0 - 1 || p.y == size.1 - 1;
        let dread = self.dreaded_by(self.raiders.get(id).expect("live").band);
        let found = route_search(&mut self.search, map, pos, &mut path, &dread, edge);
        if found {
            self.raiders.get_mut(id).expect("live").path = path;
        } else if out_of_time {
            // Shut in with no way out: they slip away unseen.
            self.raider_leaves(id);
        }
    }

    fn raider_leaves(&mut self, id: RaiderId) {
        let r = self.raiders.remove(id).expect("live");
        let band = self
            .bands
            .iter_mut()
            .find(|b| b.party == r.band)
            .expect("raiders belong to a band");
        band.gone.push(r.person);
        band.loot += r.loot.map_or(0, Loot::value);
        let from = band.from;
        if r.loot == Some(Loot::TheOne) {
            self.ring_stolen(from, r.person);
        }
    }

    /// Picks up what lies where the raider stands, goods before items.
    fn take_loot(&mut self, id: RaiderId) -> bool {
        let r = self.raiders.get(id).expect("live");
        let pos = r.pos;
        if r.loot.is_some() {
            return false;
        }
        if self.raider_takes_ring(id) {
            return true;
        }
        let loot = if let Some(pile) = self.piles.get_mut(&pos)
            && pile.amount > pile.reserved
            && super::wealth::unit_value(pile.material) > 0
        {
            let amount = (pile.amount - pile.reserved).min(RAID_LOAD);
            pile.amount -= amount;
            let material = pile.material;
            self.prune(pos);
            self.goods_version += 1;
            Loot::Goods { material, amount }
        } else if let Some(item) =
            self.free_item_at(pos, &self.items_in_use(), self.takes_books(id))
        {
            let i = *self.items.get(item).expect("live");
            if let Some(book) = i.book {
                self.lose_book(book, crate::LossReason::Raid);
            } else {
                self.lift_item(item);
                self.items.remove(item);
            }
            Loot::Piece {
                kind: i.kind,
                material: i.material,
                quality: i.quality,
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

    /// One raider in four goes for books as well as goods.
    fn takes_books(&self, id: RaiderId) -> bool {
        hash(BOOK_SALT, 47, i64::from(id.index()), 0).is_multiple_of(4)
    }

    fn free_item_at(
        &self,
        p: Pos,
        used: &BTreeSet<crate::ItemId>,
        books: bool,
    ) -> Option<crate::ItemId> {
        self.items_at(p).iter().copied().find(|i| {
            self.items
                .get(*i)
                .is_some_and(|it| it.carrier.is_none() && (books || it.kind != ItemKind::Book))
                && !used.contains(i)
        })
    }

    /// The nearest loot they can reach, or failing that the nearest
    /// citizen.
    pub(super) fn pick_target(&mut self, id: RaiderId) {
        let pos = self.raiders.get(id).expect("live").pos;
        let used = self.items_in_use();
        let books = self.takes_books(id);
        let mut path = Vec::new();
        let loose: BTreeSet<Pos> = self
            .items
            .iter()
            .filter(|(i, it)| {
                it.carrier.is_none() && (books || it.kind != ItemKind::Book) && !used.contains(i)
            })
            .map(|(_, it)| it.at)
            .collect();
        let dread = self.dreaded_by(self.raiders.get(id).expect("live").band);
        if let Some((goal, worn)) = self.raider_ring_goal(id) {
            let found = route_search(&mut self.search, &self.map, pos, &mut path, &dread, |p| {
                p == goal
            });
            if found && worn && !path.is_empty() {
                path.remove(0);
            }
            self.raiders.get_mut(id).expect("live").path = path;
            return;
        }
        let (piles, map) = (&self.piles, &self.map);
        let found = route_search(&mut self.search, map, pos, &mut path, &dread, |p| {
            let goods = piles.get(&p).is_some_and(|pile| {
                pile.amount > pile.reserved && super::wealth::unit_value(pile.material) > 0
            });
            goods || loose.contains(&p)
        });
        if !found {
            let folk: BTreeSet<Pos> = self
                .citizens
                .iter()
                .filter(|(_, c)| !c.perch.is_some_and(|p| p.out_of_reach()))
                .map(|(_, c)| c.pos)
                .collect();
            let found = route_search(&mut self.search, &self.map, pos, &mut path, &dread, |p| {
                folk.contains(&p)
            });
            if found && !path.is_empty() {
                path.remove(0);
            }
        }
        self.raiders.get_mut(id).expect("live").path = path;
    }

    fn raiders_move(&mut self) {
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            let r = self.raiders.get_mut(id).expect("live");
            let Some(&next) = r.path.last() else {
                continue;
            };
            if r.move_cooldown > 0 {
                r.move_cooldown -= 1;
            } else if self.map.walkable(next) {
                let on_lift = super::carts::is_lift_step(&self.map, r.pos, next);
                r.pos = next;
                r.path.pop();
                r.move_cooldown = if on_lift {
                    LIFT_TICKS
                } else {
                    MOVE_TICKS - 1 + r.body.slowness()
                };
            } else {
                r.path.clear();
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::world::raid::Band;
    use crate::{ATLAS_SIZES, Allegiance, Atlas, Command, Home, Map, Purpose, WorldMap, material};

    pub(in crate::world) const Z: i32 = 10;
    /// Near the middle of the one-chunk map.
    pub(in crate::world) const M: i32 = crate::CHUNK / 2;

    /// The first town after town 0 with at least `n` adults; the realms'
    /// wars decide which towns are still full.
    pub(in crate::world) fn populous_town(a: &Atlas, n: usize) -> crate::SettlementId {
        (1..a.settlements.len() as crate::SettlementId)
            .find(|&t| a.people.adults_at(Home::Town(t)).len() >= n)
            .expect("a town with enough adults")
    }

    /// A colony of `folk` adults near the middle and `raiders` raiders
    /// beside them, as one band that has just arrived.
    pub(in crate::world) fn scene(folk: usize, raiders: usize) -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let site = (0..a.size * a.size)
            .map(|i| (i % a.size, i / a.size))
            .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
            .expect("a site town 0 can reach");
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_world_map(WorldMap::new(&a, site));
        w.set_people(a.people.clone());
        let adults = a
            .people
            .adults_at(Home::Town(populous_town(&a, folk + raiders)));
        for (i, &person) in adults.iter().take(folk).enumerate() {
            w.submit(Command::SpawnPerson {
                at: Pos::new(M - 4 + i as i32, M, Z),
                person,
            });
        }
        w.step();
        let band: Vec<_> = adults[folk..folk + raiders].to_vec();
        for (i, &person) in band.iter().enumerate() {
            w.people
                .resettle(person, Home::Road, Allegiance::Faction(0));
            w.raiders.insert(super::super::raid::Raider {
                pos: Pos::new(M + i as i32, M, Z),
                person,
                band: 77,
                body: crate::Body::default(),
                gear: Vec::new(),
                ammo: 0,
                path: Vec::new(),
                move_cooldown: 0,
                loot: None,
                leaving: false,
            });
        }
        let town = &w.world_map.settlements[1];
        let route = w
            .world_map
            .route((town.x, town.y), w.world_map.site)
            .unwrap();
        w.bands.push(Band {
            party: 77,
            from: 1,
            route,
            size: raiders as u16,
            army: crate::Army::new(crate::ArmyGoal::Loot, raiders),
            gone: Vec::new(),
            loot: 0,
            routed: false,
            hazards: Vec::new(),
            siege: None,
            reserve: Vec::new(),
            sneak: None,
        });
        w
    }

    fn run(w: &mut World, ticks: u64) {
        for _ in 0..ticks {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick);
        }
    }

    #[test]
    fn citizens_and_raiders_hurt_each_other() {
        let mut w = scene(6, 3);
        let mut harmed = false;
        for _ in 0..600 {
            w.step();
            harmed |= w.raiders.iter().any(|(_, r)| r.health() < HEALTH)
                || w.citizens.iter().any(|(_, c)| c.body.harm() > 0)
                || w.events
                    .iter()
                    .any(|e| matches!(e, Event::RaiderSlain { .. }));
        }
        assert!(harmed);
    }

    #[test]
    fn a_slain_raider_dies_in_the_register_and_drops_out_of_the_band() {
        let mut w = scene(8, 1);
        let person = w.raiders.iter().next().unwrap().1.person;
        for (_, r) in w
            .raiders
            .iter()
            .map(|(i, r)| (i, r.clone()))
            .collect::<Vec<_>>()
        {
            let id = w
                .raiders
                .iter()
                .find(|(_, x)| x.person == r.person)
                .unwrap()
                .0;
            w.raiders.get_mut(id).unwrap().set_health(1);
            w.raiders.get_mut(id).unwrap().pos = Pos::new(M - 3, M + 1, Z);
        }
        let mut slain = false;
        for _ in 0..800 {
            w.step();
            slain |= w
                .events
                .iter()
                .any(|e| matches!(e, Event::RaiderSlain { .. }));
            if slain {
                break;
            }
        }
        assert!(slain);
        assert!(matches!(
            w.people.get(person).gone,
            Some((_, crate::Gone::Died))
        ));
        assert_eq!(w.people.get(person).cause, Some(DeathCause::Raiding));
        assert!(w.raiders.is_empty());
    }

    #[test]
    fn a_hurt_raider_leaves_by_the_edge_and_walks_home() {
        let mut w = scene(0, 2);
        for index in 0..w.raiders.slot_count() {
            let id = w.raiders.id_at(index).unwrap();
            w.raiders.get_mut(id).unwrap().set_health(HEALTH - DOWN_AT);
        }
        let mut left = false;
        for _ in 0..3000 {
            w.step();
            left |= w.events.iter().any(|e| matches!(e, Event::RaidLeft { .. }));
            assert_eq!(w.check_invariants(), Ok(()));
        }
        assert!(left);
        assert!(w.bands.is_empty());
        let home = w
            .world_map
            .parties
            .iter()
            .find(|p| p.purpose == Purpose::Raid)
            .expect("they walk home");
        assert!(home.homeward);
        assert_eq!(home.members.len(), 2);
    }

    #[test]
    fn raiders_carry_goods_off_and_the_pile_shrinks() {
        let mut w = scene(0, 1);
        let at = Pos::new(M - 8, M, Z);
        w.submit(Command::AddGoods {
            at,
            material: material::FOOD,
            amount: 100,
        });
        w.step();
        let before = w.piles.get(&at).map_or(0, |p| p.amount);
        assert_eq!(before, 100);
        let mut loot = 0;
        for _ in 0..3000 {
            w.step();
            for e in w.events.iter() {
                if let Event::RaidLeft { loot: l, .. } = e {
                    loot = *l;
                }
            }
        }
        assert_eq!(loot, 20, "one raider carries one load");
        assert_eq!(w.piles.get(&at).map_or(0, |p| p.amount), 80);
    }

    #[test]
    fn a_band_that_loses_half_runs() {
        let mut w = scene(0, 2);
        let first = w.raiders.id_at(0).unwrap();
        w.slay_raider(first);
        w.rout_bands();
        assert!(w.bands[0].routed);
    }

    #[test]
    fn nobody_fights_without_raiders() {
        let mut w = scene(4, 0);
        run(&mut w, 200);
        assert!(w.citizens.iter().all(|(_, c)| c.body.harm() == 0));
    }

    #[test]
    fn wounds_mend_a_day_at_a_time() {
        let mut w = scene(1, 0);
        let id = w.citizens.id_at(0).unwrap();
        w.citizens.get_mut(id).unwrap().body = crate::Body::of_harm(3);
        for _ in 0..3 {
            w.heal_wounds();
        }
        assert_eq!(w.citizens.get(id).unwrap().body.harm(), 2);
    }

    #[test]
    fn a_settlement_rests_a_year_from_when_its_band_gets_home() {
        let mut w = scene(0, 2);
        w.bands[0].gone = w.raiders.iter().map(|(_, r)| r.person).collect();
        let band = w.bands.remove(0);
        w.band_leaves(band);
        assert_eq!(
            w.raid_rest[&1] - w.tick,
            crate::YEAR_TICKS,
            "while walking home"
        );
        let party = w.world_map.parties.pop().expect("walking home");
        w.tick += 3 * crate::SEASON_TICKS;
        w.settle_raid(&party);
        assert_eq!(w.raid_rest[&1] - w.tick, crate::YEAR_TICKS);
    }

    #[test]
    fn a_band_that_all_fell_rests_its_settlement_a_year() {
        let mut w = scene(0, 2);
        let band = w.bands.remove(0);
        w.band_leaves(band);
        assert_eq!(w.raid_rest[&1] - w.tick, crate::YEAR_TICKS);
        assert!(w.world_map.parties.is_empty());
    }

    #[test]
    fn raid_state_is_part_of_the_world_state() {
        let hash = |edit: fn(&mut World)| {
            let mut w = scene(2, 2);
            edit(&mut w);
            w.state_hash()
        };
        let base = hash(|_| {});
        assert_ne!(
            base,
            hash(|w| w
                .citizens
                .get_mut(w.citizens.id_at(0).unwrap())
                .unwrap()
                .body = crate::Body::of_harm(2))
        );
        assert_ne!(
            base,
            hash(|w| w
                .raiders
                .get_mut(w.raiders.id_at(0).unwrap())
                .unwrap()
                .set_health(3))
        );
        assert_ne!(base, hash(|w| w.bands[0].loot = 5));
        assert_ne!(base, hash(|w| w.bands[0].routed = true));
        assert_ne!(
            base,
            hash(|w| {
                w.plunder.insert(1, 9);
            })
        );
        assert_ne!(
            base,
            hash(|w| {
                w.road_loot.insert(1, 9);
            })
        );
        assert_ne!(
            base,
            hash(|w| {
                w.raid_rest.insert(1, 9);
            })
        );
    }

    #[test]
    fn a_wounded_citizen_walks_slower() {
        let steps = |wounds: u8| {
            let mut w = scene(1, 0);
            let id = w.citizens.id_at(0).unwrap();
            let c = w.citizens.get_mut(id).unwrap();
            c.body = crate::Body::of_harm(wounds);
            c.path = (1..=14).rev().map(|x| Pos::new(x, M + 2, Z)).collect();
            c.move_cooldown = 0;
            let start = c.path.len();
            for _ in 0..20 {
                w.move_citizens();
            }
            start - w.citizens.get(id).unwrap().path.len()
        };
        assert!(steps(6) < steps(0), "{} {}", steps(6), steps(0));
    }

    fn leaving_after_thinking(w: &mut World) -> bool {
        for _ in 0..RAIDER_THINK {
            w.tick += 1;
            w.raiders_decide();
        }
        w.raiders.iter().next().unwrap().1.leaving
    }

    #[test]
    fn a_raider_leaves_when_outnumbered_two_to_one_and_not_before() {
        assert!(leaving_after_thinking(&mut scene(7, 1)));
        assert!(!leaving_after_thinking(&mut scene(2, 1)));
    }

    #[test]
    fn a_raider_leaves_when_hurt_to_the_flight_point_and_not_before() {
        let hurt = |health| {
            let mut w = scene(0, 1);
            let id = w.raiders.id_at(0).unwrap();
            w.raiders.get_mut(id).unwrap().set_health(health);
            leaving_after_thinking(&mut w)
        };
        assert!(hurt(HEALTH - DOWN_AT));
        assert!(!hurt((HEALTH - DOWN_AT) + 1));
    }

    #[test]
    fn a_band_that_stays_past_its_time_is_a_violation() {
        let mut w = scene(0, 1);
        w.bands[0].army.age = crate::RAID_STAY + RAID_GRACE;
        assert_eq!(w.check_invariants(), Ok(()));
        w.bands[0].army.age += 1;
        assert_eq!(
            w.check_invariants(),
            Err(crate::Violation::RaidStalled { party: 77 })
        );
    }

    /// A one-tile-wide lane from x 0 to 12 with a loop around x 5, a linked
    /// trap in the lane at x 5, and a raider at x 10 on its way off the map.
    fn lane_with_a_linked_trap() -> World {
        use crate::{MechKind, Shape, Tile};
        let band = scene(0, 1);
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for x in 0..=12 {
            map.set(Pos::new(x, 5, Z), Tile::new(material::STONE, Shape::Floor));
        }
        for x in 3..=7 {
            map.set(Pos::new(x, 4, Z), Tile::new(material::STONE, Shape::Floor));
        }
        map.reveal_from([Pos::new(0, 5, Z)]);
        let mut w = World::new(map);
        w.set_migration(false);
        w.world_map = band.world_map;
        w.people = band.people;
        w.raiders = band.raiders;
        w.bands = band.bands;
        let (trap, lever) = (Pos::new(5, 5, Z), Pos::new(12, 5, Z));
        for (at, kind) in [(trap, MechKind::Trap), (lever, MechKind::Lever)] {
            w.submit(Command::PlaceMechanism {
                area: crate::Area::single(at),
                kind,
            });
            w.apply_pending();
        }
        w.submit(Command::LinkLever {
            lever,
            target: trap,
            on: true,
        });
        w.apply_pending();
        w.bands[0].routed = true;
        let id = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(id).unwrap().pos = Pos::new(10, 5, Z);
        w
    }

    #[test]
    fn a_leaving_raider_walks_straight_over_a_linked_trap() {
        let trap = Pos::new(5, 5, Z);
        let mut w = lane_with_a_linked_trap();
        let mut stepped = false;
        for _ in 0..400 {
            w.step();
            stepped |= w.raiders.iter().any(|(_, r)| r.pos == trap);
        }
        assert!(w.raiders.iter().next().is_none(), "the raider got away");
        assert!(stepped, "the raider took the short way over the trap");
    }

    #[test]
    fn a_citizen_walks_straight_over_a_linked_colony_trap_unhurt() {
        let trap = Pos::new(5, 5, Z);
        let mut w = lane_with_a_linked_trap();
        let id = w.raiders.id_at(0).unwrap();
        w.raiders.remove(id);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(10, 5, Z),
        });
        w.submit(Command::AddItem {
            at: Pos::new(10, 5, Z),
            kind: crate::ItemKind::Pick,
            material: material::STONE,
        });
        w.apply_pending();
        w.submit(Command::Designate {
            area: crate::Area::single(Pos::new(0, 4, Z)),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        w.apply_pending();
        let mut stepped = false;
        for _ in 0..400 {
            w.step();
            stepped |= w.citizens.iter().any(|(_, c)| c.pos == trap);
            if w.citizens.iter().any(|(_, c)| c.pos.x <= 1) {
                break;
            }
        }
        assert!(w.citizens.iter().any(|(_, c)| c.pos.x <= 1), "got there");
        assert!(stepped, "the citizen took the short way over the trap");
        assert!(w.citizens.iter().all(|(_, c)| c.body.harm() == 0), "unhurt");
        let Some(crate::Mech::Trap(t)) = w.mechs.get(&trap) else {
            panic!("the trap is still there");
        };
        assert_eq!(t.ready_at, 0, "never set off, still armed");
        assert!(
            !w.events
                .iter()
                .any(|e| matches!(e, Event::TrapSprung { .. }))
        );
    }

    #[test]
    fn a_leaving_raider_is_hurt_crossing_a_colony_trap_no_lever_drives() {
        let (trap, lever) = (Pos::new(5, 5, Z), Pos::new(12, 5, Z));
        let mut w = lane_with_a_linked_trap();
        w.submit(Command::LinkLever {
            lever,
            target: trap,
            on: false,
        });
        w.apply_pending();
        let id = w.raiders.id_at(0).unwrap();
        let start = w.raiders.get(id).unwrap().health();
        let mut hurt = false;
        for _ in 0..400 {
            w.step();
            hurt |= w.raiders.iter().any(|(_, r)| r.health() < start);
        }
        assert!(hurt, "the trap hurt the raider");
    }

    fn foes_of(w: &World) -> Vec<(RaiderId, Pos)> {
        w.raiders.iter().map(|(id, r)| (id, r.pos)).collect()
    }

    #[test]
    fn only_healthy_adults_fight() {
        let mut w = scene(1, 0);
        let (cid, _) = w.citizens.iter().next().expect("one");
        assert!(w.can_fight(cid));
        w.people.year = 1000;
        assert_eq!(w.stage_of(cid), LifeStage::Elder);
        assert!(!w.can_fight(cid));
        w.people.year = -1000;
        assert_eq!(w.stage_of(cid), LifeStage::Baby);
        assert!(!w.can_fight(cid));
        w.people.year = 0;
        w.citizens.get_mut(cid).expect("live").body.hurt_part(
            crate::BodyPart::Leg,
            crate::Wound::Burn,
            9,
        );
        assert!(!w.can_fight(cid));
    }

    #[test]
    fn a_hurt_citizen_up_a_tree_stays_up_while_raiders_are_near() {
        let mut w = scene(1, 1);
        let (cid, _) = w.citizens.iter().next().expect("one");
        let c = w.citizens.get_mut(cid).expect("live");
        c.body
            .hurt_part(crate::BodyPart::Leg, crate::Wound::Burn, 9);
        c.perch = Some(crate::Perch {
            height: 3,
            down: true,
        });
        c.path = vec![Pos::new(M, M + 5, Z)];
        let foes = foes_of(&w);
        assert!(w.citizens_react(&foes).is_empty());
        let c = w.citizens.get(cid).expect("live");
        assert!(c.path.is_empty());
        assert!(c.perch.is_some_and(|p| !p.down));
    }

    #[test]
    fn raiders_strike_grown_citizens_only() {
        let grown = scene(1, 1).people.year;
        for (year, struck) in [(grown, true), (-1000, false)] {
            let mut w = scene(1, 1);
            w.people.year = year;
            let (cid, _) = w.citizens.iter().next().expect("one");
            let (_, raider) = w.raiders.iter().next().expect("one");
            w.citizens.get_mut(cid).expect("live").pos = raider.pos.offset(1, 0, 0);
            let foes = foes_of(&w);
            for t in 0..64 {
                w.tick = t;
                w.trade_blows(&foes, &[]);
            }
            let hurt = w.citizens.iter().any(|(_, c)| !c.body.is_whole());
            assert_eq!(
                hurt || w.citizens.iter().count() == 0,
                struck,
                "year {year:?}"
            );
        }
    }

    #[test]
    fn raiders_go_for_citizens_who_can_be_reached() {
        let mut w = scene(2, 1);
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        let (rid, _) = w.raiders.iter().next().expect("one");
        w.citizens.get_mut(ids[1]).expect("live").perch = Some(crate::Perch {
            height: crate::world::perch::CLIMB_TICKS,
            down: false,
        });
        w.pick_target(rid);
        let far = w.raiders.get(rid).expect("live").path.len();
        w.citizens.get_mut(ids[1]).expect("live").perch = None;
        w.pick_target(rid);
        let near = w.raiders.get(rid).expect("live").path.len();
        assert_eq!((far, near), (3, 2));
    }

    #[test]
    fn an_outnumbered_citizen_with_no_tree_runs_a_step_away() {
        let mut w = scene(1, 2);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        let at = w.citizens.get(cid).unwrap().pos;
        let ids: Vec<_> = w.raiders.iter().map(|(id, _)| id).collect();
        for (i, id) in ids.iter().enumerate() {
            w.raiders.get_mut(*id).unwrap().pos = Pos::new(at.x + 2, at.y + i as i32, at.z);
        }
        let foes: Vec<_> = w.raiders.iter().map(|(id, r)| (id, r.pos)).collect();
        w.trees.clear();
        w.plants.clear();
        w.citizens.get_mut(cid).unwrap().path.clear();
        let fighting = w.citizens_react(&foes);
        assert!(fighting.is_empty());
        let path = &w.citizens.get(cid).unwrap().path;
        assert_eq!(path.len(), 1);
    }

    #[test]
    fn a_squad_member_fights_raiders_unless_held_at_level_off() {
        let mut w = scene(1, 1);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.add_squad();
        w.join_squad(0, cid);
        let at = w.citizens.get(cid).unwrap().pos;
        let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
        w.raiders.get_mut(rid).unwrap().pos = Pos::new(at.x + 2, at.y, at.z);
        let foes: Vec<_> = w.raiders.iter().map(|(id, r)| (id, r.pos)).collect();
        assert_eq!(w.citizens_react(&foes), vec![cid], "free to fight");
        w.submit(crate::Command::AddBurrow);
        w.apply_pending();
        w.alert.shelter = w.burrows.keys().next().copied();
        w.alert.held.insert(cid);
        assert!(w.citizens_react(&foes).is_empty(), "held at Off");
        w.alert.level = AlertLevel::Fight;
        assert_eq!(w.citizens_react(&foes), vec![cid], "Fight sends it out");
    }

    /// A walking citizen (a path of one step) and the lone raider, the
    /// citizen `dx` tiles west of it, on a tick that is no thinking beat.
    fn walker_by_raider(dx: i32) -> (World, CitizenId, (RaiderId, Pos)) {
        let mut w = scene(1, 1);
        let cid = w.citizens.iter().next().expect("a citizen").0;
        let (rid, r) = w.raiders.iter().next().expect("a raider");
        let foe = (rid, r.pos);
        let c = w.citizens.get_mut(cid).unwrap();
        c.pos = foe.1.offset(-dx, 0, 0);
        c.path = vec![c.pos.offset(0, 1, 0)];
        while (w.tick + u64::from(cid.index())).is_multiple_of(RAIDER_THINK) {
            w.tick += 1;
        }
        (w, cid, foe)
    }

    #[test]
    fn a_fighter_beside_a_raider_stops_walking() {
        let (mut w, cid, foe) = walker_by_raider(1);
        w.close_in(cid, &[foe]);
        assert!(w.citizens.get(cid).unwrap().path.is_empty());
    }

    #[test]
    fn a_fighter_still_away_from_a_raider_keeps_walking_between_thinking_beats() {
        let (mut w, cid, foe) = walker_by_raider(3);
        w.close_in(cid, &[foe]);
        assert_eq!(w.citizens.get(cid).unwrap().path.len(), 1);
    }

    #[test]
    fn an_archer_with_a_clear_line_stops_walking_before_the_raider_is_beside_them() {
        let (mut w, cid, foe) = walker_by_raider(4);
        let c = w.citizens.get_mut(cid).unwrap();
        c.arms.worn.push(crate::world::squads::Worn {
            kind: crate::ItemKind::Bow,
            material: material::STONE,
            quality: crate::Quality::Plain,
        });
        c.arms.ammo = 5;
        let at = c.pos;
        assert!(w.citizen_kit(cid).shoots());
        assert!(w.clear_line(at, foe.1, BOW_RANGE));
        assert!(!beside(&w.map, at, foe.1));
        w.close_in(cid, &[foe]);
        assert!(w.citizens.get(cid).unwrap().path.is_empty());
    }

    #[test]
    fn reach_along_a_row_or_column_does_not_need_the_corner_tiles() {
        let mut w = scene(0, 0);
        let a = Pos::new(M, M, Z);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let b = a.offset(dx, dy, 0);
            w.map
                .set(b, crate::Tile::new(material::STONE, crate::Shape::Wall));
            assert!(beside(&w.map, a, b), "{dx},{dy}");
        }
    }
}
