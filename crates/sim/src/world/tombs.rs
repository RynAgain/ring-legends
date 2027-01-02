//! Bodies and tombs. An adult citizen who dies on the map leaves a body
//! where they fell. A hauler carries it to a free tile of a Tomb zone on
//! any level they can walk to, a tile with a coffin first, and the tile
//! keeps the name. Without a free tile the body waits. Those who loved the
//! dead grieve hard while the body lies and less once it has a grave, and
//! a post holder's burial is written in the colony's history.
//!
//! Strangers' bodies lie in the same list, but go to a pit: see
//! [`super::pits`].
//!
//! A body is kept in a list of its own and is no item: it has no material,
//! quality or worth, is never stored, sold or stolen, and belongs in one
//! kind of place only.

use std::collections::{BTreeMap, BTreeSet};

use super::haul::Waiting;
use super::{Citizen, CitizenId, Furniture, ThoughtKind, World, ZoneId, ZoneKind};
use crate::{Happened, Labors, PersonId, Pos, Shape};

/// Most bodies a pass looks for a grave and a hauler for.
const TRIPS_PER_PASS: usize = 4;
/// How far a body is washed or pushed from a tile it cannot lie on.
const WASH_RANGE: i32 = 8;
/// Water from here up carries a body off.
const WASH_DEPTH: u8 = 4;

/// Somebody dead with no grave yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Remains {
    /// Where the body lies, or was lifted from.
    pub pos: Pos,
    /// The tick of the death.
    pub died: u64,
    /// Held a post, so the burial goes into the history.
    post: bool,
    /// Who grieves, and whether as kin.
    pub(super) mourners: Vec<(CitizenId, bool)>,
    pub trip: Option<LastTrip>,
}

impl Remains {
    /// Of somebody nobody grieves for.
    pub(super) fn at(pos: Pos, died: u64) -> Remains {
        Remains {
            pos,
            died,
            post: false,
            mourners: Vec::new(),
            trip: None,
        }
    }
}

/// A body on its way to a grave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LastTrip {
    pub by: CitizenId,
    /// The tomb tile kept for it.
    pub to: Pos,
    /// Off the ground and in their arms.
    pub lifted: bool,
}

impl World {
    /// Who lies at `p`, if it is a grave.
    pub fn buried_at(&self, p: Pos) -> Option<PersonId> {
        self.tombs.get(&p).copied()
    }

    /// Every grave and who lies there.
    pub fn graves(&self) -> &BTreeMap<Pos, PersonId> {
        &self.tombs
    }

    /// The dead without a grave.
    pub fn remains(&self) -> &BTreeMap<PersonId, Remains> {
        &self.remains
    }

    /// The bodies that lie at `p`, leaving out one being carried past.
    pub fn bodies_at(&self, p: Pos) -> impl Iterator<Item = PersonId> {
        self.remains
            .iter()
            .filter(move |(_, r)| r.pos == p && !r.trip.is_some_and(|t| t.lifted))
            .map(|(&who, _)| who)
    }

    /// Whose body the citizen has in their arms.
    pub fn bearing(&self, cid: CitizenId) -> Option<PersonId> {
        let who = self.citizens.get(cid)?.bears?;
        self.bearer(who).map(|_| who)
    }

    /// Who has the body in their arms.
    pub fn bearer(&self, who: PersonId) -> Option<CitizenId> {
        let trip = self.remains.get(&who)?.trip?;
        trip.lifted.then_some(trip.by)
    }

    /// Whether the tile is part of a tomb.
    pub fn in_tomb(&self, p: Pos) -> bool {
        self.zone_at(p)
            .is_some_and(|(_, z)| z.kind == ZoneKind::Tomb)
    }

    pub(super) fn has_coffin(&self, p: Pos) -> bool {
        self.furniture.get(&p) == Some(&Furniture::Coffin)
    }

    /// Lays out the body of `person`, who died at `at`. Magma leaves none.
    pub(super) fn lay_out(&mut self, cid: CitizenId, person: PersonId, at: Pos) {
        let post = self.post_of(cid).is_some();
        self.lay_body(person, at, post);
    }

    /// Whether the body lies anywhere now.
    pub(super) fn lay_body(&mut self, person: PersonId, at: Pos, post: bool) -> bool {
        if self.map.get(at).is_none() || self.magma_depth(at) > 0 {
            return false;
        }
        let pos = self.resting_place(at);
        let body = Remains {
            post,
            ..Remains::at(pos, self.tick)
        };
        self.remains.insert(person, body);
        self.goods_version += 1;
        true
    }

