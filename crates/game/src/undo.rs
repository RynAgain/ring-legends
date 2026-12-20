//! Undo for what the player marked or planned: a stack of the tiles each
//! order added, taken back with cancel orders while no work has started.
//! Kept by the client, so saves do not change.

use sim::{Area, Command, Pos, World};
use std::collections::BTreeSet;

/// Orders kept; the oldest fall off.
const DEPTH: usize = 50;

#[derive(Default)]
pub struct Undo {
    /// The world these orders were given in (see `Sim::era`).
    era: u64,
    /// The tiles each order added, newest last.
    orders: Vec<Vec<Pos>>,
    /// The newest order is a brush stroke still being painted.
    stroke: bool,
}

impl Undo {
    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }

    /// Submits `command`, remembering which tiles it marked if it is one
    /// that can be taken back. With `more` it joins the brush stroke the
    /// last order began, so one undo takes back the whole stroke.
    pub fn submit(&mut self, world: &mut World, era: u64, command: Command, more: bool) {
        let Some(area) = area_of(&command) else {
            world.submit(command);
            return;
        };
        if self.era != era {
            self.era = era;
            self.orders.clear();
        }
        if !more {
            self.stroke = false;
        }
        world.apply_pending();
        let before = marked(world, area);
        world.submit(command);
        world.apply_pending();
        let added: Vec<Pos> = marked(world, area).difference(&before).copied().collect();
        if added.is_empty() {
            return;
        }
        match self.orders.last_mut() {
            Some(last) if more && self.stroke => last.extend(added),
            _ => {
                self.orders.push(added);
                self.stroke = true;
            }
        }
        if self.orders.len() > DEPTH {
            self.orders.remove(0);
        }
    }

    /// Cancels the newest order's tiles that no one has started on. Says
    /// what happened when nothing could be taken back.
    pub fn undo(&mut self, world: &mut World, era: u64) -> Option<String> {
        if self.era != era {
            self.orders.clear();
        }
        let tiles = self.orders.pop()?;
        let mut left = 0;
        for p in tiles {
            if !marked(world, Area::single(p)).contains(&p) {
                continue;
            }
            if started(world, p) {
                left += 1;
            } else {
                world.submit(Command::CancelDesignation {
                    area: Area::single(p),
                });
            }
        }
        (left > 0).then(|| format!("{left} already started, left"))
    }
}

/// The area an order of marks or plans covers.
fn area_of(command: &Command) -> Option<Area> {
    match *command {
        Command::Designate { area, .. }
        | Command::PlanFurniture { area, .. }
        | Command::PlanWall { area }
        | Command::PlanFloor { area }
        | Command::PlanStairwell { area }
        | Command::PlanReplace { area }
        | Command::PlanRamp { area }
        | Command::PlanMechanism { area, .. } => Some(area),
        _ => None,
    }
}

/// The tiles in `area` with a dig job, a building site, a planned site or
/// a stairwell.
fn marked(world: &World, area: Area) -> BTreeSet<Pos> {
    let jobs = world.jobs().iter().map(|(_, j)| j.target);
    let sites = world.sites().keys().copied();
    let planned = world.planned_sites().keys().copied();
    let wells = world.stairwells().keys().copied();
    jobs.chain(sites)
        .chain(planned)
        .chain(wells)
        .filter(|&p| area.contains(p))
        .collect()
}

/// Whether digging or building at `p` has begun.
fn started(world: &World, p: Pos) -> bool {
    let dug = world
        .jobs()
        .iter()
        .any(|(_, j)| j.target == p && j.progress > 0);
    let built = world
        .sites()
        .get(&p)
        .is_some_and(|s| s.progress > 0 || s.brought() > 0);
    dug || built
}
