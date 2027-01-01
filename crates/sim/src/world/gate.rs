//! Whether the auto alarm's hatch should be shut: held open for those who
//! can walk in before the nearest hostile can walk to it, and shut on the
//! rest.

use std::collections::{BTreeMap, BTreeSet};

use super::mechanism::Mech;
use super::{ASSIGN_PERIOD, BurrowId, CitizenId, MOVE_TICKS, Weather, World};
use crate::path::for_each_step;
use crate::{LifeStage, Pos, Shape};

/// Ticks to spare over a straight race to the gate.
const MARGIN: u64 = 30;

impl World {
    /// The hatches some lever drives, and those levers.
    fn gates(&self) -> (Vec<Pos>, Vec<Pos>) {
        let mut hatches = BTreeSet::new();
        let mut levers = Vec::new();
        for (&p, m) in &self.mechs {
            let Mech::Lever(l) = m else { continue };
            let mut drives = false;
            for &t in &l.links {
                if matches!(self.mechs.get(&t), Some(Mech::Hatch(_))) {
                    hatches.insert(t);
                    drives = true;
                }
            }
            if drives {
                levers.push(p);
            }
        }
        (hatches.into_iter().collect(), levers)
    }

    /// Whether to have the hatches shut, with `outside` still out of the
    /// shelter. A shut gate asks for twice the room before it opens again,
    /// so that a hostile standing at one distance cannot flap it.
    pub(super) fn gate_wanted_shut(&mut self, shelter: BurrowId, outside: &[CitizenId]) -> bool {
        let (hatches, levers) = self.gates();
        if hatches.is_empty() || self.alert.held.is_empty() || self.held_in_need(shelter) {
            return false;
        }
        if outside.is_empty() {
            return true;
        }
        let snow = u64::from(self.weather() == Weather::Snow);
        let region = |p| self.reach.region(&self.map, p);
        let open: BTreeSet<u32> = hatches
            .iter()
            .flat_map(|&h| self.outer_steps(h))
            .filter_map(region)
            .collect();
        let walkers: Vec<(Pos, Option<Pos>, u64)> = outside
            .iter()
            .filter(|&&id| self.stage_of(id) != LifeStage::Baby)
            .filter_map(|&id| self.citizens.get(id))
            .filter(|c| c.jail.is_none() && c.perch.is_none())
            // With no way to a hatch at all, and not worth a flood.
            .filter(|c| region(c.pos).is_some_and(|r| open.contains(&r)))
            .map(|c| {
                let pace = u64::from(MOVE_TICKS + c.body.slowness()) + snow;
                (c.pos, c.errand.map(|e| e.at), pace)
            })
            .collect();
        if walkers.is_empty() {
            return true;
        }
        let hostiles = self.hostiles_on_foot();
        let shut = |p| matches!(self.mechs.get(p), Some(Mech::Hatch(g)) if g.shut);
        let shut = hatches.iter().any(shut);
        let lead = if hostiles.is_empty() {
            0
        } else {
            self.pull_time(&levers)
        };
        // The ticks to spare one walking in needs, and the threat that
        // shuts the gate on anyone.
        let (room, close) = if shut {
            (2 * MARGIN + 2 * lead, 0)
        } else {
            (MARGIN, MARGIN + lead)
        };
        self.race(&hatches, &walkers, &hostiles, room, close)
    }

