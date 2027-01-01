//! The fort plan (`fortplan`) put on a world: where it fits, then each
//! phase ordered wave by wave, with the steps a stamp cannot say (slopes
//! removed first, trees on the cells marked, the pump house in order).
//! The player's buttons and the soak driver both send `PlaceFortPhase`;
//! this runs what follows, a few checks a tick.

use std::collections::BTreeMap;

use super::{Fnv, World};
use crate::fortplan::{self, Order, Phase, Step};
use crate::{
    Area, Command, DigKind, DigOrder, Furniture, ItemKind, Pos, Priority, Shape, material,
};

const MONTH_TICKS: u64 = 1_666;
/// A phase that has not moved for this long is given up on and reported.
pub const TIMEOUT: u64 = 3 * MONTH_TICKS;
/// Half-months a phase waits for its trees to be felled before it goes on.
pub const TREE_HOLDS: u32 = 16;
/// How far from the embark centre, in tiles each way, the fort may be
/// moved to find flat ground.
const SEARCH: i32 = 14;
const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Where the fort goes on this ground, worked out once and kept.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FortFit {
    /// Plan frame (0, 0, 0): the corner tile, at the surface level.
    pub origin: Pos,
    /// Open water is in reach of the well court, so it is built.
    pub wet: bool,
    /// The pump and cistern tiles of the pump house, when the court is not.
    pub shore: Option<(Pos, Pos)>,
    /// The pump house orders, relative to the origin.
    pub orders: Vec<Order>,
}

impl FortFit {
    /// The plan's phases, without the well court when it has no water.
    pub fn phases(&self) -> Vec<Phase> {
        let mut phases = fortplan::plan();
        if !self.wet {
            for phase in &mut phases {
                phase.parts.retain(|p| !p.wet);
            }
        }
        phases
    }

    fn abs(&self, o: &Order) -> Pos {
        self.origin.offset(o.at.0, o.at.1, o.at.2)
    }
}

/// A phase asked for and held back while slopes are removed or trees fall.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Hold {
    pub phase: u8,
}

/// A phase being ordered, wave by wave.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Active {
    phase: u8,
    wave: u8,
    waves: u8,
}

/// A phase that was finished, or given up on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Finished {
    pub phase: u8,
    pub tick: u64,
    /// Work was still open: it was moved on by the timeout.
    pub stuck: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Pump {
    wave: u8,
    started: bool,
    moved: u64,
}

/// What the fort plan has done on this world.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FortRun {
    fit: Option<FortFit>,
    /// Phases ordered, in plan order: the next to ask for is this one.
    placed: u8,
    hold: Option<Hold>,
    active: Vec<Active>,
    done: Vec<Finished>,
    pump: Pump,
    /// Slopes in the footprint when it was asked for, and the tick (since
    /// then) the last was gone.
    ramps: usize,
    ramps_since: Option<u64>,
    ramps_gone: Option<u64>,
    seen: [usize; 5],
    moved: u64,
    /// Tree fellings ordered in all (the cap is for the whole plan, as the
    /// soak driver's was) and when the next may be.
    holds: u32,
    retry_at: u64,
    notes: Vec<String>,
    first_blocker: Option<String>,
    /// Set while a command is being applied: orders then take effect at
    /// once, as the soak driver's did; otherwise they queue for the next
    /// step's start.
    #[serde(skip)]
    now: bool,
}

impl FortRun {
    pub fn fit(&self) -> Option<&FortFit> {
        self.fit.as_ref()
    }

    /// Phases ordered so far.
    pub fn placed(&self) -> usize {
        usize::from(self.placed)
    }

    /// Whether a plan is on this world, so the auto fort leaves rooms to it.
    pub fn is_placed(&self) -> bool {
        self.placed > 0 || self.hold.is_some()
    }

    pub fn hold(&self) -> Option<&Hold> {
        self.hold.as_ref()
    }

    /// The phase being worked and the wave last ordered, else the held one.
    pub fn current(&self) -> Option<(usize, u8)> {
        let a = self.active.first();
        a.map(|a| (usize::from(a.phase), a.wave))
            .or(self.hold.as_ref().map(|h| (usize::from(h.phase), 0)))
    }

    pub fn finished(&self) -> &[Finished] {
        &self.done
    }

    /// Slopes found in the footprint, and the ticks after the request that
    /// they were all gone (none while some are left).
    pub fn ramps(&self) -> (usize, Option<u64>) {
        (self.ramps, self.ramps_gone)
    }

    /// Times phases waited for trees on their cells to fall.
    pub fn tree_holds(&self) -> u32 {
        self.holds
    }

    /// What was given up on: slopes, a phase with work left, the pump house.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The first cell a stamp of the plan refused when it was ordered: the
    /// tick, the phase and part, why and where in the frame.
    pub fn first_blocker(&self) -> Option<&str> {
        self.first_blocker.as_deref()
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        let Some(fit) = &self.fit else {
            return;
        };
        h.pos(fit.origin);
        h.write(u64::from(self.placed));
        h.write(self.done.len() as u64);
        h.write(u64::from(self.pump.wave));
        h.write(self.moved);
    }
}

fn is_water(t: crate::Tile) -> bool {
    (t.material() == material::WATER && t.shape() == Shape::Liquid)
        || (t.material() == material::ICE && t.shape() == Shape::Floor)
}

impl World {
    pub fn fort_run(&self) -> &FortRun {
        &self.fort
    }

    /// Whether `World::step` leaves the Layout pass idle: a fort plan has
    /// been asked for.
    pub(super) fn fort_has_plan(&self) -> bool {
        self.fort.is_placed()
    }

    /// Where the plan fits the ground: the fit kept once a phase is placed,
    /// else the search below, which is the slow part.
    pub fn fort_fit(&self) -> Option<FortFit> {
        if let Some(fit) = &self.fort.fit {
            return Some(fit.clone());
        }
        let origin = self.fort_origin()?;
        let wet = self.fort_well_fits(origin);
        let (mut shore, mut orders) = (None, Vec::new());
        if !wet && let Some((p, c, o)) = self.shore_spot(origin) {
            shore = Some((p, c));
            orders = o;
        }
        Some(FortFit {
            origin,
            wet,
            shore,
            orders,
        })
    }

    /// The frame's centre under the embark centre, moved to where the
    /// phases' stamps are refused least, then nearest the centre.
    fn fort_origin(&self) -> Option<Pos> {
        let map = self.map();
        let (sx, sy, _) = map.size();
        let (cx, cy) = (sx / 2 - fortplan::CENTRE.0, sy / 2 - fortplan::CENTRE.1);
        let phases = fortplan::plan();
        let mut best: Option<(usize, i32, Pos)> = None;
        for dy in -SEARCH..=SEARCH {
            for dx in -SEARCH..=SEARCH {
                let (ox, oy) = (cx + dx, cy + dy);
                let core = fortplan::CORE_A;
                let Some(top) = map.top(ox + core.0, oy + core.1) else {
                    continue;
                };
                let at = Pos::new(ox, oy, top.z);
                let refused: usize = phases
                    .iter()
                    .flat_map(|ph| ph.parts.iter())
                    .map(|part| {
                        // Anything on a tree still counts against a spot.
                        let plan = self.plan_stamp_gapped(&part.stamp, part.anchor(at));
                        let on_trees = plan
                            .steps()
                            .iter()
                            .filter(|(p, c)| {
                                (c.wall || c.door || c.furniture.is_some())
                                    && self.trees.contains_key(p)
                            })
                            .count();
                        plan.refused().len() + on_trees
                    })
                    .sum();
                let key = (refused, dx.abs() + dy.abs());
                if best.is_none_or(|(r, d, _)| key < (r, d)) {
                    best = Some((key.0, key.1, at));
                }
            }
        }
        best.map(|(_, _, at)| at)
    }

