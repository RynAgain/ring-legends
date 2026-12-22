//! The Defence part of the auto fort: ways in, a shelter and an alert
//! that raises itself. Level 1 and up says what is missing. Level 2 sets
//! the shelter and the auto alert at once and queues what it would build;
//! level 3 builds as well. From Settle on it puts a hatch on the main
//! stair worked by a lever, and a few spike traps behind it, because the
//! first giants come before the colony fortifies. Once it is Fortifying or
//! Deep it also walls across the ways in besides the main stair.

use std::collections::BTreeSet;

use super::World;
use super::autodirector::Phase;
use super::autofort::{PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use super::mechanism::Mech;
use crate::{Area, Cell, Command, MechKind, Pos, Priority, Shape, Stamp, material};

/// Tiles of the colony's windows beside the core the shelter covers.
const SHELTER_REACH: i32 = 8;
/// Walkable tiles a level needs to count as dug out.
const DUG_OUT: usize = 6;
/// Spike traps laid behind the gate.
const GATE_TRAPS: usize = 3;
/// Tiles from the main stair the lever and the traps may stand.
const GATE_REACH: i32 = 4;
/// Tiles the walk over a level looks at before it gives up.
const FLOOD_LIMIT: usize = 4000;

const SHELTER_LABEL: &str = "No shelter: make a burrow and raise the alert by itself";
const ALERT_LABEL: &str = "The alert does not raise itself";

/// Whether level 2 sets this proposal at once instead of queuing it.
pub(super) fn applies_at_plan(p: &Proposal) -> bool {
    p.label == SHELTER_LABEL || p.label == ALERT_LABEL
}

/// Ways down from the surface, and whether a shelter with tiles is set.
pub(super) fn defence_state(world: &World) -> (usize, bool) {
    let sheltered = world
        .alert()
        .shelter
        .and_then(|b| world.burrows().get(&b))
        .is_some_and(|b| !b.tiles.is_empty());
    let ways = match (world.colony_core(), world.colony_surface()) {
        (Some(core), Some(surface)) => open_ways(world, core, surface).len(),
        _ => 0,
    };
    (ways, sheltered)
}

/// One tile for each way down from the surface: stairs and ramps on the
/// level under it, grouped where they touch.
fn entrances(world: &World, core: Pos, surface: i32) -> Vec<Pos> {
    let mut found: Vec<Pos> = window(world, core)
        .map(|(x, y)| Pos::new(x, y, surface - 1))
        .filter(|&p| {
            world
                .map
                .get(p)
                .is_some_and(|t| matches!(t.shape(), Shape::Stair | Shape::Ramp))
        })
        .collect();
    let mut ways = Vec::new();
    while let Some(first) = found.pop() {
        let mut group = vec![first];
        while let Some(i) = found.iter().position(|&q| {
            group
                .iter()
                .any(|&g| (g.x - q.x).abs() <= 1 && (g.y - q.y).abs() <= 1)
        }) {
            group.push(found.swap_remove(i));
        }
        ways.push(group.into_iter().min().expect("one in the group"));
    }
    ways.sort();
    ways
}

/// The ways in that are not walled off: the ones the Defence part closed
/// count only while a walker can still step off them.
fn open_ways(world: &World, core: Pos, surface: i32) -> Vec<Pos> {
    let mut ways = entrances(world, core, surface);
    ways.retain(|p| !(world.autofort.defence.closed.contains(p) && world.steps_off(*p).is_empty()));
    ways
}

/// The way in nearest the core, and the others.
fn split_ways(core: Pos, ways: &[Pos]) -> Option<(Pos, Vec<Pos>)> {
    let main = ways
        .iter()
        .copied()
        .min_by_key(|&p| (distance(p, core), p))?;
    let rest = ways.iter().copied().filter(|&p| p != main).collect();
    Some((main, rest))
}

/// What is missing from the colony's defence.
pub(super) fn plan_defence(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let (Some(core), Some(surface)) = (world.colony_core(), world.colony_surface()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let ways = open_ways(world, core, surface);
    let split = split_ways(core, &ways);
    if let Some((_, extra)) = &split
        && let Some(&first) = extra.first()
    {
        let text = format!("{} ways in besides the main stair", extra.len());
        out.push(advice(text, Some(first)));
    }
    let (_, sheltered) = defence_state(world);
    if !sheltered {
        out.extend(shelter_proposal(world, core, surface));
    } else if !world.alert().auto {
        out.push(Proposal {
            label: ALERT_LABEL.to_string(),
            at: Some(core),
            commands: vec![Command::SetAlertAuto { on: true }],
            undo: vec![Command::SetAlertAuto { on: false }],
        });
    }
    let phase = world.auto_phase();
    if phase != Phase::Found
        && let Some((main, extra)) = split
    {
        if matches!(phase, Phase::Fortify | Phase::Deep) {
            out.extend(close_ways(world, main, &extra));
        }
        out.extend(gate_proposal(world, main));
        out.extend(link_proposal(world, main));
        out.extend(trap_proposal(world, main));
    }
    out
}

/// A burrow to shelter in and the alert on auto. An existing burrow with
/// tiles is used; else one is made under the surface beside the core.
fn shelter_proposal(world: &World, core: Pos, surface: i32) -> Option<Proposal> {
    let label = SHELTER_LABEL.to_string();
    let auto = Command::SetAlertAuto { on: true };
    let auto_off = Command::SetAlertAuto { on: false };
    let held = world
        .burrows()
        .iter()
        .find(|(_, b)| !b.tiles.is_empty())
        .map(|(&id, _)| id);
    if let Some(id) = held {
        return Some(Proposal {
            label,
            at: Some(core),
            commands: vec![Command::SetShelter { shelter: Some(id) }, auto],
            undo: vec![Command::SetShelter { shelter: None }, auto_off],
        });
    }
    let z = shelter_level(world, core, surface);
    let around = Area::new(
        Pos::new(core.x - SHELTER_REACH, core.y - SHELTER_REACH, z),
        Pos::new(core.x + SHELTER_REACH, core.y + SHELTER_REACH, z),
    );
    let area = around.clamped(world.map.size())?;
    let id = world.next_burrow_id();
    Some(Proposal {
        label,
        at: Some(Pos::new(core.x, core.y, z)),
        commands: vec![
            Command::AddBurrow,
            Command::PaintBurrow {
                burrow: id,
                area,
                on: true,
            },
            Command::RenameBurrow {
                burrow: id,
                name: "Shelter".to_string(),
            },
            Command::SetShelter { shelter: Some(id) },
            auto,
        ],
        undo: vec![
            Command::SetShelter { shelter: None },
            auto_off,
            Command::RemoveBurrow { burrow: id },
        ],
    })
}

/// The dug-out level just under the surface, else the surface.
fn shelter_level(world: &World, core: Pos, surface: i32) -> i32 {
    world
        .levels_near(core)
        .into_iter()
        .filter(|&(z, walk, _)| z < surface && walk >= DUG_OUT)
        .map(|(z, _, _)| z)
        .min_by_key(|&z| distance(Pos::new(0, 0, z), Pos::new(0, 0, surface)))
        .unwrap_or(surface)
}

impl World {
    /// The id the next burrow made will get.
    fn next_burrow_id(&self) -> u32 {
        self.next_burrow
    }
}

/// One proposal to wall off the first extra way in that can be closed
/// without cutting off the level it opens on.
fn close_ways(world: &World, main: Pos, extra: &[Pos]) -> Option<Proposal> {
    extra.iter().find_map(|&way| close_one(world, main, way))
}

fn close_one(world: &World, main: Pos, way: Pos) -> Option<Proposal> {
    let beside = world.steps_off(way);
    if world.autofort.defence.closed.contains(&way)
        || beside.is_empty()
        || !joined_without(world, main, way, &beside)
    {
        return None;
    }
    let cells = beside.iter().map(|p| {
        let mut cell = Cell::at(p.x, p.y, 0);
        cell.wall = true;
        cell
    });
    let stamp = Stamp::new("Close a way in", cells)?;
    let at = Pos::new(
        beside.iter().map(|p| p.x).min()?,
        beside.iter().map(|p| p.y).min()?,
        way.z,
    );
    let plan = world.plan_stamp(&stamp, at);
    if !plan.refused().is_empty() || plan.steps().len() != beside.len() {
        return None;
    }
    let metal = world.metal_in_stock() >= beside.len() as u32;
    let marks = |on: bool| Command::MarkDefence {
        closed: vec![way],
        metal: if metal { beside.clone() } else { Vec::new() },
        on,
    };
    let area = Area::new(
        Pos::new(at.x, at.y, way.z),
        Pos::new(
            beside.iter().map(|p| p.x).max()?,
            beside.iter().map(|p| p.y).max()?,
            way.z,
        ),
    );
    Some(Proposal {
        label: "Wall off a way in besides the main stair".to_string(),
        at: Some(way),
        commands: vec![
            marks(true),
            Command::PlaceStamp {
                stamp,
                at,
                priority: Priority::DEFAULT,
                blueprint: false,
                owner: None,
                material: None,
            },
        ],
        undo: vec![Command::CancelDesignation { area }, marks(false)],
    })
}

/// Whether the tiles in `need` can all be walked to from `main`'s level
/// without crossing the stair at `skip`.
fn joined_without(world: &World, main: Pos, skip: Pos, need: &[Pos]) -> bool {
    let mut seen: BTreeSet<Pos> = BTreeSet::from([main, skip]);
    let mut todo = vec![main];
    while let Some(p) = todo.pop() {
        if seen.len() > FLOOD_LIMIT {
            break;
        }
        for (dx, dy) in SIDES {
            let q = p.offset(dx, dy, 0);
            if world.map.walkable(q) && seen.insert(q) {
                todo.push(q);
            }
        }
    }
    need.iter().all(|p| seen.contains(p))
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// A hatch on the main stair and a lever beside it, planned together.
fn gate_proposal(world: &World, main: Pos) -> Option<Proposal> {
    let hatch = crate::Piece::Mechanism(MechKind::Hatch);
    if !world.site_ground(main, hatch) || world.has_hatch(main) {
        return None;
    }
    let lever = *world.gate_spots(main).first()?;
    let plan = |at: Pos, kind: MechKind| Command::PlanMechanism {
        area: Area::single(at),
        kind,
    };
    Some(Proposal {
        label: "Put the main stair's gate on a lever".to_string(),
        at: Some(main),
        commands: vec![plan(main, MechKind::Hatch), plan(lever, MechKind::Lever)],
        undo: vec![
            Command::CancelDesignation {
                area: Area::single(main),
            },
            Command::CancelDesignation {
                area: Area::single(lever),
            },
        ],
    })
}

/// Links a built lever beside the gate to the built hatch.
fn link_proposal(world: &World, main: Pos) -> Option<Proposal> {
    if !matches!(world.mechanisms().get(&main), Some(Mech::Hatch(_))) {
        return None;
    }
    let lever = world.mechanisms().iter().find_map(|(&at, m)| match m {
        Mech::Lever(l)
            if at.z == main.z
                && (at.x - main.x).abs() + (at.y - main.y).abs() <= GATE_REACH
                && !l.links.contains(&main) =>
        {
            Some(at)
        }
        _ => None,
    })?;
    let link = |on: bool| Command::LinkSignal {
        source: lever,
        target: main,
        on,
    };
    Some(Proposal {
        label: "Link the lever to the main stair's gate".to_string(),
        at: Some(lever),
        commands: vec![link(true)],
        undo: vec![link(false)],
    })
}

/// Spike traps on the corridor tiles behind the gate, once it is planned.
fn trap_proposal(world: &World, main: Pos) -> Option<Proposal> {
    if !world.has_hatch(main) {
        return None;
    }
    let near = |p: &Pos| (p.x - main.x).abs() + (p.y - main.y).abs() <= GATE_REACH;
    let laid = world
        .mechanisms()
        .iter()
        .map(|(&p, m)| (p, Some(m.kind())))
        .chain(world.sites.iter().map(|(&p, s)| (p, site_kind(s.piece))))
        .filter(|(p, kind)| *kind == Some(MechKind::Trap) && near(p) && p.z == main.z)
        .count();
    let want = GATE_TRAPS.checked_sub(laid).filter(|&n| n > 0)?;
    let lever = world.gate_spots(main).first().copied();
    let spots: Vec<Pos> = world
        .gate_spots(main)
        .into_iter()
        .filter(|&p| Some(p) != lever)
        .take(want)
        .collect();
    let first = *spots.first()?;
    let commands = spots
        .iter()
        .map(|&at| Command::PlanMechanism {
            area: Area::single(at),
            kind: MechKind::Trap,
        })
        .collect();
    let undo = spots
        .iter()
        .map(|&at| Command::CancelDesignation {
            area: Area::single(at),
        })
        .collect();
    Some(Proposal {
        label: "Lay spike traps behind the main stair's gate".to_string(),
        at: Some(first),
        commands,
        undo,
    })
}

fn site_kind(piece: crate::Piece) -> Option<MechKind> {
    match piece {
        crate::Piece::Mechanism(kind) => Some(kind),
        _ => None,
    }
}

impl World {
    /// Whether builders have a hatch sited or fitted at `at`.
    fn has_hatch(&self, at: Pos) -> bool {
        matches!(self.mechanisms().get(&at), Some(Mech::Hatch(_)))
            || self
                .sites
                .get(&at)
                .is_some_and(|s| s.piece == crate::Piece::Mechanism(MechKind::Hatch))
    }

    /// Floor tiles a walker reaches from the stair at `main` on its level,
    /// within [`GATE_REACH`] steps, with nothing on them, the ones in a
    /// corridor before the ones in a room, then nearest first.
    fn gate_spots(&self, main: Pos) -> Vec<Pos> {
        let mut depth: std::collections::BTreeMap<Pos, i32> = std::collections::BTreeMap::new();
        depth.insert(main, 0);
        let mut todo = std::collections::VecDeque::from([main]);
        while let Some(p) = todo.pop_front() {
            let d = depth[&p];
            if d >= GATE_REACH {
                continue;
            }
            for (dx, dy) in SIDES {
                let q = p.offset(dx, dy, 0);
                if self.map.walkable(q) && !depth.contains_key(&q) {
                    depth.insert(q, d + 1);
                    todo.push_back(q);
                }
            }
        }
        let mut spots: Vec<(bool, i32, Pos)> = depth
            .iter()
            .filter(|&(&p, _)| self.free_floor(p))
            .map(|(&p, &d)| (self.floor_sides(p) > 2, d, p))
            .collect();
        spots.sort();
        spots.into_iter().map(|(_, _, p)| p).collect()
    }

    /// A plain floor tile with no piece, job or furniture on it.
    fn free_floor(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
            && !self.job_at.contains_key(&p)
            && !self.furniture.contains_key(&p)
    }

    fn floor_sides(&self, p: Pos) -> usize {
        SIDES
            .iter()
            .filter(|&&(dx, dy)| self.map.walkable(p.offset(dx, dy, 0)))
            .count()
    }

    /// The walkable tiles beside the way in at `way`, on its level.
    fn steps_off(&self, way: Pos) -> Vec<Pos> {
        SIDES
            .iter()
            .map(|&(dx, dy)| way.offset(dx, dy, 0))
            .filter(|&p| self.map.walkable(p))
            .collect()
    }

    /// Metal in goods piles nobody has set aside.
    fn metal_in_stock(&self) -> u32 {
        self.piles
            .values()
            .filter(|p| material::is_bar(p.material))
            .map(|p| u32::from(p.amount - p.reserved))
            .sum()
    }

    /// Whether a wall site at `p` takes metal first.
    pub(super) fn prefers_metal(&self, p: Pos) -> bool {
        self.autofort.defence.metal.contains(&p)
    }

    /// Whether unreserved metal lies where a walker at `at` can fetch it.
    pub(super) fn metal_in_reach(&self, at: Pos) -> bool {
        let Some(region) = self.reach.region(&self.map, at) else {
            return false;
        };
        self.piles.iter().any(|(&p, pile)| {
            material::is_bar(pile.material)
                && pile.amount > pile.reserved
                && self.reach.region(&self.map, p) == Some(region)
        })
    }

    /// Notes or forgets what the Defence part built.
    pub(super) fn mark_defence(&mut self, closed: &[Pos], metal: &[Pos], on: bool) {
        let work = &mut self.autofort.defence;
        for &p in closed {
            if on {
                work.closed.insert(p);
            } else {
                work.closed.remove(&p);
            }
        }
        for &p in metal {
            if on {
                work.metal.insert(p);
            } else {
                work.metal.remove(&p);
            }
        }
    }
}
