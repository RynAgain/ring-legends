//! The burrow and district rows.

use super::*;
use crate::ui::{Block, Cell, Page, Tone, widgets};

/// The alert, new burrow, then each burrow with its size, a shelter
/// button and a remove button, then each citizen with the burrow they
/// are held to.
pub(crate) fn burrow_page(world: &World, picked: Option<u32>, typed: Option<&str>) -> Page {
    let mut blocks = vec![Block::Header(Cell::text("Burrows (F7)"))];
    blocks.extend(
        alert_rows(world)
            .into_iter()
            .map(|row| Block::Line(widgets::cells(row))),
    );
    blocks.push(Block::Line(vec![widgets::button(
        "New burrow",
        Action::NewBurrow,
    )]));
    let current = current_burrow(world, picked);
    for (&id, b) in world.burrows() {
        let mark = if current == Some(id) { "> " } else { "" };
        let shelter = if world.alert().shelter == Some(id) {
            "Shelter *"
        } else {
            "Shelter"
        };
        blocks.push(widgets::table(
            &[("", 210.0), ("", 90.0), ("", 70.0)],
            vec![widgets::row(vec![
                Cell::new(
                    Some(Action::PickBurrow(id)),
                    format!("{mark}{}: {} tiles", world.district_name(id), b.tiles.len()),
                )
                .tone(if current == Some(id) {
                    Tone::Good
                } else {
                    Tone::Normal
                }),
                Cell::new(Some(Action::PickShelter(id)), shelter),
                Cell::new(Some(Action::RemoveBurrow(id)), "Remove"),
            ])],
        ));
        if current == Some(id) {
            blocks.extend(district_blocks(world, id, typed));
        }
    }
    let mut all: Vec<_> = world.citizens().iter().collect();
    all.sort_by_key(|(_, c)| c.arrived);
    let held = all
        .into_iter()
        .map(|(id, c)| {
            let burrow = c
                .burrow
                .map_or("no burrow".to_string(), |b| world.district_name(b));
            widgets::row(vec![
                Cell::new(Some(Action::SelectCitizen(id)), hud::citizen_name(world, c)),
                Cell::new(Some(Action::CycleBurrow(id)), burrow),
            ])
        })
        .collect();
    blocks.push(widgets::table(&[("", 190.0), ("", 150.0)], held));
    Page { blocks }
}

pub(crate) fn burrow_rows(
    world: &World,
    picked: Option<u32>,
    typed: Option<&str>,
) -> Vec<PanelRow> {
    burrow_page(world, picked, typed).flatten()
}

/// The name field, housing, spare beds and member count of one district.
fn district_blocks(world: &World, id: u32, typed: Option<&str>) -> Vec<Block> {
    let Some(b) = world.burrows().get(&id) else {
        return Vec::new();
    };
    let name = typed.map_or_else(|| world.district_name(id), |t| format!("{t}_"));
    let housing = b.housing.as_ref().map_or("colony's", housing_name);
    let members = world
        .citizens()
        .iter()
        .filter(|(_, c)| c.burrow == Some(id))
        .count();
    vec![
        Block::Line(vec![widgets::button(
            &format!("Name: {name}"),
            Action::Edit(Field::BurrowName),
        )]),
        Block::Line(vec![widgets::button(
            &format!("Housing: {housing}"),
            Action::District(District::Housing(id)),
        )]),
        widgets::stepper(
            &format!("Spare beds {}", b.spare_beds),
            Action::District(District::SpareDown(id)),
            Action::District(District::SpareUp(id)),
        ),
        Block::Note(format!("Members {members}"), Tone::Dim),
    ]
}

/// The command a click on a district row makes.
pub(crate) fn district_command(world: &World, edit: District) -> Option<Command> {
    match edit {
        District::Housing(burrow) => {
            let now = world.burrows().get(&burrow)?.housing.as_ref();
            let next = match now {
                None => Some(0),
                Some(h) => Some(housing_index(h) + 1).filter(|&i| i < HOUSING.len()),
            };
            Some(Command::SetBurrowHousing {
                burrow,
                housing: next.map(|i| housing(HOUSING[i].0)),
            })
        }
        District::SpareUp(burrow) | District::SpareDown(burrow) => {
            let now = world.burrows().get(&burrow)?.spare_beds;
            let spare = if matches!(edit, District::SpareUp(_)) {
                now.saturating_add(1)
            } else {
                now.saturating_sub(1)
            };
            Some(Command::SetBurrowSpare { burrow, spare })
        }
    }
}

/// The burrow the tools paint: the one picked, else the newest.
pub(crate) fn current_burrow(world: &World, picked: Option<u32>) -> Option<u32> {
    picked
        .filter(|b| world.burrows().contains_key(b))
        .or_else(|| world.burrows().keys().next_back().copied())
}

pub(crate) fn burrow_lines(world: &World) -> Vec<(Option<Action>, String)> {
    burrow_rows(world, None, None)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}