    /// The well court's well tile with the origin at `at`.
    fn fort_well_tile(at: Pos) -> Option<Pos> {
        fortplan::plan()
            .iter()
            .flat_map(|ph| ph.parts.iter())
            .flat_map(|part| part.cells().map(|(p, c)| (p, c.furniture)))
            .find(|(_, f)| *f == Some(Furniture::Well))
            .map(|((x, y, z), _)| at.offset(x, y, z))
    }

    /// Whether open water is within the well's reach and depth.
    pub fn fort_well_fits(&self, at: Pos) -> bool {
        let Some(well) = Self::fort_well_tile(at) else {
            return false;
        };
        let (r, d) = (crate::WELL_REACH, crate::WELL_DEPTH);
        (-r..=r).any(|dy| {
            (-r..=r).any(|dx| {
                (0..=d).any(|dz| {
                    self.map()
                        .get(well.offset(dx, dy, -dz))
                        .is_some_and(is_water)
                })
            })
        })
    }

    /// The nearest shore spot that takes the pump house (see
    /// `fortplan::pump_house`): bare ground with open water on a side of
    /// the pump tile, and bare ground for the wall block and the ramp, all
    /// with open air above. Nothing is dug. Outside the walled yard.
    /// Returns the pump tile, the cistern tile and the orders relative to
    /// the origin.
    fn shore_spot(&self, at: Pos) -> Option<(Pos, Pos, Vec<Order>)> {
        let map = self.map();
        let (sx, sy, sz) = map.size();
        let core = at.offset(fortplan::CORE_A.0, fortplan::CORE_A.1, 0);
        let wet = |p: Pos| {
            map.get(p)
                .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER)
        };
        let ground = |p: Pos| {
            map.get(p)
                .is_some_and(|t| t.shape() == Shape::Floor && t.material() != material::ICE)
                && map.get(p.up()).is_some_and(|t| t.shape() == Shape::Open)
                && map
                    .get(p.up().up())
                    .is_some_and(|t| t.shape() == Shape::Open)
                && !wet(p)
        };
        let (lo, hi) = fortplan::YARD;
        let mut found = Vec::new();
        for z in 0..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let p = Pos::new(x, y, z);
                    let inside = (at.x + lo - 2..=at.x + hi + 2).contains(&x)
                        && (at.y + lo - 2..=at.y + hi + 2).contains(&y);
                    if inside || !ground(p) {
                        continue;
                    }
                    if !DIRS
                        .iter()
                        .any(|&(dx, dy)| wet(p.offset(dx, dy, 0)) || wet(p.offset(dx, dy, -1)))
                    {
                        continue;
                    }
                    for wd in DIRS {
                        let w = p.offset(wd.0, wd.1, 0);
                        if !ground(w) {
                            continue;
                        }
                        for rd in DIRS {
                            let r = w.offset(rd.0, rd.1, 0);
                            if r != p && ground(r) {
                                let d = (p.x - core.x).abs().max((p.y - core.y).abs());
                                found.push((d, p, wd, rd));
                            }
                        }
                    }
                }
            }
        }
        found.sort_by_key(|&(d, p, wd, rd)| (d, p.x, p.y, p.z, wd, rd));
        let &(_, p, wd, rd) = found.first()?;
        let rel = |q: Pos| (q.x - at.x, q.y - at.y, q.z - at.z);
        let orders = fortplan::pump_house(rel(p), wd, rd);
        let cistern = p.offset(wd.0, wd.1, 1);
        Some((p, cistern, orders))
    }

    /// What the plan needs that the embark kit does not give: a metal bar
    /// for the screw pump and a stool for the floor over the wall, when the
    /// pump house is used and not yet built.
    pub fn fort_needs(&self, fit: &FortFit) -> Vec<String> {
        let mut out = Vec::new();
        let built = |step: Step| {
            fit.orders.iter().filter(|o| o.step == step).all(|o| {
                let p = fit.abs(o);
                match step {
                    Step::ScrewPump => self.furniture().get(&p) == Some(&Furniture::ScrewPump),
                    _ => self.map().get(p).is_some_and(|t| t.shape() == Shape::Floor),
                }
            })
        };
        if fit.shore.is_some() && !built(Step::ScrewPump) && self.stock(material::METAL) == 0 {
            out.push("1 metal bar for the screw pump (the embark kit has none)".to_string());
        }
        let stools = self
            .items()
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Stool)
            .count();
        if fit.shore.is_some() && !built(Step::Floor) && stools == 0 {
            out.push("a stool for the floor over the pump house wall".to_string());
        }
        out
    }

    /// Why phase `phase` cannot be placed now, or `None` when it can.
    pub fn fort_phase_blocked(&self, phase: usize) -> Option<String> {
        let names = fortplan::names();
        if phase >= names.len() {
            return Some("There is no such phase".to_string());
        }
        let placed = self.fort.placed();
        if self.fort.hold.is_some() {
            return Some("A phase is waiting for the ground to be cleared".to_string());
        }
        if phase < placed {
            return Some("Already placed".to_string());
        }
        if phase > placed {
            return Some(format!("Place {} first", names[placed]));
        }
        None
    }

    /// What stands on the cells the phase's first wave orders: trees, which
    /// placing marks, and the reasons the stamps refuse cells, each with a
    /// count and the first frame position.
    pub fn fort_in_the_way(&self, fit: &FortFit, phase: usize) -> Vec<String> {
        let phases = fit.phases();
        let Some(ph) = phases.get(phase) else {
            return Vec::new();
        };
        let at = fit.origin;
        let mut out = Vec::new();
        let trees = self.fort_trees(ph, at, false).len();
        if trees > 0 {
            out.push(format!("{trees} trees on its cells, marked to fell"));
        }
        let mut by: BTreeMap<&'static str, (usize, Pos)> = BTreeMap::new();
        for part in ph.parts.iter().filter(|p| p.wave == 0) {
            for &(p, reason) in self
                .plan_stamp_gapped(&part.stamp, part.anchor(at))
                .refused()
            {
                by.entry(reason).or_insert((0, p)).0 += 1;
            }
        }
        for (reason, (n, p)) in by {
            out.push(format!(
                "{reason} ({n} cells, first at {},{},{})",
                p.x - at.x,
                p.y - at.y,
                p.z - at.z
            ));
        }
        out
    }

    /// Where the plan stands, in a line, once a phase is asked for.
    pub fn fort_status(&self) -> Option<String> {
        let fit = self.fort.fit.as_ref()?;
        let phases = fit.phases();
        let name = |i: usize| phases.get(i).map_or("", |p| p.name);
        if let Some(h) = &self.fort.hold {
            let (slopes, trees) = (
                self.fort_slopes(fit.origin),
                phases
                    .get(usize::from(h.phase))
                    .map_or(0, |p| self.fort_trees(p, fit.origin, false).len()),
            );
            return Some(if self.fort.ramps_gone.is_none() {
                format!(
                    "{}: waiting for {slopes} slope tiles to be cleared",
                    name(usize::from(h.phase))
                )
            } else {
                format!(
                    "{}: waiting for {trees} trees to fall",
                    name(usize::from(h.phase))
                )
            });
        }
        let a = self.fort.active.first()?;
        Some(format!(
            "{}: wave {} of {}, {} jobs and {} sites open",
            name(usize::from(a.phase)),
            a.wave + 1,
            a.waves,
            self.jobs().len(),
            self.sites().len()
        ))
    }

    /// Cells of the phase a tree stands on: the first wave's, or every
    /// wave's with `all`.
    fn fort_trees(&self, phase: &Phase, at: Pos, all: bool) -> Vec<Pos> {
        phase
            .parts
            .iter()
            .filter(|p| all || p.wave == 0)
            .flat_map(|p| p.cells().map(|(c, _)| at.offset(c.0, c.1, c.2)))
            .filter(|&p| self.tree_base_at(p).is_some())
            .collect()
    }

    /// Marks the trees on the phase's cells and no others, so the few axes
    /// go to the cells the plan needs.
    fn fort_mark_trees(&mut self, phase: &Phase, at: Pos, all: bool) {
        for p in self.fort_trees(phase, at, all) {
            self.fort_do(Command::MarkTrees {
                area: Area::new(p, p),
                on: true,
            });
        }
    }

    /// Slope tiles on the footprint's top level, which no dig order takes
    /// (only `Remove` does).
    fn fort_slopes(&self, at: Pos) -> usize {
        let mut n = 0;
        for y in 0..fortplan::SIZE {
            for x in 0..fortplan::SIZE {
                let t = self.map().get(at.offset(x, y, 0));
                n += usize::from(t.is_some_and(|t| t.shape() == Shape::Ramp));
            }
        }
        n
    }

    /// What is still waiting to be worked: dig jobs, build sites, planned
    /// sites, roofs and stockpiles.
    fn fort_open_work(&self) -> [usize; 5] {
        [
            self.jobs().len(),
            self.sites().len(),
            self.planned_sites().len(),
            self.planned_roofs().len(),
            self.planned_stockpile().len(),
        ]
    }

    /// Whether this placement is one of the auto fort's own parts.
    pub(super) fn is_fort_part(&self, stamp: &crate::Stamp, at: Pos) -> bool {
        self.fort.fit.as_ref().is_some_and(|fit| {
            fit.phases()
                .iter()
                .flat_map(|ph| ph.parts.iter())
                .any(|part| part.anchor(fit.origin) == at && part.stamp == *stamp)
        })
    }

    /// `PlaceFortPhase`: asks for the next phase. The first ever clears the
    /// slopes off the footprint; later ones wait for trees on their cells.
    pub(super) fn place_fort_phase(&mut self, phase: u8) {
        self.fort.now = true;
        self.place_fort_now(phase);
        self.fort.now = false;
    }

    fn place_fort_now(&mut self, phase: u8) {
        if self.fort_phase_blocked(usize::from(phase)).is_some() {
            return;
        }
        if self.fort.fit.is_none() {
            let Some(fit) = self.fort_fit() else {
                return;
            };
            self.fort.fit = Some(fit);
        }
        let at = self.fort.fit.as_ref().expect("just set").origin;
        if self.fort.ramps_since.is_none() {
            self.fort.ramps = self.fort_slopes(at);
            self.fort.ramps_since = Some(self.tick);
            self.fort_do(Command::Designate {
                area: Area::new(at, at.offset(fortplan::SIZE - 1, fortplan::SIZE - 1, 0)),
                order: DigOrder::new(DigKind::Remove).priority(Priority::HIGHEST),
            });
        }
        self.fort.hold = Some(Hold { phase });
        self.settle_fort_hold();
    }

    /// Gives one order: now inside a command, else queued, so the plan's
    /// orders land at the start of the next step like a client's.
    fn fort_do(&mut self, command: Command) {
        if self.fort.now {
            self.apply(command);
        } else {
            self.submit(command);
        }
    }

    /// The try number of the tree felling a step starting now would make
    /// for `phase` (the held one, or one about to be asked for), or `None`
    /// when it would not: the slopes still stand, no trees are in the way,
    /// or it waits for its next try. A client uses it to ready axes on the
    /// same tick the trees are marked.
    pub fn fort_fell_due(&self, phase: usize) -> Option<u32> {
        let fit = self.fort.fit.as_ref()?;
        if self
            .fort
            .hold
            .as_ref()
            .is_some_and(|h| usize::from(h.phase) != phase)
        {
            return None;
        }
        let due = self.fort.ramps_gone.is_some()
            && phase > 0
            && self.fort.holds < TREE_HOLDS
            && self.tick >= self.fort.retry_at
            && !self
                .fort_trees(fit.phases().get(phase)?, fit.origin, false)
                .is_empty();
        due.then_some(self.fort.holds + 1)
    }

    /// `ResetFortPlan`: forgets the plan, so the Layout pass has the ground
    /// again. Orders already given stay as they are.
    pub(super) fn reset_fort_plan(&mut self) {
        self.fort = FortRun::default();
    }

    /// Whether the held phase can go down now, and does it.
    fn settle_fort_hold(&mut self) {
        let Some(hold) = self.fort.hold.clone() else {
            return;
        };
        let Some(fit) = self.fort.fit.clone() else {
            return;
        };
        let at = fit.origin;
        let since = self.fort.ramps_since.unwrap_or(self.tick);
        if self.fort.ramps_gone.is_none() {
            let left = self.fort_slopes(at);
            let waited = self.tick - since;
            if left == 0 || waited >= TIMEOUT {
                self.fort.ramps_gone = Some(waited);
                if left > 0 {
                    self.fort.notes.push(format!("ramps: {left} left"));
                }
            }
        }
        if self.fort.ramps_gone.is_none() {
            return;
        }
        let phases = fit.phases();
        let Some(phase) = phases.get(usize::from(hold.phase)) else {
            self.fort.hold = None;
            return;
        };
        if hold.phase > 0
            && self.fort.holds < TREE_HOLDS
            && !self.fort_trees(phase, at, false).is_empty()
        {
            if self.tick >= self.fort.retry_at {
                self.fort_mark_trees(phase, at, false);
                self.fort.holds += 1;
                self.fort.retry_at = self.tick + MONTH_TICKS / 2;
            }
            return;
        }
        self.place_fort_wave(phase, 0, at, true);
        self.fort.hold = None;
        self.fort.placed = hold.phase + 1;
        self.fort.active.push(Active {
            phase: hold.phase,
            wave: 0,
            waves: phase.waves(),
        });
    }

    /// Orders the parts of one wave, and with the first wave the trees on
    /// every wave's cells and the mechanisms.
    fn place_fort_wave(&mut self, phase: &Phase, wave: u8, at: Pos, first: bool) {
        for part in phase.parts.iter().filter(|p| p.wave == wave) {
            let anchor = part.anchor(at);
            if self.fort.first_blocker.is_none()
                && let Some(&(p, reason)) = self
                    .plan_stamp_gapped(&part.stamp, anchor)
                    .refused()
                    .first()
            {
                self.fort.first_blocker = Some(format!(
                    "tick {} (month {}): {} {}: {reason} at {},{},{}",
                    self.tick,
                    self.tick / MONTH_TICKS,
                    phase.name,
                    part.name,
                    p.x - at.x,
                    p.y - at.y,
                    p.z - at.z
                ));
            }
            self.fort_do(Command::PlaceStamp {
                stamp: part.stamp.clone(),
                at: anchor,
                priority: Priority::DEFAULT,
                blueprint: false,
                owner: None,
                material: None,
            });
        }
        if first {
            self.fort_mark_trees(phase, at, true);
            for e in phase.extras.iter().filter(|e| !e.after_dig()) {
                self.fort_do(e.command(at));
            }
        }
    }

    /// The order command of one pump house step at a tile.
    fn pump_command(o: &Order, p: Pos) -> Command {
        let area = Area::single(p);
        match o.step {
            Step::Wall => Command::PlanWall {
                area,
                material: None,
            },
            Step::Ramp => Command::PlanRamp { area },
            Step::Floor => Command::PlanFloor {
                area,
                material: None,
            },
            Step::Cistern => Command::PlanFurniture {
                area,
                furniture: Furniture::Cistern,
            },
            Step::ScrewPump => Command::PlanFurniture {
                area,
                furniture: Furniture::ScrewPump,
            },
        }
    }

    /// One tick of the plan: the held phase, the waves of the phases being
    /// ordered, the pump house, and the upkeep orders.
    pub(super) fn run_fort_plan(&mut self) {
        let Some(fit) = self.fort.fit.clone() else {
            return;
        };
        let tick = self.tick;
        let now = self.fort_open_work();
        if now != self.fort.seen {
            self.fort.seen = now;
            self.fort.moved = tick;
        }
        if self.fort.hold.is_none() && self.fort.active.is_empty() {
            return;
        }
        let empty = now.iter().all(|&n| n == 0);
        let active = !self.fort.active.is_empty();
        let timed_out = active && !empty && tick - self.fort.moved >= TIMEOUT;
        let quiet = active && (empty || timed_out);
        self.settle_fort_hold();
        if quiet && !self.fort.active.is_empty() {
            self.advance_fort_waves(&fit, now, timed_out, empty);
        }
        let at = fit.origin;
        if !self.fort.active.is_empty() && tick.is_multiple_of(MONTH_TICKS / 4) {
            self.fort_do(Command::MarkTrees {
                area: Area::new(
                    at.offset(-1, -1, -1),
                    at.offset(fortplan::SIZE, fortplan::SIZE, 12),
                ),
                on: true,
            });
            self.fort_do(Command::MakeSiteItems {
                area: Area::new(
                    at.offset(0, 0, fortplan::BAND_BOTTOM),
                    at.offset(fortplan::SIZE - 1, fortplan::SIZE - 1, 3),
                ),
            });
            if !fit.orders.is_empty() {
                self.pump_site_items(&fit);
            }
        }
        if !fit.orders.is_empty() && !self.fort.active.is_empty() {
            self.run_pump_house(&fit);
        }
    }

    fn advance_fort_waves(&mut self, fit: &FortFit, now: [usize; 5], timed_out: bool, empty: bool) {
        let phases = fit.phases();
        let at = fit.origin;
        let tick = self.tick;
        for mut a in std::mem::take(&mut self.fort.active) {
            let Some(phase) = phases.get(usize::from(a.phase)) else {
                continue;
            };
            a.wave += 1;
            if a.wave >= a.waves {
                for e in phase.extras.iter().filter(|e| e.after_dig()) {
                    self.fort_do(e.command(at));
                }
                if timed_out {
                    self.fort.notes.push(format!(
                        "{}: {} jobs, {} sites, {} planned sites, {} roofs, {} stockpiles",
                        phase.name, now[0], now[1], now[2], now[3], now[4]
                    ));
                }
                self.fort.done.push(Finished {
                    phase: a.phase,
                    tick,
                    stuck: !empty,
                });
            } else {
                self.place_fort_wave(phase, a.wave, at, false);
                self.fort.active.push(a);
            }
        }
        self.fort.moved = tick;
    }

    fn pump_site_items(&mut self, fit: &FortFit) {
        let lo = fit
            .orders
            .iter()
            .map(|o| fit.abs(o))
            .reduce(|a, p| Pos::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)));
        let hi = fit
            .orders
            .iter()
            .map(|o| fit.abs(o))
            .reduce(|a, p| Pos::new(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z)));
        if let (Some(lo), Some(hi)) = (lo, hi) {
            self.fort_do(Command::MakeSiteItems {
                area: Area::new(lo, hi),
            });
        }
    }

    /// Orders the pump house wave by wave, each when the one before is
    /// built: the cistern goes up before the pump, so nothing pours loose.
    fn run_pump_house(&mut self, fit: &FortFit) {
        let tick = self.tick;
        let last = fit.orders.iter().map(|o| o.wave).max().unwrap_or(0);
        let wave = self.fort.pump.wave;
        let built = fit.orders.iter().filter(|o| o.wave == wave).all(|o| {
            let p = fit.abs(o);
            let t = self.map().get(p);
            match o.step {
                Step::Wall => t.is_some_and(|t| t.shape() == Shape::Wall),
                Step::Ramp => t.is_some_and(|t| t.shape() == Shape::Ramp),
                Step::Floor => t.is_some_and(|t| t.shape() == Shape::Floor),
                Step::Cistern => self.furniture().get(&p) == Some(&Furniture::Cistern),
                Step::ScrewPump => self.furniture().get(&p) == Some(&Furniture::ScrewPump),
            }
        });
        if !self.fort.pump.started || (built && wave < last) {
            if self.fort.pump.started {
                self.fort.pump.wave += 1;
            }
            self.fort.pump.started = true;
            self.fort.pump.moved = tick;
            let next = self.fort.pump.wave;
            for o in fit.orders.iter().filter(|o| o.wave == next) {
                self.fort_do(Self::pump_command(o, fit.abs(o)));
            }
        } else if !built
            && tick - self.fort.pump.moved >= 6 * TIMEOUT
            && self.fort.notes.iter().all(|t| !t.starts_with("pump house"))
        {
            self.fort
                .notes
                .push(format!("pump house: wave {wave} not built"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Map, Rng};

    #[test]
    fn a_spot_with_a_tree_under_a_wall_loses_to_one_without() {
        let mut w = World::new(Map::layered(5, 5, 1, 10, &mut Rng::new(3)));
        let refused = |w: &World, at: Pos| -> (usize, Option<Pos>) {
            let (mut refused, mut wall) = (0, None);
            for part in fortplan::plan().iter().flat_map(|ph| ph.parts.iter()) {
                let plan = w.plan_stamp(&part.stamp, part.anchor(at));
                refused += plan.refused().len() + plan.fells().len();
                let open = |&(_, c): &&(Pos, crate::Cell)| c.wall && c.dig.is_none();
                wall = wall.or(plan.steps().iter().find(open).map(|&(p, _)| p));
            }
            (refused, wall)
        };
        let bare = w.fort_origin().expect("a spot");
        let (before, wall) = refused(&w, bare);
        let wall = wall.expect("the plan walls open ground");
        w.plant_tree(wall, true);
        assert!(w.trees.contains_key(&wall));
        assert_eq!(refused(&w, bare).0, before + 1);
        let moved = w.fort_origin().expect("a spot");
        assert_ne!(moved, bare);
        assert_eq!(
            refused(&w, moved).0,
            before,
            "an equal spot without the tree"
        );
    }

    const HERE: Pos = Pos { x: 4, y: 4, z: 10 };

    /// Flat bare ground with the plan already fitted at `HERE`.
    fn planned() -> World {
        let mut w = World::new(Map::layered(3, 3, 1, HERE.z, &mut Rng::new(3)));
        w.fort.fit = Some(fit_at(HERE));
        w
    }

    fn fit_at(origin: Pos) -> FortFit {
        FortFit {
            origin,
            wet: false,
            shore: None,
            orders: Vec::new(),
        }
    }

    fn tile(material: crate::MaterialId, shape: Shape) -> crate::Tile {
        crate::Tile::new(material, shape)
    }

    fn mark(p: Pos) -> Command {
        Command::MarkTrees {
            area: Area::single(p),
            on: true,
        }
    }

    /// Frame cells of the waves of a phase that `pick` takes.
    fn cells_of(phase: usize, pick: impl Fn(u8) -> bool) -> Vec<(i32, i32, i32)> {
        fortplan::plan()[phase]
            .parts
            .iter()
            .filter(|p| pick(p.wave))
            .flat_map(|p| p.cells().map(|(c, _)| c))
            .collect()
    }

    /// A surface cell of the first wave of a phase.
    fn first_wave_cell(phase: usize) -> Pos {
        let c = cells_of(phase, |w| w == 0)
            .into_iter()
            .find(|c| c.2 == 0)
            .expect("a surface cell");
        HERE.offset(c.0, c.1, c.2)
    }

    fn active(phase: u8, wave: u8, waves: u8) -> Active {
        Active { phase, wave, waves }
    }

    #[test]
    fn a_phase_gets_three_of_the_planners_months_however_long_a_year_is() {
        assert_eq!((MONTH_TICKS, TIMEOUT), (1_666, 4_998));
    }

    #[test]
    fn only_open_water_and_ice_lying_as_a_floor_count_as_water() {
        use material::{BREW, ICE, WATER};
        for (m, shape, wet) in [
            (WATER, Shape::Liquid, true),
            (ICE, Shape::Floor, true),
            (BREW, Shape::Liquid, false),
            (WATER, Shape::Floor, false),
            (ICE, Shape::Wall, false),
            (material::STONE, Shape::Floor, false),
        ] {
            assert_eq!(is_water(tile(m, shape)), wet, "{m} {shape:?}");
        }
    }

    #[test]
    fn a_plan_reports_nothing_until_asked_and_then_what_it_holds() {
        let mut w = World::new(Map::layered(3, 3, 1, HERE.z, &mut Rng::new(3)));
        let run = w.fort_run();
        assert_eq!((run.fit(), run.hold(), run.current()), (None, None, None));
        assert_eq!((run.ramps(), run.tree_holds()), ((0, None), 0));
        assert_eq!((run.finished().len(), run.notes().len()), (0, 0));
        assert_eq!(run.first_blocker(), None);
        assert_eq!(w.fort_status(), None);
        assert!(!w.fort_has_plan());

        w.fort.fit = Some(fit_at(HERE));
        w.fort.hold = Some(Hold { phase: 2 });
        assert!(w.fort_has_plan());
        assert_eq!(w.fort_run().fit(), Some(&fit_at(HERE)));
        assert_eq!(w.fort_run().hold(), Some(&Hold { phase: 2 }));
        assert_eq!(w.fort_run().current(), Some((2, 0)));
        w.fort.active.push(active(3, 1, 2));
        assert_eq!(w.fort_run().current(), Some((3, 1)));
        let done = Finished {
            phase: 1,
            tick: 9,
            stuck: true,
        };
        w.fort.done.push(done.clone());
        (w.fort.ramps, w.fort.ramps_gone, w.fort.holds) = (7, Some(30), 5);
        w.fort.notes.push("ramps: 7 left".to_string());
        w.fort.first_blocker = Some("tick 0".to_string());
        let run = w.fort_run();
        assert_eq!(run.finished(), [done]);
        assert_eq!((run.ramps(), run.tree_holds()), ((7, Some(30)), 5));
        assert_eq!(run.notes(), ["ramps: 7 left"]);
        assert_eq!(run.first_blocker(), Some("tick 0"));
    }

    #[test]
    fn where_the_plan_stands_is_part_of_the_world_state() {
        let (mut a, b) = (planned(), planned());
        assert_eq!(a.state_hash(), b.state_hash());
        a.fort.fit = Some(fit_at(HERE.offset(1, 0, 0)));
        assert_ne!(a.state_hash(), b.state_hash());
    }

    /// Ground with a bump on each column a wrongly placed core would read.
    fn wide() -> (World, Pos) {
        let mut w = World::new(Map::layered(5, 5, 1, HERE.z, &mut Rng::new(3)));
        let centred = Pos::new(40 - fortplan::CENTRE.0, 40 - fortplan::CENTRE.1, HERE.z);
        let core = fortplan::CORE_A;
        for (x, y) in [(-core.0, core.1), (core.0, -core.1)] {
            let bump = centred.offset(x, y, 1);
            w.map.set(bump, tile(material::STONE, Shape::Wall));
        }
        (w, centred)
    }

    #[test]
    fn open_ground_takes_the_plan_centred_and_of_equal_spots_the_first_scanned() {
        let (w, centred) = wide();
        assert_eq!(w.fort_origin(), Some(centred));
        // A tree in the west wall of the yard: a step east or west clears it.
        let (lo, hi) = fortplan::YARD;
        let (mut w, centred) = wide();
        w.plant_tree(centred.offset(lo, 20, 0), true);
        assert_eq!(w.fort_origin(), Some(centred.offset(-1, 0, 0)));
        // One in the south wall: a step north or south.
        let (mut w, centred) = wide();
        w.plant_tree(centred.offset(12, hi, 0), true);
        assert_eq!(w.fort_origin(), Some(centred.offset(0, -1, 0)));
    }

    #[test]
    fn the_well_is_the_plans_one_well() {
        let well = World::fort_well_tile(HERE).expect("a well");
        let found: Vec<Pos> = fortplan::plan()
            .iter()
            .flat_map(|ph| ph.parts.iter())
            .flat_map(|part| part.cells())
            .filter(|(_, c)| c.furniture == Some(Furniture::Well))
            .map(|((x, y, z), _)| HERE.offset(x, y, z))
            .collect();
        assert_eq!(found, [well]);
    }

    #[test]
    fn a_well_takes_water_within_its_reach_and_below_it() {
        let (r, d) = (crate::WELL_REACH, crate::WELL_DEPTH);
        let mid = Pos::new(24, 24, 20);
        let rel = World::fort_well_tile(Pos::new(0, 0, 0)).expect("a well");
        let at = mid.offset(-rel.x, -rel.y, -rel.z);
        let fits = |dx: i32, dy: i32, dz: i32| {
            let air = tile(material::AIR, Shape::Open);
            let mut w = World::new(Map::new(3, 3, 2, air));
            let water = tile(material::WATER, Shape::Liquid);
            w.map.set(mid.offset(dx, dy, dz), water);
            w.fort_well_fits(at)
        };
        for (dx, dy, dz) in [(0, 0, 0), (-r, -r, 0), (r, r, -d)] {
            assert!(fits(dx, dy, dz), "{dx} {dy} {dz}");
        }
        for (dx, dy, dz) in [(r + 1, 0, 0), (0, -r - 1, 0), (0, 0, 1), (0, 0, -d - 1)] {
            assert!(!fits(dx, dy, dz), "{dx} {dy} {dz}");
        }
    }

    #[test]
    fn a_fit_has_a_well_court_with_water_and_else_a_pump_house_on_a_shore() {
        let (mut w, centred) = wide();
        w.map
            .set(Pos::new(1, 1, HERE.z), tile(material::WATER, Shape::Liquid));
        let dry = w.fort_fit().expect("fits");
        assert!(!dry.wet && dry.shore.is_some() && !dry.orders.is_empty());
        let wet_parts = |f: &FortFit| {
            let phases = f.phases();
            phases
                .iter()
                .flat_map(|p| &p.parts)
                .filter(|p| p.wet)
                .count()
        };
        assert_eq!(wet_parts(&dry), 0);

        let well = World::fort_well_tile(centred).expect("a well");
        let beside = well.offset(1, 0, 0);
        w.map.set(beside, tile(material::WATER, Shape::Liquid));
        let wet = w.fort_fit().expect("fits");
        assert!(wet.wet && wet.shore.is_none() && wet.orders.is_empty());
        assert!(wet_parts(&wet) > 0);
    }

    /// A tile to stand a pump house on, and the water beside it.
    type Shore = ((i32, i32), (i32, i32));

    /// Air, but for the pump, wall and ramp tiles of each spot in a row
    /// running south from the pump, and water on the side given.
    fn shores(spots: &[Shore]) -> World {
        let mut w = World::new(Map::new(3, 3, 1, tile(material::AIR, Shape::Open)));
        for &((x, y), (wx, wy)) in spots {
            for k in 0..3 {
                let floor = tile(material::SOIL, Shape::Floor);
                w.map.set(Pos::new(x, y + k, 5), floor);
            }
            let water = tile(material::WATER, Shape::Liquid);
            w.map.set(Pos::new(x + wx, y + wy, 5), water);
        }
        w
    }

    #[test]
    fn the_pump_house_goes_on_the_spot_nearest_the_stair_core() {
        let east = (1, 0);
        let spots = [(19, 0), (0, 13), (44, 0), (19, 40)];
        let mut w = shores(&[
            (spots[2], east),
            (spots[0], east),
            (spots[3], east),
            (spots[1], (0, -1)),
        ]);
        let at = Pos::new(0, 0, 3);
        for (x, y) in spots {
            let (p, _, _) = w.shore_spot(at).expect("a spot");
            assert_eq!(p, Pos::new(x, y, 5));
            w.map.set(p, tile(material::AIR, Shape::Open));
        }
        assert_eq!(w.shore_spot(at), None);
    }

    #[test]
    fn a_pump_house_is_ordered_from_the_origin_of_the_fort() {
        let w = shores(&[((2, 20), (-1, 0))]);
        let at = Pos::new(3, 5, 3);
        let (p, cistern, orders) = w.shore_spot(at).expect("a spot");
        assert_eq!(p, Pos::new(2, 20, 5));
        assert_eq!(cistern, Pos::new(2, 21, 6));
        assert_eq!(orders, fortplan::pump_house((-1, 15, 2), (0, 1), (0, 1)));
    }

    #[test]
    fn the_pump_house_stays_out_of_the_yard_and_two_tiles_round_it() {
        // The yard and its margin run from 5 to 40 across and 7 to 42 down.
        let at = Pos::new(3, 5, 3);
        for (spot, taken) in [
            ((4, 20), true),
            ((5, 20), false),
            ((40, 20), false),
            ((41, 20), true),
            ((20, 6), true),
            ((20, 7), false),
            ((20, 42), false),
            ((20, 43), true),
        ] {
            let w = shores(&[(spot, (-1, 0))]);
            assert_eq!(w.shore_spot(at).is_some(), taken, "{spot:?}");
        }
    }

    #[test]
    fn a_pump_house_needs_bare_ground_under_open_air_beside_open_water() {
        use material::{AIR, BREW, ICE, SOIL, STONE, WATER};
        let at = Pos::new(0, 0, 3);
        let pump = Pos::new(10, 0, 5);
        let water = pump.offset(-1, 0, 0);
        let spot = |changes: &[(Pos, crate::Tile)]| {
            let mut w = shores(&[((10, 0), (-1, 0))]);
            for &(p, t) in changes {
                w.map.set(p, t);
            }
            w.shore_spot(at).map(|(p, _, _)| p)
        };
        let (air, wall) = (tile(AIR, Shape::Open), tile(STONE, Shape::Wall));
        let liquid = tile(WATER, Shape::Liquid);
        assert_eq!(spot(&[]), Some(pump));
        let below = water.offset(0, 0, -1);
        assert_eq!(spot(&[(water, air), (below, liquid)]), Some(pump));
        let deeper = water.offset(0, 0, -2);
        assert_eq!(spot(&[(water, air), (deeper, liquid)]), None);
        assert_eq!(spot(&[(water, tile(BREW, Shape::Liquid))]), None);
        assert_eq!(spot(&[(water, tile(WATER, Shape::Floor))]), None);
        for k in 0..3 {
            let p = pump.offset(0, k, 0);
            assert_eq!(spot(&[(p, air)]), None, "no floor at {k}");
            assert_eq!(spot(&[(p, tile(ICE, Shape::Floor))]), None, "ice at {k}");
            assert_eq!(spot(&[(p.up(), wall)]), None, "a wall over {k}");
            assert_eq!(spot(&[(p.up().up(), wall)]), None, "a roof over {k}");
        }
        assert_eq!(spot(&[(pump, tile(SOIL, Shape::Wall))]), None);
    }

    #[test]
    fn a_pump_house_asks_for_what_is_not_yet_built_or_in_store() {
        let mut w = planned();
        let mut fit = fit_at(HERE);
        fit.shore = Some((HERE, HERE));
        fit.orders = fortplan::pump_house((0, 0, 0), (1, 0), (0, 1));
        let needs = |w: &World| {
            let needs = w.fort_needs(&fit);
            let has = |what: &str| needs.iter().any(|n| n.contains(what));
            (has("metal bar"), has("stool"))
        };
        let step = |step: Step| {
            let o = fit.orders.iter().find(|o| o.step == step).expect("a step");
            fit.abs(o)
        };
        assert_eq!(needs(&w), (true, true));
        w.furniture
            .insert(step(Step::ScrewPump), Furniture::ScrewPump);
        assert_eq!(needs(&w), (false, true));
        w.map
            .set(step(Step::Floor), tile(material::STONE, Shape::Floor));
        assert_eq!(needs(&w), (false, false));

        let mut w = planned();
        w.make_item(HERE, ItemKind::Stool, material::WOOD, 0, None);
        assert_eq!(needs(&w), (true, false));
    }

    #[test]
    fn what_stands_in_a_phases_way_is_counted_by_reason() {
        let mut w = planned();
        assert_eq!(w.fort_in_the_way(&fit_at(HERE), 0), Vec::<String>::new());
        let tree = first_wave_cell(0);
        w.plant_tree(tree, true);
        let dug = cells_of(0, |w| w == 0)
            .into_iter()
            .find(|c| c.2 < -1)
            .expect("a cell underground");
        let dug = HERE.offset(dug.0, dug.1, dug.2);
        w.map.set(dug, tile(material::WATER, Shape::Liquid));

        let phase = &fortplan::plan()[0];
        let mut by: BTreeMap<&str, (usize, Pos)> = BTreeMap::new();
        for part in &phase.parts {
            for &(p, why) in w.plan_stamp(&part.stamp, part.anchor(HERE)).refused() {
                by.entry(why).or_insert((0, p)).0 += 1;
            }
        }
        assert!(by.values().any(|&(n, _)| n > 1), "{by:?}");
        let trees = w.fort_trees(phase, HERE, false).len();
        assert!(trees > 0);
        let mut want = vec![format!("{trees} trees on its cells, marked to fell")];
        want.extend(by.iter().map(|(why, &(n, p))| {
            let (x, y, z) = (p.x - HERE.x, p.y - HERE.y, p.z - HERE.z);
            format!("{why} ({n} cells, first at {x},{y},{z})")
        }));
        assert_eq!(w.fort_in_the_way(&fit_at(HERE), 0), want);
    }

    #[test]
    fn the_first_cell_a_stamp_refuses_is_remembered_with_when_and_where() {
        let mut w = planned();
        let dug = cells_of(0, |w| w == 0)
            .into_iter()
            .find(|c| c.2 < -1)
            .expect("a cell underground");
        let dug = HERE.offset(dug.0, dug.1, dug.2);
        w.map.set(dug, tile(material::WATER, Shape::Liquid));
        let phase = &fortplan::plan()[0];
        let (part, p, why) = phase
            .parts
            .iter()
            .find_map(|part| {
                let plan = w.plan_stamp(&part.stamp, part.anchor(HERE));
                let &(p, why) = plan.refused().first()?;
                Some((part.name.clone(), p, why))
            })
            .expect("water is refused");
        w.tick = 2 * MONTH_TICKS + 5;
        w.place_fort_wave(phase, 0, HERE, true);
        let want = format!(
            "tick {} (month 2): 0 Entry {part}: {why} at {},{},{}",
            w.tick,
            p.x - HERE.x,
            p.y - HERE.y,
            p.z - HERE.z
        );
        assert_eq!(w.fort_run().first_blocker(), Some(want.as_str()));
        w.tick += 1;
        w.place_fort_wave(phase, 0, HERE, true);
        assert_eq!(w.fort_run().first_blocker(), Some(want.as_str()));
    }

    #[test]
    fn mechanisms_go_in_with_the_first_wave_and_fields_when_the_digging_is_done() {
        let phases = fortplan::plan();
        let extras = |w: &World| -> Vec<Command> {
            let wanted =
                |c: &&Command| matches!(c, Command::SetFarm { .. } | Command::PlanMechanism { .. });
            w.pending.iter().filter(wanted).cloned().collect()
        };
        let all = |i: usize| -> Vec<Command> {
            phases[i].extras.iter().map(|e| e.command(HERE)).collect()
        };
        let mut w = planned();
        w.place_fort_wave(&phases[1], 0, HERE, true);
        assert_eq!(extras(&w), all(1));
        w.pending.clear();
        w.place_fort_wave(&phases[1], 1, HERE, false);
        assert!(!w.pending.is_empty() && extras(&w).is_empty());
        w.pending.clear();
        w.place_fort_wave(&phases[0], 0, HERE, true);
        assert!(extras(&w).is_empty());
        w.pending.clear();
        w.fort.active.push(active(0, 0, 1));
        w.advance_fort_waves(&fit_at(HERE), [0; 5], false, true);
        assert_eq!(extras(&w), all(0));
    }

    #[test]
    fn a_phase_goes_wave_by_wave_and_says_what_it_left_when_time_ran_out() {
        let mut w = planned();
        let fit = fit_at(HERE);
        w.fort.active.push(active(1, 0, 2));
        w.tick = 77;
        w.advance_fort_waves(&fit, [1, 2, 3, 4, 5], true, false);
        assert_eq!(w.fort_run().current(), Some((1, 1)));
        assert!(!w.pending.is_empty());
        assert_eq!((w.fort.done.len(), w.fort.notes.len()), (0, 0));
        assert_eq!(w.fort.moved, 77);
        w.advance_fort_waves(&fit, [1, 2, 3, 4, 5], true, false);
        assert_eq!(w.fort_run().current(), None);
        assert_eq!(
            w.fort_run().notes(),
            ["1 Site: 1 jobs, 2 sites, 3 planned sites, 4 roofs, 5 stockpiles"]
        );
        let done = |phase, tick, stuck| Finished { phase, tick, stuck };
        assert_eq!(w.fort_run().finished(), [done(1, 77, true)]);
        w.fort.active.push(active(0, 0, 1));
        w.advance_fort_waves(&fit, [0; 5], false, true);
        assert_eq!(w.fort_run().finished()[1], done(0, 77, false));
        assert_eq!(w.fort_run().notes().len(), 1);
    }

    /// A plan working on the second phase's first wave, at `tick`.
    fn working(tick: u64) -> World {
        let mut w = planned();
        w.fort.active.push(active(1, 0, 2));
        w.tick = tick;
        w
    }

    fn dig(w: &mut World, x: i32) {
        w.apply(Command::Designate {
            area: Area::single(Pos::new(x, 0, HERE.z - 1)),
            order: DigOrder::new(DigKind::Floor),
        });
    }

    #[test]
    fn a_wave_with_nothing_open_moves_on_at_once() {
        let mut w = working(9 * TIMEOUT + 1);
        // No wait is owed: something moved this very tick.
        w.fort.moved = w.tick;
        w.run_fort_plan();
        assert_eq!(w.fort_run().current(), Some((1, 1)));
    }

    #[test]
    fn a_wave_with_work_open_waits_until_nothing_has_moved_for_a_quarter_year() {
        let start = 9 * TIMEOUT + 1;
        let mut w = working(start);
        dig(&mut w, 0);
        w.run_fort_plan();
        assert_eq!(w.fort_run().current(), Some((1, 0)));
        w.tick = start + TIMEOUT - 1;
        w.run_fort_plan();
        assert_eq!(w.fort_run().current(), Some((1, 0)));
        // More work counts as movement and starts the wait again.
        dig(&mut w, 1);
        w.run_fort_plan();
        let moved = w.tick;
        w.tick = moved + TIMEOUT - 1;
        w.run_fort_plan();
        assert_eq!(w.fort_run().current(), Some((1, 0)));
        w.tick = moved + TIMEOUT;
        w.run_fort_plan();
        assert_eq!(w.fort_run().current(), Some((1, 1)));
    }

    #[test]
    fn the_status_line_says_what_the_plan_waits_for() {
        let mut w = planned();
        assert_eq!(w.fort_status(), None);
        w.fort.hold = Some(Hold { phase: 1 });
        let ramp = tile(material::STONE, Shape::Ramp);
        for k in 0..3 {
            w.map.set(HERE.offset(k, k, 0), ramp);
        }
        assert_eq!(
            w.fort_status().as_deref(),
            Some("1 Site: waiting for 3 slope tiles to be cleared")
        );
        w.fort.ramps_gone = Some(0);
        w.plant_tree(first_wave_cell(1), true);
        let trees = w.fort_trees(&fortplan::plan()[1], HERE, false).len();
        assert!(trees > 0);
        assert_eq!(
            w.fort_status(),
            Some(format!("1 Site: waiting for {trees} trees to fall"))
        );
        w.fort.hold = None;
        assert_eq!(w.fort_status(), None);
        w.fort.active.push(active(1, 0, 2));
        dig(&mut w, 0);
        assert_eq!(
            w.fort_status().as_deref(),
            Some("1 Site: wave 1 of 2, 1 jobs and 0 sites open")
        );
    }

    #[test]
    fn the_first_phase_clears_the_slopes_of_its_footprint_and_no_others() {
        let mut w = planned();
        let edge = fortplan::SIZE - 1;
        let inside = [(0, 0), (edge, edge)];
        let outside = [(edge + 1, 0), (0, edge + 1), (edge + 1, edge + 1)];
        for (x, y) in inside.into_iter().chain(outside) {
            w.map
                .set(HERE.offset(x, y, 0), tile(material::STONE, Shape::Ramp));
        }
        w.tick = 50;
        w.place_fort_phase(0);
        assert_eq!(w.fort_run().ramps(), (2, None));
        let mut jobs: Vec<Pos> = w.jobs().iter().map(|(_, j)| j.target).collect();
        jobs.sort();
        assert_eq!(jobs, inside.map(|(x, y)| HERE.offset(x, y, 0)));
    }

    #[test]
    fn a_phase_waits_for_its_slopes_and_gives_up_after_a_quarter_year() {
        for left in [false, true] {
            let mut w = planned();
            let slope = HERE.offset(2, 2, 0);
            w.map.set(slope, tile(material::STONE, Shape::Ramp));
            w.tick = 50;
            w.place_fort_phase(0);
            let waited = if left { TIMEOUT } else { 100 };
            w.tick = 50 + waited - 1;
            w.settle_fort_hold();
            assert_eq!(w.fort_run().hold(), Some(&Hold { phase: 0 }));
            assert_eq!(w.fort_run().placed(), 0);
            w.tick = 50 + waited;
            if !left {
                w.map.set(slope, tile(material::SOIL, Shape::Floor));
            }
            w.settle_fort_hold();
            assert_eq!(w.fort_run().ramps(), (1, Some(waited)));
            let notes: &[&str] = if left { &["ramps: 1 left"] } else { &[] };
            assert_eq!(w.fort_run().notes(), notes);
            assert_eq!((w.fort_run().hold(), w.fort_run().placed()), (None, 1));
            assert_eq!(w.fort_run().current(), Some((0, 0)));
            assert_eq!(w.fort.active, [active(0, 0, fortplan::plan()[0].waves())]);
        }
    }

    /// A plan about to put down `phase`, its slopes long gone.
    fn holding(phase: u8) -> World {
        let mut w = planned();
        w.fort.placed = phase;
        w.fort.hold = Some(Hold { phase });
        (w.fort.ramps_since, w.fort.ramps_gone) = (Some(0), Some(0));
        w
    }

    #[test]
    fn a_later_phase_has_its_trees_marked_each_half_month_sixteen_times_then_goes_on() {
        let tree = first_wave_cell(1);
        let mut w = holding(1);
        w.plant_tree(tree, true);
        w.tick = 1000;
        for k in 1..=u64::from(TREE_HOLDS) {
            w.settle_fort_hold();
            assert!(w.pending.contains(&mark(tree)), "try {k}");
            assert_eq!(u64::from(w.fort_run().tree_holds()), k);
            w.pending.clear();
            // The last try has no half-month of its own: see below.
            if k == u64::from(TREE_HOLDS) {
                break;
            }
            w.tick += MONTH_TICKS / 2 - 1;
            w.settle_fort_hold();
            assert!(w.pending.is_empty(), "too soon after try {k}");
            assert_eq!(u64::from(w.fort_run().tree_holds()), k);
            w.tick += 1;
        }
        assert_eq!(w.fort_run().placed(), 1);
        w.tick += 1;
        w.settle_fort_hold();
        assert_eq!((w.fort_run().hold(), w.fort_run().placed()), (None, 2));
        assert_eq!(w.fort_run().tree_holds(), TREE_HOLDS);
    }

    #[test]
    fn the_first_phase_and_a_clear_one_go_down_without_waiting() {
        let mut w = holding(0);
        w.plant_tree(first_wave_cell(0), true);
        w.settle_fort_hold();
        assert_eq!((w.fort_run().placed(), w.fort_run().tree_holds()), (1, 0));
        let mut w = holding(1);
        w.settle_fort_hold();
        assert_eq!((w.fort_run().placed(), w.fort_run().tree_holds()), (2, 0));
    }

    #[test]
    fn trees_on_later_waves_are_marked_with_the_first_and_do_not_hold_the_phase() {
        // The plan's own later waves add no cells, so move a phase's to one.
        let mut phase = fortplan::plan()[1].clone();
        for part in &mut phase.parts {
            part.wave = 1;
        }
        let tree = first_wave_cell(1);
        let mut w = planned();
        w.plant_tree(tree, true);
        assert!(w.fort_trees(&phase, HERE, false).is_empty());
        w.place_fort_wave(&phase, 0, HERE, true);
        assert!(w.pending.contains(&mark(tree)));
    }

    #[test]
    fn a_client_is_told_which_try_is_due_only_when_one_is() {
        let mut w = planned();
        w.plant_tree(first_wave_cell(1), true);
        w.fort.ramps_gone = Some(0);
        (w.fort.holds, w.fort.retry_at, w.tick) = (3, 100, 100);
        assert_eq!(w.fort_fell_due(1), Some(4));
        w.fort.hold = Some(Hold { phase: 1 });
        assert_eq!(w.fort_fell_due(1), Some(4));
        w.fort.hold = Some(Hold { phase: 2 });
        assert_eq!(w.fort_fell_due(1), None, "another phase is held");
        w.fort.hold = None;
        w.tick = 99;
        assert_eq!(w.fort_fell_due(1), None, "not yet");
        w.tick = 100;
        w.fort.holds = TREE_HOLDS - 1;
        assert_eq!(w.fort_fell_due(1), Some(TREE_HOLDS));
        w.fort.holds = TREE_HOLDS;
        assert_eq!(w.fort_fell_due(1), None, "given up");
        w.fort.holds = 0;
        w.fort.ramps_gone = None;
        assert_eq!(w.fort_fell_due(1), None, "slopes first");
    }

    #[test]
    fn upkeep_is_ordered_every_quarter_month_while_a_phase_is_worked() {
        let at = HERE;
        let size = fortplan::SIZE;
        let marks = Command::MarkTrees {
            area: Area::new(at.offset(-1, -1, -1), at.offset(size, size, 12)),
            on: true,
        };
        let items = |lo: Pos, hi: Pos| Command::MakeSiteItems {
            area: Area::new(lo, hi),
        };
        let fort = items(
            at.offset(0, 0, fortplan::BAND_BOTTOM),
            at.offset(size - 1, size - 1, 3),
        );
        // A dig left open keeps the wave from moving on.
        let run = |tick: u64, fit: FortFit, worked: bool| {
            let mut w = planned();
            w.fort.fit = Some(fit);
            if worked {
                w.fort.active.push(active(1, 0, 2));
            } else {
                w.fort.hold = Some(Hold { phase: 1 });
            }
            dig(&mut w, 0);
            w.fort.seen = w.fort_open_work();
            (w.tick, w.fort.moved) = (tick, tick);
            // Slopes left: a held phase orders nothing.
            w.map.set(HERE, tile(material::STONE, Shape::Ramp));
            w.run_fort_plan();
            (w.pending.clone(), w.fort.pump.started)
        };
        let due = MONTH_TICKS / 4 * 3;
        let dry = fit_at(at);
        assert_eq!(
            run(due, dry.clone(), true),
            (vec![marks.clone(), fort.clone()], false)
        );
        assert_eq!(run(due + 1, dry.clone(), true), (vec![], false));
        assert_eq!(run(due, dry, false), (vec![], false));

        let mut shore = fit_at(at);
        shore.orders = fortplan::pump_house((-3, 2, 0), (1, 0), (0, 1));
        let house = items(at.offset(-3, 2, 0), at.offset(-2, 3, 1));
        let first: Vec<Command> = shore
            .orders
            .iter()
            .filter(|o| o.wave == 0)
            .map(|o| World::pump_command(o, shore.abs(o)))
            .collect();
        let (got, started) = run(due, shore.clone(), true);
        assert_eq!(got, [vec![marks, fort, house], first.clone()].concat());
        assert!(started);
        assert_eq!(run(due + 1, shore.clone(), true), (first, true));
        assert_eq!(run(due, shore, false), (vec![], false));
    }

    #[test]
    fn the_pump_house_is_ordered_wave_by_wave_as_the_one_before_is_built() {
        let mut w = planned();
        let mut fit = fit_at(HERE);
        fit.orders = fortplan::pump_house((0, 0, 0), (1, 0), (0, 1));
        let [pump, wall, ramp] = [(0, 0), (1, 0), (1, 1)].map(|(x, y)| HERE.offset(x, y, 0));
        let top = wall.up();
        let one = |p: Pos| Area::single(p);
        let run = |w: &mut World| {
            w.run_pump_house(&fit);
            std::mem::take(&mut w.pending)
        };
        assert_eq!(
            run(&mut w),
            [
                Command::PlanWall {
                    area: one(wall),
                    material: None
                },
                Command::PlanRamp { area: one(ramp) },
            ]
        );
        assert_eq!(run(&mut w), []);
        w.map.set(wall, tile(material::STONE, Shape::Wall));
        assert_eq!(run(&mut w), [], "the ramp is not built");
        w.map.set(ramp, tile(material::STONE, Shape::Ramp));
        assert_eq!(
            run(&mut w),
            [Command::PlanFloor {
                area: one(top),
                material: None
            }]
        );
        assert_eq!(run(&mut w), []);
        w.map.set(top, tile(material::STONE, Shape::Floor));
        let furnish = |p: Pos, furniture| Command::PlanFurniture {
            area: one(p),
            furniture,
        };
        assert_eq!(run(&mut w), [furnish(top, Furniture::Cistern)]);
        assert_eq!(run(&mut w), []);
        w.furniture.insert(top, Furniture::Cistern);
        assert_eq!(run(&mut w), [furnish(pump, Furniture::ScrewPump)]);
        assert_eq!(run(&mut w), []);
        w.furniture.insert(pump, Furniture::ScrewPump);
        assert_eq!(run(&mut w), []);
        assert_eq!(w.fort.pump.wave, 3);
        w.tick = 100 * TIMEOUT;
        run(&mut w);
        assert!(w.fort_run().notes().is_empty(), "it is built");
    }

    #[test]
    fn a_pump_house_not_built_in_eighteen_months_is_noted_once() {
        let mut w = planned();
        let mut fit = fit_at(HERE);
        fit.orders = fortplan::pump_house((0, 0, 0), (1, 0), (0, 1));
        w.fort.notes.push("ramps: 1 left".to_string());
        let start = 9 * TIMEOUT + 1;
        w.tick = start;
        w.run_pump_house(&fit);
        w.tick = start + 6 * TIMEOUT - 1;
        w.run_pump_house(&fit);
        assert_eq!(w.fort_run().notes().len(), 1);
        for _ in 0..2 {
            w.tick += 1;
            w.run_pump_house(&fit);
            assert_eq!(
                w.fort_run().notes(),
                ["ramps: 1 left", "pump house: wave 0 not built"]
            );
        }
    }
}
