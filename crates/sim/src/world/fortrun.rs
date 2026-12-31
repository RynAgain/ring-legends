//! The fort plan (`fortplan`) put on a world: where it fits, then each
//! phase ordered wave by wave, with the steps a stamp cannot say (slopes
//! removed first, trees on the cells marked, the pump house in order).
//! The player's buttons and the soak driver both send `PlaceFortPhase`;
//! this runs what follows, a few checks a tick.

use std::collections::BTreeMap;

use super::{Fnv, World};
use crate::fortplan::{self, Order, Phase, Step};
use crate::{
    Area, Command, DigKind, DigOrder, Furniture, ItemKind, Pos, Priority, Shape, YEAR_TICKS,
    material,
};

const MONTH_TICKS: u64 = YEAR_TICKS / 12;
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
                        let plan = self.plan_stamp(&part.stamp, part.anchor(at));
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
            for &(p, reason) in self.plan_stamp(&part.stamp, part.anchor(at)).refused() {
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
                && let Some(&(p, reason)) = self.plan_stamp(&part.stamp, anchor).refused().first()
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
}
