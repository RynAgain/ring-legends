//! Poured water that flows, and the magma sea. A tile holds 0 to 7 units of
//! water or of magma, never both. A fluid falls through open air and
//! stairs, then evens out sideways, one unit at a time, until each tile is
//! within one unit of its neighbours. Magma flows the same way, a fifth as
//! often as water.
//!
//! Only active tiles are looked at. A tile that moved fluid, or sits beside
//! one that did, stays active for the next pass; one that settled sleeps and
//! costs nothing. Every `WAKE_PERIOD` ticks every wet tile is woken once,
//! so water finds a way round a wall that was dug or a floor that was made.
//! Magma works a limited number of tiles a pass. It is woken when a dig
//! opens a wall beside it, and once when the world first runs, since
//! a whole sea waking every few hundred ticks would cost too much. The
//! active lists are saved, since which tiles are awake decides where water
//! goes next: a river intake keeps water moving, so a loaded game that woke
//! every tile would part ways with the one it was saved from.
//!
//! Water and magma that meet turn the tile they meet in into obsidian wall.
//! Magma lights what burns beside a tile it flowed into.
//!
//! A shore never floods, but a space dug beside open water, at its level or
//! under it, is an intake: it is kept full from the lake or river, so a
//! channel cut from a river fills and flows on, but its water stops at the
//! lip and never climbs onto the ground beside it. A lake takes in any water
//! that reaches it, except through an intake. Digging into aquifer rock opens a seep: a
//! tile that takes a unit of water now and then, a unit every pass for a
//! heavy aquifer and every `LIGHT_SEEP_PERIOD` ticks for a light one.

use std::collections::{BTreeMap, BTreeSet};

use super::{Mech, World};
use crate::{Aquifer, Area, Pos, Shape, Tile, material};

/// The deepest a tile can hold.
pub const MAX_DEPTH: u8 = 7;
/// Ticks between flow passes.
pub const FLOW_PERIOD: u64 = 5;
/// Ticks between waking every wet tile.
pub const WAKE_PERIOD: u64 = 500;
/// Ticks between the units a cistern-fed pipe run draws.
pub const CISTERN_DRAW_PERIOD: u64 = 50;
/// Ticks between magma passes; a multiple of `FLOW_PERIOD`.
pub const MAGMA_PERIOD: u64 = 20;
/// Magma tiles worked in one pass; the rest wait for the next, so a
/// whole sea waking at once is spread over many passes.
pub const MAGMA_BUDGET: usize = 512;
/// Ticks between the units a light aquifer seep gives; a multiple of
/// `FLOW_PERIOD`.
pub const LIGHT_SEEP_PERIOD: u64 = 50;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Liquid {
    Water,
    Magma,
}

impl Liquid {
    fn other(self) -> Liquid {
        match self {
            Liquid::Water => Liquid::Magma,
            Liquid::Magma => Liquid::Water,
        }
    }
}

/// Where water and magma are and which tiles are still moving.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Fluid {
    pub(super) depth: BTreeMap<Pos, u8>,
    pub(super) magma: BTreeMap<Pos, u8>,
    /// Dug-out aquifer tiles that keep letting water in, `true` for heavy.
    pub(super) seeps: BTreeMap<Pos, bool>,
    /// Dug-out tiles beside open water that the lake or river keeps full.
    pub(super) intakes: BTreeSet<Pos>,
    /// Water each cistern holds, in units.
    pub(super) cisterns: BTreeMap<Pos, u16>,
    /// Pipe tiles a running pump lifts water into, and the units a flow
    /// pass takes from each. Looked at again every pump pass.
    #[serde(skip)]
    pub(super) pumped: BTreeMap<Pos, u8>,
    active: BTreeSet<Pos>,
    magma_active: BTreeSet<Pos>,
    woken: bool,
    /// Wet pipe ends, kept full. A cache of the pipe runs, worked out
    /// again when `plumb_stale`.
    #[serde(skip)]
    pub(super) feeds: BTreeMap<Pos, u8>,
    #[serde(skip)]
    pub(super) wet: BTreeSet<Pos>,
    #[serde(skip, default = "stale")]
    pub(super) plumb_stale: bool,
}

