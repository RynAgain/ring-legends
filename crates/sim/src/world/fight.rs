//! Fighting on the map, kept simple (see 14). Raiders and citizens each
//! have [`HEALTH`]; a blow lands now and then on someone beside them for
//! a point or three, and a wounded fighter walks slower. A citizen who
//! sees raiders close by fights back when they are an adult in good
//! health and there are at least as many defenders as raiders near;
//! everyone else runs from the nearest raider. Raiders go for the
//! nearest loot they can reach, or failing that for a citizen; they leave
//! for the map edge once loaded, hurt, outnumbered, routed or out of
//! time. A raider who dies drops what they carried.

use crate::grievance::Grievance;
use crate::lore::Holder;
use std::collections::{BTreeMap, BTreeSet};

use super::blows::{BOW_RANGE, DOWN_AT, Stats, Strike, Who, resolve};
use super::raid::{LORE_DREAD, Loot, RAID_GRACE, RAID_LOAD, WALK_BASE, raid_goods};
use super::{AlertLevel, CitizenId, LIFT_TICKS, MOVE_TICKS, RaiderId, World};
use crate::atlas::hash;
use crate::lore::Cause;
use crate::path::for_each_step;
use crate::people::{Allegiance, DeathCause, Home, PersonId};
use crate::worldgen::deeds;
use crate::{ArmyPlan, Map};
use crate::{Event, Happened, Item, ItemKind, LifeStage, Pos, Quality, Rng, Threat};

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
/// Steps of one run away from a beast.
const RAIDER_FLEES: usize = 3;
/// What a realm thinks less of the colony for each of its raiders slain.
const RAIDER_SLAIN_STANDING: i8 = 1;
/// An unsquadded citizen with this much harm runs rather than fights.
const LIGHT_WOUND: u8 = 2;
/// What a raider may pick up where they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Take {
    /// Only what is worth a raid.
    Worthy,
    /// Anything of value: nothing better is in reach.
    Any,
    Nothing,
}

