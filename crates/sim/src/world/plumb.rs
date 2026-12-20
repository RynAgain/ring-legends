//! Pipes, floodgates, grates, doors and hatches.
//!
//! A pipe run is a set of connected pipe tiles (beside, above or below
//! each other). Water in a run rises to the top level of the lake, river
//! or well that touches it: every pipe tile at or under that level is
//! full, with no loss however long the run. Water only comes out at the
//! ends of a run, where the end tile is kept wet until its neighbours are
//! full. Only those end tiles are looked at each flow pass; the runs are
//! worked out again when a pipe or gate changes, and on the wake tick,
//! since a lake can freeze.
//!
//! A shut floodgate stops water and cuts a run in two; people walk over
//! it. A grate passes water. A shut grate, a locked door and a locked
//! hatch bar the tile to everyone who walks. A hatch sits on a stair, so
//! it bars the way between levels.

use std::collections::{BTreeMap, BTreeSet};

use super::fluid::MAX_DEPTH;
use super::{Furniture, Mech, World};
use crate::{Pos, Shape, material};

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// A floodgate, grate, door or hatch. Shut means closed to water or, for
/// a door or hatch, locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Gate {
    pub shut: bool,
}

impl Mech {
    pub fn gate(&self) -> Option<Gate> {
        match self {
            Mech::Floodgate(g) | Mech::Grate(g) | Mech::Door(g) | Mech::Hatch(g) => Some(*g),
            _ => None,
        }
    }

    fn gate_mut(&mut self) -> Option<&mut Gate> {
        match self {
            Mech::Floodgate(g) | Mech::Grate(g) | Mech::Door(g) | Mech::Hatch(g) => Some(g),
            _ => None,
        }
    }
}

fn neighbours(p: Pos) -> [Pos; 6] {
    let [a, b, c, d] = SIDES.map(|(dx, dy)| p.offset(dx, dy, 0));
    [a, b, c, d, p.up(), p.down()]
}

impl World {
    /// Whether the tile at `p` is a pipe, or an open floodgate, which
    /// water passes through.
    pub(super) fn carries_water(&self, p: Pos) -> bool {
        matches!(self.mechs.get(&p), Some(Mech::PlumbPipe))
            || matches!(self.mechs.get(&p), Some(Mech::Floodgate(g)) if !g.shut)
    }

