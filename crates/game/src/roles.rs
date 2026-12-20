//! The roles panel: roles and their work priorities, and the bulk bar, a
//! set of citizens picked by box, by filter or by row, that roles, burrows
//! and bedrooms are given to at once. Everything is a click.

use std::collections::BTreeSet;

use sim::{Area, CitizenId, Command, Labors, Priority, RoleId, World};

use crate::{Action, LABORS, PanelRow};

/// What the roles panel remembers between frames.
#[derive(Default)]
pub struct State {
    pub role: Option<RoleId>,
    pub bulk: BTreeSet<CitizenId>,
    /// Where a box drag on the map began.
    pub box_start: Option<sim::Pos>,
}

/// One click in the roles panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    New,
    Copy,
    Remove,
    Pick(RoleId),
    Labor(Labors),
    Doctor,
    /// Adds the citizen to the bulk set, or takes them out.
    Toggle(CitizenId),
    AllIdle,
    NoBed,
    Clear,
    /// Everyone in the bulk set holds only this role.
    Set(RoleId),
    /// Everyone in the bulk set also holds this role.
    Add(RoleId),
    Burrow(Option<u32>),
    FreeBeds,
    /// Holds everyone in the bulk set out of housing, or lets them in.
    NoHousing(bool),
}

impl Edit {
    /// Whether the click only changes what the panel shows.
    pub fn is_view(self) -> bool {
        matches!(
            self,
            Edit::Pick(_) | Edit::Toggle(_) | Edit::AllIdle | Edit::NoBed | Edit::Clear
        )
    }
}

/// The role the panel shows: the one picked, else the first.
pub fn current(world: &World, picked: Option<RoleId>) -> Option<RoleId> {
    picked
        .filter(|r| world.roles().contains_key(r))
        .or_else(|| world.roles().keys().next().copied())
}

impl State {
    /// Applies a click that changes only the panel.
    pub fn apply(&mut self, world: &World, edit: Edit) {
        match edit {
            Edit::Pick(role) => self.role = Some(role),
            Edit::Toggle(id) => {
                if !self.bulk.remove(&id) {
                    self.bulk.insert(id);
                }
            }
            Edit::AllIdle => self.bulk = pick(world, |_, c| c.idle()),
            Edit::NoBed => self.bulk = pick(world, |id, _| world.sleeps_in(id).is_none()),
            Edit::Clear => self.bulk.clear(),
            _ => {}
        }
    }

    /// Sets the bulk set to the citizens standing in the box.
    pub fn select_box(&mut self, world: &World, area: Area) {
        self.bulk = pick(world, |_, c| area.contains(c.pos));
    }

    /// Drops citizens who are gone.
    pub fn keep_bulk(&mut self, world: &World) {
        self.bulk.retain(|&id| world.citizens().contains(id));
    }
}

fn pick(world: &World, keep: impl Fn(CitizenId, &sim::Citizen) -> bool) -> BTreeSet<CitizenId> {
    world
        .citizens()
        .iter()
        .filter(|&(id, c)| keep(id, c))
        .map(|(id, _)| id)
        .collect()
}

/// The order a click makes, if it makes one.
pub fn command(world: &World, state: &State, edit: Edit) -> Option<Command> {
    let role = current(world, state.role);
    let citizens: Vec<CitizenId> = state.bulk.iter().copied().collect();
    let some = |c: Command| (!citizens.is_empty()).then_some(c);
    match edit {
        Edit::New => Some(Command::AddRole { copy: None }),
        Edit::Copy => Some(Command::AddRole { copy: Some(role?) }),
        Edit::Remove => Some(Command::RemoveRole { role: role? }),
        Edit::Labor(labor) => {
            let r = world.roles().get(&role?)?;
            let priority = if !r.labors.contains(labor) {
                Some(Priority::HIGHEST)
            } else if r.priorities[sim::labor_index(labor)] == Priority::LOWEST {
                None
            } else {
                let level = r.priorities[sim::labor_index(labor)].level();
                Some(Priority::new(level + 1))
            };
            Some(Command::SetRoleLabor {
                role: role?,
                labor,
                priority,
            })
        }
        Edit::Doctor => {
            let id = role?;
            Some(Command::SetRoleDoctor {
                role: id,
                on: !world.roles().get(&id)?.doctor,
            })
        }
        Edit::Set(role) => some(Command::SetCitizenRoles {
            citizens: citizens.clone(),
            roles: vec![role],
        }),
        Edit::Add(role) => some(Command::AddCitizenRole {
            citizens: citizens.clone(),
            role,
        }),
        Edit::Burrow(burrow) => some(Command::AssignBurrows {
            citizens: citizens.clone(),
            burrow,
        }),
        Edit::FreeBeds => some(Command::FreeBedrooms {
            citizens: citizens.clone(),
        }),
        Edit::NoHousing(flag) => some(Command::SetNoHousing {
            citizens: citizens.clone(),
            flag,
        }),
        Edit::Pick(_) | Edit::Toggle(_) | Edit::AllIdle | Edit::NoBed | Edit::Clear => None,
    }
}

