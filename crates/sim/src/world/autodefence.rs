//! The Defence part of the auto fort: ways in, a shelter and an alert
//! that raises itself. Level 1 and up says what is missing; 2 queues a
//! shelter and the auto alert, 3 sets them. Building walls and a gate is
//! not here yet.

use super::World;
use super::autofort::{PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use crate::{Area, Command, Pos, Shape};

/// Tiles of the colony's windows beside the core the shelter covers.
const SHELTER_REACH: i32 = 8;
/// Walkable tiles a level needs to count as dug out.
const DUG_OUT: usize = 6;

/// Ways down from the surface, and whether a shelter with tiles is set.
pub(super) fn defence_state(world: &World) -> (usize, bool) {
    let sheltered = world
        .alert()
        .shelter
        .and_then(|b| world.burrows().get(&b))
        .is_some_and(|b| !b.tiles.is_empty());
    let ways = match (world.colony_core(), world.colony_surface()) {
        (Some(core), Some(surface)) => entrances(world, core, surface).len(),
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

/// What is missing from the colony's defence.
pub(super) fn plan_defence(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let (Some(core), Some(surface)) = (world.colony_core(), world.colony_surface()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let ways = entrances(world, core, surface);
    if let Some(&extra) = ways.get(1) {
        let text = format!("{} ways in besides the main stair", ways.len() - 1);
        out.push(advice(text, Some(extra)));
    }
    let (_, sheltered) = defence_state(world);
    if !sheltered {
        out.extend(shelter_proposal(world, core, surface));
    } else if !world.alert().auto {
        out.push(Proposal {
            label: "The alert does not raise itself".to_string(),
            at: Some(core),
            commands: vec![Command::SetAlertAuto { on: true }],
            undo: vec![Command::SetAlertAuto { on: false }],
        });
    }
    out
}

/// A burrow to shelter in and the alert on auto. An existing burrow with
/// tiles is used; else one is made under the surface beside the core.
fn shelter_proposal(world: &World, core: Pos, surface: i32) -> Option<Proposal> {
    let label = "No shelter: make a burrow and raise the alert by itself".to_string();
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
