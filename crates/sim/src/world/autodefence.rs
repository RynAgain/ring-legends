//! The Defence part of the auto fort: ways in, a shelter and an alert
//! that raises itself. Level 1 and up says what is missing. Level 2 sets
//! the shelter and the auto alert at once and queues what it would build;
//! level 3 builds as well. From Settle on it puts a hatch on the main
//! stair worked by a lever, and a few spike traps behind it, because the
//! first giants come before the colony fortifies. Once it is Fortifying or
//! Deep it also walls across the ways in besides the main stair.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::autodirector::Phase;
use super::autofort::{PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use super::mechanism::Mech;
use super::{CitizenId, World};
use crate::{
    Area, Cell, Command, Labors, LifeStage, MechKind, Pos, Priority, Shape, Stamp, material,
};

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
/// Tiles the walk from a shelter looks at for open sky before it gives
/// up and calls the shelter open.
const SKY_FLOOD: usize = 12_000;

const SHELTER_LABEL: &str = "No shelter: make a burrow and raise the alert by itself";
const ALERT_LABEL: &str = "The alert does not raise itself";
const SHELTER_MOVE: &str = "Shelter moves where animals cannot walk";
/// Adults who stay in the shelter whatever the party: traps and the
/// shelter do the work, hunting is the backup.
const HUNT_RESERVE: usize = 2;
/// How far from the core a giant is for the party to go after it; past
/// that it is left to the traps, not chased across the map.
const HUNT_REACH: i32 = 14;
const HUNT_LABEL: &str = "Hunt";
const HUNT_DONE: &str = "The giant is gone: hunters stand down";

/// Whether level 2 sets this proposal at once instead of queuing it.
pub(super) fn applies_at_plan(p: &Proposal) -> bool {
    p.label == SHELTER_LABEL || p.label == ALERT_LABEL || p.label.starts_with(SHELTER_MOVE)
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
    out.extend(hunt_proposal(world, core));
    let (_, sheltered) = defence_state(world);
    if !sheltered {
        out.extend(shelter_proposal(world, core, surface));
    } else if let Some(down) = shelter_down(world, core, surface) {
        out.push(down);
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
        let hatched = hatched_ways(world, surface);
        let gate = gate_proposal(world, main);
        let lever = match gate {
            None => lever_proposal(world, main, &hatched),
            Some(_) => None,
        };
        out.extend(gate);
        out.extend(lever);
        out.extend(link_proposal(world, main, &hatched));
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

/// With a giant hunting near the colony: a party of able adults take
/// hunting first, which keeps them out of the shelter to go after it
/// (see `giant_hunter`). Once it is gone they stand down.
fn hunt_proposal(world: &World, core: Pos) -> Option<Proposal> {
    let hunters = auto_hunters(world);
    let menaces = world.giant_menaces(Some((core, HUNT_REACH)));
    if menaces.is_empty() {
        return stand_down(&hunters, world, core);
    }
    let want = menaces.iter().map(|s| s.party()).sum::<usize>() + 1;
    let mut able: Vec<CitizenId> = world
        .citizens
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| {
            let c = world.citizens.get(id).expect("live");
            world.stage_of(id) == LifeStage::Adult
                && world.can_fight(id)
                && c.roles.is_empty()
                && !world.is_manual_citizen(id)
                && !hunters.contains(&id)
        })
        .collect();
    able.sort_by_key(|&id| {
        let c = world.citizens.get(id).expect("live");
        (std::cmp::Reverse(c.skills.level(Labors::HUNTING)), id)
    });
    if menaces.len() > 1 || able.len() + hunters.len() < want + HUNT_RESERVE {
        return stand_down(&hunters, world, core);
    }
    let new: Vec<CitizenId> = able
        .into_iter()
        .take(want.saturating_sub(hunters.len()))
        .collect();
    if new.is_empty() {
        return None;
    }
    let mut commands = Vec::new();
    let mut undo = Vec::new();
    for &id in &new {
        let c = world.citizens.get(id).expect("live");
        commands.push(Command::SetLaborPriority {
            citizen: id,
            labor: Labors::HUNTING,
            priority: Priority::HIGHEST,
        });
        undo.push(Command::SetLabors {
            citizen: id,
            labors: c.labors,
        });
        undo.push(Command::SetLaborPriority {
            citizen: id,
            labor: Labors::HUNTING,
            priority: c.priority(Labors::HUNTING),
        });
    }
    Some(Proposal {
        label: format!(
            "{HUNT_LABEL} the {}: {} hunters",
            menaces[0].name(),
            hunters.len() + new.len()
        ),
        at: Some(core),
        commands,
        undo,
    })
}

/// Takes the party off hunting once the giant is gone, or when too few
/// are able to match what is out there: then the shelter must do.
fn stand_down(hunters: &[CitizenId], world: &World, core: Pos) -> Option<Proposal> {
    if hunters.is_empty() {
        return None;
    }
    let mut commands = Vec::new();
    let mut undo = Vec::new();
    for &id in hunters {
        let labors = world.citizens.get(id).expect("live").labors;
        commands.push(Command::SetLabors {
            citizen: id,
            labors: labors.toggle(Labors::HUNTING),
        });
        undo.push(Command::SetLabors {
            citizen: id,
            labors,
        });
    }
    Some(Proposal {
        label: HUNT_DONE.to_string(),
        at: Some(core),
        commands,
        undo,
    })
}

/// Citizens the Defence part set to hunt first: hunting at the highest
/// priority, set by no hand.
fn auto_hunters(world: &World) -> Vec<CitizenId> {
    world
        .citizens
        .iter()
        .filter(|&(id, c)| {
            c.labors.contains(Labors::HUNTING)
                && c.priority(Labors::HUNTING) == Priority::HIGHEST
                && !world.is_manual_citizen(id)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Moves a shelter that animals can walk into from open ground to a
/// dug-out level they cannot, once there is one.
fn shelter_down(world: &World, core: Pos, surface: i32) -> Option<Proposal> {
    let id = world.alert().shelter?;
    let burrow = world.burrows().get(&id)?;
    let now = burrow.tiles.iter().map(|p| p.z).min()?;
    let z = shelter_level(world, core, surface);
    if z == now || !sky_free(world, core, z) || sky_free(world, core, now) {
        return None;
    }
    let area = Area::new(
        Pos::new(core.x - SHELTER_REACH, core.y - SHELTER_REACH, z),
        Pos::new(core.x + SHELTER_REACH, core.y + SHELTER_REACH, z),
    )
    .clamped(world.map.size())?;
    let old: Vec<Pos> = burrow.tiles.iter().copied().collect();
    let paint = |p: Pos, on: bool| Command::PaintBurrow {
        burrow: id,
        area: Area::single(p),
        on,
    };
    let mut commands: Vec<Command> = old.iter().map(|&p| paint(p, false)).collect();
    commands.push(Command::PaintBurrow {
        burrow: id,
        area,
        on: true,
    });
    let mut undo = vec![Command::PaintBurrow {
        burrow: id,
        area,
        on: false,
    }];
    undo.extend(old.iter().map(|&p| paint(p, true)));
    Some(Proposal {
        label: format!("{SHELTER_MOVE}, to level {z}"),
        at: Some(Pos::new(core.x, core.y, z)),
        commands,
        undo,
    })
}

/// The dug-out level nearest under the surface that animals cannot walk
/// to, else the nearest dug-out one, else the surface.
fn shelter_level(world: &World, core: Pos, surface: i32) -> i32 {
    let mut dug: Vec<i32> = world
        .levels_near(core)
        .into_iter()
        .filter(|&(z, walk, _)| z < surface && walk >= DUG_OUT)
        .map(|(z, _, _)| z)
        .collect();
    dug.sort_by_key(|&z| std::cmp::Reverse(z));
    dug.iter()
        .copied()
        .find(|&z| sky_free(world, core, z))
        .or_else(|| dug.first().copied())
        .unwrap_or(surface)
}

/// Whether no walk from the shelter's tiles on level `z` reaches a tile
/// open to the sky without taking a stair. Animals never take stairs, so
/// that is a shelter no animal from the surface walks into.
fn sky_free(world: &World, core: Pos, z: i32) -> bool {
    let mut todo: Vec<Pos> = (-SHELTER_REACH..=SHELTER_REACH)
        .flat_map(|dy| (-SHELTER_REACH..=SHELTER_REACH).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| Pos::new(core.x + dx, core.y + dy, z))
        .filter(|&p| world.map.walkable(p))
        .collect();
    if todo.is_empty() {
        return false;
    }
    let mut seen: BTreeSet<Pos> = todo.iter().copied().collect();
    while let Some(p) = todo.pop() {
        if seen.len() > SKY_FLOOD || world.map.top(p.x, p.y) == Some(p) {
            return false;
        }
        crate::path::for_each_step(&world.map, p, |q| {
            if (q.x, q.y) != (p.x, p.y) && seen.insert(q) {
                todo.push(q);
            }
        });
    }
    true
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
    let plan = world.plan_stamp_gapped(&stamp, at);
    if !plan.refused().is_empty() || !plan.fells().is_empty() || plan.steps().len() != beside.len()
    {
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

/// A hatch on the main stair and a lever inside the shelter, planned
/// together; the lever alone for a hatch left without one.
fn gate_proposal(world: &World, main: Pos) -> Option<Proposal> {
    if world.has_hatch(main) {
        return None;
    }
    if !world.site_ground(main, crate::Piece::Mechanism(MechKind::Hatch)) {
        return None;
    }
    let lever = world.lever_spot(main)?;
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

/// Every built or sited hatch on a way down. Not `open_ways`: that has one
/// tile for each run of stairs that touch, not always the hatched one.
fn hatched_ways(world: &World, surface: i32) -> BTreeSet<Pos> {
    let way = |p: &Pos| {
        p.z == surface - 1
            && world
                .map
                .get(*p)
                .is_some_and(|t| matches!(t.shape(), Shape::Stair | Shape::Ramp))
    };
    world
        .mechanisms()
        .keys()
        .chain(world.sites.keys())
        .copied()
        .filter(|&p| way(&p) && world.has_hatch(p))
        .collect()
}

/// The hatches no lever drives: the one on `main` first, then the `other`
/// hatched ways, any of which may have been the main stair.
fn undriven<'a>(
    world: &'a World,
    main: Pos,
    other: &'a BTreeSet<Pos>,
) -> impl Iterator<Item = Pos> + 'a {
    let driven = |at: Pos| {
        world
            .mechanisms()
            .values()
            .any(|m| matches!(m, Mech::Lever(l) if l.links.contains(&at)))
    };
    std::iter::once(main)
        .chain(other.iter().copied())
        .filter(move |&at| world.has_hatch(at) && !driven(at))
}

/// Plans a lever for a hatch no lever drives, with none waiting or unused
/// inside: the shelter moved off the first one, or it was lost.
fn lever_proposal(world: &World, main: Pos, other: &BTreeSet<Pos>) -> Option<Proposal> {
    let lever = crate::Piece::Mechanism(MechKind::Lever);
    let has_one = |p: Pos| {
        matches!(world.mechanisms().get(&p), Some(Mech::Lever(l)) if l.links.is_empty())
            || world.sites.get(&p).is_some_and(|s| s.piece == lever)
            || world
                .planned_sites
                .get(&p)
                .is_some_and(|c| c.contains(&lever))
    };
    let at = undriven(world, main, other).find_map(|hatch| {
        if world.inside_shelter(hatch).into_iter().any(has_one) {
            return None;
        }
        world.lever_spot(hatch)
    })?;
    Some(Proposal {
        label: "Put a lever for a stair's gate in the shelter".to_string(),
        at: Some(at),
        commands: vec![Command::PlanMechanism {
            area: Area::single(at),
            kind: MechKind::Lever,
        }],
        undo: vec![Command::CancelDesignation {
            area: Area::single(at),
        }],
    })
}

/// Links a built, unused lever inside the shelter to a built hatch no
/// lever drives.
fn link_proposal(world: &World, main: Pos, other: &BTreeSet<Pos>) -> Option<Proposal> {
    let (lever, hatch) = undriven(world, main, other)
        .filter(|at| matches!(world.mechanisms().get(at), Some(Mech::Hatch(_))))
        .find_map(|hatch| {
            let lever = world.inside_shelter(hatch).into_iter().find(
                |p| matches!(world.mechanisms().get(p), Some(Mech::Lever(l)) if l.links.is_empty()),
            )?;
            Some((lever, hatch))
        })?;
    let link = |on: bool| Command::LinkSignal {
        source: lever,
        target: hatch,
        on,
    };
    Some(Proposal {
        label: "Link the lever to a stair's gate".to_string(),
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
    let lever = world.lever_spot(main);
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

    /// The shelter's tiles a walker reaches from the hatch on `main`
    /// without crossing it, nearest first, corridor before room at the
    /// same distance: from the foot of the stair, and from beside the
    /// hatch when the shelter is on its level.
    fn inside_shelter(&self, main: Pos) -> Vec<Pos> {
        let Some(shelter) = self.alert.shelter.and_then(|b| self.burrows.get(&b)) else {
            return Vec::new();
        };
        let mut seeds = Vec::new();
        if shelter.tiles.iter().any(|p| p.z == main.z) {
            seeds = self.steps_off(main);
        }
        if self.map.walkable(main.down()) {
            seeds.push(main.down());
        }
        let mut depth: BTreeMap<Pos, i32> = seeds.iter().map(|&p| (p, 0)).collect();
        depth.insert(main, 0);
        let mut todo: VecDeque<Pos> = seeds.into();
        let mut found = Vec::new();
        while let Some(p) = todo.pop_front() {
            if depth.len() > FLOOD_LIMIT {
                break;
            }
            let d = depth[&p];
            if p.z <= main.z && shelter.tiles.contains(&p) {
                found.push((d, self.floor_sides(p) > 2, p));
            }
            crate::path::for_each_step(&self.map, p, |q| {
                depth.entry(q).or_insert_with(|| {
                    todo.push_back(q);
                    d + 1
                });
            });
        }
        found.sort();
        found.into_iter().map(|(.., p)| p).collect()
    }

    /// Where the gate's lever goes: inside, so those shut in can pull it.
    fn lever_spot(&self, main: Pos) -> Option<Pos> {
        self.inside_shelter(main)
            .into_iter()
            .find(|&p| self.free_floor(p))
    }

    /// Floor tiles a walker reaches from the stair at `main` on its level,
    /// within [`GATE_REACH`] steps, with nothing on them, the ones in a
    /// corridor before the ones in a room, then nearest first.
    fn gate_spots(&self, main: Pos) -> Vec<Pos> {
        let mut depth = BTreeMap::from([(main, 0)]);
        let mut todo = VecDeque::from([main]);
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
    pub(super) fn free_floor(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
            && !self.job_at.contains_key(&p)
            && !self.furniture.contains_key(&p)
            && self.tree_base_at(p).is_none()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::burrow::BurrowId;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{Area, AutoPart, Species};

    fn crew(n: i32) -> (World, Vec<CitizenId>) {
        let mut w = hall();
        let ids = (0..n).map(|i| citizen(&mut w, 10 + i, 8)).collect();
        (w, ids)
    }

    fn apply(w: &mut World, p: &Proposal) {
        for c in &p.commands {
            w.apply(c.clone());
        }
    }

    #[test]
    fn a_giant_near_the_colony_makes_a_hunting_party_that_stands_down_after() {
        let (mut w, ids) = crew(7);
        let core = w.colony_core().expect("a colony");
        assert!(hunt_proposal(&w, core).is_none(), "no giant, no hunt");
        w.spawn_animal(Pos::new(14, 8, Z), Species::DireWolf, false);
        assert_eq!(w.giant_menace(), Some(Species::DireWolf));
        let p = hunt_proposal(&w, core).expect("a party");
        assert!(p.label.starts_with(HUNT_LABEL), "{}", p.label);
        apply(&mut w, &p);
        let hunters = auto_hunters(&w);
        assert_eq!(hunters.len(), Species::DireWolf.party() + 1);
        assert!(hunters.iter().all(|h| ids.contains(h)));
        assert!(
            hunt_proposal(&w, core).is_none(),
            "a full party asks for no more"
        );
        let beast = w.animals.iter().next().expect("the wolf").0;
        w.animals.remove(beast);
        let done = hunt_proposal(&w, core).expect("stand down");
        assert_eq!(done.label, HUNT_DONE);
        apply(&mut w, &done);
        assert!(auto_hunters(&w).is_empty());
        assert!(hunt_proposal(&w, core).is_none());
    }

    #[test]
    fn a_hunting_party_is_only_able_adults_the_player_has_not_set() {
        let (mut w, ids) = crew(6);
        let core = w.colony_core().expect("a colony");
        w.spawn_animal(Pos::new(14, 8, Z), Species::DireWolf, false);
        w.submit(Command::SetLaborPriority {
            citizen: ids[0],
            labor: Labors::HUNTING,
            priority: Priority::HIGHEST,
        });
        w.apply_pending();
        assert!(w.is_manual_citizen(ids[0]));
        assert!(auto_hunters(&w).is_empty());
        let p = hunt_proposal(&w, core).expect("a party");
        apply(&mut w, &p);
        assert!(!auto_hunters(&w).contains(&ids[0]));
    }

    #[test]
    fn no_party_goes_out_that_is_too_small_for_the_giants_about() {
        let (mut w, _) = crew(5);
        let core = w.colony_core().expect("a colony");
        w.spawn_animal(Pos::new(14, 8, Z), Species::DireWolf, false);
        let p = hunt_proposal(&w, core).expect("a party");
        apply(&mut w, &p);
        assert_eq!(auto_hunters(&w).len(), 3);
        w.spawn_animal(Pos::new(15, 8, Z), Species::DireWolf, false);
        let p = hunt_proposal(&w, core).expect("too few now");
        assert_eq!(p.label, HUNT_DONE);
        apply(&mut w, &p);
        assert!(auto_hunters(&w).is_empty());
        assert!(hunt_proposal(&w, core).is_none(), "the shelter does it");
    }

    #[test]
    fn a_way_in_is_not_walled_off_at_the_cost_of_a_tree() {
        let mut w = World::new(crate::Map::layered(1, 1, 1, Z, &mut crate::Rng::new(3)));
        let (main, way) = (Pos::new(2, 2, Z), Pos::new(8, 8, Z));
        assert!(close_one(&w, main, way).is_some(), "open ground");
        w.plant_tree(way.offset(1, 0, 0), true);
        assert!(w.trees.contains_key(&way.offset(1, 0, 0)));
        assert!(close_one(&w, main, way).is_none());
    }

    /// The hall's upper floor is open ground; its lower floor is dug out,
    /// joined to it by one stair, with the shelter on the open floor.
    fn shelter_above() -> (World, BurrowId) {
        let mut w = hall();
        let up = Z + 1;
        for z in up + 1..w.map.size().2 {
            for y in 0..16 {
                for x in 0..40 {
                    w.map.set(
                        Pos::new(x, y, z),
                        crate::Tile::new(crate::material::AIR, crate::Shape::Open),
                    );
                }
            }
        }
        for z in [Z, up] {
            w.map.set(
                Pos::new(30, 12, z),
                crate::Tile::new(crate::material::STONE, crate::Shape::Stair),
            );
        }
        w.reach.rebuild(&w.map);
        for i in 0..3 {
            w.add_citizen(Pos::new(10 + i, 8, up), None);
        }
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(8, 6, up), Pos::new(12, 10, up)),
            on: true,
        });
        w.submit(Command::SetShelter {
            shelter: Some(burrow),
        });
        w.apply_pending();
        (w, burrow)
    }

    #[test]
    fn a_shelter_on_open_ground_moves_down_to_a_level_animals_cannot_walk_to() {
        let (mut w, burrow) = shelter_above();
        let core = w.colony_core().expect("a colony");
        let surface = w.colony_surface().expect("a surface");
        assert_eq!(surface, Z + 1);
        assert!(!sky_free(&w, core, surface));
        assert!(sky_free(&w, core, Z));
        let p = shelter_down(&w, core, surface).expect("a move");
        assert!(applies_at_plan(&p));
        apply(&mut w, &p);
        let tiles = &w.burrows()[&burrow].tiles;
        assert!(!tiles.is_empty() && tiles.iter().all(|t| t.z == Z));
        assert!(
            shelter_down(&w, core, surface).is_none(),
            "once down it stays"
        );
        for c in &p.undo {
            w.apply(c.clone());
        }
        assert!(w.burrows()[&burrow].tiles.iter().all(|t| t.z == Z + 1));
    }

    #[test]
    fn a_shelter_stays_put_where_there_is_no_dug_out_level() {
        let (mut w, _) = shelter_above();
        let core = w.colony_core().expect("a colony");
        let surface = w.colony_surface().expect("a surface");
        for x in 0..40 {
            for y in 0..16 {
                w.map.set(
                    Pos::new(x, y, Z),
                    crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
                );
            }
        }
        assert!(shelter_down(&w, core, surface).is_none());
    }

    /// Rooms on z 3 to 6 down one stair at (4, 2), the hatch's tile at z 6,
    /// with the whole of level `z` as the shelter.
    fn stairwell(z: i32) -> (World, Pos) {
        stairwells(z, &[(4, 2)])
    }

    /// `stairwell`, with a stair at each of `stairs`; the first is returned.
    fn stairwells(z: i32, stairs: &[(i32, i32)]) -> (World, Pos) {
        let mut map = crate::Map::new(1, 1, 1, crate::Tile::new(material::STONE, Shape::Wall));
        for level in 3..7 {
            for y in 0..5 {
                for x in 0..8 {
                    map.set(
                        Pos::new(x, y, level),
                        crate::Tile::new(material::STONE, Shape::Floor),
                    );
                }
            }
            for &(x, y) in stairs {
                map.set(
                    Pos::new(x, y, level),
                    crate::Tile::new(material::STONE, Shape::Stair),
                );
            }
        }
        map.reveal_from((3..7).map(|z| Pos::new(0, 0, z)));
        let mut w = World::new(map);
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(0, 0, z), Pos::new(7, 4, z)),
            on: true,
        });
        w.submit(Command::SetShelter {
            shelter: Some(burrow),
        });
        w.apply_pending();
        (w, Pos::new(stairs[0].0, stairs[0].1, 6))
    }

    fn build(w: &mut World, at: Pos, kind: MechKind) {
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind,
        });
        w.apply_pending();
    }

    fn linked(w: &mut World, main: Pos) {
        let p = link_proposal(w, main, &BTreeSet::new()).expect("a lever to link");
        apply(w, &p);
        w.apply_pending();
    }

    #[test]
    fn the_gate_lever_is_reached_from_the_shelter_with_the_hatch_shut() {
        for z in [5, 4, 6] {
            let (mut w, main) = stairwell(z);
            let p = gate_proposal(&w, main).expect("a gate");
            let Command::PlanMechanism { area, .. } = p.commands[1] else {
                panic!("no lever: {:?}", p.commands);
            };
            let lever = area.positions().next().expect("one tile");
            assert_eq!(lever.z, z);
            build(&mut w, main, MechKind::Hatch);
            build(&mut w, lever, MechKind::Lever);
            linked(&mut w, main);
            assert!(
                link_proposal(&w, main, &BTreeSet::new()).is_none(),
                "one lever inside"
            );
            w.pull_lever(lever);
            assert!(w.barred(main));
            let region = |p| w.reach.region(&w.map, p).expect("open");
            assert_eq!(region(lever), region(Pos::new(0, 0, z)), "shelter z {z}");
        }
    }

    /// Moves the shelter's paint from level `from` to level `to`.
    fn move_shelter(w: &mut World, from: i32, to: i32) {
        let burrow = w.alert.shelter.expect("set");
        for (z, on) in [(from, false), (to, true)] {
            w.submit(Command::PaintBurrow {
                burrow,
                area: Area::new(Pos::new(0, 0, z), Pos::new(7, 4, z)),
                on,
            });
        }
        w.apply_pending();
    }

    /// The level of the one lever `p` plans.
    fn lever_level(p: &Proposal) -> i32 {
        let [Command::PlanMechanism { area, kind }] = p.commands[..] else {
            panic!("not one piece: {:?}", p.commands);
        };
        assert_eq!(kind, MechKind::Lever);
        area.min().z
    }

    #[test]
    fn a_hatch_with_no_lever_inside_gets_one_and_a_linked_one_stays_alone() {
        let (mut w, main) = stairwell(5);
        build(&mut w, main, MechKind::Hatch);
        build(&mut w, main.offset(1, 0, 0), MechKind::Lever);
        assert!(
            link_proposal(&w, main, &BTreeSet::new()).is_none(),
            "not inside"
        );
        assert!(gate_proposal(&w, main).is_none(), "a hatch is there");
        let p = lever_proposal(&w, main, &BTreeSet::new()).expect("a lever");
        assert_eq!(lever_level(&p), 5);
        apply(&mut w, &p);
        w.apply_pending();
        assert!(
            lever_proposal(&w, main, &BTreeSet::new()).is_none(),
            "one is waiting"
        );
        move_shelter(&mut w, 5, 3);
        let p = lever_proposal(&w, main, &BTreeSet::new()).expect("the shelter left it");
        assert_eq!(lever_level(&p), 3);
        let at = p.at.expect("a tile");
        build(&mut w, at, MechKind::Lever);
        assert!(
            lever_proposal(&w, main, &BTreeSet::new()).is_none(),
            "one is unused"
        );
        linked(&mut w, main);
        move_shelter(&mut w, 3, 4);
        assert!(
            lever_proposal(&w, main, &BTreeSet::new()).is_none(),
            "a lever drives it"
        );
    }

    /// What `link_proposal` links: the lever and the hatch.
    fn link_of(w: &World, main: Pos, other: &BTreeSet<Pos>) -> Option<(Pos, Pos)> {
        match link_proposal(w, main, other)?.commands[..] {
            [Command::LinkSignal { source, target, .. }] => Some((source, target)),
            ref c => panic!("not one link: {c:?}"),
        }
    }

    #[test]
    fn a_hatch_left_behind_when_the_main_stair_moves_still_gets_its_lever() {
        let (mut w, old) = stairwells(5, &[(1, 2), (6, 2)]);
        let main = Pos::new(6, 2, 6);
        build(&mut w, old, MechKind::Hatch);
        assert!(
            lever_proposal(&w, main, &BTreeSet::new()).is_none(),
            "not a way"
        );
        let p = lever_proposal(&w, main, &BTreeSet::from([old])).expect("a lever");
        let at = p.at.expect("a tile");
        build(&mut w, at, MechKind::Lever);
        assert_eq!(link_of(&w, main, &BTreeSet::new()), None);
        assert_eq!(link_of(&w, main, &BTreeSet::from([old])), Some((at, old)));
    }

    #[test]
    fn two_hatches_with_no_lever_are_finished_one_after_the_other() {
        let (mut w, main) = stairwells(5, &[(1, 2), (6, 2)]);
        let other = BTreeSet::from([Pos::new(6, 2, 6)]);
        build(&mut w, main, MechKind::Hatch);
        build(&mut w, Pos::new(6, 2, 6), MechKind::Hatch);
        for hatch in [main, Pos::new(6, 2, 6)] {
            let p = lever_proposal(&w, main, &other).expect("a lever");
            apply(&mut w, &p);
            w.apply_pending();
            assert!(lever_proposal(&w, main, &other).is_none(), "one at a time");
            let at = p.at.expect("a tile");
            w.sites.remove(&at);
            w.planned_sites.remove(&at);
            build(&mut w, at, MechKind::Lever);
            assert_eq!(link_of(&w, main, &other), Some((at, hatch)));
            let p = link_proposal(&w, main, &other).expect("a link");
            apply(&mut w, &p);
            w.apply_pending();
        }
        assert!(lever_proposal(&w, main, &other).is_none(), "both driven");
        assert_eq!(link_of(&w, main, &other), None);
    }

    #[test]
    fn a_players_gate_on_another_way_is_left_alone_and_the_main_stair_gets_its_own() {
        let (mut w, main) = stairwells(5, &[(1, 2), (6, 2)]);
        let other = BTreeSet::from([Pos::new(6, 2, 6)]);
        let theirs = Pos::new(6, 4, 5);
        build(&mut w, Pos::new(6, 2, 6), MechKind::Hatch);
        build(&mut w, theirs, MechKind::Lever);
        w.submit(Command::LinkSignal {
            source: theirs,
            target: Pos::new(6, 2, 6),
            on: true,
        });
        w.apply_pending();
        assert!(
            lever_proposal(&w, main, &other).is_none(),
            "theirs is driven"
        );
        assert_eq!(link_of(&w, main, &other), None);
        let p = gate_proposal(&w, main).expect("a gate");
        assert_eq!(p.commands.len(), 2, "a hatch and its lever");
    }

    #[test]
    fn no_gate_is_planned_without_a_free_tile_inside() {
        let (mut w, main) = stairwell(5);
        for y in 0..5 {
            for x in 0..8 {
                let p = Pos::new(x, y, 5);
                if p != main.down() {
                    w.furniture.insert(p, crate::world::Furniture::Bed);
                }
            }
        }
        assert!(gate_proposal(&w, main).is_none());
        let (mut w, main) = stairwell(5);
        w.submit(Command::SetShelter { shelter: None });
        w.apply_pending();
        assert!(gate_proposal(&w, main).is_none(), "no shelter");
    }

    #[test]
    fn a_pass_links_a_hatch_with_no_lever_whichever_stair_is_the_main_one() {
        let (mut w, _) = stairwells(5, &[(1, 2), (6, 2), (7, 2)]);
        // The last stair touches the second, which stands for both.
        let (one, two) = (Pos::new(1, 2, 5), Pos::new(7, 2, 5));
        for y in 0..3 {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(0, y, 6),
            });
        }
        build(&mut w, one, MechKind::Hatch);
        build(&mut w, two, MechKind::Hatch);
        let (used, spare) = (Pos::new(2, 0, 5), Pos::new(3, 0, 5));
        build(&mut w, used, MechKind::Lever);
        build(&mut w, spare, MechKind::Lever);
        w.set_auto_phase_for_tests(Phase::Fortify);
        for (driven, free) in [(one, two), (two, one)] {
            let link = |on| Command::LinkSignal {
                source: used,
                target: driven,
                on,
            };
            w.submit(link(true));
            w.apply_pending();
            let out = plan_defence(&w, &PartCfg::new(AutoPart::Defence));
            let want = Command::LinkSignal {
                source: spare,
                target: free,
                on: true,
            };
            assert!(
                out.iter().any(|p| p.commands.contains(&want)),
                "the hatch at {free:?}: {out:?}"
            );
            w.submit(link(false));
            w.apply_pending();
        }
    }
}