/// A loaded game works its pipe runs out again.
fn stale() -> bool {
    true
}

impl Fluid {
    pub(super) fn wake_all(&mut self) {
        self.active.extend(self.depth.keys().copied());
    }

    fn layer(&self, liquid: Liquid) -> &BTreeMap<Pos, u8> {
        match liquid {
            Liquid::Water => &self.depth,
            Liquid::Magma => &self.magma,
        }
    }

    fn layer_mut(&mut self, liquid: Liquid) -> &mut BTreeMap<Pos, u8> {
        match liquid {
            Liquid::Water => &mut self.depth,
            Liquid::Magma => &mut self.magma,
        }
    }

    fn active_mut(&mut self, liquid: Liquid) -> &mut BTreeSet<Pos> {
        match liquid {
            Liquid::Water => &mut self.active,
            Liquid::Magma => &mut self.magma_active,
        }
    }
}

/// A fluid can lie on anything but rock and walls and the open water of a lake.
fn holds_fluid(shape: Shape) -> bool {
    !matches!(shape, Shape::Wall | Shape::Liquid)
}

impl World {
    /// Water on each tile, 1 to 7.
    pub fn water_depth(&self, p: Pos) -> u8 {
        self.fluid.depth.get(&p).copied().unwrap_or(0)
    }

    /// Magma on each tile, 1 to 7.
    pub fn magma_depth(&self, p: Pos) -> u8 {
        self.fluid.magma.get(&p).copied().unwrap_or(0)
    }

    pub fn flowing_water(&self) -> &BTreeMap<Pos, u8> {
        &self.fluid.depth
    }

    pub fn magma(&self) -> &BTreeMap<Pos, u8> {
        &self.fluid.magma
    }

    /// Fills the magma sea a new ground made. Done once, before any step.
    pub fn fill_magma(&mut self, tiles: &[Pos]) {
        for &p in tiles {
            if self.map.get(p).is_some_and(|t| holds_fluid(t.shape())) {
                self.fluid.magma.insert(p, MAX_DEPTH);
            }
        }
    }

    /// How many wet tiles are still being worked out.
    pub fn water_active(&self) -> usize {
        self.fluid.active.len()
    }

    /// How many magma tiles are still being worked out.
    pub fn magma_active(&self) -> usize {
        self.fluid.magma_active.len()
    }

    /// Whether digging at `p` lets water in: the rock there is an aquifer.
    pub fn aquifer_at(&self, p: Pos) -> Aquifer {
        self.map.get(p).map_or(Aquifer::None, |t| t.aquifer())
    }

