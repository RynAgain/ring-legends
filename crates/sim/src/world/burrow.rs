//! Burrows: areas the player paints, and citizens assigned to one. A
//! citizen in a burrow only takes new work whose spot is inside it, and
//! only takes a bedroom inside it. What they already do is left to finish.
//! Eating, drinking and sleeping errands are not limited.

use std::collections::BTreeSet;

use super::{Citizen, CitizenId, World};
use crate::{Area, Pos};

pub type BurrowId = u32;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Burrow {
    pub tiles: BTreeSet<Pos>,
}

impl Citizen {
    /// Whether work at `at` is open to this citizen, given their burrow.
    pub(super) fn may_work_at(
        &self,
        burrows: &std::collections::BTreeMap<BurrowId, Burrow>,
        at: Pos,
    ) -> bool {
        self.burrow
            .and_then(|b| burrows.get(&b))
            .is_none_or(|b| b.tiles.contains(&at))
    }
}

impl World {
    pub fn burrows(&self) -> &std::collections::BTreeMap<BurrowId, Burrow> {
        &self.burrows
    }

    pub(super) fn add_burrow(&mut self) {
        self.burrows.insert(self.next_burrow, Burrow::default());
        self.next_burrow += 1;
        self.rooms_version += 1;
    }

    pub(super) fn remove_burrow(&mut self, burrow: BurrowId) {
        if self.burrows.remove(&burrow).is_none() {
            return;
        }
        let held: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.burrow == Some(burrow))
            .map(|(id, _)| id)
            .collect();
        for id in held {
            self.citizens.get_mut(id).expect("live").burrow = None;
        }
        if self.alert.shelter == Some(burrow) {
            self.alert.shelter = None;
            self.release_alert();
        }
        self.rooms_version += 1;
        self.release_burrow_fetches();
    }

    /// Ends crafts fetching from piles a burrow no longer holds.
    fn release_burrow_fetches(&mut self) {
        if self.workshops.values().any(|w| w.burrow_input) {
            self.release_unlinked_fetches();
        }
    }

    pub(super) fn paint_burrow(&mut self, burrow: BurrowId, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let Some(b) = self.burrows.get_mut(&burrow) else {
            return;
        };
        for p in area.positions() {
            if on {
                b.tiles.insert(p);
            } else {
                b.tiles.remove(&p);
            }
        }
        self.rooms_version += 1;
        self.release_burrow_fetches();
    }

    pub(super) fn assign_burrow(&mut self, citizen: CitizenId, burrow: Option<BurrowId>) {
        if burrow.is_some_and(|b| !self.burrows.contains_key(&b)) {
            return;
        }
        if let Some(c) = self.citizens.get_mut(citizen) {
            c.burrow = burrow;
            self.rooms_version += 1;
        }
    }
}
