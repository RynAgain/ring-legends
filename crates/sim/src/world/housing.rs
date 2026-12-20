//! Housing policy. The player orders the rules, the sim hands out free
//! bedrooms by them. A room the player assigns by hand is locked to that
//! citizen until they free it. Nobody is moved out of a room to make way
//! for someone the rules rank higher.

use super::{CitizenId, Furniture, World, ZoneId, ZoneKind};
use crate::{Event, Labors, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum HousingRule {
    /// Citizens with this labor first.
    Labor(Labors),
    /// Earlier arrivals first.
    Seniority,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Housing {
    /// Applied in order. A later rule only decides between citizens every
    /// earlier rule ranks alike.
    pub rules: Vec<HousingRule>,
}

impl Housing {
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        for rule in &self.rules {
            h.write(match *rule {
                HousingRule::Labor(l) => u64::from(l.bits()),
                HousingRule::Seniority => u64::MAX - 1,
            });
        }
        h.write(u64::MAX - 2);
    }
}

impl Default for Housing {
    fn default() -> Housing {
        Housing {
            rules: vec![HousingRule::Seniority],
        }
    }
}

impl World {
    pub fn housing(&self) -> &Housing {
        &self.housing
    }

    pub(super) fn set_housing(&mut self, housing: Housing) {
        self.housing = housing;
        self.rooms_version += 1;
    }

    /// Locks a bedroom or office to `citizen`, who leaves any other of
    /// the same kind, or frees and unlocks it for `None`.
    pub(super) fn assign_bedroom(&mut self, zone: ZoneId, citizen: Option<CitizenId>) {
        let Some(kind) = self.zones.get(zone).map(|z| z.kind) else {
            return;
        };
        if !matches!(kind, ZoneKind::Bedroom | ZoneKind::Office)
            || citizen.is_some_and(|c| !self.citizens.contains(c))
        {
            return;
        }
        if let Some(c) = citizen {
            let old = if kind == ZoneKind::Bedroom {
                self.bedroom_of(c)
            } else {
                self.office_of(c)
            };
            if let Some(old) = old {
                let z = self.zones.get_mut(old).expect("live");
                z.owner = None;
                z.locked = false;
            }
        }
        let z = self.zones.get_mut(zone).expect("checked");
        z.owner = citizen;
        z.locked = citizen.is_some();
        self.rooms_version += 1;
        if let Some(citizen) = citizen {
            self.events.push(Event::BedroomAssigned { citizen, zone });
        }
    }

    /// Gives free bedrooms to citizens without one, the policy's first
    /// pick first, each the nearest free room they can walk to. Runs only
    /// when rooms, rules, citizens or regions have changed since the last
    /// time.
    pub(super) fn assign_housing(&mut self) {
        let key = (self.rooms_version, self.reach_version);
        if self.housed == Some(key) {
            return;
        }
        let mut free: Vec<(ZoneId, Pos, u32)> = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Bedroom && z.owner.is_none())
            .filter_map(|(id, z)| {
                let (&bed, _) = self
                    .furniture
                    .iter()
                    .find(|&(&p, &f)| f == Furniture::Bed && z.area.contains(p))?;
                Some((id, bed, self.reach.region(&self.map, bed)?))
            })
            .collect();
        if !free.is_empty() {
            let mut homeless: Vec<(Vec<u32>, CitizenId)> = self
                .citizens
                .iter()
                .filter(|&(id, _)| {
                    self.bedroom_of(id).is_none() && self.stage_of(id) != crate::LifeStage::Baby
                })
                .map(|(id, c)| {
                    let rules = c
                        .burrow
                        .and_then(|b| self.burrows.get(&b))
                        .and_then(|b| b.housing.as_ref())
                        .unwrap_or(&self.housing)
                        .rules
                        .clone();
                    let rank = rules
                        .iter()
                        .map(|rule| match *rule {
                            HousingRule::Labor(l) => u32::from(!c.labors.contains(l)),
                            HousingRule::Seniority => c.arrived,
                        })
                        .collect();
                    (rank, id)
                })
                .collect();
            homeless.sort_by_key(|(rank, id)| (rank.clone(), id.index()));
            for (_, cid) in homeless {
                let at = self.citizens.get(cid).expect("live").pos;
                let Some(region) = self.reach.region(&self.map, at) else {
                    continue;
                };
                let nearest = free
                    .iter()
                    .enumerate()
                    .filter(|(_, room)| room.2 == region)
                    .filter(|(_, room)| self.may_take_room(cid, room.1))
                    .min_by_key(|(_, room)| self.room_cost(cid, at, room.1))
                    .map(|(i, _)| i);
                let Some(i) = nearest else {
                    continue;
                };
                let (zone, _, _) = free.swap_remove(i);
                self.zones.get_mut(zone).expect("live").owner = Some(cid);
                self.rooms_version += 1;
                self.events
                    .push(Event::BedroomAssigned { citizen: cid, zone });
                if free.is_empty() {
                    break;
                }
            }
        }
        self.housed = Some((self.rooms_version, self.reach_version));
    }
}

impl World {
    /// Whether the citizen may be given the room at `bed`. A district
    /// with housing rules of its own lets its citizens take any room.
    fn may_take_room(&self, cid: CitizenId, bed: Pos) -> bool {
        self.district_housing(cid).is_some() || self.may_work(cid, bed)
    }

    /// Distance to a room, with rooms outside the citizen's district
    /// last.
    fn room_cost(&self, cid: CitizenId, at: Pos, bed: Pos) -> i32 {
        let outside = self.district_housing(cid).is_some() && !self.may_work_at_all(cid, bed);
        distance(at, bed) + if outside { 10_000 } else { 0 }
    }

    fn district_housing(&self, cid: CitizenId) -> Option<&Housing> {
        let burrow = self.citizens.get(cid)?.burrow?;
        self.burrows.get(&burrow)?.housing.as_ref()
    }

    fn may_work_at_all(&self, cid: CitizenId, at: Pos) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.may_work_at(&self.burrows, at))
    }
}

fn distance(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + 4 * (a.z - b.z).abs()
}
