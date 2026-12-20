//! The burrow and district rows.

use super::*;

/// The alert, new burrow, then each burrow with its size, a shelter
/// button and a remove button, then each citizen with the burrow they
/// are held to.
pub(crate) fn burrow_rows(
    world: &World,
    picked: Option<u32>,
    typed: Option<&str>,
) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Burrows (F7)".to_string())]];
    rows.extend(alert_rows(world));
    rows.push(vec![(Some(Action::NewBurrow), "New burrow".to_string())]);
    let current = current_burrow(world, picked);
    for (&id, b) in world.burrows() {
        let mark = if current == Some(id) { "> " } else { "" };
        rows.push(vec![
            (
                Some(Action::PickBurrow(id)),
                format!("{mark}{}: {} tiles", world.district_name(id), b.tiles.len()),
            ),
            (
                Some(Action::PickShelter(id)),
                if world.alert().shelter == Some(id) {
                    "Shelter *".to_string()
                } else {
                    "Shelter".to_string()
                },
            ),
            (Some(Action::RemoveBurrow(id)), "Remove".to_string()),
        ]);
        if current == Some(id) {
            rows.extend(district_rows(world, id, typed));
        }
    }
    let mut all: Vec<_> = world.citizens().iter().collect();
    all.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in all {
        let held = c
            .burrow
            .map_or("no burrow".to_string(), |b| world.district_name(b));
        rows.push(vec![
            (Some(Action::SelectCitizen(id)), hud::citizen_name(world, c)),
            (Some(Action::CycleBurrow(id)), held),
        ]);
    }
    rows
}

/// The name field, housing, spare beds and member count of one district.
pub(crate) fn district_rows(world: &World, id: u32, typed: Option<&str>) -> Vec<PanelRow> {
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
        vec![(
            Some(Action::Edit(Field::BurrowName)),
            format!("Name: {name}"),
        )],
        vec![(
            Some(Action::District(District::Housing(id))),
            format!("Housing: {housing}"),
        )],
        vec![
            (None, format!("Spare beds {}", b.spare_beds)),
            (
                Some(Action::District(District::SpareDown(id))),
                "-".to_string(),
            ),
            (
                Some(Action::District(District::SpareUp(id))),
                "+".to_string(),
            ),
        ],
        vec![(None, format!("Members {members}"))],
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