    pub(super) fn pour_water(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let Some(tile) = self.map.get(p) else {
                continue;
            };
            if !on {
                self.drain_tile(p);
            } else if holds_fluid(tile.shape()) && !self.shut_out(Liquid::Water, p) {
                if self.magma_depth(p) > 0 {
                    self.quench(p);
                } else {
                    self.fluid.depth.insert(p, MAX_DEPTH);
                    self.wake_around(Liquid::Water, p);
                }
            }
        }
    }

    /// Takes the water and magma off a tile that became a wall.
    pub(super) fn drain_tile(&mut self, p: Pos) {
        self.seep_stop(p);
        for liquid in [Liquid::Water, Liquid::Magma] {
            if self.fluid.layer_mut(liquid).remove(&p).is_some() {
                self.wake_around(liquid, p);
            }
        }
    }

    /// A dig at `at` through `old` rock: aquifer rock now seeps water into
    /// the tile, and magma beside the opening starts to flow.
    pub(super) fn dug_open(&mut self, at: Pos, old: Tile) {
        let heavy = match old.aquifer() {
            Aquifer::None => None,
            Aquifer::Light => Some(false),
            Aquifer::Heavy => Some(true),
        };
        if let Some(heavy) = heavy
            && self.map.get(at).is_some_and(|t| holds_fluid(t.shape()))
        {
            self.fluid.seeps.insert(at, heavy);
            self.wake_around(Liquid::Water, at);
        }
        if self.map.get(at).is_some_and(|t| holds_fluid(t.shape())) && self.open_water_beside(at) {
            self.fluid.intakes.insert(at);
            self.wake_around(Liquid::Water, at);
        }
        for q in around(at) {
            if self.fluid.magma.contains_key(&q) {
                self.wake_around(Liquid::Magma, q);
            }
        }
    }

    /// Whether a lake or river lies beside `p` at its level, or above it,
    /// so that water would run into a dug `p`.
    pub(super) fn open_water_beside(&self, p: Pos) -> bool {
        let open_water = |q: Pos| {
            self.map
                .get(q)
                .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER)
        };
        open_water(p.up())
            || SIDES
                .iter()
                .any(|&(dx, dy)| open_water(p.offset(dx, dy, 0)) || open_water(p.offset(dx, dy, 1)))
    }

    /// Fills each intake to the brim from the open water beside it, and
    /// forgets one that has no water beside it or can no longer hold any.
    fn take_in(&mut self) {
        if self.fluid.intakes.is_empty() {
            return;
        }
        let intakes: Vec<Pos> = self.fluid.intakes.iter().copied().collect();
        for p in intakes {
            let open = self.map.get(p).is_some_and(|t| holds_fluid(t.shape()));
            if !open || !self.open_water_beside(p) {
                self.fluid.intakes.remove(&p);
            } else if !self.shut_out(Liquid::Water, p) {
                let held = self.water_depth(p);
                if held < MAX_DEPTH {
                    self.put(Liquid::Water, p, MAX_DEPTH - held);
                    self.wake_around(Liquid::Water, p);
                }
            }
        }
    }

    fn seep_stop(&mut self, p: Pos) {
        self.fluid.seeps.remove(&p);
    }

    fn wake_around(&mut self, liquid: Liquid, p: Pos) {
        let active = self.fluid.active_mut(liquid);
        active.insert(p);
        for q in around(p) {
            active.insert(q);
        }
    }

    pub(super) fn flow_water(&mut self) {
        if !self.fluid.woken {
            self.fluid.woken = true;
            self.fluid.plumb_stale = true;
            self.fluid.wake_all();
            self.fluid.magma_active = self.fluid.magma.keys().copied().collect();
        }
        if self.tick % WAKE_PERIOD == 2 {
            self.fluid.wake_all();
            self.fluid.plumb_stale = true;
            self.silt_floors();
        }
        self.seep();
        self.take_in();
        self.feed_pipes();
        if !self.fluid.active.is_empty() {
            let cells = std::mem::take(&mut self.fluid.active);
            for p in cells {
                self.flow_cell(Liquid::Water, p);
            }
        }
        if self.tick % MAGMA_PERIOD == 2 && !self.fluid.magma_active.is_empty() {
            let cells: Vec<Pos> = self
                .fluid
                .magma_active
                .iter()
                .take(MAGMA_BUDGET)
                .copied()
                .collect();
            for p in &cells {
                self.fluid.magma_active.remove(p);
            }
            for p in cells {
                self.flow_cell(Liquid::Magma, p);
            }
        }
    }

    /// Whether a shut floodgate on `p` keeps this liquid out.
    fn shut_out(&self, liquid: Liquid, p: Pos) -> bool {
        liquid == Liquid::Water && matches!(self.mechs.get(&p), Some(Mech::Floodgate(g)) if g.shut)
    }

    /// Takes the water off a tile a floodgate just shut.
    pub(super) fn dry_tile(&mut self, p: Pos) {
        if self.fluid.depth.remove(&p).is_some() {
            self.wake_around(Liquid::Water, p);
        }
    }

    /// Fills each wet pipe end that has room. Only the ends are visited.
    fn feed_pipes(&mut self) {
        if self.mechs.is_empty() {
            return;
        }
        if self.fluid.plumb_stale {
            self.fluid.plumb_stale = false;
            (self.fluid.wet, self.fluid.feeds) = self.pipe_runs();
        }
        if self.tick % CISTERN_DRAW_PERIOD == 2 {
            self.draw_for_pipes();
        }
        let feeds = std::mem::take(&mut self.fluid.feeds);
        for (&p, &cap) in &feeds {
            let held = self.water_depth(p);
            if held < MAX_DEPTH {
                self.put(Liquid::Water, p, (MAX_DEPTH - held).min(cap));
                self.wake_around(Liquid::Water, p);
            }
        }
        self.fluid.feeds = feeds;
    }

    /// Room for more water on `at` for a pump to pour into: 0 where it
    /// cannot lie.
    pub(super) fn water_room(&self, at: Pos) -> u8 {
        let open = self.map.get(at).is_some_and(|t| holds_fluid(t.shape()));
        if !open || self.shut_out(Liquid::Water, at) || self.magma_depth(at) > 0 {
            return 0;
        }
        MAX_DEPTH - self.water_depth(at)
    }

    /// Pours up to `units` of pumped water onto `at`.
    pub(super) fn pour_pumped(&mut self, at: Pos, units: u8) -> u8 {
        let units = units.min(self.water_room(at));
        if units > 0 {
            self.put(Liquid::Water, at, units);
            self.wake_around(Liquid::Water, at);
        }
        units
    }

    /// Takes up to `units` of water off `at` into a pump.
    pub(super) fn draw_pumped(&mut self, at: Pos, units: u8) {
        let held = self.water_depth(at);
        let left = held.saturating_sub(units);
        if held == 0 {
            return;
        }
        if left == 0 {
            self.fluid.depth.remove(&at);
        } else {
            self.fluid.depth.insert(at, left);
        }
        self.wake_around(Liquid::Water, at);
    }

    /// Takes up to `units` of magma off `at` into a casting.
    pub(super) fn draw_magma(&mut self, at: Pos, units: u8) {
        let held = self.magma_depth(at);
        if held == 0 {
            return;
        }
        match held.saturating_sub(units) {
            0 => self.fluid.magma.remove(&at),
            left => self.fluid.magma.insert(at, left),
        };
        self.wake_around(Liquid::Magma, at);
    }

    /// Lets one unit in at each open seep that is due one.
    fn seep(&mut self) {
        if self.fluid.seeps.is_empty() {
            return;
        }
        let light_due = self.tick % LIGHT_SEEP_PERIOD == 2;
        let seeps: Vec<(Pos, bool)> = self.fluid.seeps.iter().map(|(&p, &h)| (p, h)).collect();
        for (p, heavy) in seeps {
            if !self.map.get(p).is_some_and(|t| holds_fluid(t.shape())) {
                self.seep_stop(p);
            } else if (heavy || light_due) && self.water_depth(p) < MAX_DEPTH {
                self.put(Liquid::Water, p, 1);
                self.wake_around(Liquid::Water, p);
            }
        }
    }

    /// Turns each bare rock floor with water lying on it into mud. It
    /// runs at the wake tick, so water has to be standing there then.
    fn silt_floors(&mut self) {
        let silted: Vec<Pos> = self
            .fluid
            .depth
            .keys()
            .copied()
            .filter(|&p| {
                self.map
                    .get(p)
                    .is_some_and(|t| t.shape() == Shape::Floor && material::is_rock(t.material()))
            })
            .collect();
        for &p in &silted {
            let tile = self.map.get(p).expect("listed");
            self.map.set(
                p,
                Tile::new(material::MUD, Shape::Floor)
                    .with_revealed(tile.revealed())
                    .with_designated(tile.designated()),
            );
        }
        if !silted.is_empty() {
            self.farms_version += 1;
        }
    }

    /// Whether the other fluid is on or beside `p`, above or below it, or
    /// a lake is beside magma.
    fn meets(&self, liquid: Liquid, p: Pos) -> bool {
        let other = self.fluid.layer(liquid.other());
        std::iter::once(p).chain(around(p)).any(|q| {
            other.contains_key(&q)
                || (liquid == Liquid::Magma
                    && self.map.get(q).is_some_and(|t| {
                        t.shape() == Shape::Liquid && t.material() == material::WATER
                    }))
        })
    }

    /// Adds `units` of a fluid to a tile, unless it meets the other fluid
    /// there, when the tile turns to obsidian and the units are lost.
    fn put(&mut self, liquid: Liquid, at: Pos, units: u8) {
        if self.meets(liquid, at) {
            self.quench(at);
            return;
        }
        let layer = self.fluid.layer_mut(liquid);
        let held = layer.get(&at).copied().unwrap_or(0);
        layer.insert(at, (held + units).min(MAX_DEPTH));
    }

    /// Water meeting magma: the tile they meet in becomes obsidian wall.
    fn quench(&mut self, at: Pos) {
        let Some(tile) = self.map.get(at) else {
            return;
        };
        if !holds_fluid(tile.shape()) {
            return;
        }
        let landing = SIDES
            .iter()
            .map(|&(dx, dy)| at.offset(dx, dy, 0))
            .find(|&q| self.map.walkable(q))
            .unwrap_or(at.up());
        let obsidian = Tile::new(material::OBSIDIAN, Shape::Wall).with_revealed(tile.revealed());
        self.close_tile(at, obsidian, landing);
        for liquid in [Liquid::Water, Liquid::Magma] {
            self.wake_around(liquid, at);
        }
    }

    fn flow_cell(&mut self, liquid: Liquid, p: Pos) {
        let Some(mut d) = self.fluid.layer(liquid).get(&p).copied() else {
            return;
        };
        let here = self.map.get(p).map(|t| t.shape());
        if !here.is_some_and(holds_fluid) || self.shut_out(liquid, p) {
            self.fluid.layer_mut(liquid).remove(&p);
            self.wake_around(liquid, p);
            return;
        }
        let mut moved = false;
        if matches!(here, Some(Shape::Open | Shape::Stair))
            && let Some(below) = self.map.get(p.down())
        {
            match below.shape() {
                Shape::Wall => {}
                Shape::Liquid if liquid == Liquid::Water => {
                    self.fluid.depth.remove(&p);
                    self.wake_around(liquid, p);
                    return;
                }
                Shape::Liquid => {}
                _ if self.shut_out(liquid, p.down()) => {}
                _ => {
                    let at = p.down();
                    let there = self.fluid.layer(liquid).get(&at).copied().unwrap_or(0);
                    let go = d.min(MAX_DEPTH - there);
                    if go > 0 {
                        d -= go;
                        self.put(liquid, at, go);
                        moved = true;
                    }
                }
            }
        }
        for (dx, dy) in SIDES {
            if d == 0 {
                break;
            }
            let at = p.offset(dx, dy, 0);
            let Some(next) = self.map.get(at) else {
                continue;
            };
            match next.shape() {
                Shape::Wall => {}
                Shape::Liquid if liquid == Liquid::Water && next.material() == material::WATER => {
                    if !self.fluid.intakes.contains(&p) {
                        d -= 1;
                        moved = true;
                    }
                }
                Shape::Liquid => {}
                _ if self.shut_out(liquid, at) => {}
                // A pit's water stops at the lip: a full channel tile does
                // not climb out onto the ground beside it.
                Shape::Floor if liquid == Liquid::Water && here == Some(Shape::Open) => {}
                _ => {
                    let there = self.fluid.layer(liquid).get(&at).copied().unwrap_or(0);
                    if d > there + 1 && there < MAX_DEPTH {
                        d -= 1;
                        self.put(liquid, at, 1);
                        moved = true;
                    }
                }
            }
        }
        if self.map.get(p).is_some_and(|t| holds_fluid(t.shape())) {
            if d == 0 {
                self.fluid.layer_mut(liquid).remove(&p);
            } else {
                self.fluid.layer_mut(liquid).insert(p, d);
            }
        }
        if moved {
            self.wake_around(liquid, p);
            for (dx, dy) in SIDES {
                self.wake_around(liquid, p.offset(dx, dy, 0));
            }
            self.wake_around(liquid, p.down());
            if liquid == Liquid::Magma {
                self.ignite_around(p);
            }
        }
    }

    pub(super) fn water_ok(&self) -> Result<(), Pos> {
        for liquid in [Liquid::Water, Liquid::Magma] {
            for (&p, &d) in self.fluid.layer(liquid) {
                let on = self.map.get(p).map(|t| t.shape());
                let doubled = self.fluid.layer(liquid.other()).contains_key(&p);
                if d == 0 || d > MAX_DEPTH || !on.is_some_and(holds_fluid) || doubled {
                    return Err(p);
                }
            }
        }
        Ok(())
    }
}

