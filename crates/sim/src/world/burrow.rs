//! Burrows: areas the player paints, and citizens assigned to one. A
//! citizen in a burrow only takes new work whose spot is inside it, and
//! only takes a bedroom inside it. What they already do is left to finish.
//! Eating, drinking and sleeping errands are not limited.
//!
//! A burrow is also a district: it has a name, may carry housing rules of
//! its own for its citizens, and a spare-bed target. Stockpiles and
//! warehouse zones on its tiles are its stores, which hauling and
//! fetching try first for the district's own goods and citizens.

use std::collections::BTreeSet;

use super::{Citizen, CitizenId, Furniture, Housing, World, ZoneKind};
use crate::{Area, LifeStage, Pos};

/// Longest district name.
pub const NAME_MAX: usize = 20;
/// Most spare beds a district can ask for.
pub const SPARE_MAX: u16 = 20;

pub type BurrowId = u32;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Burrow {
    pub tiles: BTreeSet<Pos>,
    /// Empty shows as "Burrow N".
    pub name: String,
    /// Rules for housing this burrow's citizens. They may then take rooms
    /// outside it, inside ones first. `None` follows the colony's rules
    /// and keeps them to rooms inside.
    pub housing: Option<Housing>,
    /// Beds wanted beyond the citizens held to the burrow.
    pub spare_beds: u16,
}

/// Beds against need in one district.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistrictBeds {
    pub burrow: BurrowId,
    pub name: String,
    /// Bedrooms with a bed, and dormitory beds, on the burrow's tiles.
    pub have: usize,
    /// Citizens held to the burrow past babyhood, plus the spare target.
    pub need: usize,
    /// Citizens held to the burrow.
    pub members: usize,
}

impl Burrow {
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        for &p in &self.tiles {
            h.pos(p);
        }
        for b in self.name.bytes() {
            h.write(u64::from(b));
        }
        h.write(u64::from(self.spare_beds));
        match &self.housing {
            None => h.write(u64::MAX),
            Some(housing) => housing.hash_into(h),
        }
    }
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

    /// The name shown for a district.
    pub fn district_name(&self, burrow: BurrowId) -> String {
        match self.burrows.get(&burrow) {
            Some(b) if !b.name.is_empty() => b.name.clone(),
            _ => format!("Burrow {}", burrow + 1),
        }
    }

    /// Beds against need for each district, in id order.
    pub fn district_beds(&self) -> Vec<DistrictBeds> {
        self.burrows
            .iter()
            .map(|(&id, b)| {
                let in_burrow = |area: Area| {
                    self.furniture.iter().any(|(p, &f)| {
                        f == Furniture::Bed && area.contains(*p) && b.tiles.contains(p)
                    })
                };
                let have = self
                    .zones
                    .iter()
                    .filter(|(_, z)| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Dormitory))
                    .map(|(_, z)| match z.kind {
                        ZoneKind::Bedroom => usize::from(in_burrow(z.area)),
                        _ => self
                            .furniture
                            .iter()
                            .filter(|&(p, &f)| {
                                f == Furniture::Bed && z.area.contains(*p) && b.tiles.contains(p)
                            })
                            .count(),
                    })
                    .sum();
                let held = || self.citizens.iter().filter(|(_, c)| c.burrow == Some(id));
                let members = held().count();
                let adults = held()
                    .filter(|&(cid, _)| self.stage_of(cid) != LifeStage::Baby)
                    .count();
                DistrictBeds {
                    burrow: id,
                    name: self.district_name(id),
                    have,
                    need: adults + usize::from(b.spare_beds),
                    members,
                }
            })
            .collect()
    }

    pub(super) fn rename_burrow(&mut self, burrow: BurrowId, name: String) {
        if let Some(b) = self.burrows.get_mut(&burrow) {
            b.name = name
                .chars()
                .filter(|c| c.is_ascii_graphic() || *c == ' ')
                .take(NAME_MAX)
                .collect();
        }
    }

    pub(super) fn set_burrow_housing(&mut self, burrow: BurrowId, housing: Option<Housing>) {
        if let Some(b) = self.burrows.get_mut(&burrow) {
            b.housing = housing;
            self.rooms_version += 1;
        }
    }

    pub(super) fn set_burrow_spare(&mut self, burrow: BurrowId, spare: u16) {
        if let Some(b) = self.burrows.get_mut(&burrow) {
            b.spare_beds = spare.min(SPARE_MAX);
        }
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
