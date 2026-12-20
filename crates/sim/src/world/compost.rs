//! Compost and soil. A compost bin is a built piece that turns rotted
//! food into Fertilizer and Soil, kept in the bin without limit.
//!
//! When a pile of food rots and the colony has a bin, the lost units
//! stay behind as scraps on that tile (not goods: they never count in
//! wealth and never sit in a stockpile). A citizen with the hauling labor
//! carries scraps to the nearest bin in reach. With no bin the rot just
//! vanishes. A batch in a bin takes [`COMPOST_TICKS`] from its first
//! delivery, then turns into one Fertilizer for each two units, rounded
//! up, and one Soil for each two rounded down.
//!
//! A plot marked for fertilizing is spread by a citizen with the farming
//! labor, who fetches one Fertilizer from a bin; the plot then grows
//! faster and yields more for [`FERTILIZED_TICKS`] (see farm.rs). Soil
//! ordered onto a stone floor is spread by a citizen with the farming or
//! building labor, and the floor becomes soil, which can be farmed.

use std::collections::BTreeMap;

use super::{CARRY, CitizenId, Furniture, SEASON_TICKS, World};
use crate::{Area, DAY_TICKS, Labors, Pos, Shape, Tile, material};

/// Ticks from the first scraps in a batch to finished compost.
pub const COMPOST_TICKS: u64 = 3 * DAY_TICKS;
/// How long fertilizer works on a plot.
pub const FERTILIZED_TICKS: u64 = SEASON_TICKS;
/// Ticks of work to spread one unit.
pub const SPREAD_TICKS: u32 = 15;
/// Compost trips one assignment pass sends out, of each kind.
pub const COMPOST_TRIPS_PER_PASS: usize = 4;

/// What a compost bin holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Bin {
    pub rotted: u32,
    pub fertilizer: u32,
    pub soil: u32,
    /// Tick the current batch of rotted matter began.
    pub started: u64,
}

/// Rotted matter left where food rotted, waiting for a hauler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Scraps {
    pub amount: u16,
    /// Units haulers are on their way to pick up.
    pub claimed: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CompostKind {
    /// Scraps from `from` to the bin at `to`.
    Scraps,
    /// One Fertilizer from the bin at `from` to the plot at `to`.
    Fertilizer,
    /// One Soil from the bin at `from` to the floor at `to`.
    Soil,
}

/// A citizen's compost errand: pick up at `from`, then work at `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Compost {
    pub kind: CompostKind,
    pub from: Pos,
    pub to: Pos,
    pub amount: u16,
    pub carrying: bool,
    pub progress: u32,
}

impl World {
    pub fn bins(&self) -> &BTreeMap<Pos, Bin> {
        &self.bins
    }

    pub fn scraps(&self) -> &BTreeMap<Pos, Scraps> {
        &self.scraps
    }

    /// Floors ordered to be spread with soil, and who is on the way.
    pub fn soil_orders(&self) -> &BTreeMap<Pos, Option<CitizenId>> {
        &self.soil_orders
    }

    /// Fertilizer and soil across every bin.
    pub fn compost_stock(&self) -> (u32, u32) {
        self.bins
            .values()
            .fold((0, 0), |(f, s), b| (f + b.fertilizer, s + b.soil))
    }

    /// Ticks of fertilizer left on the plot at `p`.
    pub fn fertilized_left(&self, p: Pos) -> u64 {
        self.farms
            .get(&p)
            .map_or(0, |plot| plot.fertilized_until.saturating_sub(self.tick))
    }

    pub(super) fn add_bin(&mut self, at: Pos, piece: Furniture) {
        if piece == Furniture::CompostBin {
            self.bins.insert(at, Bin::default());
        }
    }

    /// Removes the bin at `at` with what it holds. Without a bin left the
    /// scraps lying about are gone too.
    pub(super) fn drop_bin(&mut self, at: Pos) {
        if self.bins.remove(&at).is_none() {
            return;
        }
        self.release_compost(|k| k.from == at || k.to == at);
        if self.bins.is_empty() {
            self.release_compost(|k| k.kind == CompostKind::Scraps);
            self.scraps.clear();
        }
    }

    /// Leaves `amount` rotted units at `p` for haulers, if there is a bin
    /// to take them to.
    pub(super) fn leave_scraps(&mut self, p: Pos, amount: u16) {
        if self.bins.is_empty() || amount == 0 {
            return;
        }
        let s = self.scraps.entry(p).or_default();
        s.amount = s.amount.saturating_add(amount);
    }

    /// Turns each bin's finished batch into fertilizer and soil.
    pub(super) fn age_bins(&mut self) {
        let tick = self.tick;
        for bin in self.bins.values_mut() {
            if tick >= bin.started + COMPOST_TICKS {
                bin.fertilizer += bin.rotted.div_ceil(2);
                bin.soil += bin.rotted / 2;
                bin.rotted = 0;
            }
        }
    }