fn role_names(world: &World, roles: &[RoleId]) -> String {
    let names: Vec<&str> = roles
        .iter()
        .filter_map(|r| world.roles().get(r))
        .map(|r| r.name.as_str())
        .collect();
    if names.is_empty() {
        "no role".to_string()
    } else {
        names.join(", ")
    }
}

/// Roles and the picked role's name, work and holders, then the bulk bar
/// and a row for every citizen.
pub fn rows(world: &World, state: &State, typed: Option<&str>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Roles (9)".to_string())]];
    rows.push(vec![
        (Some(Action::Roles(Edit::New)), "New role".to_string()),
        (Some(Action::Roles(Edit::Copy)), "Copy role".to_string()),
        (Some(Action::Roles(Edit::Remove)), "Remove role".to_string()),
    ]);
    let cur = current(world, state.role);
    for (&id, r) in world.roles() {
        let mark = if cur == Some(id) { "> " } else { "" };
        let held = world
            .citizens()
            .iter()
            .filter(|(_, c)| c.roles.contains(&id))
            .count();
        rows.push(vec![(
            Some(Action::Roles(Edit::Pick(id))),
            format!("{mark}{}: {held} hold it", r.name),
        )]);
    }
    if let Some(r) = cur.and_then(|id| world.roles().get(&id)) {
        let name = typed.map_or_else(|| r.name.clone(), |t| format!("{t}_"));
        rows.push(vec![(
            Some(Action::Edit(crate::Field::RoleName)),
            format!("Name: {name}"),
        )]);
        for group in LABORS.chunks(3) {
            rows.push(
                group
                    .iter()
                    .map(|&(labor, name)| {
                        let on = r.labors.contains(labor);
                        let level = r.priorities[sim::labor_index(labor)].level();
                        (
                            Some(Action::Roles(Edit::Labor(labor))),
                            format!("{name} {}", crate::work_cell_text(on, level)),
                        )
                    })
                    .collect(),
            );
        }
        rows.push(vec![(
            Some(Action::Roles(Edit::Doctor)),
            format!("Doctor: {}", if r.doctor { "yes" } else { "no" }),
        )]);
    }
    rows.push(vec![(None, format!("Selected: {}", state.bulk.len()))]);
    rows.push(vec![
        (Some(Action::Roles(Edit::AllIdle)), "All idle".to_string()),
        (
            Some(Action::Roles(Edit::NoBed)),
            "All without a bed".to_string(),
        ),
        (Some(Action::Roles(Edit::Clear)), "Clear".to_string()),
    ]);
    if !state.bulk.is_empty() {
        for (&id, r) in world.roles() {
            rows.push(vec![
                (
                    Some(Action::Roles(Edit::Set(id))),
                    format!("Set {}", r.name),
                ),
                (
                    Some(Action::Roles(Edit::Add(id))),
                    format!("Add {}", r.name),
                ),
            ]);
        }
        let mut burrows: PanelRow = vec![(
            Some(Action::Roles(Edit::Burrow(None))),
            "No burrow".to_string(),
        )];
        burrows.extend(world.burrows().keys().map(|&b| {
            (
                Some(Action::Roles(Edit::Burrow(Some(b)))),
                format!("Burrow {}", b + 1),
            )
        }));
        rows.push(burrows);
        rows.push(vec![(
            Some(Action::Roles(Edit::FreeBeds)),
            "Free bedrooms".to_string(),
        )]);
        rows.push(vec![
            (
                Some(Action::Roles(Edit::NoHousing(true))),
                "Hold out of housing".to_string(),
            ),
            (
                Some(Action::Roles(Edit::NoHousing(false))),
                "Let into housing".to_string(),
            ),
        ]);
    }
    let mut all: Vec<_> = world.citizens().iter().collect();
    all.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in all {
        let mark = if state.bulk.contains(&id) {
            "[x]"
        } else {
            "[ ]"
        };
        rows.push(vec![(
            Some(Action::Roles(Edit::Toggle(id))),
            format!(
                "{mark} {}: {}",
                crate::hud::citizen_name(world, c),
                role_names(world, &c.roles)
            ),
        )]);
    }
    rows
}
