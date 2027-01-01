//! Roles: named sets of work priorities. A citizen holds an ordered list
//! of roles; for each labor the first role that has it decides the priority.
//! Labors the player set by hand on that citizen stay on top of their roles.
//! Editing a role applies to every holder.

use super::{CitizenId, World};
use crate::skills::{LABORS, labor_index};
use crate::{Labors, Priority};

pub type RoleId = u32;

/// The most roles one citizen holds.
pub const MAX_ROLES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Role {
    pub name: String,
    pub labors: Labors,
    pub priorities: [Priority; 11],
    /// Holders treat the hurt when idle.
    pub doctor: bool,
}

impl Role {
    fn starter(name: &str, work: &[(Labors, u8)], doctor: bool) -> Role {
        let mut role = Role {
            name: name.to_string(),
            labors: Labors::NONE,
            priorities: [Priority::DEFAULT; 11],
            doctor,
        };
        for &(labor, level) in work {
            role.labors = role.labors.with(labor);
            role.priorities[labor_index(labor)] = Priority::new(level);
        }
        role
    }
}

/// Miner, Hauler, Builder, Farmer, Cook, Crafter and Doctor.
pub(super) fn starter_roles() -> std::collections::BTreeMap<RoleId, Role> {
    let roles = [
        Role::starter("Miner", &[(Labors::MINING, 1), (Labors::HAULING, 5)], false),
        Role::starter("Hauler", &[(Labors::HAULING, 1)], false),
        Role::starter(
            "Builder",
            &[(Labors::BUILDING, 1), (Labors::HAULING, 5)],
            false,
        ),
        Role::starter(
            "Farmer",
            &[(Labors::FARMING, 1), (Labors::HAULING, 5)],
            false,
        ),
        Role::starter(
            "Cook",
            &[(Labors::CRAFTING, 1), (Labors::FARMING, 4)],
            false,
        ),
        Role::starter(
            "Crafter",
            &[(Labors::CRAFTING, 1), (Labors::HAULING, 5)],
            false,
        ),
        Role::starter(
            "Doctor",
            &[(Labors::MEDICINE, 1), (Labors::HAULING, 5)],
            true,
        ),
    ];
    (0..).zip(roles).collect()
}

impl World {
    pub fn roles(&self) -> &std::collections::BTreeMap<RoleId, Role> {
        &self.roles
    }

    /// Makes a new role: a copy of `copy`, or an empty one.
    pub(super) fn add_role(&mut self, copy: Option<RoleId>) {
        let role = match copy.and_then(|r| self.roles.get(&r)) {
            Some(r) => Role {
                name: format!("{} copy", r.name),
                ..r.clone()
            },
            None => Role {
                name: format!("Role {}", self.next_role + 1),
                labors: Labors::NONE,
                priorities: [Priority::DEFAULT; 11],
                doctor: false,
            },
        };
        self.roles.insert(self.next_role, role);
        self.next_role += 1;
    }

    /// Removes a role; its holders keep only their other roles.
    pub(super) fn remove_role(&mut self, role: RoleId) {
        if self.roles.remove(&role).is_none() {
            return;
        }
        for holder in self.holders_of(role) {
            self.citizens
                .get_mut(holder)
                .expect("live")
                .roles
                .retain(|&r| r != role);
            self.apply_roles(holder);
        }
    }

    pub(super) fn rename_role(&mut self, role: RoleId, name: String) {
        if let Some(r) = self.roles.get_mut(&role) {
            r.name = name.chars().take(24).collect();
        }
    }

    /// Sets how soon the role takes one labor, or drops the labor for `None`.
    pub(super) fn set_role_labor(
        &mut self,
        role: RoleId,
        labor: Labors,
        priority: Option<Priority>,
    ) {
        let Some(r) = self.roles.get_mut(&role) else {
            return;
        };
        match priority {
            Some(p) => {
                r.labors = r.labors.with(labor);
                r.priorities[labor_index(labor)] = p;
            }
            None => r.labors = r.labors.and(Labors::ALL.toggle(labor)),
        }
        self.apply_to_holders(role);
    }

    pub(super) fn set_role_doctor(&mut self, role: RoleId, on: bool) {
        let Some(r) = self.roles.get_mut(&role) else {
            return;
        };
        r.doctor = on;
        self.apply_to_holders(role);
    }

    /// Gives each citizen exactly these roles, in order, and lifts what
    /// they set by hand.
    pub(super) fn set_citizen_roles(&mut self, citizens: &[CitizenId], roles: &[RoleId]) {
        let mut list: Vec<RoleId> = Vec::new();
        for &r in roles {
            if self.roles.contains_key(&r) && !list.contains(&r) && list.len() < MAX_ROLES {
                list.push(r);
            }
        }
        for &citizen in citizens {
            let Some(c) = self.citizens.get_mut(citizen) else {
                continue;
            };
            c.roles = list.clone();
            c.override_labors = Labors::NONE;
            self.apply_roles(citizen);
        }
    }