    pub(super) fn set_fertilize(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            if let Some(plot) = self.farms.get_mut(&p)
                && plot.fertilize != on
            {
                plot.fertilize = on;
                self.farms_version += 1;
            }
        }
    }

    pub(super) fn set_soil(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            if !on {
                if let Some(who) = self.soil_orders.remove(&p) {
                    if let Some(cid) = who {
                        self.drop_compost(cid);
                    }
                    self.farms_version += 1;
                }
                continue;
            }
            if self.soil_fits(p) && !self.soil_orders.contains_key(&p) {
                self.soil_orders.insert(p, None);
                self.farms_version += 1;
            }
        }
    }

    /// A bare rock floor with nothing built on it.
    pub fn soil_fits(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| {
            t.revealed() && t.shape() == Shape::Floor && material::is_rock(t.material())
        }) && !self.furniture.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.trees.contains_key(&p)
    }

    /// Nearest bin in `region` that `ok` accepts.
    fn nearest_bin(&self, p: Pos, region: u32, ok: impl Fn(&Bin) -> bool) -> Option<Pos> {
        self.bins
            .iter()
            .filter(|&(&q, b)| ok(b) && self.reach.region(&self.map, q) == Some(region))
            .min_by_key(|&(&q, _)| {
                (
                    (q.x - p.x).abs() + (q.y - p.y).abs() + 4 * (q.z - p.z).abs(),
                    q,
                )
            })
            .map(|(&q, _)| q)
    }

    pub(super) fn assign_compost(&mut self) {
        if self.bins.is_empty() {
            return;
        }
        self.assign_scraps();
        self.assign_fertilizing();
        self.assign_soil();
    }

    fn start_compost(&mut self, cid: CitizenId, path: Vec<Pos>, job: Compost) {
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.compost = Some(job);
    }

    fn assign_scraps(&mut self) {
        let work: Vec<(Pos, u16)> = self
            .scraps
            .iter()
            .filter(|(_, s)| s.amount > s.claimed)
            .map(|(&p, s)| (p, s.amount - s.claimed))
            .collect();
        if work.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        let mut trips = 0;
        for (p, free) in work {
            if waiting.is_empty() || trips == COMPOST_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some(bin) = self.nearest_bin(p, region, |_| true) else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting_for(p, p, &mut waiting) else {
                continue;
            };
            let amount = free.min(CARRY);
            self.scraps.get_mut(&p).expect("listed").claimed += amount;
            let job = Compost {
                kind: CompostKind::Scraps,
                from: p,
                to: bin,
                amount,
                carrying: false,
                progress: 0,
            };
            self.start_compost(cid, path, job);
            trips += 1;
        }
    }

    fn assign_fertilizing(&mut self) {
        let tick = self.tick;
        let work: Vec<Pos> = self
            .farms
            .iter()
            .filter(|(_, plot)| {
                plot.fertilize
                    && plot.fertilized_until <= tick
                    && plot.farmer.is_none()
                    && plot.spreader.is_none()
            })
            .map(|(&p, _)| p)
            .collect();
        if work.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::FARMING);
        let mut trips = 0;
        for p in work {
            if waiting.is_empty() || trips == COMPOST_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some(bin) = self.nearest_bin(p, region, |b| b.fertilizer > 0) else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting_for(p, bin, &mut waiting) else {
                continue;
            };
            self.bins.get_mut(&bin).expect("listed").fertilizer -= 1;
            self.farms.get_mut(&p).expect("listed").spreader = Some(cid);
            let job = Compost {
                kind: CompostKind::Fertilizer,
                from: bin,
                to: p,
                amount: 1,
                carrying: false,
                progress: 0,
            };
            self.start_compost(cid, path, job);
            trips += 1;
        }
    }

    fn assign_soil(&mut self) {
        let stale: Vec<Pos> = self
            .soil_orders
            .iter()
            .filter(|&(&p, who)| who.is_none() && !self.soil_fits(p))
            .map(|(&p, _)| p)
            .collect();
        for p in stale {
            self.soil_orders.remove(&p);
            self.farms_version += 1;
        }
        let work: Vec<Pos> = self
            .soil_orders
            .iter()
            .filter(|(_, who)| who.is_none())
            .map(|(&p, _)| p)
            .collect();
        if work.is_empty() {
            return;
        }
        let mut waiting = self.waiting_where(|_, c| {
            self.takes(c, Labors::FARMING) || self.takes(c, Labors::BUILDING)
        });
        let mut trips = 0;
        for p in work {
            if waiting.is_empty() || trips == COMPOST_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some(bin) = self.nearest_bin(p, region, |b| b.soil > 0) else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting_for(p, bin, &mut waiting) else {
                continue;
            };
            self.bins.get_mut(&bin).expect("listed").soil -= 1;
            self.soil_orders.insert(p, Some(cid));
            let job = Compost {
                kind: CompostKind::Soil,
                from: bin,
                to: p,
                amount: 1,
                carrying: false,
                progress: 0,
            };
            self.start_compost(cid, path, job);
            trips += 1;
        }
    }

    /// Picks up, delivers or spreads for a citizen at the end of a path.
    pub(super) fn work_compost(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, job) = (c.pos, c.compost.expect("called for compost workers"));
        if !job.carrying {
            if at != job.from || !self.pick_up_compost(job) {
                self.drop_compost(cid);
                return;
            }
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == job.to).then_some((0, ()))
            });
            let c = self.citizens.get_mut(cid).expect("live");
            c.path = path;
            c.compost = Some(Compost {
                carrying: true,
                ..job
            });
            if found.is_none() {
                self.drop_compost(cid);
            }
            return;
        }
        if at != job.to {
            self.drop_compost(cid);
            return;
        }
        match job.kind {
            CompostKind::Scraps => self.deliver_scraps(cid, job),
            CompostKind::Fertilizer | CompostKind::Soil => self.spread(cid, job),
        }
    }

    /// Takes the load: scraps leave their tile, bin stock was taken when
    /// the trip began. False when the source is gone.
    fn pick_up_compost(&mut self, job: Compost) -> bool {
        if job.kind != CompostKind::Scraps {
            return self.bins.contains_key(&job.from);
        }
        let Some(s) = self.scraps.get_mut(&job.from) else {
            return false;
        };
        s.amount -= job.amount;
        s.claimed -= job.amount;
        if s.amount == 0 {
            self.scraps.remove(&job.from);
        }
        true
    }

    fn deliver_scraps(&mut self, cid: CitizenId, job: Compost) {
        let tick = self.tick;
        let Some(bin) = self.bins.get_mut(&job.to) else {
            self.drop_compost(cid);
            return;
        };
        if bin.rotted == 0 {
            bin.started = tick;
        }
        bin.rotted += u32::from(job.amount);
        self.citizens.get_mut(cid).expect("live").compost = None;
        self.practice(cid, Labors::HAULING);
    }

    fn spread(&mut self, cid: CitizenId, job: Compost) {
        let valid = match job.kind {
            CompostKind::Fertilizer => self
                .farms
                .get(&job.to)
                .is_some_and(|plot| plot.spreader == Some(cid)),
            _ => self.soil_orders.get(&job.to) == Some(&Some(cid)) && self.soil_fits(job.to),
        };
        if !valid {
            self.drop_compost(cid);
            return;
        }
        let labor = match job.kind {
            CompostKind::Fertilizer => Labors::FARMING,
            _ if self
                .citizens
                .get(cid)
                .expect("live")
                .labors
                .contains(Labors::FARMING) =>
            {
                Labors::FARMING
            }
            _ => Labors::BUILDING,
        };
        let ticks = self.work_ticks(cid, labor, SPREAD_TICKS);
        self.practice(cid, labor);
        if job.progress + 1 < ticks {
            self.citizens.get_mut(cid).expect("live").compost = Some(Compost {
                progress: job.progress + 1,
                ..job
            });
            return;
        }
        self.citizens.get_mut(cid).expect("live").compost = None;
        match job.kind {
            CompostKind::Fertilizer => {
                let until = self.tick + FERTILIZED_TICKS;
                let plot = self.farms.get_mut(&job.to).expect("checked");
                plot.fertilized_until = until;
                plot.spreader = None;
            }
            _ => {
                self.soil_orders.remove(&job.to);
                self.map.set(
                    job.to,
                    Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
                );
            }
        }
        self.farms_version += 1;
    }

    /// Ends a citizen's compost errand. Stock taken from a bin goes back;
    /// scraps in hand are lost.
    pub(super) fn drop_compost(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(job) = c.compost.take() else {
            return;
        };
        c.path.clear();
        match job.kind {
            CompostKind::Scraps => {
                if !job.carrying
                    && let Some(s) = self.scraps.get_mut(&job.from)
                {
                    s.claimed -= job.amount;
                }
            }
            CompostKind::Fertilizer | CompostKind::Soil => {
                if let Some(plot) = self.farms.get_mut(&job.to)
                    && job.kind == CompostKind::Fertilizer
                {
                    plot.spreader = None;
                }
                if let Some(who) = self.soil_orders.get_mut(&job.to)
                    && job.kind == CompostKind::Soil
                {
                    *who = None;
                }
                if let Some(bin) = self.bins.get_mut(&job.from) {
                    if job.kind == CompostKind::Fertilizer {
                        bin.fertilizer += 1;
                    } else {
                        bin.soil += 1;
                    }
                }
            }
        }
    }

    /// Ends the errand of a citizen who no longer holds the labor for it.
    pub(super) fn drop_compost_unless(&mut self, cid: CitizenId, labors: Labors) {
        let Some(kind) = self
            .citizens
            .get(cid)
            .and_then(|c| c.compost)
            .map(|k| k.kind)
        else {
            return;
        };
        let held = match kind {
            CompostKind::Scraps => labors.contains(Labors::HAULING),
            CompostKind::Fertilizer => labors.contains(Labors::FARMING),
            CompostKind::Soil => {
                labors.contains(Labors::FARMING) || labors.contains(Labors::BUILDING)
            }
        };
        if !held {
            self.drop_compost(cid);
        }
    }

    pub(super) fn release_compost(&mut self, affected: impl Fn(&Compost) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.compost.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_compost(cid);
        }
    }

    /// Orders and errands agree: each worker and what they work on point
    /// at each other, scraps claims add up, bins exist where jobs say.
    pub(super) fn compost_consistent(&self) -> Result<(), Pos> {
        let mut claims: BTreeMap<Pos, u16> = BTreeMap::new();
        for (cid, c) in self.citizens.iter() {
            let Some(k) = c.compost else { continue };
            let ok = match k.kind {
                CompostKind::Scraps => {
                    if !k.carrying {
                        *claims.entry(k.from).or_default() += k.amount;
                    }
                    self.bins.contains_key(&k.to)
                        && (k.carrying || self.scraps.contains_key(&k.from))
                }
                CompostKind::Fertilizer => {
                    self.bins.contains_key(&k.from)
                        && self
                            .farms
                            .get(&k.to)
                            .is_some_and(|p| p.spreader == Some(cid))
                }
                CompostKind::Soil => {
                    self.bins.contains_key(&k.from)
                        && self.soil_orders.get(&k.to) == Some(&Some(cid))
                }
            };
            if !ok {
                return Err(c.pos);
            }
        }
        for (&p, s) in &self.scraps {
            if s.amount == 0
                || s.claimed > s.amount
                || claims.get(&p).copied().unwrap_or(0) != s.claimed
            {
                return Err(p);
            }
        }
        for (&p, plot) in &self.farms {
            if plot.spreader.is_some_and(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.compost)
                    .is_none_or(|k| k.to != p)
            }) {
                return Err(p);
            }
        }
        for (&p, who) in &self.soil_orders {
            if who.is_some_and(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.compost)
                    .is_none_or(|k| k.to != p)
            }) {
                return Err(p);
            }
        }
        if let Some(&p) = self
            .bins
            .keys()
            .find(|p| self.furniture.get(p) != Some(&Furniture::CompostBin))
        {
            return Err(p);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::farm::Plot;
    use super::super::testkit::{self, Z};
    use super::*;

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn bin(w: &mut World, p: Pos, fertilizer: u32, soil: u32) {
        w.furniture.insert(p, Furniture::CompostBin);
        w.bins.insert(
            p,
            Bin {
                fertilizer,
                soil,
                ..Bin::default()
            },
        );
    }

    fn worker(w: &mut World, x: i32, y: i32, labors: Labors) -> CitizenId {
        let id = testkit::citizen(w, x, y);
        w.citizens.get_mut(id).unwrap().labors = labors;
        id
    }

    fn job(kind: CompostKind, from: Pos, to: Pos) -> Compost {
        Compost {
            kind,
            from,
            to,
            amount: 1,
            carrying: false,
            progress: 0,
        }
    }

    fn give(w: &mut World, id: CitizenId, job: Compost) {
        w.citizens.get_mut(id).unwrap().compost = Some(job);
    }

    fn has_job(w: &World, id: CitizenId) -> bool {
        w.citizens.get(id).unwrap().compost.is_some()
    }

    #[test]
    fn a_batch_takes_three_days() {
        assert_eq!(COMPOST_TICKS, 3 * DAY_TICKS);
    }

    #[test]
    fn a_lost_bin_releases_only_the_trips_that_touch_it() {
        let mut w = testkit::hall();
        bin(&mut w, at(10, 2), 0, 0);
        bin(&mut w, at(20, 2), 0, 0);
        let from_it = worker(&mut w, 0, 0, Labors::ALL);
        let to_it = worker(&mut w, 1, 0, Labors::ALL);
        let apart = worker(&mut w, 2, 0, Labors::ALL);
        give(
            &mut w,
            from_it,
            job(CompostKind::Fertilizer, at(10, 2), at(5, 5)),
        );
        give(&mut w, to_it, job(CompostKind::Scraps, at(5, 6), at(10, 2)));
        give(&mut w, apart, job(CompostKind::Soil, at(20, 2), at(5, 7)));
        w.drop_bin(at(10, 2));
        assert!(!has_job(&w, from_it));
        assert!(!has_job(&w, to_it));
        assert!(has_job(&w, apart));
        assert!(!w.bins.contains_key(&at(10, 2)));
    }

    #[test]
    fn the_last_bin_takes_the_scraps_and_their_trips_with_it() {
        let mut w = testkit::hall();
        bin(&mut w, at(10, 2), 0, 0);
        w.scraps.insert(
            at(5, 5),
            Scraps {
                amount: 3,
                claimed: 2,
            },
        );
        let hauler = worker(&mut w, 0, 0, Labors::ALL);
        let spreader = worker(&mut w, 1, 0, Labors::ALL);
        give(
            &mut w,
            hauler,
            job(CompostKind::Scraps, at(5, 5), at(15, 2)),
        );
        give(
            &mut w,
            spreader,
            job(CompostKind::Soil, at(30, 2), at(5, 7)),
        );
        w.drop_bin(at(10, 2));
        assert!(!has_job(&w, hauler));
        assert!(has_job(&w, spreader));
        assert!(w.scraps.is_empty());
        w.drop_bin(at(10, 2));
    }

    #[test]
    fn one_pass_sends_at_most_four_scrap_trips() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 0);
        for i in 0..6 {
            w.scraps.insert(
                at(5, i),
                Scraps {
                    amount: 2,
                    claimed: 0,
                },
            );
            worker(&mut w, 10, i, Labors::HAULING);
        }
        w.assign_compost();
        let sent: Vec<_> = w.scraps.values().filter(|s| s.claimed > 0).collect();
        assert_eq!(sent.len(), COMPOST_TRIPS_PER_PASS);
        assert!(sent.iter().all(|s| s.claimed == 2));
        let busy = w
            .citizens
            .iter()
            .filter(|(_, c)| c.compost.is_some())
            .count();
        assert_eq!(busy, COMPOST_TRIPS_PER_PASS);
        assert!(w.compost_consistent().is_ok());
    }

    #[test]
    fn one_pass_sends_at_most_four_fertilizer_trips() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 10, 0);
        for i in 0..6 {
            w.farms.insert(
                at(5, i),
                Plot {
                    fertilize: true,
                    ..Plot::default()
                },
            );
            worker(&mut w, 10, i, Labors::FARMING);
        }
        w.assign_compost();
        let sent = w.farms.values().filter(|p| p.spreader.is_some()).count();
        assert_eq!(sent, COMPOST_TRIPS_PER_PASS);
        assert_eq!(
            w.bins[&at(30, 2)].fertilizer,
            10 - COMPOST_TRIPS_PER_PASS as u32
        );
        assert!(w.compost_consistent().is_ok());
    }

    #[test]
    fn one_pass_sends_at_most_four_soil_trips() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 10);
        for i in 0..6 {
            w.soil_orders.insert(at(5, i), None);
            worker(&mut w, 10, i, Labors::BUILDING);
        }
        w.assign_compost();
        let sent = w.soil_orders.values().filter(|c| c.is_some()).count();
        assert_eq!(sent, COMPOST_TRIPS_PER_PASS);
        assert_eq!(w.bins[&at(30, 2)].soil, 10 - COMPOST_TRIPS_PER_PASS as u32);
    }

    #[test]
    fn soil_is_spread_by_farmers_or_builders_but_not_haulers() {
        for (labors, takes) in [
            (Labors::FARMING, true),
            (Labors::BUILDING, true),
            (Labors::HAULING, false),
        ] {
            let mut w = testkit::hall();
            bin(&mut w, at(30, 2), 0, 1);
            w.soil_orders.insert(at(5, 5), None);
            let id = worker(&mut w, 10, 5, labors);
            w.assign_compost();
            assert_eq!(has_job(&w, id), takes);
            assert_eq!(w.soil_orders[&at(5, 5)].is_some(), takes);
        }
    }

    #[test]
    fn soil_comes_from_a_bin_that_has_some() {
        let mut w = testkit::hall();
        bin(&mut w, at(6, 5), 0, 0);
        bin(&mut w, at(30, 2), 0, 1);
        w.soil_orders.insert(at(5, 5), None);
        let id = worker(&mut w, 10, 5, Labors::BUILDING);
        w.assign_compost();
        let k = w.citizens.get(id).unwrap().compost.unwrap();
        assert_eq!(k.from, at(30, 2));
        assert_eq!(w.bins[&at(30, 2)].soil, 0);
    }

    #[test]
    fn a_soil_order_that_no_longer_fits_goes_and_the_plots_are_redrawn() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 1);
        w.soil_orders.insert(at(30, 2), None);
        let before = w.farms_version;
        w.assign_compost();
        assert!(w.soil_orders.is_empty());
        assert_eq!(w.farms_version, before + 1);
    }

    fn carrying(kind: CompostKind, from: Pos, to: Pos) -> Compost {
        Compost {
            carrying: true,
            ..job(kind, from, to)
        }
    }

    #[test]
    fn soil_is_spread_only_where_the_order_names_the_worker() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 0);
        let me = worker(&mut w, 5, 5, Labors::FARMING);
        let other = worker(&mut w, 6, 5, Labors::FARMING);
        w.soil_orders.insert(at(5, 5), Some(other));
        give(&mut w, me, carrying(CompostKind::Soil, at(30, 2), at(5, 5)));
        w.work_compost(me);
        assert!(!has_job(&w, me));
        assert_eq!(w.soil_orders[&at(5, 5)], None);
        assert_eq!(w.bins[&at(30, 2)].soil, 1);
    }

    fn practiced(w: &World, id: CitizenId, labor: Labors, base: &crate::Citizen) -> bool {
        let mut want = base.skills;
        want.practice(labor);
        w.citizens.get(id).unwrap().skills.hash_word() == want.hash_word()
    }

    #[test]
    fn spreading_trains_the_labor_it_used() {
        for (kind, labors, trained) in [
            (CompostKind::Fertilizer, Labors::BUILDING, Labors::FARMING),
            (CompostKind::Fertilizer, Labors::FARMING, Labors::FARMING),
            (CompostKind::Soil, Labors::FARMING, Labors::FARMING),
            (CompostKind::Soil, Labors::BUILDING, Labors::BUILDING),
            (CompostKind::Soil, Labors::ALL, Labors::FARMING),
        ] {
            let mut w = testkit::hall();
            bin(&mut w, at(30, 2), 0, 0);
            let id = worker(&mut w, 5, 5, labors);
            match kind {
                CompostKind::Fertilizer => {
                    w.farms.insert(
                        at(5, 5),
                        Plot {
                            spreader: Some(id),
                            ..Plot::default()
                        },
                    );
                }
                _ => {
                    w.soil_orders.insert(at(5, 5), Some(id));
                }
            }
            give(&mut w, id, carrying(kind, at(30, 2), at(5, 5)));
            let base = w.citizens.get(id).unwrap().clone();
            w.work_compost(id);
            assert!(practiced(&w, id, trained, &base), "{kind:?} {labors:?}");
        }
    }

    #[test]
    fn spreading_takes_its_ticks_then_finishes() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 0);
        let id = worker(&mut w, 5, 5, Labors::FARMING);
        w.farms.insert(
            at(5, 5),
            Plot {
                spreader: Some(id),
                ..Plot::default()
            },
        );
        give(
            &mut w,
            id,
            carrying(CompostKind::Fertilizer, at(30, 2), at(5, 5)),
        );
        let ticks = w.work_ticks(id, Labors::FARMING, SPREAD_TICKS);
        assert!(ticks > 1);
        let before = w.farms_version;
        w.tick = 1000;
        let mut calls = 0;
        while has_job(&w, id) {
            w.work_compost(id);
            calls += 1;
            assert!(calls <= ticks, "never finishes");
        }
        assert_eq!(calls, ticks);
        assert_eq!(w.farms[&at(5, 5)].fertilized_until, 1000 + FERTILIZED_TICKS);
        assert_eq!(w.farms[&at(5, 5)].spreader, None);
        assert_eq!(w.farms_version, before + 1);
    }

    #[test]
    fn soil_spread_turns_the_floor_to_soil() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 0, 0);
        let id = worker(&mut w, 5, 5, Labors::BUILDING);
        w.soil_orders.insert(at(5, 5), Some(id));
        give(&mut w, id, carrying(CompostKind::Soil, at(30, 2), at(5, 5)));
        let before = w.farms_version;
        for _ in 0..w.work_ticks(id, Labors::BUILDING, SPREAD_TICKS) {
            w.work_compost(id);
        }
        assert!(!has_job(&w, id));
        assert!(w.soil_orders.is_empty());
        assert_eq!(w.map.get(at(5, 5)).unwrap().material(), material::SOIL);
        assert_eq!(w.farms_version, before + 1);
    }

    #[test]
    fn dropping_a_trip_puts_back_what_it_took() {
        let mut w = testkit::hall();
        bin(&mut w, at(30, 2), 3, 5);
        w.scraps.insert(
            at(5, 5),
            Scraps {
                amount: 8,
                claimed: 7,
            },
        );
        let a = worker(&mut w, 0, 0, Labors::ALL);
        let b = worker(&mut w, 1, 0, Labors::ALL);
        let c = worker(&mut w, 2, 0, Labors::ALL);
        let d = worker(&mut w, 3, 0, Labors::ALL);
        let scraps = Compost {
            amount: 4,
            ..job(CompostKind::Scraps, at(5, 5), at(30, 2))
        };
        give(&mut w, a, scraps);
        w.drop_compost(a);
        assert_eq!(w.scraps[&at(5, 5)].claimed, 3);
        give(
            &mut w,
            b,
            Compost {
                carrying: true,
                ..scraps
            },
        );
        w.drop_compost(b);
        assert_eq!(w.scraps[&at(5, 5)].claimed, 3);

        w.farms.insert(
            at(6, 6),
            Plot {
                spreader: Some(c),
                ..Plot::default()
            },
        );
        w.soil_orders.insert(at(6, 6), Some(d));
        give(&mut w, c, job(CompostKind::Fertilizer, at(30, 2), at(6, 6)));
        w.drop_compost(c);
        assert_eq!(w.farms[&at(6, 6)].spreader, None);
        assert_eq!(w.soil_orders[&at(6, 6)], Some(d));
        assert_eq!(
            (w.bins[&at(30, 2)].fertilizer, w.bins[&at(30, 2)].soil),
            (4, 5)
        );

        w.farms.get_mut(&at(6, 6)).unwrap().spreader = Some(c);
        give(&mut w, d, job(CompostKind::Soil, at(30, 2), at(6, 6)));
        w.drop_compost(d);
        assert_eq!(w.farms[&at(6, 6)].spreader, Some(c));
        assert_eq!(w.soil_orders[&at(6, 6)], None);
        assert_eq!(
            (w.bins[&at(30, 2)].fertilizer, w.bins[&at(30, 2)].soil),
            (4, 6)
        );
    }

    #[test]
    fn a_trip_goes_when_its_labor_is_taken_away() {
        for (kind, labors, keeps) in [
            (CompostKind::Scraps, Labors::HAULING, true),
            (CompostKind::Scraps, Labors::FARMING, false),
            (CompostKind::Fertilizer, Labors::FARMING, true),
            (CompostKind::Fertilizer, Labors::BUILDING, false),
            (CompostKind::Soil, Labors::FARMING, true),
            (CompostKind::Soil, Labors::BUILDING, true),
            (CompostKind::Soil, Labors::HAULING, false),
        ] {
            let mut w = testkit::hall();
            bin(&mut w, at(30, 2), 1, 1);
            let id = worker(&mut w, 0, 0, Labors::ALL);
            give(&mut w, id, job(kind, at(30, 2), at(6, 6)));
            w.drop_compost_unless(id, labors);
            assert_eq!(has_job(&w, id), keeps, "{kind:?} {labors:?}");
        }
    }

    #[test]
    fn a_consistent_world_passes_and_each_slip_is_found() {
        let mut w = testkit::hall();
        assert!(w.compost_consistent().is_ok());
        bin(&mut w, at(30, 2), 0, 0);
        assert!(w.compost_consistent().is_ok());
        let id = worker(&mut w, 0, 0, Labors::ALL);
        w.scraps.insert(
            at(5, 5),
            Scraps {
                amount: 2,
                claimed: 2,
            },
        );
        let scraps = Compost {
            amount: 2,
            ..job(CompostKind::Scraps, at(5, 5), at(30, 2))
        };
        give(&mut w, id, scraps);
        assert!(w.compost_consistent().is_ok());
        w.scraps.get_mut(&at(5, 5)).unwrap().claimed = 1;
        assert!(w.compost_consistent().is_err());
        w.scraps.get_mut(&at(5, 5)).unwrap().claimed = 2;
        give(
            &mut w,
            id,
            Compost {
                to: at(31, 2),
                ..scraps
            },
        );
        assert!(w.compost_consistent().is_err());
        w.scraps.remove(&at(5, 5));
        give(&mut w, id, scraps);
        assert!(w.compost_consistent().is_err());
        give(
            &mut w,
            id,
            Compost {
                carrying: true,
                ..scraps
            },
        );
        assert!(w.compost_consistent().is_ok());
        w.scraps.insert(
            at(7, 7),
            Scraps {
                amount: 0,
                claimed: 0,
            },
        );
        assert!(w.compost_consistent().is_err());
        w.scraps.insert(
            at(7, 7),
            Scraps {
                amount: 1,
                claimed: 2,
            },
        );
        assert!(w.compost_consistent().is_err());
        w.scraps.remove(&at(7, 7));
        w.bins.insert(at(9, 9), Bin::default());
        assert!(w.compost_consistent().is_err());
    }

    fn plot(w: &mut World, p: Pos, fertilize: bool) {
        w.farms.insert(
            p,
            Plot {
                fertilize,
                ..Plot::default()
            },
        );
    }

    fn scraps(w: &mut World, p: Pos, amount: u16, claimed: u16) {
        w.scraps.insert(p, Scraps { amount, claimed });
    }

    #[test]
    fn accessors_show_what_the_world_holds() {
        let mut w = testkit::hall();
        bin(&mut w, at(3, 3), 2, 5);
        bin(&mut w, at(6, 3), 1, 1);
        scraps(&mut w, at(1, 1), 4, 0);
        w.soil_orders.insert(at(2, 2), None);
        assert_eq!(w.bins().len(), 2);
        assert_eq!(w.scraps().len(), 1);
        assert_eq!(w.soil_orders().len(), 1);
        assert_eq!(w.compost_stock(), (3, 6));
        plot(&mut w, at(8, 8), false);
        w.farms.get_mut(&at(8, 8)).unwrap().fertilized_until = 150;
        w.tick = 100;
        assert_eq!(w.fertilized_left(at(8, 8)), 50);
        assert_eq!(w.fertilized_left(at(9, 8)), 0);
        w.tick = 200;
        assert_eq!(w.fertilized_left(at(8, 8)), 0);
    }

    #[test]
    fn only_a_compost_bin_piece_makes_a_bin() {
        let mut w = testkit::hall();
        w.add_bin(at(3, 3), Furniture::Bed);
        assert!(w.bins.is_empty());
        w.add_bin(at(3, 3), Furniture::CompostBin);
        assert_eq!(w.bins.get(&at(3, 3)), Some(&Bin::default()));
    }

    #[test]
    fn scraps_pile_up_only_with_a_bin_to_take_them() {
        let mut w = testkit::hall();
        w.leave_scraps(at(5, 5), 3);
        assert!(w.scraps.is_empty());
        bin(&mut w, at(3, 3), 0, 0);
        w.leave_scraps(at(5, 5), 0);
        assert!(w.scraps.is_empty());
        w.leave_scraps(at(5, 5), 3);
        w.leave_scraps(at(5, 5), 4);
        assert_eq!(w.scraps.get(&at(5, 5)).unwrap().amount, 7);
        w.leave_scraps(at(5, 5), u16::MAX);
        assert_eq!(w.scraps.get(&at(5, 5)).unwrap().amount, u16::MAX);
    }

    #[test]
    fn a_batch_turns_to_compost_on_the_third_day() {
        let mut w = testkit::hall();
        bin(&mut w, at(3, 3), 1, 1);
        w.bins.get_mut(&at(3, 3)).unwrap().rotted = 5;
        w.bins.get_mut(&at(3, 3)).unwrap().started = 10;
        w.tick = 10 + COMPOST_TICKS - 1;
        w.age_bins();
        assert_eq!(w.bins.get(&at(3, 3)).unwrap().rotted, 5);
        w.tick = 10 + COMPOST_TICKS;
        w.age_bins();
        let b = w.bins.get(&at(3, 3)).unwrap();
        assert_eq!((b.rotted, b.fertilizer, b.soil), (0, 4, 3));
        w.age_bins();
        assert_eq!(w.compost_stock(), (4, 3));
    }

    #[test]
    fn fertilizing_orders_change_the_farms_version_only_when_they_flip() {
        let mut w = testkit::hall();
        plot(&mut w, at(5, 5), false);
        plot(&mut w, at(6, 5), true);
        let v = w.farms_version;
        let both = Area::new(at(5, 5), at(6, 5));
        w.set_fertilize(both, true);
        assert!(w.farms.values().all(|p| p.fertilize));
        assert_eq!(w.farms_version, v + 1);
        w.set_fertilize(both, true);
        assert_eq!(w.farms_version, v + 1);
        w.set_fertilize(both, false);
        assert!(w.farms.values().all(|p| !p.fertilize));
        assert_eq!(w.farms_version, v + 3);
        w.set_fertilize(Area::new(at(5, 5), at(5, 5)), true);
        assert!(w.farms.get(&at(5, 5)).unwrap().fertilize);
        assert!(!w.farms.get(&at(6, 5)).unwrap().fertilize);
    }

    #[test]
    fn soil_orders_are_made_and_taken_back() {
        let mut w = testkit::hall();
        let v = w.farms_version;
        let area = Area::new(at(5, 5), at(6, 5));
        w.set_soil(area, true);
        assert_eq!(w.soil_orders.len(), 2);
        assert_eq!(w.farms_version, v + 2);
        w.set_soil(area, true);
        assert_eq!(w.farms_version, v + 2);
        let c = worker(&mut w, 5, 4, Labors::ALL);
        w.soil_orders.insert(at(5, 5), Some(c));
        give(&mut w, c, job(CompostKind::Soil, at(3, 3), at(5, 5)));
        bin(&mut w, at(3, 3), 0, 0);
        w.set_soil(Area::new(at(5, 5), at(5, 5)), false);
        assert!(!has_job(&w, c));
        assert_eq!(w.soil_orders.len(), 1);
        assert_eq!(w.farms_version, v + 3);
        assert_eq!(w.bins.get(&at(3, 3)).unwrap().soil, 1);
        w.set_soil(area, false);
        assert!(w.soil_orders.is_empty());
        assert_eq!(w.farms_version, v + 4);
        w.set_soil(area, false);
        assert_eq!(w.farms_version, v + 4);
    }

    #[test]
    fn soil_goes_only_on_bare_revealed_stone_floor() {
        let mut w = testkit::hall();
        let p = at(5, 5);
        assert!(w.soil_fits(p));
        assert!(!w.soil_fits(at(5, 16)), "a wall");
        assert!(!w.soil_fits(Pos::new(5, 5, Z + 3)), "open air");
        w.map.set(
            p,
            Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
        );
        assert!(!w.soil_fits(p), "soil already");
        w.map.set(
            p,
            Tile::new(material::STONE, Shape::Floor).with_revealed(false),
        );
        assert!(!w.soil_fits(p), "hidden");
        w.map.set(
            p,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        assert!(w.soil_fits(p));
        w.furniture.insert(p, Furniture::Bed);
        assert!(!w.soil_fits(p));
        w.furniture.clear();
        w.sites.insert(
            p,
            crate::world::build::Site {
                piece: crate::world::build::Piece::Stair,
                delivered: Default::default(),
                builder: None,
                progress: 0,
                item: None,
            },
        );
        assert!(!w.soil_fits(p));
    }

    #[test]
    fn the_nearest_bin_weighs_depth_and_breaks_ties_by_position() {
        let mut w = testkit::hall();
        let region = w.reach.region(&w.map, at(10, 5)).unwrap();
        bin(&mut w, at(14, 5), 0, 0);
        bin(&mut w, at(6, 5), 0, 0);
        assert_eq!(w.nearest_bin(at(10, 5), region, |_| true), Some(at(6, 5)));
        bin(&mut w, at(10, 8), 1, 0);
        assert_eq!(w.nearest_bin(at(10, 5), region, |_| true), Some(at(10, 8)));
        assert_eq!(w.nearest_bin(at(10, 5), region, |b| b.fertilizer > 5), None);
        w.bins.clear();
        bin(&mut w, at(10, 12), 0, 0);
        bin(&mut w, at(15, 5), 0, 0);
        let above = Pos::new(10, 5, Z + 1);
        assert_eq!(w.nearest_bin(above, region, |_| true), Some(at(15, 5)));
        assert_eq!(w.nearest_bin(at(10, 5), region, |_| true), Some(at(15, 5)));
        assert_eq!(w.nearest_bin(at(10, 9), region, |_| true), Some(at(10, 12)));
        assert_eq!(w.nearest_bin(at(10, 5), region + 1, |_| true), None);
    }

    #[test]
    fn scraps_trips_take_the_free_units_up_to_a_load() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let h = worker(&mut w, 5, 5, Labors::HAULING);
        scraps(&mut w, at(6, 5), 25, 20);
        w.assign_scraps();
        let k = w.citizens.get(h).unwrap().compost.unwrap();
        assert_eq!(
            (k.kind, k.from, k.to, k.amount),
            (CompostKind::Scraps, at(6, 5), at(20, 5), 5)
        );
        assert_eq!(w.scraps.get(&at(6, 5)).unwrap().claimed, 25);
        assert!(!w.citizens.get(h).unwrap().path.is_empty() || at(6, 5) == at(5, 5));
        let h2 = worker(&mut w, 5, 6, Labors::HAULING);
        scraps(&mut w, at(6, 5), 25, 25);
        scraps(&mut w, at(7, 5), 40, 0);
        w.assign_scraps();
        assert!(!has_job(&w, h2) || w.scraps.get(&at(7, 5)).unwrap().claimed == CARRY);
        assert_eq!(w.scraps.get(&at(6, 5)).unwrap().claimed, 25);
        assert_eq!(w.scraps.get(&at(7, 5)).unwrap().claimed, CARRY);
        assert_eq!(w.citizens.get(h2).unwrap().compost.unwrap().amount, CARRY);
    }

    #[test]
    fn nobody_without_the_hauling_labor_carries_scraps() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let h = worker(&mut w, 5, 5, Labors::FARMING);
        scraps(&mut w, at(6, 5), 3, 0);
        w.assign_scraps();
        assert!(!has_job(&w, h));
    }

    #[test]
    fn fertilizing_waits_for_a_dry_plot_and_stock() {
        let mut w = testkit::hall();
        let f = worker(&mut w, 5, 5, Labors::FARMING);
        plot(&mut w, at(8, 8), true);
        bin(&mut w, at(20, 5), 0, 0);
        w.assign_fertilizing();
        assert!(!has_job(&w, f), "no fertilizer in the bin");
        w.bins.get_mut(&at(20, 5)).unwrap().fertilizer = 2;
        w.tick = 100;
        w.farms.get_mut(&at(8, 8)).unwrap().fertilized_until = 101;
        w.assign_fertilizing();
        assert!(!has_job(&w, f), "still fertilized");
        w.farms.get_mut(&at(8, 8)).unwrap().fertilized_until = 100;
        w.farms.get_mut(&at(8, 8)).unwrap().farmer = Some(f);
        w.assign_fertilizing();
        assert!(!has_job(&w, f), "a farmer is on it");
        w.farms.get_mut(&at(8, 8)).unwrap().farmer = None;
        w.farms.get_mut(&at(8, 8)).unwrap().fertilize = false;
        w.assign_fertilizing();
        assert!(!has_job(&w, f), "not ordered");
        w.farms.get_mut(&at(8, 8)).unwrap().fertilize = true;
        w.assign_fertilizing();
        let k = w.citizens.get(f).unwrap().compost.unwrap();
        assert_eq!(
            (k.kind, k.from, k.to),
            (CompostKind::Fertilizer, at(20, 5), at(8, 8))
        );
        assert_eq!(w.bins.get(&at(20, 5)).unwrap().fertilizer, 1);
        assert_eq!(w.farms.get(&at(8, 8)).unwrap().spreader, Some(f));
        let g = worker(&mut w, 5, 6, Labors::FARMING);
        w.assign_fertilizing();
        assert!(!has_job(&w, g), "a spreader is already on it");
    }

    #[test]
    fn soil_orders_that_no_longer_fit_are_struck_but_not_those_in_hand() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 3);
        let f = worker(&mut w, 5, 5, Labors::FARMING);
        w.soil_orders.insert(at(8, 8), None);
        w.soil_orders.insert(at(9, 8), None);
        w.furniture.insert(at(9, 8), Furniture::Bed);
        let v = w.farms_version;
        w.assign_soil();
        assert!(!w.soil_orders.contains_key(&at(9, 8)));
        assert_eq!(w.soil_orders.get(&at(8, 8)), Some(&Some(f)));
        assert_eq!(w.farms_version, v + 1);
        assert_eq!(w.bins.get(&at(20, 5)).unwrap().soil, 2);
        w.furniture.insert(at(8, 8), Furniture::Bed);
        w.assign_soil();
        assert!(
            w.soil_orders.contains_key(&at(8, 8)),
            "an errand is out for it"
        );
        assert_eq!(w.farms_version, v + 1);
    }

    #[test]
    fn a_worker_off_the_pickup_gives_up_and_a_bad_pickup_gives_up() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let c = worker(&mut w, 5, 5, Labors::ALL);
        give(&mut w, c, job(CompostKind::Scraps, at(6, 5), at(20, 5)));
        w.work_compost(c);
        assert!(!has_job(&w, c), "not at the scraps");
        give(&mut w, c, job(CompostKind::Scraps, at(5, 5), at(20, 5)));
        w.work_compost(c);
        assert!(!has_job(&w, c), "no scraps there");
        give(&mut w, c, job(CompostKind::Fertilizer, at(5, 5), at(20, 5)));
        w.work_compost(c);
        assert!(!has_job(&w, c), "no bin there");
    }

    #[test]
    fn picking_up_scraps_sets_off_for_the_bin() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        scraps(&mut w, at(5, 5), 6, 4);
        let c = worker(&mut w, 5, 5, Labors::ALL);
        give(
            &mut w,
            c,
            Compost {
                amount: 4,
                ..job(CompostKind::Scraps, at(5, 5), at(20, 5))
            },
        );
        w.work_compost(c);
        let k = w.citizens.get(c).unwrap().compost.unwrap();
        assert!(k.carrying);
        assert!(!w.citizens.get(c).unwrap().path.is_empty());
        assert_eq!(
            w.scraps.get(&at(5, 5)),
            Some(&Scraps {
                amount: 2,
                claimed: 0
            })
        );
        let mut w2 = testkit::hall();
        bin(&mut w2, at(20, 5), 0, 0);
        scraps(&mut w2, at(5, 5), 4, 4);
        let c = worker(&mut w2, 5, 5, Labors::ALL);
        give(
            &mut w2,
            c,
            Compost {
                amount: 4,
                ..job(CompostKind::Scraps, at(5, 5), at(20, 5))
            },
        );
        w2.work_compost(c);
        assert!(w2.scraps.is_empty());
    }

    #[test]
    fn a_trip_with_no_way_to_the_bin_ends_with_the_scraps_lost() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        scraps(&mut w, at(5, 5), 4, 4);
        for y in 0..16 {
            w.map
                .set(at(10, y), Tile::new(material::STONE, Shape::Wall));
        }
        let c = worker(&mut w, 5, 5, Labors::ALL);
        give(
            &mut w,
            c,
            Compost {
                amount: 4,
                ..job(CompostKind::Scraps, at(5, 5), at(20, 5))
            },
        );
        w.work_compost(c);
        assert!(!has_job(&w, c));
        assert!(w.scraps.is_empty());
        assert_eq!(w.bins.get(&at(20, 5)).unwrap().rotted, 0);
    }

    #[test]
    fn a_carrier_off_the_dropoff_gives_up() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let c = worker(&mut w, 5, 5, Labors::ALL);
        give(
            &mut w,
            c,
            carrying(CompostKind::Scraps, at(5, 5), at(20, 5)),
        );
        w.work_compost(c);
        assert!(!has_job(&w, c));
        assert_eq!(w.bins.get(&at(20, 5)).unwrap().rotted, 0);
    }

    #[test]
    fn delivered_scraps_start_a_batch_and_join_a_running_one() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let c = worker(&mut w, 20, 5, Labors::ALL);
        let base = w.citizens.get(c).unwrap().clone();
        w.tick = 500;
        give(
            &mut w,
            c,
            Compost {
                amount: 3,
                ..carrying(CompostKind::Scraps, at(5, 5), at(20, 5))
            },
        );
        w.work_compost(c);
        let b = *w.bins.get(&at(20, 5)).unwrap();
        assert_eq!((b.rotted, b.started), (3, 500));
        assert!(!has_job(&w, c));
        assert!(practiced(&w, c, Labors::HAULING, &base));
        w.tick = 900;
        give(
            &mut w,
            c,
            Compost {
                amount: 4,
                ..carrying(CompostKind::Scraps, at(5, 5), at(20, 5))
            },
        );
        w.work_compost(c);
        let b = *w.bins.get(&at(20, 5)).unwrap();
        assert_eq!((b.rotted, b.started), (7, 500));
        w.bins.clear();
        give(
            &mut w,
            c,
            carrying(CompostKind::Scraps, at(5, 5), at(20, 5)),
        );
        w.work_compost(c);
        assert!(!has_job(&w, c));
    }

    #[test]
    fn consistency_names_the_slip() {
        let mut w = testkit::hall();
        bin(&mut w, at(20, 5), 0, 0);
        let c = worker(&mut w, 5, 5, Labors::ALL);
        give(
            &mut w,
            c,
            carrying(CompostKind::Scraps, at(6, 5), at(20, 5)),
        );
        assert_eq!(w.compost_consistent(), Ok(()), "carrying needs no scraps");
        give(&mut w, c, job(CompostKind::Scraps, at(6, 5), at(20, 5)));
        assert_eq!(
            w.compost_consistent(),
            Err(at(5, 5)),
            "fetching needs scraps"
        );
        scraps(&mut w, at(6, 5), 2, 1);
        assert_eq!(w.compost_consistent(), Ok(()));
        give(&mut w, c, job(CompostKind::Scraps, at(6, 5), at(21, 5)));
        assert_eq!(w.compost_consistent(), Err(at(5, 5)), "no bin to take it");
        w.scraps.clear();
        give(&mut w, c, job(CompostKind::Soil, at(20, 5), at(8, 8)));
        assert_eq!(w.compost_consistent(), Err(at(5, 5)), "no order");
        w.soil_orders.insert(at(8, 8), Some(c));
        assert_eq!(w.compost_consistent(), Ok(()));
        give(&mut w, c, job(CompostKind::Soil, at(21, 5), at(8, 8)));
        assert_eq!(
            w.compost_consistent(),
            Err(at(5, 5)),
            "no bin to take it from"
        );
        w.soil_orders.clear();
        give(&mut w, c, job(CompostKind::Soil, at(20, 5), at(8, 8)));
        w.soil_orders.insert(at(8, 8), None);
        assert_eq!(
            w.compost_consistent(),
            Err(at(5, 5)),
            "ordered for someone else"
        );
        w.soil_orders.clear();
        w.citizens.get_mut(c).unwrap().compost = None;
        w.soil_orders.insert(at(8, 8), Some(c));
        assert_eq!(w.compost_consistent(), Err(at(8, 8)));
    }
}