    /// The level of the water a lake, river or well beside `p` holds.
    fn source_level(&self, p: Pos) -> Option<i32> {
        SIDES.iter().find_map(|&(dx, dy)| {
            let q = p.offset(dx, dy, 0);
            let lake = self
                .map
                .get(q)
                .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER);
            let well = self.furniture.get(&q) == Some(&Furniture::Well)
                || (self.furniture.get(&q) == Some(&Furniture::Cistern)
                    && self.fluid.cisterns.get(&q).is_some_and(|&n| n > 0));
            (lake || well).then_some(i32::from(q.z))
        })
    }

    /// The cistern a run lives off: it touches one with water and no lake
    /// or well.
    fn run_cistern(&self, run: &[Pos]) -> Option<Pos> {
        let mut cistern = None;
        for &p in run {
            for (dx, dy) in SIDES {
                let q = p.offset(dx, dy, 0);
                let lake = self
                    .map
                    .get(q)
                    .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER);
                if lake || self.furniture.get(&q) == Some(&Furniture::Well) {
                    return None;
                }
                let full = self.fluid.cisterns.get(&q).is_some_and(|&n| n > 0);
                if full && self.furniture.get(&q) == Some(&Furniture::Cistern) {
                    if cistern.is_none_or(|c| q < c) {
                        cistern = Some(q);
                    }
                }
            }
        }
        cistern
    }

    /// Each run fed by a cistern with an open end draws a unit from it.
    pub(super) fn draw_for_pipes(&mut self) {
        let mut seen = BTreeSet::new();
        let mut drawn = Vec::new();
        for &end in self.fluid.feeds.keys() {
            if seen.contains(&end) {
                continue;
            }
            let run = self.pipe_run(end);
            seen.extend(run.iter().copied());
            drawn.extend(self.run_cistern(&run));
        }
        for q in drawn {
            self.draw_cistern(q);
        }
    }

    /// The pipe tiles joined to `start`.
    fn pipe_run(&self, start: Pos) -> Vec<Pos> {
        let mut run = vec![start];
        let mut seen = BTreeSet::from([start]);
        let mut next = 0;
        while next < run.len() {
            for q in neighbours(run[next]) {
                if self.carries_water(q) && seen.insert(q) {
                    run.push(q);
                }
            }
            next += 1;
        }
        run
    }

    /// The level of a lake, river, well or cistern the run touches.
    fn run_level(&self, run: &[Pos]) -> Option<i32> {
        run.iter().filter_map(|&p| self.source_level(p)).max()
    }

    /// The level a running pump lifts the run to, and the units a flow
    /// pass takes from all of its pumps together.
    fn run_pumped(&self, run: &[Pos]) -> Option<(i32, u8)> {
        let outlets = run
            .iter()
            .filter_map(|p| self.fluid.pumped.get(p).map(|&r| (p, r)));
        outlets.fold(None, |acc, (p, rate)| {
            let (level, sum) = acc.unwrap_or((i32::MIN, 0u8));
            Some((level.max(i32::from(p.z)), sum.saturating_add(rate)))
        })
    }

    /// Whether the pipe at `p` holds water: it is at or under the level
    /// of a source its run reaches. Seen as of the last flow pass.
    pub fn pipe_wet(&self, p: Pos) -> bool {
        self.fluid.wet.contains(&p)
    }

    /// The wet pipe tiles, and of them the ends of runs: the tiles water
    /// comes out of.
    pub(super) fn pipe_runs(&self) -> (BTreeSet<Pos>, BTreeMap<Pos, u8>) {
        let mut wet = BTreeSet::new();
        let mut outlets = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let pipes = self
            .mechs
            .keys()
            .copied()
            .filter(|&p| self.carries_water(p));
        for start in pipes {
            if seen.contains(&start) {
                continue;
            }
            let run = self.pipe_run(start);
            seen.extend(run.iter().copied());
            let natural = self.run_level(&run);
            let pumped = self.run_pumped(&run);
            let Some(level) = natural.max(pumped.map(|(l, _)| l)) else {
                continue;
            };
            let cap = if natural.is_some() {
                MAX_DEPTH
            } else {
                pumped.map_or(0, |(_, rate)| rate).min(MAX_DEPTH)
            };
            for &p in run.iter().filter(|p| i32::from(p.z) <= level) {
                wet.insert(p);
                let joined = neighbours(p)
                    .into_iter()
                    .filter(|q| run.contains(q))
                    .count();
                let pump_end = self.fluid.pumped.contains_key(&p);
                let inlet = self.source_level(p).is_some() || (pump_end && run.len() > 1);
                if joined <= 1 && !inlet {
                    outlets.insert(p, cap);
                }
            }
        }
        (wet, outlets)
    }

    /// Opens or shuts the gate, door or hatch at `at`.
    pub(super) fn set_gate(&mut self, at: Pos, shut: bool) {
        let Some(kind) = self.mechs.get(&at).map(Mech::kind) else {
            return;
        };
        let Some(gate) = self.mechs.get_mut(&at).and_then(Mech::gate_mut) else {
            return;
        };
        if gate.shut == shut {
            return;
        }
        gate.shut = shut;
        if kind == super::MechKind::Floodgate {
            self.fluid.plumb_stale = true;
            self.dry_tile(at);
        } else {
            self.bar_tile(at, shut);
        }
    }

    /// Bars the tile to walkers, or lets them through again. Whoever stands
    /// on a barred tile steps to the nearest free one.
    fn bar_tile(&mut self, p: Pos, shut: bool) {
        let Some(tile) = self.map.get(p) else {
            return;
        };
        self.map.set(p, tile.with_blocked(shut));
        if shut {
            if let Some(landing) = self.landing_beside(p) {
                for index in 0..self.citizens.slot_count() {
                    let Some(cid) = self.citizens.id_at(index) else {
                        continue;
                    };
                    if self.citizens.get(cid).expect("live").pos == p {
                        self.citizens.get_mut(cid).expect("live").pos = landing;
                        self.abandon(cid);
                    }
                }
                self.displace_goods(p, landing);
                self.displace_animals(p, landing);
            }
            self.reach.rebuild(&self.map);
        } else {
            self.reach.link(&self.map, p);
        }
        self.reach_version += 1;
    }

    /// Whether the tile at `p` is barred to walkers by a gate.
    pub fn barred(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.blocked())
    }

    pub(super) fn hash_gate(&self, g: Gate) -> u64 {
        u64::from(g.shut)
    }
}
