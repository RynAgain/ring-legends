//! The squads panel: squads and who is in them, loadout, schedule,
//! orders and war animals. Everything is a click; orders and stations
//! are given by clicking a tile once the tool is chosen.

use sim::{AnimalId, Command, Order, Schedule, Slot, Squad, World, slot_name};

use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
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
pub fn page(world: &World, picked: Option<usize>, typed: Option<&str>) -> Page {
    let mut blocks = vec![
        Block::Header(Cell::text("Squads (7)")),
        Block::Line(vec![widgets::button("New squad", Action::Squad(Edit::New))]),
    ];
    let cur = current(world, picked);
    let list = world
        .squads()
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mark = if cur == Some(i) { "> " } else { "" };
            let mut row = widgets::pick_row(
                Action::Squad(Edit::Pick(i)),
                format!("{mark}{}: {} members", s.name, s.members.len()),
            );
            if cur == Some(i) {
                row.cells[0].tone = Tone::Good;
            }
            row
        })
        .collect();
    blocks.push(widgets::table(&[("", 460.0)], list));
    if let Some(squad) = cur {
        blocks.extend(detail(world, squad, typed));
    }
    Page { blocks }
}

fn detail(world: &World, squad: usize, typed: Option<&str>) -> Vec<Block> {
    let s = &world.squads()[squad];
    let name = typed.map_or_else(|| s.name.clone(), |t| format!("{t}_"));
    let mut blocks = vec![Block::Buttons(vec![
        widgets::button(
            &format!("Name: {name}"),
            Action::Edit(crate::Field::SquadName),
        ),
        widgets::button("Remove squad", Action::Squad(Edit::Remove)),
    ])];
    let loadout = sim::SLOTS
        .iter()
        .map(|&slot| {
            widgets::pick_row(
                Action::Squad(Edit::Loadout(slot)),
                format!(
                    "{}: {}",
                    slot_name(slot),
                    s.loadout[slot_index(slot)].name()
                ),
            )
        })
        .collect();
    blocks.push(widgets::table(&[("", 300.0)], loadout));
    blocks.push(Block::Line(vec![widgets::button(
        "Equip all",
        Action::Squad(Edit::EquipAll),
    )]));
    let on = |pick: Pick| match (pick, s.schedule) {
        (Pick::Off, Schedule::Off) | (Pick::Train, Schedule::Train) => "*",
        (Pick::Patrol, Schedule::Patrol(_)) => "*",
        _ => "",
    };
    blocks.push(Block::Buttons(vec![
        widgets::button(
            &format!("Off{}", on(Pick::Off)),
            Action::Squad(Edit::Schedule(Pick::Off)),
        ),
        widgets::button(
            &format!("Train{}", on(Pick::Train)),
            Action::Squad(Edit::Schedule(Pick::Train)),
        ),
        widgets::button(
            &format!("Patrol{}", on(Pick::Patrol)),
            Action::Squad(Edit::Schedule(Pick::Patrol)),
        ),
        widgets::button("Station", Action::Tool(crate::Tool::Squad(Aim::Station))),
    ]));
    blocks.push(Block::Note(
        format!("Schedule: {}", schedule_text(world, s)),
        Tone::Dim,
    ));
    blocks.push(Block::Buttons(vec![
        widgets::button(
            &format!("Order: {}", order_text(s)),
            Action::Tool(crate::Tool::Squad(Aim::Order)),
        ),
        widgets::button("Clear order", Action::Squad(Edit::ClearOrder)),
    ]));
    let animals = world
        .animals()
        .iter()
        .filter(|(_, a)| a.tame())
        .take(12)
        .map(|(id, a)| {
            let mark = if s.animals.contains(&id) { "* " } else { "" };
            widgets::pick_row(
                Action::Squad(Edit::Animal(id)),
                format!("{mark}{} ({},{})", a.species.name(), a.pos.x, a.pos.y),
            )
        })
        .collect();
    blocks.push(widgets::table(&[("", 300.0)], animals));
    blocks.push(widgets::table(
        &[("", 190.0), ("", 150.0)],
        adult_rows(world, squad),
    ));
    blocks
}

/// Every adult, with the click that adds them to the squad or lets them go.
fn adult_rows(world: &World, squad: usize) -> Vec<Row> {
    let mut adults: Vec<_> = world
        .citizens()
        .iter()
        .filter(|&(id, _)| world.stage_of(id) == sim::LifeStage::Adult)
        .collect();
    adults.sort_by_key(|(_, c)| c.arrived);
    adults
        .into_iter()
        .map(|(id, c)| {
            let name = crate::hud::citizen_name(world, c);
            let (action, label) = match world.squad_of(id) {
                _ if world.is_keeper(id) => (None, "Keeper: no fighting".to_string()),
                Some(i) if i == squad => {
                    (Some(Action::Squad(Edit::Leave(id))), "Leave".to_string())
                }
                Some(i) => (
                    Some(Action::Squad(Edit::Join(id))),
                    format!("From {}", world.squads()[i].name),
                ),
                None => (Some(Action::Squad(Edit::Join(id))), "Join".to_string()),
            };
            widgets::row(vec![
                Cell::new(Some(Action::SelectCitizen(id)), name),
                Cell::new(action, label),
            ])
        })
        .collect()
}

pub fn rows(world: &World, picked: Option<usize>, typed: Option<&str>) -> Vec<PanelRow> {
    page(world, picked, typed).flatten()
}
