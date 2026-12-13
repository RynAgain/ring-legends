//! Beds and the zones that make them usable. A bedroom belongs to one
//! citizen, who claims a free one the first time they go to sleep. A
//! dormitory's beds are shared, one sleeper each. Beds outside both are
//! not slept in, and citizens without a bed sleep on the ground.

use std::collections::{BTreeMap, BTreeSet};

use super::{CitizenId, World};
use crate::{Area, Event, Id, Need, Pos, Shape};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Furniture {
    Bed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZoneKind {
    Bedroom,
    Dormitory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub kind: ZoneKind,
    pub area: Area,
    /// The citizen a bedroom belongs to. Dormitories have none.
    pub owner: Option<CitizenId>,
}

pub type ZoneId = Id<Zone>;

/// Sleepiness a citizen loses each tick asleep in a bed. On the ground it
/// is [`super::REST_PER_TICK`].
pub const BED_REST_PER_TICK: u16 = 20;

impl World {
    pub fn furniture(&self) -> &BTreeMap<Pos, Furniture> {
        &self.furniture
    }

    pub fn zones(&self) -> &crate::Store<Zone> {
        &self.zones
    }

    /// Changes whenever furniture, zones or owners change.
    pub fn rooms_version(&self) -> u64 {
        self.rooms_version
    }

    pub fn zone_at(&self, p: Pos) -> Option<(ZoneId, &Zone)> {
        self.zones.iter().find(|(_, z)| z.area.contains(p))
    }

    /// The bedroom a citizen owns, if any.
    pub fn bedroom_of(&self, cid: CitizenId) -> Option<ZoneId> {
        self.zones
            .iter()
            .find(|(_, z)| z.owner == Some(cid))
            .map(|(id, _)| id)
    }

    pub(super) fn in_bed(&self, p: Pos) -> bool {
        self.furniture.get(&p) == Some(&Furniture::Bed)
    }

    /// Puts a piece on every free plain floor tile of the area.
    pub(super) fn place_furniture(&mut self, area: Area, piece: Furniture) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for at in area.positions() {
            let fits = self
                .map
                .get(at)
                .is_some_and(|t| t.revealed() && t.shape() == Shape::Floor);
            if fits && !self.furniture.contains_key(&at) {
                self.furniture.insert(at, piece);
                self.rooms_version += 1;
            }
        }
    }

    /// Removes furniture from a tile that is no longer plain floor.
    pub(super) fn drop_furniture(&mut self, at: Pos) {
        if self.furniture.remove(&at).is_some() {
            self.rooms_version += 1;
        }
    }

    /// Replaces every zone the area touches with one zone over the area,
    /// or with nothing for `None`.
    pub(super) fn set_zone(&mut self, area: Area, kind: Option<ZoneKind>) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let hit: Vec<ZoneId> = self
            .zones
            .iter()
            .filter(|(_, z)| overlaps(z.area, area))
            .map(|(id, _)| id)
            .collect();
        for id in hit {
            self.zones.remove(id);
        }
        if let Some(kind) = kind {
            self.zones.insert(Zone {
                kind,
                area,
                owner: None,
            });
        }
        self.rooms_version += 1;
    }

    pub(super) fn disown(&mut self, cid: CitizenId) {
        if let Some(id) = self.bedroom_of(cid) {
            self.zones.get_mut(id).expect("live").owner = None;
            self.rooms_version += 1;
        }
    }

    /// The nearest bed `cid` may sleep in from `start`, with the path to
    /// it in `path`. Their own bedroom comes first, then claiming a free
    /// bedroom, then a free dormitory bed.
    pub(super) fn find_bed(
        &mut self,
        cid: CitizenId,
        start: Pos,
        path: &mut Vec<Pos>,
    ) -> Option<Pos> {
        if self.furniture.is_empty() || self.zones.is_empty() {
            return None;
        }
        let taken: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, _)| id != cid)
            .filter_map(|(_, c)| c.errand.filter(|e| e.need == Need::Sleep))
            .map(|e| e.at)
            .collect();
        let owns = self.bedroom_of(cid);
        let mut beds: BTreeMap<Pos, (u8, Option<ZoneId>)> = BTreeMap::new();
        for (&p, _) in self.furniture.iter().filter(|(_, f)| **f == Furniture::Bed) {
            let Some((zid, zone)) = self.zone_at(p) else {
                continue;
            };
            let rank = match (zone.kind, zone.owner) {
                (ZoneKind::Bedroom, Some(owner)) if owner == cid => (0, None),
                (ZoneKind::Bedroom, None) if owns.is_none() => (1, Some(zid)),
                (ZoneKind::Dormitory, _) => (2, None),
                _ => continue,
            };
            if !taken.contains(&p) && self.connected(start, p) {
                beds.insert(p, rank);
            }
        }
        if beds.is_empty() {
            return None;
        }
        let found = self
            .search
            .best(&self.map, start, path, 0, |p| beds.get(&p).copied());
        let (at, (_, claim)) = found?;
        if let Some(zid) = claim {
            self.zones.get_mut(zid).expect("live").owner = Some(cid);
            self.rooms_version += 1;
            self.events.push(Event::BedroomClaimed {
                citizen: cid,
                zone: zid,
            });
        }
        Some(at)
    }

    /// Furniture on plain floor, zones apart, owners alive and owning one
    /// bedroom each.
    pub(super) fn rooms_consistent(&self) -> Result<(), Pos> {
        if let Some((&at, _)) = self
            .furniture
            .iter()
            .find(|&(&p, _)| self.map.get(p).is_none_or(|t| t.shape() != Shape::Floor))
        {
            return Err(at);
        }
        let zones: Vec<&Zone> = self.zones.iter().map(|(_, z)| z).collect();
        for (i, z) in zones.iter().enumerate() {
            let bad_owner = z.owner.is_some_and(|o| {
                z.kind != ZoneKind::Bedroom
                    || !self.citizens.contains(o)
                    || zones[..i].iter().any(|y| y.owner == Some(o))
            });
            if bad_owner || zones[..i].iter().any(|y| overlaps(y.area, z.area)) {
                return Err(z.area.min());
            }
        }
        Ok(())
    }
}

fn overlaps(a: Area, b: Area) -> bool {
    let (a0, a1, b0, b1) = (a.min(), a.max(), b.min(), b.max());
    a0.x <= b1.x && b0.x <= a1.x && a0.y <= b1.y && b0.y <= a1.y && a0.z <= b1.z && b0.z <= a1.z
}
