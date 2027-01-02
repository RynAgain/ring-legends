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
//! A shore never floods, but a space dug where a lake or river can reach it
//! is an intake. Beside the water at its level, or open straight up into it,
//! water pours in, `OPENING_UNITS` a pass; with only the lake bed left as a
//! ceiling it drips. Water at the diagonal has rock in between and stays
//! out. So a channel cut from a river fills and flows on, but its water
//! stops at the lip and never climbs onto the ground beside it. A lake takes
//! in any water that reaches it, except through an intake. Digging into aquifer rock opens a seep: a
//! tile that takes a unit of water now and then, a unit every pass for a
//! heavy aquifer and every `LIGHT_SEEP_PERIOD` ticks for a light one.

use std::collections::{BTreeMap, BTreeSet};

use super::{Mech, World};
use crate::{Aquifer, Area, DigKind, Pos, Shape, Tile, material};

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
/// Ticks between the units that drip through a lake bed; a multiple of
/// `FLOW_PERIOD`.
pub const LEAK_DRIP_PERIOD: u64 = 50;
/// Units a flow pass lets in through an opening onto a lake or river.
pub const OPENING_UNITS: u8 = 2;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// How a lake or river gets into a dug tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leak {
    Dry,
    Drip,
    Opening,
}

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
    /// Dug-out tiles a lake or river leaks or pours into.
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

    pub(super) fn pour_magma(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let Some(tile) = self.map.get(p) else {
                continue;
            };
            if !on {
                self.drain_tile(p);
            } else if holds_fluid(tile.shape()) && !self.shut_out(Liquid::Magma, p) {
                if self.water_depth(p) > 0 {
                    self.quench(p);
                } else {
                    self.fluid.magma.insert(p, MAX_DEPTH);
                    self.wake_around(Liquid::Magma, p);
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
    /// the tile, and magma beside the opening starts to flow. Whether a lake
    /// or river now gets in.
    pub(super) fn dug_open(&mut self, at: Pos, old: Tile) -> bool {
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
        let mut wet = self.open_intake(at);
        // A channel leaves a ramp below it, which water may reach from the side.
        if self.map.get(at).is_some_and(|t| t.shape() == Shape::Open)
            && self
                .map
                .get(at.down())
                .is_some_and(|t| t.shape() == Shape::Ramp)
        {
            wet |= self.open_intake(at.down());
        }
        for q in around(at) {
            if self.fluid.magma.contains_key(&q) {
                self.wake_around(Liquid::Magma, q);
            }
        }
        wet
    }

    fn open_intake(&mut self, at: Pos) -> bool {
        let leaks = self
            .map
            .get(at)
            .is_some_and(|t| self.lake_leak(at, t.shape()) != Leak::Dry);
        let new = leaks && self.fluid.intakes.insert(at);
        if new {
            self.wake_around(Liquid::Water, at);
        }
        new
    }

    /// Whether a lake or river already gets in at a tile next to `at`, other
    /// than `at` and the tile under it.
    pub(super) fn leaks_near(&self, at: Pos) -> bool {
        (-1..=1).any(|dz| {
            (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let q = at.offset(dx, dy, dz);
                    q != at && q != at.down() && self.fluid.intakes.contains(&q)
                })
            })
        })
    }

    fn lake_at(&self, q: Pos) -> bool {
        self.map
            .get(q)
            .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER)
    }

    /// How a lake or river gets into `p` once it has the shape `shape`.
    fn lake_leak(&self, p: Pos, shape: Shape) -> Leak {
        if !holds_fluid(shape) {
            return Leak::Dry;
        }
        if SIDES
            .iter()
            .any(|&(dx, dy)| self.lake_at(p.offset(dx, dy, 0)))
        {
            Leak::Opening
        } else if !self.lake_at(p.up()) {
            Leak::Dry
        } else if shape == Shape::Floor {
            Leak::Drip
        } else {
            Leak::Opening
        }
    }

    /// Whether a `kind` dig at `p` would let water in: from a lake or river,
    /// from aquifer rock, or by breaking into water standing right there.
    pub fn dig_would_wet(&self, p: Pos, kind: DigKind) -> bool {
        let Some(tile) = self.map.get(p) else {
            return false;
        };
        let shape = match kind {
            DigKind::Floor | DigKind::Remove => Shape::Floor,
            DigKind::Stair => Shape::Stair,
            DigKind::Ramp => Shape::Ramp,
            DigKind::Channel => Shape::Open,
            DigKind::Deconstruct if tile.shape() == Shape::Wall => Shape::Floor,
            DigKind::Deconstruct => tile.shape(),
        };
        let below = p.down();
        if tile.aquifer() != Aquifer::None
            || self.lake_leak(p, shape) != Leak::Dry
            || (kind == DigKind::Channel
                && self
                    .map
                    .get(below)
                    .is_some_and(|t| t.shape() == Shape::Wall)
                && self.lake_leak(below, Shape::Ramp) != Leak::Dry)
        {
            return true;
        }
        // Water one unit deep does not flow on.
        let falls = self
            .map
            .get(p.up())
            .is_some_and(|t| matches!(t.shape(), Shape::Open | Shape::Stair));
        tile.shape() == Shape::Wall
            && ((falls && self.water_depth(p.up()) > 1)
                || SIDES
                    .iter()
                    .any(|&(dx, dy)| self.water_depth(p.offset(dx, dy, 0)) > 1))
    }

    /// Whether a lake or river lies above `p`, or beside it at its level or
    /// one up. Flattening keeps clear of all of these.
    pub(super) fn open_water_beside(&self, p: Pos) -> bool {
        self.lake_at(p.up())
            || SIDES.iter().any(|&(dx, dy)| {
                self.lake_at(p.offset(dx, dy, 0)) || self.lake_at(p.offset(dx, dy, 1))
            })
    }

    /// Lets water in at each intake, and forgets one the lake or river no
    /// longer reaches or that can no longer hold any.
    fn take_in(&mut self) {
        if self.fluid.intakes.is_empty() {
            return;
        }
        let drip_due = self.tick % LEAK_DRIP_PERIOD == 2;
        let intakes: Vec<Pos> = self.fluid.intakes.iter().copied().collect();
        for p in intakes {
            let leak = self
                .map
                .get(p)
                .map_or(Leak::Dry, |t| self.lake_leak(p, t.shape()));
            let units = match leak {
                Leak::Dry => {
                    self.fluid.intakes.remove(&p);
                    continue;
                }
                Leak::Drip => u8::from(drip_due),
                Leak::Opening => OPENING_UNITS,
            };
            let units = units.min(MAX_DEPTH - self.water_depth(p));
            if units > 0 && !self.shut_out(Liquid::Water, p) {
                self.put(Liquid::Water, p, units);
                self.wake_around(Liquid::Water, p);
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

    use crate::{Command, DigOrder, Event, Furniture, ItemKind};

    const LOW: i32 = Z - 1;

    fn low(x: i32, y: i32) -> Pos {
        Pos::new(x, y, LOW)
    }

    /// [`hall`] with a lake over `x` 10 to 13 on row 5, in the rock's roof.
    fn under_lake() -> World {
        let mut w = hall();
        for x in 10..=13 {
            w.map
                .set(Pos::new(x, 5, Z), Tile::new(material::WATER, Shape::Liquid));
        }
        w
    }

    fn dig(w: &mut World, p: Pos, shape: Shape) -> bool {
        let old = w.map.get(p).unwrap();
        w.map
            .set(p, Tile::new(material::STONE, shape).with_revealed(true));
        w.reach.rebuild(&w.map);
        w.dug_open(p, old)
    }

    fn wall(w: &mut World, p: Pos) {
        w.map.set(p, Tile::new(material::STONE, Shape::Wall));
        w.reach.rebuild(&w.map);
        w.drain_tile(p);
    }

    fn steps(w: &mut World, n: u64) {
        for _ in 0..n {
            w.step();
        }
    }

    fn units(w: &World, z: i32) -> u32 {
        w.flowing_water()
            .iter()
            .filter(|(p, _)| p.z == z)
            .map(|(_, &d)| u32::from(d))
            .sum()
    }

    #[test]
    fn water_at_the_diagonal_only_leaves_a_dug_tile_dry() {
        let mut w = under_lake();
        assert!(!dig(&mut w, low(14, 5), Shape::Floor));
        assert!(!dig(&mut w, low(10, 6), Shape::Floor));
        steps(&mut w, 300);
        assert_eq!(units(&w, LOW), 0);
        assert!(w.fluid.intakes.is_empty());
    }

    #[test]
    fn a_lake_overhead_drips_slowly_until_a_wall_stops_it() {
        let mut w = under_lake();
        assert!(dig(&mut w, low(10, 5), Shape::Floor));
        steps(&mut w, LEAK_DRIP_PERIOD * 2);
        assert_eq!(units(&w, LOW), 2);
        steps(&mut w, LEAK_DRIP_PERIOD * 10);
        assert_eq!(w.water_depth(low(10, 5)), MAX_DEPTH);
        wall(&mut w, low(10, 5));
        steps(&mut w, LEAK_DRIP_PERIOD * 4);
        assert_eq!(units(&w, LOW), 0);
        assert!(w.fluid.intakes.is_empty());
    }

    #[test]
    fn a_way_into_the_lake_pours_in_over_time() {
        let mut w = hall();
        w.map
            .set(low(10, 5), Tile::new(material::WATER, Shape::Liquid));
        for x in (5..=9).rev() {
            dig(&mut w, low(x, 5), Shape::Floor);
        }
        w.tick = 1;
        w.flow_water();
        assert_eq!(
            units(&w, LOW),
            u32::from(OPENING_UNITS),
            "no full tile in a pass"
        );
        for _ in 0..40 {
            w.tick += FLOW_PERIOD;
            w.flow_water();
        }
        assert!(
            units(&w, LOW) > u32::from(MAX_DEPTH) * 3,
            "{}",
            units(&w, LOW)
        );

        // A stair dug up into the lake bed is a hole.
        let mut w = under_lake();
        dig(&mut w, low(10, 5), Shape::Stair);
        steps(&mut w, FLOW_PERIOD * 5);
        assert_eq!(w.water_depth(low(10, 5)), MAX_DEPTH);
    }

    /// A dripping room under the lake with a screw pump at its dry end and
    /// a stair down from the hall for whoever turns it.
    fn pump_room() -> World {
        let mut w = under_lake();
        for x in 10..=16 {
            dig(&mut w, low(x, 5), Shape::Floor);
        }
        w.map
            .set(low(16, 5), Tile::new(material::STONE, Shape::Stair));
        w.map
            .set(Pos::new(16, 5, Z), Tile::new(material::STONE, Shape::Stair));
        w.reach.rebuild(&w.map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(18, 5, Z),
        });
        w.apply_pending();
        w
    }

    fn screw_pump(w: &mut World) {
        w.submit(Command::PlaceFurniture {
            area: Area::single(low(14, 5)),
            furniture: Furniture::ScrewPump,
        });
        w.apply_pending();
    }

    #[test]
    fn a_screw_pump_keeps_a_dripping_room_dry_enough() {
        let mut wet = pump_room();
        let mut pumped = pump_room();
        screw_pump(&mut pumped);
        steps(&mut wet, 600);
        steps(&mut pumped, 600);
        assert!(units(&wet, LOW) > 30, "{}", units(&wet, LOW));
        assert!(pumped.pump_info(low(14, 5)).is_some(), "placed");
        assert!(units(&pumped, LOW) < 10, "{}", units(&pumped, LOW));
    }

    #[test]
    fn a_room_flooded_the_old_way_loads_and_dries_when_walled_and_pumped() {
        let mut w = pump_room();
        // Every tile full, and the diagonal one an intake, as before.
        for x in 10..=16 {
            w.fluid.depth.insert(low(x, 5), MAX_DEPTH);
        }
        w.fluid.intakes.insert(low(14, 5));
        let mut w = World::load_bytes(&w.save_bytes()).unwrap();
        steps(&mut w, FLOW_PERIOD);
        assert_eq!(w.fluid.intakes, (10..=13).map(|x| low(x, 5)).collect());
        for x in 10..=13 {
            wall(&mut w, low(x, 5));
        }
        screw_pump(&mut w);
        assert!(w.pump_info(low(14, 5)).is_some(), "placed");
        assert!(units(&w, LOW) >= 20);
        steps(&mut w, 600);
        assert!(units(&w, LOW) <= 3, "{}", units(&w, LOW));
        assert!(w.fluid.intakes.is_empty());
    }

    #[test]
    fn the_dig_rule_names_only_tiles_water_would_reach() {
        let mut w = under_lake();
        let wet = |w: &World, p: Pos, k: DigKind| w.dig_would_wet(p, k);
        assert!(wet(&w, low(10, 5), DigKind::Floor), "lake overhead");
        assert!(!wet(&w, low(14, 5), DigKind::Floor), "diagonal");
        assert!(!wet(&w, low(10, 6), DigKind::Floor), "diagonal");
        for (x, y) in [(9, 5), (10, 4)] {
            w.map
                .set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Wall));
            assert!(wet(&w, Pos::new(x, y, Z), DigKind::Floor), "lake beside");
        }
        // A channel over the shore opens the lake to itself.
        assert!(wet(&w, Pos::new(14, 5, Z), DigKind::Channel));
        assert!(!wet(&w, Pos::new(20, 5, Z), DigKind::Channel));
        // Standing water: a breach is wet, rock between is not.
        w.fluid.depth.insert(low(20, 5), 5);
        w.map
            .set(low(20, 5), Tile::new(material::STONE, Shape::Floor));
        assert!(wet(&w, low(21, 5), DigKind::Floor));
        assert!(!wet(&w, low(22, 5), DigKind::Floor));
        w.fluid.depth.insert(low(20, 5), 1);
        assert!(!wet(&w, low(21, 5), DigKind::Floor), "a puddle stays put");
    }

    #[test]
    fn a_channel_dug_to_the_side_of_a_lake_wets_the_ramp_under_it_too() {
        let mut w = hall();
        w.map.set(
            Pos::new(10, 5, LOW),
            Tile::new(material::WATER, Shape::Liquid),
        );
        assert!(w.dig_would_wet(Pos::new(9, 5, Z), DigKind::Channel));
        w.map
            .set(low(9, 5), Tile::new(material::STONE, Shape::Ramp));
        assert!(dig(&mut w, Pos::new(9, 5, Z), Shape::Open));
        assert!(w.fluid.intakes.contains(&low(9, 5)));
    }

    #[test]
    fn digging_stops_at_the_first_wet_tile_and_goes_on_when_ordered_again() {
        let mut w = under_lake();
        for z in [LOW, Z] {
            w.map
                .set(Pos::new(8, 5, z), Tile::new(material::STONE, Shape::Stair));
        }
        w.reach.rebuild(&w.map);
        let at = Pos::new(8, 5, Z);
        w.submit(Command::SpawnCitizen { at });
        w.submit(Command::AddItem {
            at,
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        w.apply_pending();
        let order = Command::Designate {
            area: Area::new(low(9, 5), low(13, 5)),
            order: DigOrder::new(DigKind::Floor),
        };
        w.submit(order.clone());
        let struck = |w: &mut World, n: u64| {
            let mut out = Vec::new();
            for _ in 0..n {
                w.step();
                out.extend(w.events().iter().filter_map(|e| match *e {
                    Event::DigStruckWater { at } => Some(at),
                    _ => None,
                }));
            }
            out
        };
        assert_eq!(struck(&mut w, 600), [low(10, 5)]);
        let plans: Vec<(Pos, bool)> = w
            .jobs()
            .iter()
            .map(|(_, j)| (j.target, j.blueprint))
            .collect();
        assert_eq!(plans.len(), 3, "{plans:?}");
        assert!(plans.iter().all(|&(_, plan)| plan));
        w.submit(order);
        assert_eq!(struck(&mut w, 900), []);
        assert_eq!(w.jobs().len(), 0);
        assert_eq!(w.fluid.intakes.len(), 4);
    }

    #[test]
    fn a_monster_is_pushed_out_of_new_obsidian() {
        let mut w = hall();
        let p = Pos::new(10, 5, Z);
        w.place_megabeast(crate::BeastKind::Roc, p);
        w.quench(p);
        assert!(!w.map.walkable(p), "obsidian");
        let at = w.monsters.list[0].pos;
        assert!(at != p && w.map.walkable(at), "left at {at:?}");
    }
}