    /// Whether the gate is to be shut on `walkers`: where each stands, where
    /// its errand takes it and its ticks a step. One gets in when it walks
    /// to a hatch `room` ticks before the soonest of `hostiles`, which must
    /// also be further off than `close`. The flood out from the hatches,
    /// what lies behind them left out, stops once that is settled.
    fn race(
        &self,
        hatches: &[Pos],
        walkers: &[(Pos, Option<Pos>, u64)],
        hostiles: &[(Pos, u64)],
        room: u64,
        close: u64,
    ) -> bool {
        let mut seen = vec![false; self.map.tiles().len()];
        let mut mark = |p: Pos| {
            self.map
                .index(p)
                .is_some_and(|i| !std::mem::replace(&mut seen[i], true))
        };
        let mut layer = Vec::new();
        for &h in hatches {
            mark(h);
        }
        for &h in hatches {
            layer.extend(self.outer_steps(h).into_iter().filter(|&p| mark(p)));
        }
        let mut want: BTreeSet<Pos> = walkers.iter().map(|w| w.0).collect();
        want.extend(walkers.iter().filter_map(|w| w.1));
        let mut walks = BTreeMap::new();
        let mut threat: Option<u64> = None;
        let quickest = hostiles.iter().map(|h| h.1).min();
        let least_pace = walkers.iter().map(|w| w.2).min().unwrap_or(0);
        let mut tiles: u64 = 1;
        while !layer.is_empty() {
            let mut next = Vec::new();
            for p in layer {
                if want.remove(&p) {
                    walks.insert(p, tiles);
                }
                for &(_, pace) in hostiles.iter().filter(|h| h.0 == p) {
                    let t = tiles * pace;
                    threat = Some(threat.map_or(t, |best| best.min(t)));
                }
                for_each_step(&self.map, p, |q| {
                    if mark(q) {
                        next.push(q);
                    }
                });
            }
            layer = next;
            tiles += 1;
            // The least the threat can still turn out to be.
            let ahead = quickest.map_or(u64::MAX, |pace| tiles * pace);
            let low = threat.map_or(ahead, |t| t.min(ahead));
            // Someone on an errand is known to be coming only once the
            // flood is done and has not met where it goes.
            if low > close
                && walkers.iter().filter(|w| w.1.is_none()).any(|w| {
                    walks
                        .get(&w.0)
                        .is_some_and(|&d| (d * w.2).saturating_add(room) <= low)
                })
            {
                return false;
            }
            if let Some(t) = threat {
                if t <= close {
                    return true;
                }
                // Nobody met so far gets in, and nobody further out can.
                if tiles * least_pace + room > t
                    && !walkers.iter().any(|w| {
                        walks.get(&w.0).is_some_and(|&d| d * w.2 + room <= t)
                            && !w.1.is_some_and(|at| walks.contains_key(&at))
                    })
                {
                    return true;
                }
            }
            // All are met and no sooner hostile is left to meet.
            if want.is_empty() && threat.is_some_and(|t| t <= ahead) {
                break;
            }
        }
        let threat = threat.unwrap_or(u64::MAX);
        threat <= close
            || !walkers.iter().any(|w| {
                walks
                    .get(&w.0)
                    .is_some_and(|&d| (d * w.2).saturating_add(room) <= threat)
                    && !w.1.is_some_and(|at| walks.contains_key(&at))
            })
    }

    /// Where each hostile the auto alarm answers stands, and its ticks a
    /// step. A band sneaking up unseen is not among them.
    fn hostiles_on_foot(&self) -> Vec<(Pos, u64)> {
        let seen = |band| !self.bands.iter().any(|b| b.party == band && b.hidden());
        let raiders = self
            .raiders
            .iter()
            .filter(|(_, r)| seen(r.band))
            .map(|(_, r)| (r.pos, MOVE_TICKS + r.body.slowness()));
        let monsters = self
            .monsters
            .list
            .iter()
            .filter(|m| m.great())
            .map(|m| (m.pos, MOVE_TICKS + m.body.slowness()));
        let giants = self
            .menacing(None)
            .map(|a| (a.pos, a.species.habits().walk_ticks));
        raiders
            .chain(monsters)
            .chain(giants)
            .map(|(p, pace)| (p, u64::from(pace)))
            .collect()
    }

    /// The first steps away from the side of `hatch` it shuts off: up its
    /// stair or ramp, or beside it where nothing leads up.
    fn outer_steps(&self, hatch: Pos) -> Vec<Pos> {
        const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let shape = |p| self.map.get(p).map(|t| t.shape());
        let mut up = Vec::new();
        if shape(hatch) == Some(Shape::Ramp) {
            up.extend(SIDES.map(|(dx, dy)| hatch.offset(dx, dy, 1)));
        } else if shape(hatch.up()) == Some(Shape::Stair) {
            up.push(hatch.up());
        }
        up.retain(|&p| self.map.walkable(p));
        if up.is_empty() {
            up.extend(SIDES.map(|(dx, dy)| hatch.offset(dx, dy, 0)));
            up.retain(|&p| self.map.walkable(p));
        }
        up
    }

    /// Ticks from ordering a pull to the hatch moving: the walk of whoever
    /// has the lever, or of the adult nearest it, and one assignment pass.
    fn pull_time(&mut self, levers: &[Pos]) -> u64 {
        let adults: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, c)| c.jail.is_none() && self.stage_of(id) == LifeStage::Adult)
            .map(|(_, c)| c.pos)
            .collect();
        let mut longest = 0;
        let mut path = std::mem::take(&mut self.scratch_path);
        for &lever in levers {
            let puller = self.mechs.get(&lever).and_then(Mech::puller);
            let steps = match puller.and_then(|c| self.citizens.get(c)) {
                Some(c) => c.path.len(),
                None => {
                    let spot = self.pull_spot(lever);
                    let found = self.search.best(&self.map, spot, &mut path, 0, |p| {
                        adults.contains(&p).then_some((0, ()))
                    });
                    if found.is_some() { path.len() } else { 0 }
                }
            };
            longest = longest.max(steps as u64);
        }
        path.clear();
        self.scratch_path = path;
        longest * u64::from(MOVE_TICKS) + ASSIGN_PERIOD
    }
}