/// What lies on a tile for a raider: its best load worth a raid (nought
/// when there is none) and how many raiders it can load.
#[derive(Default)]
struct Spot {
    worth: u64,
    loads: usize,
}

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

    /// Whether a citizen can fight: grown, not too old and not hurt. An old
    /// orc seeking a death in battle is never too old.
    pub(super) fn can_fight(&self, cid: CitizenId) -> bool {
        self.fit_stage(cid) && self.citizens.get(cid).is_some_and(|c| c.body.can_fight())
    }

    /// Whether a person is an old orc, seeking a death in battle.
    pub(super) fn person_seeks(&self, person: PersonId) -> bool {
        self.people.get(person).seeks_death(self.people.year)
    }

    /// Whether a citizen is an old orc, seeking a death in battle.
    pub(super) fn citizen_seeks(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .is_some_and(|p| self.person_seeks(p))
    }

    /// Grown, and not yet too old to fight, unless an orc seeks the fight.
    pub(super) fn fit_stage(&self, cid: CitizenId) -> bool {
        match self.stage_of(cid) {
            LifeStage::Adult => true,
            LifeStage::Elder => self.citizen_seeks(cid),
            _ => false,
        }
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
            let seeker = self.citizen_seeks(cid);
            let hunted: Vec<(RaiderId, Pos)> = if seeker {
                foes.to_vec()
            } else {
                squad
                    .flatten()
                    .and_then(|r| foes.iter().find(|&&(id, _)| id == r))
                    .into_iter()
                    .copied()
                    .collect()
            };
            if (close.is_empty() && hunted.is_empty()) || self.stage_of(cid) == LifeStage::Baby {
                continue;
            }
            // Someone on their assigned post stays there unless hurt.
            let c = self.citizens.get(cid).expect("live");
            if c.crew.is_some() && !c.body.needs_care() && self.due_on_post(cid) {
                continue;
            }
            let friends = defenders.iter().filter(|&&p| near(at, p)).count();
            let able = if squad.is_some() {
                self.squad_can_fight(cid)
            } else {
                self.can_fight(cid)
                    && (seeker || self.citizens.get(cid).expect("live").body.harm() < LIGHT_WOUND)
            };
            let down = squad.is_some() && self.stands_down(cid);
            let fights = able
                && !down
                && (squad.is_some()
                    || seeker
                    || friends >= close.len()
                    || self.alert.level == AlertLevel::Fight);
            if self.citizens.get(cid).expect("live").played {
                if able {
                    fighting.push(cid);
                }
                continue;
            }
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
            } else if !close.is_empty() && !self.flee_to_tree(cid, &close) {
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
        let at = c.pos;
        let Some(&nearest) = close.iter().min_by_key(|&&p| distance(at, p)) else {
            return;
        };
        if !c.path.is_empty() {
            return;
        }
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
                let result = self.opening_blow(band, result, kit.blow().wound(), &mut rng);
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
        let seeker = self.person_seeks(r.person);
        self.people.die(r.person, DeathCause::Raiding);
        if seeker {
            self.chronicle(Happened::SoughtDeath {
                person: r.person,
                against: None,
            });
        }
        self.raider_kin_remember(r.person);
        if let Allegiance::Faction(realm) = self.people.get(r.person).allegiance {
            self.slew(realm, r.person);
            // What the raider carried is the colony's now, and was theirs.
            for artifact in 0..self.people.lore.artifacts.len() as u16 {
                let held = self.people.lore.artifacts[usize::from(artifact)].holder;
                if held == Holder::Person(r.person) {
                    self.wronged(realm, Grievance::Artifact { artifact });
                }
            }
        }
        self.drop_belongings(&r);
        self.loot_artifacts(r.person, r.pos);
        self.lay_out_stranger(r.person, r.pos);
        self.death_blood(r.pos, crate::Death::Slain);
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
            Some(Loot::FirstStar) => {
                self.place_first_star(r.pos);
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
            if self.raider_meets_beasts(id) {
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
            let seeker = !hidden && self.person_seeks(r.person);
            let leaving = if seeker {
                r.down() || age >= stay + RAID_GRACE
            } else {
                r.loot.is_some()
                    || r.down()
                    || routed
                    || age >= stay
                    || (!hidden && self.outnumbered(pos))
            };
            let r = self.raiders.get_mut(id).expect("live");
            if leaving && !r.leaving {
                r.path.clear();
            }
            r.leaving = leaving;
            if leaving {
                self.head_for_edge(id, age >= stay + RAID_GRACE);
            } else if let Some(s) = sneak {
                self.sneak_hunt(id, s.threat);
            } else if self.raiders.get(id).expect("live").path.is_empty() {
                let take = self.pick_target(id);
                if self.raiders.get(id).expect("live").path.is_empty()
                    && (seeker || !self.take_loot(id, take))
                {
                    self.siege_raider_pulls(id);
                }
            }
        }
    }

    /// A raider with a beast in sight stands and fights when enough of
    /// their own are near, and else runs from it. Whether one is in sight.
    pub(super) fn raider_meets_beasts(&mut self, id: RaiderId) -> bool {
        if self.monsters.list.is_empty() && !self.animals.iter().any(|(_, a)| a.fights()) {
            return false;
        }
        let r = self.raiders.get(id).expect("live");
        let (pos, down, person) = (r.pos, r.down(), r.person);
        if self.raider_hidden(r.band) {
            return false;
        }
        let (spots, threat) = self.raider_dangers(id, pos);
        let Some(&nearest) = spots.iter().min_by_key(|&&p| distance(pos, p)) else {
            return false;
        };
        let friends = self
            .raiders
            .iter()
            .filter(|(_, r)| !r.down() && !self.raider_hidden(r.band) && near(pos, r.pos))
            .count();
        let mut path = Vec::new();
        if !down && (friends >= threat || self.person_seeks(person)) {
            if !spots.iter().any(|&p| beside(&self.map, pos, p)) {
                self.search.best(&self.map, pos, &mut path, 0, |p| {
                    spots.contains(&p).then_some((0, ()))
                });
                if !path.is_empty() {
                    path.remove(0);
                }
            }
        } else {
            let mut at = pos;
            while path.len() < RAIDER_FLEES {
                let mut best = (distance(at, nearest), at);
                for_each_step(&self.map, at, |n| {
                    if distance(n, nearest) > best.0 {
                        best = (distance(n, nearest), n);
                    }
                });
                if best.1 == at {
                    break;
                }
                at = best.1;
                path.push(at);
            }
            path.reverse();
        }
        self.raiders.get_mut(id).expect("live").path = path;
        true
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
        if r.loot == Some(Loot::FirstStar) {
            self.ring_stolen(from, r.person);
        }
    }

    /// Picks up the best of what lies where the raider stands.
    fn take_loot(&mut self, id: RaiderId, take: Take) -> bool {
        let r = self.raiders.get(id).expect("live");
        let pos = r.pos;
        if r.loot.is_some() || take == Take::Nothing {
            return false;
        }
        if self.raider_takes_ring(id) {
            return true;
        }
        // Worth a raid ranks first, then what it is worth.
        let goods = self
            .piles
            .get(&pos)
            .filter(|p| p.amount > p.reserved)
            .and_then(|p| {
                let amount = (p.amount - p.reserved).min(RAID_LOAD);
                let value = super::wealth::unit_value(p.material) * u64::from(amount);
                let worthy = raid_goods(p.material, amount).is_some();
                (value > 0).then_some((worthy, value))
            });
        let (used, books) = (self.items_in_use(), self.takes_books(id));
        let item =
            self.items_at(pos)
                .iter()
                .copied()
                .filter(|&i| {
                    self.items.get(i).is_some_and(|it| {
                        it.carrier.is_none() && (books || it.kind != ItemKind::Book)
                    }) && !used.contains(&i)
                })
                .map(|i| match self.raid_item(i) {
                    Some(value) => ((true, value), i),
                    None => ((false, self.item_worth(i)), i),
                })
                .max_by_key(|&(rank, i)| (rank, std::cmp::Reverse(i)));
        let wanted = |rank: &(bool, u64)| rank.0 || take == Take::Any;
        let goods = goods.filter(wanted);
        let item = item.filter(|(rank, _)| wanted(rank));
        let loot = match (goods, item) {
            (Some(g), i) if i.is_none_or(|(rank, _)| g >= rank) => {
                let pile = self.piles.get_mut(&pos).expect("checked");
                let amount = (pile.amount - pile.reserved).min(RAID_LOAD);
                pile.amount -= amount;
                let material = pile.material;
                self.prune(pos);
                self.goods_version += 1;
                Loot::Goods { material, amount }
            }
            (_, Some((_, item))) => {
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
            }
            _ => return false,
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

    /// Every tile with something a raider would carry off.
    fn loot_spots(&self, books: bool) -> BTreeMap<Pos, Spot> {
        let used = self.items_in_use();
        let mut spots: BTreeMap<Pos, Spot> = BTreeMap::new();
        for (&at, pile) in &self.piles {
            let free = pile.amount.saturating_sub(pile.reserved);
            if free > 0 && super::wealth::unit_value(pile.material) > 0 {
                let spot = spots.entry(at).or_default();
                spot.worth = raid_goods(pile.material, free).unwrap_or(0);
                spot.loads = usize::from(free.div_ceil(RAID_LOAD));
            }
        }
        for (id, it) in self.items.iter() {
            if it.carrier.is_none() && (books || it.kind != ItemKind::Book) && !used.contains(&id) {
                let spot = spots.entry(it.at).or_default();
                spot.worth = spot.worth.max(self.raid_item(id).unwrap_or(0));
                spot.loads += 1;
            }
        }
        spots
    }

    /// The load worth most for its walk that no one else is on the way
    /// to; with nothing worth a raid in reach a small band takes the
    /// nearest of the rest; failing that the nearest citizen. Half of an
    /// army at war goes for the citizens first.
    pub(super) fn pick_target(&mut self, id: RaiderId) -> Take {
        let r = self.raiders.get(id).expect("live");
        let (pos, band, person) = (r.pos, r.band, r.person);
        let dread = self.dreaded_by(band);
        let seeker = self.person_seeks(person);
        let mut path = Vec::new();
        if !seeker && let Some((goal, worn)) = self.raider_ring_goal(id) {
            let found = route_search(&mut self.search, &self.map, pos, &mut path, &dread, |p| {
                p == goal
            });
            if found && worn && !path.is_empty() {
                path.remove(0);
            }
            self.raiders.get_mut(id).expect("live").path = path;
            return Take::Worthy;
        }
        let band = self.bands.iter().find(|b| b.party == band);
        let army = band.is_some_and(|b| b.siege.is_some());
        let at_war = army
            && band.is_some_and(|b| {
                self.at_war_with(self.world_map.settlements[usize::from(b.from)].faction)
            });
        if at_war && id.index().is_multiple_of(2) && self.walk_to_folk(id, &dread) {
            return Take::Nothing;
        }
        if !seeker {
            let spots = self.loot_spots(self.takes_books(id));
            let mut claims: BTreeMap<Pos, usize> = BTreeMap::new();
            for (other, r) in self.raiders.iter() {
                if other != id
                    && !r.leaving
                    && let Some(&goal) = r.path.first()
                {
                    *claims.entry(goal).or_default() += 1;
                }
            }
            const WORTHY: u64 = 1 << 62;
            let mut worth_in_reach = false;
            let richest = spots.values().map(|s| s.worth).max().unwrap_or(0);
            let rate = |worth: u64, steps: u64| WORTHY + worth * 1024 / (steps + WALK_BASE);
            let most = |steps: u32| match richest {
                0 => WORTHY - 1 - u64::from(steps),
                _ => rate(richest, u64::from(steps)),
            };
            let score = |p: Pos, steps: u32| {
                let Some(spot) = spots.get(&p) else {
                    return 0;
                };
                let steps = u64::from(steps);
                if spot.worth > 0 {
                    worth_in_reach = true;
                    if claims.get(&p).is_some_and(|&n| n >= spot.loads) {
                        return 0;
                    }
                    rate(spot.worth, steps)
                } else if army {
                    0
                } else {
                    WORTHY - 1 - steps
                }
            };
            let goal = self.search.richest(&self.map, pos, &mut path, score, most);
            if let Some(goal) = goal {
                let worthy = spots[&goal].worth > 0;
                if worthy || !worth_in_reach {
                    if !dread.is_empty() {
                        route_search(&mut self.search, &self.map, pos, &mut path, &dread, |p| {
                            p == goal
                        });
                    }
                    self.raiders.get_mut(id).expect("live").path = path;
                    return if worthy { Take::Worthy } else { Take::Any };
                }
            }
        }
        if !self.walk_to_folk(id, &dread) {
            self.raiders.get_mut(id).expect("live").path = Vec::new();
        }
        Take::Worthy
    }

    /// Sets the way to beside the nearest citizen. False when none can be
    /// reached.
    fn walk_to_folk(&mut self, id: RaiderId, dread: &BTreeSet<Pos>) -> bool {
        let pos = self.raiders.get(id).expect("live").pos;
        let folk: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter(|(_, c)| !c.perch.is_some_and(|p| p.out_of_reach()))
            .map(|(_, c)| c.pos)
            .collect();
        let mut path = Vec::new();
        let found = route_search(&mut self.search, &self.map, pos, &mut path, dread, |p| {
            folk.contains(&p)
        });
        if found {
            if !path.is_empty() {
                path.remove(0);
            }
            self.raiders.get_mut(id).expect("live").path = path;
        }
        found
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
    use crate::{
        ATLAS_SIZES, Allegiance, Atlas, Command, Death, Home, Map, Purpose, WorldMap, material,
    };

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

    /// Makes `person` a `folk` of the given age.
    fn aged(w: &mut World, person: PersonId, folk: crate::Folk, age: i32) {
        w.people.set_folk(person, folk);
        w.people.set_age(person, age);
    }

    /// An old orc seeking battle is one past nine tenths of fifty years.
    const SEEKING: i32 = 45;

    #[test]
    fn an_old_orc_citizen_can_fight_as_an_elder_and_others_cannot() {
        let seeks = |folk, age| {
            let mut w = scene(1, 0);
            let (cid, c) = w.citizens.iter().next().expect("one");
            let person = c.person.expect("a person");
            aged(&mut w, person, folk, age);
            w.add_squad();
            w.join_squad(0, cid);
            (w.can_fight(cid), w.squad_can_fight(cid))
        };
        assert_eq!(seeks(crate::Folk::Orc, 55), (true, true), "elder orc");
        assert_eq!(seeks(crate::Folk::Orc, SEEKING), (true, true), "adult orc");
        assert_eq!(seeks(crate::Folk::Men, 75), (false, false), "elder man");
        assert_eq!(
            seeks(crate::Folk::Goblin, 45),
            (false, false),
            "elder goblin"
        );
    }

    #[test]
    fn a_hurt_old_orc_citizen_cannot_fight() {
        let mut w = scene(1, 0);
        let (cid, c) = w.citizens.iter().next().expect("one");
        let person = c.person.expect("a person");
        aged(&mut w, person, crate::Folk::Orc, 55);
        w.citizens.get_mut(cid).expect("live").body.hurt_part(
            crate::BodyPart::Leg,
            crate::Wound::Burn,
            9,
        );
        assert!(!w.can_fight(cid));
    }

    /// One citizen of `folk` and `age` against three raiders two tiles away.
    fn outnumbered(folk: crate::Folk, age: i32) -> Vec<CitizenId> {
        let mut w = scene(1, 3);
        let (_, c) = w.citizens.iter().next().expect("one");
        let (person, at) = (c.person.expect("a person"), c.pos);
        aged(&mut w, person, folk, age);
        let ids: Vec<_> = w.raiders.iter().map(|(id, _)| id).collect();
        for (i, id) in ids.iter().enumerate() {
            w.raiders.get_mut(*id).unwrap().pos = Pos::new(at.x + 2, at.y + i as i32, at.z);
        }
        w.trees.clear();
        w.plants.clear();
        let foes = foes_of(&w);
        w.citizens_react(&foes)
    }

    #[test]
    fn an_old_orc_citizen_fights_a_band_that_sends_others_running() {
        assert_eq!(outnumbered(crate::Folk::Orc, SEEKING).len(), 1);
        assert_eq!(outnumbered(crate::Folk::Orc, 55).len(), 1, "an elder");
        assert!(outnumbered(crate::Folk::Orc, SEEKING - 1).is_empty());
        assert!(outnumbered(crate::Folk::Men, 30).is_empty());
        assert!(outnumbered(crate::Folk::Men, 69).is_empty());
        assert!(outnumbered(crate::Folk::Goblin, 36).is_empty());
    }

    #[test]
    fn a_wounded_old_orc_citizen_keeps_fighting_where_others_would_not() {
        let mut w = scene(1, 1);
        let (cid, c) = w.citizens.iter().next().expect("one");
        let (person, at) = (c.person.expect("a person"), c.pos);
        aged(&mut w, person, crate::Folk::Orc, SEEKING);
        w.citizens.get_mut(cid).expect("live").body = crate::Body::of_harm(LIGHT_WOUND);
        let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
        w.raiders.get_mut(rid).unwrap().pos = Pos::new(at.x + 2, at.y, at.z);
        let foes = foes_of(&w);
        assert!(w.citizens.get(cid).unwrap().body.can_fight());
        assert_eq!(w.citizens_react(&foes), vec![cid]);
        aged(&mut w, person, crate::Folk::Men, 30);
        w.citizens.get_mut(cid).unwrap().path.clear();
        assert!(w.citizens_react(&foes).is_empty());
    }

    #[test]
    fn an_old_orc_citizen_hunts_raiders_beyond_its_own_sight() {
        let mut w = scene(1, 1);
        let (cid, c) = w.citizens.iter().next().expect("one");
        let (person, at) = (c.person.expect("a person"), c.pos);
        let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
        let far = Pos::new(at.x + 12, at.y, at.z);
        w.raiders.get_mut(rid).unwrap().pos = far;
        let foes = foes_of(&w);
        aged(&mut w, person, crate::Folk::Men, 30);
        assert!(w.citizens_react(&foes).is_empty());
        aged(&mut w, person, crate::Folk::Orc, SEEKING);
        assert_eq!(w.citizens_react(&foes), vec![cid]);
    }

    /// A lone raider of the given folk and age in a colony of seven.
    fn raider_of(folk: crate::Folk, age: i32) -> World {
        let mut w = scene(7, 1);
        let person = w.raiders.iter().next().unwrap().1.person;
        aged(&mut w, person, folk, age);
        w
    }

    #[test]
    fn an_old_orc_raider_fights_on_outnumbered_and_others_leave() {
        assert!(leaving_after_thinking(&mut raider_of(crate::Folk::Men, 30)));
        assert!(leaving_after_thinking(&mut raider_of(
            crate::Folk::Orc,
            SEEKING - 1
        )));
        assert!(!leaving_after_thinking(&mut raider_of(
            crate::Folk::Orc,
            SEEKING
        )));
        assert!(!leaving_after_thinking(&mut raider_of(
            crate::Folk::Orc,
            60
        )));
    }

    #[test]
    fn an_old_orc_raider_does_not_leave_with_loot_or_when_the_band_is_routed() {
        let leaves = |folk, loaded: bool, routed: bool| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, SEEKING);
            if loaded {
                w.raiders.get_mut(rid).unwrap().loot = Some(Loot::Goods {
                    material: material::FOOD,
                    amount: 5,
                });
            }
            w.bands[0].routed = routed;
            leaving_after_thinking(&mut w)
        };
        assert!(leaves(crate::Folk::Men, true, false));
        assert!(leaves(crate::Folk::Men, false, true));
        assert!(!leaves(crate::Folk::Orc, true, false));
        assert!(!leaves(crate::Folk::Orc, false, true));
    }

    #[test]
    fn an_old_orc_raider_leaves_when_down_and_only_long_after_the_raid_should_end() {
        let leaves = |folk, health: Option<u8>, age: Option<u64>| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, SEEKING);
            if let Some(h) = health {
                w.raiders.get_mut(rid).unwrap().set_health(h);
            }
            if let Some(a) = age {
                w.bands[0].army.age = w.bands[0].stay() + a;
            }
            leaving_after_thinking(&mut w)
        };
        let orc = crate::Folk::Orc;
        assert!(leaves(orc, Some(HEALTH - DOWN_AT), None), "down");
        assert!(!leaves(orc, Some(HEALTH - DOWN_AT + 1), None));
        assert!(leaves(crate::Folk::Men, None, Some(0)));
        assert!(!leaves(orc, None, Some(0)), "past its stay");
        assert!(!leaves(orc, None, Some(RAID_GRACE - 1)));
        assert!(leaves(orc, None, Some(RAID_GRACE)));
    }

    #[test]
    fn an_old_orc_raider_goes_for_the_colonists_and_not_the_goods() {
        let target = |folk, age| {
            let mut w = scene(1, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, age);
            let pile = Pos::new(M + 6, M, Z);
            w.submit(Command::AddGoods {
                at: pile,
                material: material::FOOD,
                amount: 100,
            });
            w.step();
            w.raiders.get_mut(rid).unwrap().pos = Pos::new(M, M, Z);
            w.pick_target(rid);
            (w.raiders.get(rid).unwrap().path.first().copied(), pile)
        };
        let (goal, pile) = target(crate::Folk::Men, 30);
        assert_eq!(goal, Some(pile), "others go for the goods");
        let (goal, pile) = target(crate::Folk::Orc, SEEKING);
        let goal = goal.expect("a way to the colonists");
        assert!(goal.x < M && goal != pile, "{goal:?}");
    }

    #[test]
    fn a_slain_old_orc_raider_is_told_as_a_death_sought() {
        let sought = |folk, age| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, age);
            w.slay_raider(rid);
            assert_eq!(w.people.get(person).cause, Some(DeathCause::Raiding));
            w.people.history.entries().iter().any(|e| {
                e.what
                    == Happened::SoughtDeath {
                        person,
                        against: None,
                    }
            })
        };
        assert!(sought(crate::Folk::Orc, SEEKING));
        assert!(!sought(crate::Folk::Orc, SEEKING - 1));
        assert!(!sought(crate::Folk::Men, 69));
    }

    fn hostile_town(w: &mut World, from: crate::SettlementId) {
        let faction = w.world_map.settlements[usize::from(from)].faction;
        w.world_map.standing[usize::from(faction)] = crate::world::raid::RAID_STANDING;
    }

    #[test]
    fn a_town_of_a_realm_at_peace_with_the_colony_sends_no_old_orcs_against_it() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        let faction = usize::from(w.world_map.settlements[usize::from(from)].faction);
        let old = w.people.adults_at(Home::Town(from))[0];
        aged(&mut w, old, crate::Folk::Orc, 55);
        w.world_map.standing[faction] = crate::world::raid::RAID_STANDING + 1;
        assert!(!w.at_war_with(faction as crate::FactionId));
        assert!(w.old_orcs_at(from).is_empty());
        w.world_map.standing[faction] = crate::world::raid::RAID_STANDING;
        assert_eq!(w.old_orcs_at(from), [old]);
    }

    #[test]
    fn an_old_orc_raider_comes_very_armed_and_a_young_one_as_the_colony_is_worth() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        let adults = w.people.adults_at(Home::Town(from));
        let (old, young) = (adults[0], adults[1]);
        aged(&mut w, old, crate::Folk::Orc, 55);
        aged(&mut w, young, crate::Folk::Orc, SEEKING - 1);
        let at = Pos::new(M, M, Z);
        let gear_of = |w: &mut World, p| {
            w.put_raider(p, 77, at);
            let id = w.raiders.id_at(w.raiders.len() - 1).unwrap();
            w.raiders.get(id).unwrap().gear.clone()
        };
        let mean = crate::world::arms::loadout_for_wealth(w.wealth());
        assert!(
            w.wealth() < 2000 && mean.len() == 1,
            "a poor colony meets a spear"
        );
        assert_eq!(gear_of(&mut w, young), mean);
        let best = gear_of(&mut w, old);
        assert_eq!(best, crate::world::arms::loadout_for_wealth(u64::MAX));
        for kind in [
            ItemKind::Sword,
            ItemKind::Shield,
            ItemKind::Helm,
            ItemKind::Mail,
            ItemKind::Greaves,
        ] {
            assert!(best.iter().any(|g| g.kind == kind), "{kind:?}");
        }
    }

    #[test]
    fn a_town_at_war_with_the_colony_sends_its_old_orcs_whatever_the_standing() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        let faction = w.world_map.settlements[usize::from(from)].faction;
        let old = w.people.adults_at(Home::Town(from))[0];
        aged(&mut w, old, crate::Folk::Orc, 55);
        w.world_map.standing[usize::from(faction)] = crate::world::raid::RAID_STANDING + 1;
        assert!(w.old_orcs_at(from).is_empty());
        w.start_war(faction);
        assert_eq!(w.old_orcs_at(from), [old]);
    }

    #[test]
    fn a_rich_colony_meets_an_old_orc_with_a_sword_and_never_a_bow() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        let old = w.people.adults_at(Home::Town(from))[0];
        aged(&mut w, old, crate::Folk::Orc, 55);
        for i in 0..40 {
            w.submit(Command::AddGoods {
                at: Pos::new(M - 8 + i % 8, M - i / 8, Z),
                material: material::FOOD,
                amount: 100,
            });
        }
        w.step();
        assert!(w.wealth() >= 2000, "{}", w.wealth());
        let at = Pos::new(M, M, Z);
        for _ in 0..64 {
            w.put_raider(old, 77, at);
            let id = w.raiders.id_at(w.raiders.len() - 1).unwrap();
            let gear = &w.raiders.get(id).unwrap().gear;
            assert!(gear.iter().all(|g| g.kind != ItemKind::Bow));
            assert!(gear.iter().any(|g| g.kind == ItemKind::Sword));
        }
        let young = w.people.adults_at(Home::Town(from))[1];
        aged(&mut w, young, crate::Folk::Orc, SEEKING - 1);
        let mut seen = std::collections::BTreeMap::new();
        for _ in 0..64 {
            w.put_raider(young, 77, at);
            let id = w.raiders.id_at(w.raiders.len() - 1).unwrap();
            for g in &w.raiders.get(id).unwrap().gear {
                *seen.entry(g.kind).or_insert(0) += 1;
            }
        }
        for kind in [ItemKind::Sword, ItemKind::Hammer, ItemKind::Bow] {
            assert!(seen.contains_key(&kind), "{seen:?}");
        }
        assert!(seen[&ItemKind::Sword] > seen[&ItemKind::Hammer], "{seen:?}");
    }

    #[test]
    fn a_band_sent_against_the_colony_takes_the_old_orcs_of_the_town() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        hostile_town(&mut w, from);
        let adults = w.people.adults_at(Home::Town(from));
        let (old, young) = (adults[0], adults[1]);
        aged(&mut w, old, crate::Folk::Orc, 55);
        aged(&mut w, young, crate::Folk::Orc, SEEKING - 1);
        let rest: Vec<_> = adults[1..].to_vec();
        assert!(w.send_band(from, rest, 2));
        let band = &w.world_map.parties.last().unwrap().members;
        assert_eq!(band.len(), 2);
        assert!(band.contains(&old), "the old orc rides");
    }

    fn populous_town_of(w: &World) -> crate::SettlementId {
        (1..w.world_map.settlements.len() as crate::SettlementId)
            .find(|&t| {
                w.people.adults_at(Home::Town(t)).len() >= 6
                    && w.world_map
                        .route(
                            (
                                w.world_map.settlements[usize::from(t)].x,
                                w.world_map.settlements[usize::from(t)].y,
                            ),
                            w.world_map.site,
                        )
                        .is_some_and(|r| r.len() >= 2)
            })
            .expect("a town that can send a band")
    }

    #[test]
    fn a_band_does_not_take_a_ruler_or_a_town_old_orc_of_another_town() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        let other = (1..w.world_map.settlements.len() as crate::SettlementId)
            .find(|&t| t != from && !w.people.adults_at(Home::Town(t)).is_empty())
            .expect("another town");
        let stranger = w.people.adults_at(Home::Town(other))[0];
        aged(&mut w, stranger, crate::Folk::Orc, 55);
        let adults = w.people.adults_at(Home::Town(from));
        let ruler = w.world_map.factions
            [usize::from(w.world_map.settlements[usize::from(from)].faction)]
        .ruler;
        if let Some(ruler) = ruler {
            aged(&mut w, ruler, crate::Folk::Orc, 55);
        }
        assert!(w.send_band(from, adults, 2));
        let band = &w.world_map.parties.last().unwrap().members;
        assert!(!band.contains(&stranger));
        assert!(ruler.is_none_or(|r| !band.contains(&r)));
    }

    #[test]
    fn a_colony_death_of_an_old_orc_is_told_as_sought_or_denied() {
        let told = |folk, age, death| {
            let mut w = scene(2, 0);
            let (cid, c) = w.citizens.iter().next().expect("one");
            let person = c.person.expect("a person");
            aged(&mut w, person, folk, age);
            w.kill(cid, death);
            let h = w.people.history.entries();
            (
                h.iter().any(|e| {
                    e.what
                        == Happened::SoughtDeath {
                            person,
                            against: None,
                        }
                }),
                h.iter().any(|e| e.what == Happened::DeniedDeath { person }),
            )
        };
        let orc = crate::Folk::Orc;
        assert_eq!(told(orc, SEEKING, Death::Slain), (true, false));
        assert_eq!(told(orc, SEEKING, Death::OldAge), (false, true));
        assert_eq!(told(orc, SEEKING, Death::Fire), (false, false));
        assert_eq!(told(orc, SEEKING - 1, Death::Slain), (false, false));
        assert_eq!(told(orc, SEEKING - 1, Death::OldAge), (false, false));
        assert_eq!(told(crate::Folk::Men, 69, Death::Slain), (false, false));
    }

    #[test]
    fn an_old_orc_citizen_rarely_dies_of_age_in_the_colony() {
        let run = |folk, age| {
            let mut w = scene(12, 0);
            let ids: Vec<_> = w.citizens.iter().map(|(_, c)| c.person.unwrap()).collect();
            for &p in &ids {
                aged(&mut w, p, folk, age);
            }
            for day in 0..3 * crate::DAYS_PER_YEAR {
                w.tick = 1 + day * crate::DAY_TICKS;
                w.pass_day();
            }
            ids.iter().filter(|&&p| !w.people.get(p).alive()).count()
        };
        let men = run(crate::Folk::Men, 80);
        assert!(men >= 8, "{men} of 12 men of eighty died");
        let orcs = run(crate::Folk::Orc, 56);
        assert!(orcs <= 5, "{orcs} of 12 old orcs died in bed");
    }

    #[test]
    fn a_town_has_only_its_own_old_orcs_who_are_not_its_ruler() {
        let mut w = scene(0, 0);
        w.world_map
            .standing
            .iter_mut()
            .for_each(|s| *s = crate::world::raid::RAID_STANDING);
        let from = populous_town_of(&w);
        let adults = w.people.adults_at(Home::Town(from));
        let ruler = w.world_map.factions
            [usize::from(w.world_map.settlements[usize::from(from)].faction)]
        .ruler;
        let others: Vec<_> = adults
            .iter()
            .copied()
            .filter(|&p| Some(p) != ruler)
            .collect();
        let (old, young) = (others[0], others[1]);
        aged(&mut w, old, crate::Folk::Orc, 55);
        aged(&mut w, young, crate::Folk::Orc, SEEKING - 1);
        let other = (1..w.world_map.settlements.len() as crate::SettlementId)
            .find(|&t| t != from && !w.people.adults_at(Home::Town(t)).is_empty())
            .expect("another town");
        let stranger = w.people.adults_at(Home::Town(other))[0];
        aged(&mut w, stranger, crate::Folk::Orc, 55);
        if let Some(r) = ruler {
            aged(&mut w, r, crate::Folk::Orc, 55);
        }
        let home = w.old_orcs_at(from);
        assert!(home.contains(&old));
        assert!(!home.contains(&young) && !home.contains(&stranger));
        assert!(ruler.is_none_or(|r| !home.contains(&r)));
        let other_orcs = w.old_orcs_at(other);
        assert!(other_orcs.contains(&stranger) && !other_orcs.contains(&old));
    }

    #[test]
    fn a_band_is_never_larger_than_asked_for_however_many_old_orcs_there_are() {
        let mut w = scene(0, 0);
        let from = populous_town_of(&w);
        hostile_town(&mut w, from);
        let adults = w.people.adults_at(Home::Town(from));
        for &p in &adults[..4] {
            aged(&mut w, p, crate::Folk::Orc, 55);
        }
        assert!(w.send_band(from, adults, 2));
        assert_eq!(w.world_map.parties.last().unwrap().members.len(), 2);
    }

    #[test]
    fn an_old_orc_raider_on_loot_does_not_take_it_and_others_do() {
        let carried = |folk| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, SEEKING);
            let at = Pos::new(M, M + 3, Z);
            w.raiders.get_mut(rid).unwrap().pos = at;
            w.submit(Command::AddGoods {
                at,
                material: material::FOOD,
                amount: 100,
            });
            w.step();
            w.raiders.get_mut(rid).unwrap().pos = at;
            for _ in 0..RAIDER_THINK {
                w.tick += 1;
                w.raiders_decide();
            }
            w.raiders.iter().next().and_then(|(_, r)| r.loot).is_some()
        };
        assert!(carried(crate::Folk::Men));
        assert!(!carried(crate::Folk::Orc));
    }

    #[test]
    fn an_old_orc_raider_goes_for_the_colonists_and_not_the_ring() {
        let goal = |folk| {
            let mut w = scene(1, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, folk, SEEKING);
            let ring = Pos::new(M + 3, M, Z);
            assert!(w.place_first_star(ring).is_some());
            let realm = w.world_map.settlements[1].faction;
            w.ring_word.told.push(realm);
            w.ring_word.refused.push(realm);
            assert_eq!(w.raider_ring_goal(rid).map(|g| g.0), Some(ring));
            w.raiders.get_mut(rid).unwrap().pos = Pos::new(M, M, Z);
            w.pick_target(rid);
            (w.raiders.get(rid).unwrap().path.first().copied(), ring)
        };
        let (path, ring) = goal(crate::Folk::Men);
        assert_eq!(path, Some(ring));
        let (path, ring) = goal(crate::Folk::Orc);
        assert_ne!(path, Some(ring));
    }

    /// Goods laid on the one-level scene.
    fn lay(w: &mut World, at: Pos, material: crate::MaterialId, amount: u16) {
        w.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
        w.step();
    }

    /// The raider alone walks and decides until they hold something.
    fn walk_until_loaded(w: &mut World, id: RaiderId) -> Option<Loot> {
        for _ in 0..600 {
            w.tick += 1;
            w.raiders_decide();
            w.raiders_move();
            let loot = w.raiders.get(id).and_then(|r| r.loot);
            if loot.is_some() {
                return loot;
            }
        }
        None
    }

    /// Walls round the tiles beside `at`, with no way in.
    fn shut_in(w: &mut World, at: Pos) {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx, dy) != (0, 0) {
                    let stone = crate::Tile::new(material::STONE, crate::Shape::Wall);
                    w.map.set(at.offset(dx, dy, 0), stone);
                }
            }
        }
        w.reach.rebuild(&w.map);
    }

    #[test]
    fn raiders_pass_logs_by_and_go_in_for_the_gold() {
        let mut w = scene(0, 1);
        let rid = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(rid).unwrap().pos = Pos::new(1, M, Z);
        lay(&mut w, Pos::new(4, M, Z), material::WOOD, 40);
        lay(&mut w, Pos::new(M + 6, M, Z), material::GOLD, 10);
        let loot = walk_until_loaded(&mut w, rid);
        assert_eq!(
            loot,
            Some(Loot::Goods {
                material: material::GOLD,
                amount: 10
            })
        );
    }

    #[test]
    fn shut_out_a_band_takes_the_logs_and_an_army_besieges() {
        let set = |army: bool| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            w.raiders.get_mut(rid).unwrap().pos = Pos::new(1, M, Z);
            let gold = Pos::new(M + 6, M, Z);
            lay(&mut w, gold, material::GOLD, 10);
            shut_in(&mut w, gold);
            lay(&mut w, Pos::new(4, M, Z), material::WOOD, 40);
            if army {
                w.bands[0].siege = Some(w.begin_siege(Pos::new(0, M, Z)));
                w.bands[0].army.set_plan(ArmyPlan::Siege);
            }
            (w, rid)
        };
        let (mut w, rid) = set(false);
        assert!(matches!(
            walk_until_loaded(&mut w, rid),
            Some(Loot::Goods {
                material: material::WOOD,
                ..
            })
        ));
        assert!(w.raiders.get(rid).is_none_or(|r| r.leaving));
        let (mut w, rid) = set(true);
        w.siege_tick();
        assert_eq!(w.bands[0].army.plan, ArmyPlan::Siege);
        assert_eq!(walk_until_loaded(&mut w, rid), None);
    }

    #[test]
    fn a_richer_load_is_worth_a_longer_walk_only_so_far() {
        let goal = |cloth: u16, gold: u16| {
            let mut w = scene(0, 1);
            let rid = w.raiders.id_at(0).unwrap();
            w.raiders.get_mut(rid).unwrap().pos = Pos::new(1, M, Z);
            let (near, far) = (Pos::new(5, M, Z), Pos::new(15, M, Z));
            lay(&mut w, near, material::CLOTH, cloth);
            lay(&mut w, far, material::GOLD, gold);
            w.pick_target(rid);
            w.raiders.get(rid).unwrap().path.first() == Some(&far)
        };
        assert!(goal(2, 10), "a far heap of gold");
        assert!(!goal(20, 1), "not one bit of gold past a load of cloth");
    }

    #[test]
    fn two_raiders_do_not_make_for_the_same_single_load() {
        let mut w = scene(0, 2);
        let (a, b) = (w.raiders.id_at(0).unwrap(), w.raiders.id_at(1).unwrap());
        lay(&mut w, Pos::new(M + 6, M, Z), material::GOLD, 10);
        lay(&mut w, Pos::new(M + 7, M, Z), material::CLOTH, 10);
        w.pick_target(a);
        w.pick_target(b);
        let goal = |id| w.raiders.get(id).unwrap().path.first().copied();
        assert_eq!(goal(a), Some(Pos::new(M + 6, M, Z)));
        assert_eq!(goal(b), Some(Pos::new(M + 7, M, Z)));
    }

    #[test]
    fn half_an_army_at_war_goes_for_the_people_first() {
        let goals = |war: bool| {
            let mut w = scene(1, 2);
            let gold = Pos::new(M + 6, M, Z);
            lay(&mut w, gold, material::GOLD, 40);
            w.bands[0].siege = Some(w.begin_siege(Pos::new(0, M, Z)));
            if war {
                w.start_war(w.world_map.settlements[1].faction);
            }
            [0, 1].map(|i| {
                let id = w.raiders.id_at(i).unwrap();
                w.pick_target(id);
                w.raiders.get(id).unwrap().path.first() == Some(&gold)
            })
        };
        assert_eq!(goals(false), [true, true]);
        assert_eq!(goals(true), [false, true]);
    }

    /// What one raid beat of picking targets costs in a big fort.
    #[test]
    #[ignore]
    fn cost_of_picking_targets() {
        let mut w = World::new(Map::layered(12, 12, 1, Z, &mut Rng::new(1)));
        let base = scene(0, 12);
        w.set_world_map(base.world_map.clone());
        w.set_people(base.people.clone());
        for (_, r) in base.raiders.iter() {
            let mut r = r.clone();
            r.pos = Pos::new(1, 1, Z);
            w.raiders.insert(r);
        }
        w.bands = base.bands.clone();
        let side = w.map.size().0;
        for i in 0..600 {
            let at = Pos::new(side / 2 + i % 30, side / 2 + i / 30, Z);
            let m = [material::WOOD, material::CLOTH, material::IRON_BAR][i as usize % 3];
            w.drop_goods(at, m, 20);
        }
        let ids: Vec<_> = w.raiders.iter().map(|(id, _)| id).collect();
        let from = std::time::Instant::now();
        for _ in 0..50 {
            for &id in &ids {
                w.raiders.get_mut(id).unwrap().path.clear();
                w.pick_target(id);
            }
        }
        assert_eq!((w.piles.len(), ids.len()), (600, 12));
        let took = from.elapsed();
        println!(
            "map {side}x{side}, 600 piles, 12 raiders: {:?} a pick",
            took / 600
        );
    }

    #[test]
    fn raiders_pass_by_goods_that_are_all_spoken_for_or_worth_nothing() {
        let goal_of = |material, reserved: u16| {
            let mut w = scene(1, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let pile = Pos::new(M + 6, M, Z);
            w.submit(Command::AddGoods {
                at: pile,
                material,
                amount: 100,
            });
            w.step();
            w.piles.get_mut(&pile).expect("a pile").reserved = reserved;
            w.raiders.get_mut(rid).unwrap().pos = Pos::new(M, M, Z);
            w.pick_target(rid);
            (w.raiders.get(rid).unwrap().path.first().copied(), pile)
        };
        let (goal, pile) = goal_of(material::FOOD, 0);
        assert_eq!(goal, Some(pile), "free goods of value draw them");
        let (goal, pile) = goal_of(material::FOOD, 100);
        assert!(goal.is_some_and(|g| g != pile), "all reserved: {goal:?}");
        let (goal, pile) = goal_of(material::SOIL, 0);
        assert!(goal.is_some_and(|g| g != pile), "worth nothing: {goal:?}");
    }

    #[test]
    fn an_old_orc_raider_with_a_path_keeps_it_and_one_without_picks_a_target() {
        let path_after = |path: Vec<Pos>| {
            let mut w = scene(1, 1);
            let rid = w.raiders.id_at(0).unwrap();
            let person = w.raiders.get(rid).unwrap().person;
            aged(&mut w, person, crate::Folk::Orc, SEEKING);
            w.raiders.get_mut(rid).unwrap().path = path;
            for _ in 0..RAIDER_THINK {
                w.tick += 1;
                w.raiders_decide();
            }
            w.raiders.get(rid).unwrap().path.clone()
        };
        let held = vec![Pos::new(M + 9, M, Z)];
        assert_eq!(path_after(held.clone()), held, "a way to go is kept");
        assert!(!path_after(Vec::new()).is_empty(), "none is picked");
    }

    #[test]
    fn a_squad_member_ordered_to_kill_goes_for_that_raider_and_no_other() {
        let mut w = scene(1, 2);
        let (cid, _) = w.citizens.iter().next().expect("one");
        let ids: Vec<_> = w.raiders.iter().map(|(id, _)| id).collect();
        w.raiders.get_mut(ids[0]).unwrap().pos = Pos::new(M, M - 3, Z);
        w.raiders.get_mut(ids[1]).unwrap().pos = Pos::new(M, M + 3, Z);
        w.add_squad();
        w.squads[0].members = vec![cid];
        w.squads[0].order = Some(crate::world::squads::Order::Kill(ids[1]));
        let foes = foes_of(&w);
        assert_eq!(w.citizens_react(&foes), vec![cid]);
        let goal = w.citizens.get(cid).unwrap().path.first().copied();
        assert!(goal.is_some_and(|g| g.y > M), "toward the second: {goal:?}");
    }

    #[test]
    fn a_held_squad_member_with_a_raider_out_of_range_does_not_flee() {
        let mut w = scene(1, 1);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.add_squad();
        w.join_squad(0, cid);
        let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
        w.squads[0].order = Some(crate::world::squads::Order::Kill(rid));
        w.submit(crate::Command::AddBurrow);
        w.apply_pending();
        w.alert.shelter = w.burrows.keys().next().copied();
        w.alert.held.insert(cid);
        let at = w.citizens.get(cid).unwrap().pos;
        w.raiders.get_mut(rid).unwrap().pos = Pos::new(at.x + 30, at.y, at.z);
        let foes: Vec<_> = w.raiders.iter().map(|(id, r)| (id, r.pos)).collect();
        w.trees.clear();
        w.plants.clear();
        w.citizens.get_mut(cid).unwrap().path.clear();
        assert!(w.citizens_react(&foes).is_empty());
        assert!(w.citizens.get(cid).unwrap().path.is_empty());
    }

    #[test]
    fn running_from_nothing_leaves_the_path_empty() {
        let mut w = scene(1, 0);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.run_from(cid, &[]);
        assert!(w.citizens.get(cid).unwrap().path.is_empty());
    }
}
