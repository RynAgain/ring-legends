//! The One as a thing in the colony. It is made of metal and cannot be
//! broken, burned, looted or traded: raiders and thieves pass it by (it
//! counts as in use) and nothing in the game removes it. A citizen can put
//! it on; while worn it lifts their best skill that is not yet at the top
//! and holds that labor on. Every day it is worn is counted, for the ring's
//! slow toll on the wearer. It reaches a colony only through play; nothing
//! here spawns it but [`World::place_the_one`], a hook for the dev tools.

use super::{CitizenId, Item, ItemId, ItemKind, Quality, World};
use crate::{Happened, material};

/// Chance in a hundred that raiders who slay the wearer take the ring.
const RING_TAKEN_PERCENT: u64 = 50;
const RING_TAKEN_SALT: u64 = 0x5bd1_e995_2f6b_a3c7;

/// The ring's state in one colony.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TheOne {
    /// The ring's item, once it is in the colony.
    pub item: Option<ItemId>,
    /// Who wears it.
    pub wearer: Option<CitizenId>,
    /// Days it has been worn, over every wearer.
    pub worn_days: u32,
}

impl World {
    pub fn the_one(&self) -> &TheOne {
        &self.the_one
    }

    /// The ring lies free, for anyone to put on.
    pub fn ring_free(&self) -> bool {
        let TheOne { item, wearer, .. } = self.the_one;
        wearer.is_none()
            && item
                .and_then(|i| self.items.get(i))
                .is_some_and(|i| i.carrier.is_none())
    }

    /// Lays the ring on `at`. A hook for tests and dev tools: the ring
    /// reaches a real colony through play. Does nothing when the colony
    /// has it already.
    pub fn place_the_one(&mut self, at: crate::Pos) -> Option<ItemId> {
        if self.the_one.item.is_some() || !self.map.walkable(at) {
            return None;
        }
        let item = self.items.insert(Item {
            kind: ItemKind::Ring,
            material: material::METAL,
            quality: Quality::Masterwork,
            brew: 0,
            maker: None,
            book: None,
            magic: None,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.the_one.item = Some(item);
        Some(item)
    }

    /// The citizen takes the ring from where it lies and puts it on. Their
    /// best skill short of the top is lifted and its labor held on.
    pub(super) fn put_on_ring(&mut self, cid: CitizenId) {
        let Some(item) = self.the_one.item else {
            return;
        };
        if !self.ring_free() || !self.citizens.contains(cid) {
            return;
        }
        self.lift_item(item);
        self.the_one.wearer = Some(cid);
        let c = self.citizens.get_mut(cid).expect("checked");
        let labor = c.skills.best_unmaxed();
        c.skills.set_ring_labor(labor);
        let (person, labors) = (c.person, c.labors);
        self.set_labors(cid, labors);
        if let Some(person) = person {
            self.chronicle(Happened::RingWorn { person });
        }
    }

    /// The wearer takes it off and it lies where they stand.
    pub(super) fn take_off_ring(&mut self, cid: CitizenId) {
        let Some(item) = self.the_one.item else {
            return;
        };
        if self.the_one.wearer != Some(cid) {
            return;
        }
        self.the_one.wearer = None;
        let c = self.citizens.get_mut(cid).expect("wearer is live");
        c.skills.set_ring_labor(None);
        let (person, at) = (c.person, c.pos);
        self.place_item(item, at);
        if let Some(person) = person {
            self.chronicle(Happened::RingRemoved { person });
        }
    }

    /// A citizen about to leave the map or die drops the ring first.
    pub(super) fn drop_ring(&mut self, cid: CitizenId) {
        self.take_off_ring(cid);
    }

    /// The raiders who slew the wearer may take the ring off the body:
    /// it was dropped where they fell, and leaves the colony with them.
    pub(super) fn raiders_take_ring(&mut self, person: Option<crate::PersonId>) {
        let Some(item) = self.the_one.item else {
            return;
        };
        let mut rng = crate::Rng::mixed(self.tick ^ RING_TAKEN_SALT);
        if rng.next_u64() % 100 >= RING_TAKEN_PERCENT {
            return;
        }
        self.lift_item(item);
        self.items.remove(item);
        self.the_one.item = None;
        if let Some(person) = person {
            self.chronicle(Happened::RingTaken { person });
        }
    }

    /// Whether the ring holds `labor` for `cid`.
    pub(super) fn ring_holds(&self, cid: CitizenId, labor: crate::Labors) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.skills.ring_labor() == Some(labor))
    }

    /// `labors` with the labor the ring holds put back on.
    pub(super) fn with_ring_labor(&self, cid: CitizenId, labors: crate::Labors) -> crate::Labors {
        match self.citizens.get(cid).and_then(|c| c.skills.ring_labor()) {
            Some(held) => labors.with(held),
            None => labors,
        }
    }

    /// One more day worn.
    pub(super) fn count_ring_day(&mut self) {
        if self.the_one.wearer.is_some() {
            self.the_one.worn_days += 1;
        }
    }

    pub(super) fn hash_the_one(&self, h: &mut super::Fnv) {
        let one = &self.the_one;
        h.write(one.item.map_or(u64::MAX, |i| {
            u64::from(i.index()) << 32 | u64::from(i.generation())
        }));
        h.write(one.wearer.map_or(u64::MAX, |c| {
            u64::from(c.index()) << 32 | u64::from(c.generation())
        }));
        h.write(u64::from(one.worn_days));
    }
}