    /// Takes somebody off the list of those who lie out.
    pub(super) fn take_remains(&mut self, who: PersonId) -> Option<Remains> {
        self.strangers.lying.remove(&who);
        let r = self.remains.remove(&who)?;
        if let Some(t) = r.trip
            && let Some(c) = self.citizens.get_mut(t.by)
        {
            c.bears = None;
            c.path.clear();
        }
        Some(r)
    }

    /// Where a body at `p` comes to lie: there, on the ground below an open
    /// tile, or on the nearest dry floor. It stays put when there is none.
    fn resting_place(&self, p: Pos) -> Pos {
        let dry = |q: Pos| {
            self.map.walkable(q) && self.water_depth(q) < WASH_DEPTH && self.magma_depth(q) == 0
        };
        let mut at = p;
        while !self.map.walkable(at)
            && self.map.get(at).is_some_and(|t| t.shape() == Shape::Open)
            && self.map.get(at.down()).is_some()
        {
            at = at.down();
        }
        if dry(at) {
            return at;
        }
        let home = self.reach.region(&self.map, at);
        (-WASH_RANGE..=WASH_RANGE)
            .flat_map(|dy| (-WASH_RANGE..=WASH_RANGE).map(move |dx| at.offset(dx, dy, 0)))
            .filter(|&q| dry(q))
            .min_by_key(|&q| {
                let apart = home.is_some() && self.reach.region(&self.map, q) != home;
                (apart, (q.x - at.x).abs() + (q.y - at.y).abs(), q)
            })
            .unwrap_or(p)
    }