/// The tiles beside, above and below `p`.
fn around(p: Pos) -> [Pos; 6] {
    [
        p.offset(1, 0, 0),
        p.offset(-1, 0, 0),
        p.offset(0, 1, 0),
        p.offset(0, -1, 0),
        p.up(),
        p.down(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, hall};

    #[test]
    fn standing_water_silts_bare_rock_floors_once() {
        let mut w = hall();
        let (a, b) = (Pos::new(3, 3, Z), Pos::new(4, 3, Z));
        w.fluid.depth.insert(a, 2);
        let before = w.farms_version;
        w.silt_floors();
        assert_eq!(w.map.get(a).map(|t| t.material()), Some(material::MUD));
        assert_eq!(w.map.get(b).map(|t| t.material()), Some(material::STONE));
        assert_eq!(w.farms_version, before + 1);
        w.silt_floors();
        assert_eq!(w.farms_version, before + 1);
        w.farms_version = 5;
        w.fluid.depth.insert(b, 1);
        w.silt_floors();
        assert_eq!(w.farms_version, 6);
    }

    #[test]
    fn dry_floors_leave_the_farms_alone() {
        let mut w = hall();
        w.farms_version = 7;
        w.silt_floors();
        assert_eq!(w.farms_version, 7);
    }

    fn spill(liquid: Liquid, pit: Shape) -> World {
        let mut w = hall();
        let (at, beside) = (Pos::new(3, 3, Z), Pos::new(4, 3, Z));
        w.map.set(at, Tile::new(material::AIR, pit));
        w.fluid.layer_mut(liquid).insert(at, MAX_DEPTH);
        w.flow_cell(liquid, at);
        assert_eq!(
            w.fluid.layer(liquid).contains_key(&beside),
            pit != Shape::Open || liquid == Liquid::Magma
        );
        w
    }

    #[test]
    fn a_full_pit_does_not_spill_water_onto_the_ground_beside_it() {
        spill(Liquid::Water, Shape::Open);
    }

    #[test]
    fn water_on_the_ground_and_magma_in_a_pit_still_spread() {
        spill(Liquid::Water, Shape::Floor);
        spill(Liquid::Magma, Shape::Open);
    }

    #[test]
    fn a_full_pit_still_spills_into_the_pit_beside_it() {
        let mut w = hall();
        let (at, beside) = (Pos::new(3, 3, Z), Pos::new(4, 3, Z));
        for p in [at, beside] {
            w.map.set(p, Tile::new(material::AIR, Shape::Open));
        }
        w.fluid.depth.insert(at, MAX_DEPTH);
        w.flow_cell(Liquid::Water, at);
        assert!(w.water_depth(beside) > 0);
    }
}
