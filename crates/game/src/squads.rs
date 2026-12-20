//! The squads panel: squads and who is in them, loadout, schedule,
//! orders and war animals. Everything is a click; orders and stations
//! are given by clicking a tile once the tool is chosen.

use sim::{AnimalId, Command, Order, Schedule, Slot, Squad, World, slot_name};

use crate::{Action, PanelRow};

/// Where the squad tool sends a click on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    /// Order the squad to kill the raider there, or move to the tile.
    Order,
    /// Make the tile the squad's station.
    Station,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Off,
    Train,
    Patrol,
}

/// One click in the squads panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    New,
    Pick(usize),
    Remove,
    Join(sim::CitizenId),
    Leave(sim::CitizenId),
    Loadout(Slot),
    Schedule(Pick),
    EquipAll,
    ClearOrder,
    Animal(AnimalId),
}

/// The squad the panel shows: the one picked, else the first.
pub fn current(world: &World, picked: Option<usize>) -> Option<usize> {
    picked
        .filter(|&i| i < world.squads().len())
        .or_else(|| (!world.squads().is_empty()).then_some(0))
}

/// The order a click makes, if it makes one.
pub fn command(
    world: &World,
    picked: Option<usize>,
    burrow: Option<u32>,
    edit: Edit,
) -> Option<Command> {
    if edit == Edit::New {
        return Some(Command::AddSquad);
    }
    let squad = current(world, picked)?;
    let s = &world.squads()[squad];
    let id = squad as u32;
    Some(match edit {
        Edit::New | Edit::Pick(_) => return None,
        Edit::Remove => Command::RemoveSquad { squad: id },
        Edit::Join(citizen) => Command::JoinSquad { squad: id, citizen },
        Edit::Leave(citizen) => Command::LeaveSquad { citizen },
        Edit::Loadout(slot) => Command::SetLoadout {
            squad: id,
            slot,
            want: s.loadout[slot_index(slot)].next(slot),
        },
        Edit::Schedule(pick) => Command::SetSchedule {
            squad: id,
            schedule: match pick {
                Pick::Off => Schedule::Off,
                Pick::Train => Schedule::Train,
                Pick::Patrol => Schedule::Patrol(
                    burrow
                        .filter(|b| world.burrows().contains_key(b))
                        .or_else(|| world.burrows().keys().next().copied())?,
                ),
            },
        },
        Edit::EquipAll => Command::EquipSquad { squad: id },
        Edit::ClearOrder => Command::OrderSquad {
            squad: id,
            order: None,
        },
        Edit::Animal(animal) => Command::SquadAnimal {
            squad: id,
            animal,
            on: !s.animals.contains(&animal),
        },
    })
}

fn slot_index(slot: Slot) -> usize {
    sim::SLOTS
        .iter()
        .position(|&s| s == slot)
        .expect("a loadout slot")
}

fn schedule_text(world: &World, s: &Squad) -> String {
    match s.schedule {
        Schedule::Off => "Off".to_string(),
        Schedule::Train => "Train".to_string(),
        Schedule::Patrol(b) if world.burrows().contains_key(&b) => {
            format!("Patrol burrow {}", b + 1)
        }
        Schedule::Patrol(_) => "Patrol".to_string(),
        Schedule::Station(p) => format!("Station {},{}", p.x, p.y),
    }
}

fn order_text(s: &Squad) -> String {
    match s.order {
        None => "none".to_string(),
        Some(Order::Kill(_)) => "Kill".to_string(),
        Some(Order::Move(p)) => format!("Move {},{}", p.x, p.y),
    }
}

/// Squads with a new button, then the picked squad's name, loadout,
/// schedule, order, animals and every adult citizen to add or remove.
pub fn rows(world: &World, picked: Option<usize>, typed: Option<&str>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Squads (7)".to_string())]];
    rows.push(vec![(
        Some(Action::Squad(Edit::New)),
        "New squad".to_string(),
    )]);
    let cur = current(world, picked);
    for (i, s) in world.squads().iter().enumerate() {
        let mark = if cur == Some(i) { "> " } else { "" };
        rows.push(vec![(
            Some(Action::Squad(Edit::Pick(i))),
            format!("{mark}{}: {} members", s.name, s.members.len()),
        )]);
    }
    let Some(squad) = cur else {
        return rows;
    };
    let s = &world.squads()[squad];
    let name = typed.map_or_else(|| s.name.clone(), |t| format!("{t}_"));
    rows.push(vec![
        (
            Some(Action::Edit(crate::Field::SquadName)),
            format!("Name: {name}"),
        ),
        (
            Some(Action::Squad(Edit::Remove)),
            "Remove squad".to_string(),
        ),
    ]);
    for &slot in &sim::SLOTS {
        rows.push(vec![(
            Some(Action::Squad(Edit::Loadout(slot))),
            format!(
                "{}: {}",
                slot_name(slot),
                s.loadout[slot_index(slot)].name()
            ),
        )]);
    }
    rows.push(vec![(
        Some(Action::Squad(Edit::EquipAll)),
        "Equip all".to_string(),
    )]);
    let on = |pick: Pick| match (pick, s.schedule) {
        (Pick::Off, Schedule::Off) | (Pick::Train, Schedule::Train) => "*",
        (Pick::Patrol, Schedule::Patrol(_)) => "*",
        _ => "",
    };
    rows.push(vec![
        (
            Some(Action::Squad(Edit::Schedule(Pick::Off))),
            format!("Off{}", on(Pick::Off)),
        ),
        (
            Some(Action::Squad(Edit::Schedule(Pick::Train))),
            format!("Train{}", on(Pick::Train)),
        ),
        (
            Some(Action::Squad(Edit::Schedule(Pick::Patrol))),
            format!("Patrol{}", on(Pick::Patrol)),
        ),
        (
            Some(Action::Tool(crate::Tool::Squad(Aim::Station))),
            "Station".to_string(),
        ),
    ]);
    rows.push(vec![(
        None,
        format!("Schedule: {}", schedule_text(world, s)),
    )]);
    rows.push(vec![
        (
            Some(Action::Tool(crate::Tool::Squad(Aim::Order))),
            format!("Order: {}", order_text(s)),
        ),
        (
            Some(Action::Squad(Edit::ClearOrder)),
            "Clear order".to_string(),
        ),
    ]);
    for (id, a) in world.animals().iter().filter(|(_, a)| a.tame()).take(12) {
        let mark = if s.animals.contains(&id) { "* " } else { "" };
        rows.push(vec![(
            Some(Action::Squad(Edit::Animal(id))),
            format!("{mark}{} ({},{})", a.species.name(), a.pos.x, a.pos.y),
        )]);
    }
    let mut adults: Vec<_> = world
        .citizens()
        .iter()
        .filter(|&(id, _)| world.stage_of(id) == sim::LifeStage::Adult)
        .collect();
    adults.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in adults {
        let name = crate::hud::citizen_name(world, c);
        let cell = match world.squad_of(id) {
            _ if world.is_keeper(id) => (None, "Keeper: no fighting".to_string()),
            Some(i) if i == squad => (Some(Action::Squad(Edit::Leave(id))), "Leave".to_string()),
            Some(i) => (
                Some(Action::Squad(Edit::Join(id))),
                format!("From {}", world.squads()[i].name),
            ),
            None => (Some(Action::Squad(Edit::Join(id))), "Join".to_string()),
        };
        rows.push(vec![(Some(Action::SelectCitizen(id)), name), cell]);
    }
    rows
}