    /// Puts `role` last in each citizen's roles, if there is room.
    pub(super) fn add_citizen_role(&mut self, citizens: &[CitizenId], role: RoleId) {
        if !self.roles.contains_key(&role) {
            return;
        }
        for &citizen in citizens {
            let Some(c) = self.citizens.get_mut(citizen) else {
                continue;
            };
            if !c.roles.contains(&role) && c.roles.len() < MAX_ROLES {
                c.roles.push(role);
                self.apply_roles(citizen);
            }
        }
    }

    /// Holds each citizen to a burrow, or frees them for `None`.
    pub(super) fn assign_burrows(&mut self, citizens: &[CitizenId], burrow: Option<u32>) {
        for &citizen in citizens {
            self.assign_burrow(citizen, burrow);
        }
    }

    /// Frees and unlocks the bedroom of each citizen.
    pub(super) fn free_bedrooms(&mut self, citizens: &[CitizenId]) {
        for &citizen in citizens {
            if let Some(zone) = self.bedroom_of(citizen) {
                self.assign_bedroom(zone, None);
            }
            self.leave_shares(citizen);
            if let Some(c) = self.citizens.get_mut(citizen) {
                c.no_housing = true;
            }
        }
    }

    /// Notes the labors a hand edit changed, so roles leave them be.
    pub(super) fn mark_labor_override(&mut self, citizen: CitizenId, labors: Labors) {
        let allowed = self.allowed_labors(citizen);
        if let Some(c) = self.citizens.get_mut(citizen)
            && !c.roles.is_empty()
        {
            let changed = c.labors.toggle(labors.and(allowed));
            c.override_labors = c.override_labors.with(changed);
        }
    }

    pub(super) fn mark_priority_override(&mut self, citizen: CitizenId, labor: Labors) {
        if let Some(c) = self.citizens.get_mut(citizen)
            && !c.roles.is_empty()
        {
            c.override_labors = c.override_labors.with(labor);
        }
    }

    fn holders_of(&self, role: RoleId) -> Vec<CitizenId> {
        self.citizens
            .iter()
            .filter(|(_, c)| c.roles.contains(&role))
            .map(|(id, _)| id)
            .collect()
    }

    fn apply_to_holders(&mut self, role: RoleId) {
        for holder in self.holders_of(role) {
            self.apply_roles(holder);
        }
    }

    /// Works out the citizen's labors from their roles. A citizen with no
    /// role keeps what they have.
    fn apply_roles(&mut self, citizen: CitizenId) {
        let Some(c) = self.citizens.get(citizen) else {
            return;
        };
        if c.roles.is_empty() {
            return;
        }
        let mut labors = c.labors.and(c.override_labors);
        let mut priorities = c.priorities;
        for (i, &labor) in LABORS.iter().enumerate() {
            if c.override_labors.contains(labor) {
                continue;
            }
            let first = c
                .roles
                .iter()
                .filter_map(|r| self.roles.get(r))
                .find(|r| r.labors.contains(labor));
            if let Some(r) = first {
                labors = labors.with(labor);
                priorities[i] = r.priorities[i];
            }
        }
        let doctor = c
            .roles
            .iter()
            .filter_map(|r| self.roles.get(r))
            .any(|r| r.doctor);
        let was_doctor = c.doctor;
        let c = self.citizens.get_mut(citizen).expect("live");
        c.priorities = priorities;
        c.doctor = doctor;
        if was_doctor && !doctor {
            self.drop_care(citizen);
        }
        self.set_labors(citizen, labors);
    }

    /// Takes the labors of `labors` that are off, then drops work the
    /// citizen can no longer do.
    pub(super) fn set_labors(&mut self, citizen: CitizenId, labors: Labors) {
        let labors = self
            .with_ring_labor(citizen, labors)
            .and(self.allowed_labors(citizen));
        let Some(c) = self.citizens.get_mut(citizen) else {
            return;
        };
        c.labors = labors;
        if c.job.is_some() && !labors.contains(Labors::MINING) {
            self.abandon(citizen);
        }
        if !labors.contains(Labors::HAULING) {
            self.drop_haul(citizen);
            self.drop_carry(citizen);
            self.drop_burial(citizen);
        }
        if !labors.contains(Labors::MEDICINE)
            && self
                .citizens
                .get(citizen)
                .is_some_and(|c| matches!(c.care, Some(super::Care::Doctor { .. })))
        {
            self.drop_care(citizen);
        }
        if !labors.contains(Labors::BUILDING) {
            self.drop_build(citizen);
        }
        if !self.is_scribe(citizen) && !labors.contains(self.craft_labor(citizen)) {
            self.drop_craft(citizen);
        }
        if !labors.contains(Labors::WRITING) && self.is_scribe(citizen) {
            self.drop_craft(citizen);
        }
        let chase = self.citizens.get(citizen).and_then(|c| c.hunt);
        if let Some(h) = chase {
            let labor = if h.tame || h.tend {
                Labors::TAMING
            } else {
                Labors::HUNTING
            };
            if !labors.contains(labor) {
                self.drop_hunt(citizen);
            }
        }
        self.drop_compost_unless(citizen, labors);
        if !labors.contains(Labors::FARMING) {
            self.drop_forage(citizen);
            self.drop_farm(citizen);
        }
    }
}