    /// Whether a hauler at `p` would walk into a fight, a beast, fire or
    /// magma.
    pub(super) fn deadly(&self, p: Pos) -> bool {
        let burns = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| p.offset(dx, dy, 0)))
            .any(|q| self.fire_at(q) > 0 || self.magma_depth(q) > 0);
        burns
            || self.raider_near(p)
            || self.giant_near(p)
            || self.monsters().iter().any(|m| super::fight::near(p, m.pos))
    }

    /// Bodies on ground that went away, under water or in magma, and trips
    /// that lost their grave or became deadly.
    pub(super) fn settle_remains(&mut self) {
        if self.remains.is_empty() {
            return;
        }
        let all: Vec<PersonId> = self.remains.keys().copied().collect();
        for who in all {
            let r = &self.remains[&who];
            let (pos, trip) = (r.pos, r.trip);
            if let Some(t) = trip
                && (!self.takes_body(who, t.to)
                    || self.deadly(t.to)
                    || !t.lifted && self.deadly(pos))
            {
                self.end_trip(who);
            }
            if trip.is_some_and(|t| t.lifted) {
                continue;
            }
            if self.magma_depth(pos) > 0 {
                self.take_remains(who);
                self.goods_version += 1;
                continue;
            }
            let to = self.resting_place(pos);
            if to != pos {
                self.end_trip(who);
                self.remains.get_mut(&who).expect("listed").pos = to;
                self.goods_version += 1;
            }
        }
        self.age_strangers();
    }

    /// Sends haulers for bodies, the colony's own before strangers.
    pub(super) fn assign_burials(&mut self) {
        if self.remains.values().all(|r| r.trip.is_some()) {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        if !waiting.is_empty() && self.assign_tombs(&mut waiting) {
            self.assign_pit_trips(&mut waiting);
        }
    }

    /// The free tomb tiles are listed once a pass and only when a body waits
    /// and someone could fetch it. Whether all that can be fetched are.
    fn assign_tombs(&mut self, waiting: &mut Waiting) -> bool {
        let lying: Vec<(PersonId, Pos)> = self
            .remains
            .iter()
            .filter(|(who, r)| r.trip.is_none() && !self.is_stranger(**who))
            .map(|(&who, r)| (who, r.pos))
            .collect();
        if lying.is_empty() {
            return true;
        }
        let mut free = self.free_tomb_tiles();
        let with_kin = self.buries_with_kin();
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % lying.len();
        let mut tries = 0;
        for &(who, from) in lying[first..].iter().chain(&lying[..first]) {
            if free.is_empty() || tries == TRIPS_PER_PASS {
                return free.is_empty();
            }
            let Some(region) = self.reach.region(&self.map, from) else {
                continue;
            };
            if !waiting.any_in(region) || self.deadly(from) {
                continue;
            }
            tries += 1;
            let kin: BTreeSet<ZoneId> = if with_kin {
                let zones: BTreeSet<ZoneId> = free.values().map(|&(_, z)| z).collect();
                zones
                    .into_iter()
                    .filter(|&z| self.tomb_has_kin(z, who))
                    .collect()
            } else {
                BTreeSet::new()
            };
            let rank = |&(coffin, zone): &(bool, ZoneId)| {
                2 * u8::from(!kin.contains(&zone)) + u8::from(!coffin)
            };
            let best = free
                .iter()
                .filter(|&(&p, _)| self.reach.region(&self.map, p) == Some(region))
                .map(|(_, tile)| rank(tile))
                .min();
            let Some(best) = best else {
                continue;
            };
            let mut path = std::mem::take(&mut self.scratch_path);
            let found = self.search.best(&self.map, from, &mut path, best, |p| {
                free.get(&p).map(|tile| (rank(tile), ()))
            });
            self.scratch_path = path;
            let Some((to, _)) = found.filter(|&(to, _)| !self.deadly(to)) else {
                continue;
            };
            if self.send_bearer(who, from, to, waiting) {
                free.remove(&to);
            }
        }
        true
    }

    /// Sends the nearest hauler who may to fetch `who` to `to`, if any.
    pub(super) fn send_bearer(
        &mut self,
        who: PersonId,
        from: Pos,
        to: Pos,
        waiting: &mut Waiting,
    ) -> bool {
        let able: BTreeSet<CitizenId> = self
            .citizens
            .iter()
            .filter(|&(id, c)| self.alert.may_work(id, c, &self.burrows, from))
            .map(|(id, _)| id)
            .collect();
        let fit = |id: CitizenId, _: &Citizen| able.contains(&id);
        let Some((cid, path)) = self.nearest_fit(to, from, waiting, fit) else {
            return false;
        };
        self.remains.get_mut(&who).expect("listed").trip = Some(LastTrip {
            by: cid,
            to,
            lifted: false,
        });
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.bears = Some(who);
        true
    }

    /// Tomb tiles nobody lies in and no trip ends at: whether each has a
    /// coffin, and its zone.
    fn free_tomb_tiles(&self) -> BTreeMap<Pos, (bool, ZoneId)> {
        let kept: BTreeSet<Pos> = self
            .remains
            .values()
            .filter_map(|r| r.trip.map(|t| t.to))
            .collect();
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Tomb)
            .flat_map(|(id, z)| z.area.positions().map(move |p| (p, id)))
            .filter(|(p, _)| {
                !self.tombs.contains_key(p)
                    && !self.strangers.pits.contains_key(p)
                    && !kept.contains(p)
                    && self.map.walkable(*p)
            })
            .map(|(p, id)| (p, (self.has_coffin(p), id)))
            .collect()
    }

    /// At the body, or at the grave with it.
    pub(super) fn work_burial(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, who) = (c.pos, c.bears.expect("called for bearers"));
        let Some((pos, trip)) = self
            .remains
            .get(&who)
            .and_then(|r| r.trip.map(|t| (r.pos, t)))
        else {
            self.citizens.get_mut(cid).expect("live").bears = None;
            return;
        };
        if trip.lifted {
            if at != trip.to || !self.takes_body(who, at) {
                self.end_trip(who);
            } else if self.is_stranger(who) {
                self.lay_in_pit(who, at);
            } else {
                self.entomb(who, at);
            }
            return;
        }
        if at != pos || self.deadly(at) {
            self.end_trip(who);
            return;
        }
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == trip.to).then_some((0, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        if found.is_none() {
            self.end_trip(who);
            return;
        }
        let r = self.remains.get_mut(&who).expect("checked above");
        r.trip = Some(LastTrip {
            lifted: true,
            ..trip
        });
        self.goods_version += 1;
    }

    fn entomb(&mut self, who: PersonId, at: Pos) {
        let Some(r) = self.take_remains(who) else {
            return;
        };
        self.tombs.insert(at, who);
        self.remember_grave(who, at, &r);
        self.goods_version += 1;
        self.rooms_version += 1;
        if r.post {
            self.chronicle(Happened::ColonyBurial { person: who });
        }
        self.ease_grief(&r, self.has_coffin(at));
    }

    /// A coffin of `made` at `at`.
    #[doc(hidden)]
    pub fn put_coffin_for_tests(&mut self, at: Pos, made: crate::MaterialId) {
        self.put_made_for_tests(at, Furniture::Coffin, made);
    }

    /// A piece set up at `at` from an item of `made`.
    #[doc(hidden)]
    pub fn put_made_for_tests(&mut self, at: Pos, piece: Furniture, made: crate::MaterialId) {
        let kind = crate::Piece::Furniture(piece).item().expect("an item");
        let id = self.make_item(at, kind, made, 0, None);
        self.lift_item(id);
        self.placed.insert(at, id);
        self.place_furniture(crate::Area::single(at), piece);
    }

    /// Kills the citizen at `at`, where they are buried at once if it is a
    /// tomb.
    #[doc(hidden)]
    pub fn die_for_tests(&mut self, cid: CitizenId, at: Pos) {
        let c = self.citizens.get_mut(cid).expect("live");
        c.pos = at;
        let person = c.person.expect("somebody");
        self.kill(cid, crate::Death::Bled);
        if !self.in_tomb(at) {
            return;
        }
        let grief = |id| Some((id, self.grief_for(id, person)? == ThoughtKind::KinDied));
        let all = self.citizens.iter();
        let mourners = all.filter_map(|(id, _)| grief(id)).collect();
        if let Some(r) = self.remains.get_mut(&person) {
            r.mourners = mourners;
        }
        self.entomb(person, at);
    }

    /// Puts a carried body down where its bearer stands and frees them and
    /// the grave.
    fn end_trip(&mut self, who: PersonId) {
        let Some(t) = self.remains.get_mut(&who).and_then(|r| r.trip.take()) else {
            return;
        };
        if let Some(c) = self.citizens.get_mut(t.by) {
            c.bears = None;
            c.path.clear();
            if t.lifted {
                self.remains.get_mut(&who).expect("checked above").pos = c.pos;
                self.goods_version += 1;
            }
        }
    }

    pub(super) fn drop_burial(&mut self, cid: CitizenId) {
        if let Some(who) = self.citizens.get_mut(cid).expect("live").bears.take() {
            self.end_trip(who);
        }
    }

    /// Moves the bodies on `p` to `to` when the tile under them goes away.
    /// A grave there opens: whoever lay in it waits for a new one.
    pub(super) fn displace_remains(&mut self, p: Pos, to: Pos) {
        if self.remains.is_empty() && self.tombs.is_empty() && self.strangers.is_empty() {
            return;
        }
        self.open_pit(p, to);
        if let Some(who) = self.tombs.remove(&p) {
            self.mourning.open(who);
            self.remains.insert(who, Remains::at(to, self.tick));
            self.goods_version += 1;
            self.rooms_version += 1;
        }
        let hit: Vec<PersonId> = self
            .remains
            .iter()
            .filter(|(_, r)| {
                r.trip.is_some_and(|t| t.to == p) || r.pos == p && !r.trip.is_some_and(|t| t.lifted)
            })
            .map(|(&who, _)| who)
            .collect();
        for who in hit {
            self.end_trip(who);
            let r = self.remains.get_mut(&who).expect("listed");
            if r.pos == p {
                r.pos = to;
                self.goods_version += 1;
            }
        }
    }

    /// Tells each bearer again what they carry, which a save leaves to the
    /// list of bodies.
    pub(super) fn rebuild_bearers(&mut self) {
        for (&who, r) in &mut self.remains {
            let Some(t) = r.trip else {
                continue;
            };
            match self.citizens.get_mut(t.by) {
                Some(c) => c.bears = Some(who),
                None => r.trip = None,
            }
        }
    }

    /// Every trip has one bearer who knows of it, ends at a tile of its
    /// own unless that is a pit, and nobody both lies out and has a grave.
    pub(super) fn remains_consistent(&self) -> Result<(), Pos> {
        let mut ends = BTreeSet::new();
        for (&who, r) in &self.remains {
            if let Some(t) = r.trip
                && (self.citizens.get(t.by).and_then(|c| c.bears) != Some(who)
                    || !self.is_stranger(who) && !ends.insert(t.to))
            {
                return Err(r.pos);
            }
            if self.map.get(r.pos).is_none() {
                return Err(r.pos);
            }
        }
        if !self.remains.is_empty()
            && let Some((&p, _)) = self
                .tombs
                .iter()
                .find(|(_, w)| self.remains.contains_key(w))
        {
            return Err(p);
        }
        let bearers = self.citizens.iter().filter(|(_, c)| c.bears.is_some());
        for (cid, c) in bearers {
            let who = c.bears.expect("filtered");
            let known = self.remains.get(&who).and_then(|r| r.trip);
            if known.is_none_or(|t| t.by != cid) {
                return Err(c.pos);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tombs_tests.rs"]
pub(super) mod tests;
