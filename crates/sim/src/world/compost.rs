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
            if bin.rotted > 0 && tick >= bin.started + COMPOST_TICKS {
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
                if let Some(Some(cid)) = self.soil_orders.remove(&p) {
                    self.drop_compost(cid);
                    self.farms_version += 1;
                } else if self.soil_orders.contains_key(&p) {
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
        if work.is_empty() || self.compost_stock().0 == 0 {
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
        if work.is_empty() || self.compost_stock().1 == 0 {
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
