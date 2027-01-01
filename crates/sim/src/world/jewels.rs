//! What the jeweler's workshop makes (see 03): cut gems, and plain rings,
//! amulets and crowns. Plain jewellery is for show. It holds no magic and
//! no charge, and is worn apart from the magic of [`super::charms`]: one
//! ring and one amulet each, and a crown on a noble or the ruler. Once a day
//! people take free pieces for themselves, those with a crown to wear and
//! then those with the least first, the finest piece first.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::{CitizenId, Fnv, ItemId, ItemKind, World};
use crate::{LifeStage, MaterialId, PersonId, Pos, Quality, Rng, material, skills::shift_roll};

/// Mood from each piece worn, and the most all of them give.
const JOY_PER_PIECE: i8 = 1;
const JOY_MOST: i8 = 3;

/// Ticks to set a gem in something.
pub const SET_TICKS: u32 = 100;
/// What a gem adds to the worth of what it is set in, in percent of its own.
pub const SET_PERCENT: u64 = 150;
/// What a thing with a gem in it adds to a room.
pub(super) const ROOM_GEM: u32 = 2;
/// Ticks to cut one gem.
pub const CUT_TICKS: u32 = 80;
/// Mixed into the roll of a cut, so it is not the roll of an item.
const CUT_SALT: u64 = 0x6a65_7765_6c73_2121;

/// How well work of this quality cuts a gem.
fn cut_by(quality: Quality) -> u16 {
    match quality {
        Quality::Plain | Quality::Good => 0,
        Quality::Fine | Quality::Superior => 1,
        Quality::Masterwork => 2,
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Jewels {
    /// The pieces each citizen wears; nobody is listed with none.
    pub(super) worn: BTreeMap<CitizenId, Vec<ItemId>>,
    /// The cut gem set in an item.
    pub(super) set: BTreeMap<ItemId, MaterialId>,
    /// The cut gem in a piece of gear someone wears, which is no item while
    /// worn. By person, for it goes with them on a mission.
    gear: BTreeMap<(PersonId, ItemKind), MaterialId>,
}

impl Jewels {
    pub(super) fn hash_into(&self, h: &mut Fnv) {
        for (cid, pieces) in &self.worn {
            h.write(u64::from(cid.index()));
            for item in pieces {
                h.write(u64::from(item.index()));
            }
        }
        for (item, &gem) in &self.set {
            h.write(u64::from(item.index()) << 16 | u64::from(gem));
        }
        for (&(person, kind), &gem) in &self.gear {
            h.write(person.into());
            h.write((kind as u64) << 16 | u64::from(gem));
        }
    }
}

impl World {
    /// Puts a piece with a gem in it at `at`, for the game's tests.
    #[doc(hidden)]
    pub fn put_piece_for_tests(
        &mut self,
        at: Pos,
        piece: crate::Furniture,
        made: MaterialId,
        gem: MaterialId,
    ) {
        let kind = crate::Piece::Furniture(piece).item().expect("made as one");
        let id = self.make_item(at, kind, made, 0, None);
        self.lift_item(id);
        self.placed.insert(at, id);
        self.jewels.set.insert(id, gem);
        self.place_furniture(crate::Area::single(at), piece);
    }

    #[doc(hidden)]
    pub fn set_gem_for_tests(&mut self, item: ItemId, gem: MaterialId, made: Quality) {
        self.items.get_mut(item).expect("lies there").quality = made;
        self.jewels.set.insert(item, gem);
    }

    /// The plain jewellery `cid` wears.
    pub fn jewels_of(&self, cid: CitizenId) -> &[ItemId] {
        self.jewels.worn.get(&cid).map_or(&[], |v| v)
    }

    /// The cut gem set in the item.
    pub fn gem_in(&self, item: ItemId) -> Option<MaterialId> {
        self.jewels.set.get(&item).copied()
    }

    /// The cut gem set in the gear of this kind that `cid` wears.
    pub fn gem_in_gear(&self, cid: CitizenId, kind: ItemKind) -> Option<MaterialId> {
        let person = self.citizens.get(cid)?.person?;
        self.jewels.gear.get(&(person, kind)).copied()
    }

    /// The cut gem set in the furniture at `p`.
    pub fn gem_at(&self, p: Pos) -> Option<MaterialId> {
        self.gem_in(*self.placed.get(&p)?)
    }

    /// `item` becomes gear that `cid` wears: its gem goes with it.
    pub(super) fn gem_to_gear(&mut self, cid: CitizenId, item: ItemId, kind: ItemKind) {
        let person = self.citizens.get(cid).and_then(|c| c.person);
        if let (Some(gem), Some(person)) = (self.jewels.set.remove(&item), person) {
            self.jewels.gear.insert((person, kind), gem);
        }
    }

    /// Gear of `cid` becomes `item` again.
    pub(super) fn gem_to_item(&mut self, cid: CitizenId, item: ItemId, kind: ItemKind) {
        let person = self.citizens.get(cid).and_then(|c| c.person);
        let gem = person.and_then(|p| self.jewels.gear.remove(&(p, kind)));
        if let Some(gem) = gem {
            self.jewels.set.insert(item, gem);
        }
    }

    /// Forgets the gems of what is gone.
    fn prune_gems(&mut self) {
        let (items, people) = (&self.items, &self.people);
        self.jewels.set.retain(|&id, _| items.contains(id));
        self.jewels
            .gear
            .retain(|&(who, _), _| people.get(who).alive());
    }

    /// Whether `cid` is of a standing to wear a crown.
    pub fn may_wear_crown(&self, cid: CitizenId) -> bool {
        self.noble() == Some(cid) || self.resident_ruler() == Some(cid)
    }

    /// Whether `cid` can put plain jewellery `item` on: it lies free, they
    /// wear none of its kind, and a crown is for those of standing.
    pub fn can_wear_jewel(&self, cid: CitizenId, item: ItemId) -> bool {
        let Some(i) = self.items.get(item) else {
            return false;
        };
        i.kind.is_jewellery()
            && i.carrier.is_none()
            && self.item_at.get(&i.at).is_some_and(|l| l.contains(&item))
            && self.lacks_jewel(cid, i.kind)
    }

    /// Makes `cid` the noble, for the game's tests.
    pub fn seat_noble_for_tests(&mut self, cid: CitizenId) {
        self.posts[crate::Post::Noble.code()] = Some(cid);
    }

    fn lacks_jewel(&self, cid: CitizenId, kind: ItemKind) -> bool {
        self.citizens.contains(cid)
            && self.stage_of(cid) != LifeStage::Baby
            && (kind != ItemKind::Crown || self.may_wear_crown(cid))
            && !self.wears_jewel(cid, kind)
    }

    fn wears_jewel(&self, cid: CitizenId, kind: ItemKind) -> bool {
        let worn = self.jewels_of(cid).iter();
        worn.filter_map(|&i| self.items.get(i))
            .any(|i| i.kind == kind)
    }

    pub(super) fn wear_jewel(&mut self, cid: CitizenId, item: ItemId) {
        if self.can_wear_jewel(cid, item) {
            self.lift_item(item);
            self.jewels.worn.entry(cid).or_default().push(item);
        }
    }

    pub(super) fn remove_jewel(&mut self, cid: CitizenId, item: ItemId) {
        let (Some(c), Some(pieces)) = (self.citizens.get(cid), self.jewels.worn.get_mut(&cid))
        else {
            return;
        };
        let Some(n) = pieces.iter().position(|&w| w == item) else {
            return;
        };
        pieces.remove(n);
        if pieces.is_empty() {
            self.jewels.worn.remove(&cid);
        }
        self.place_item(item, c.pos);
    }

    /// A citizen about to die or leave sets their jewellery down.
    pub(super) fn drop_jewels(&mut self, cid: CitizenId) {
        for item in self.jewels_of(cid).to_vec() {
            self.remove_jewel(cid, item);
        }
    }

    /// Once a day each citizen takes at most one free piece. What lies in a
    /// vault stays there.
    pub(super) fn hand_out_jewels(&mut self) {
        self.prune_gems();
        let mut free: Vec<ItemId> = self
            .items
            .iter()
            .filter(|(id, i)| {
                i.kind.is_jewellery()
                    && i.carrier.is_none()
                    && self.item_at.get(&i.at).is_some_and(|l| l.contains(id))
                    && !self.in_vault(i.at)
            })
            .map(|(id, _)| id)
            .collect();
        if free.is_empty() {
            return;
        }
        free.sort_by_key(|&id| (Reverse(self.item_worth(id)), id));
        let mut people: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        people.sort_by_key(|&id| (!self.may_wear_crown(id), self.jewels_of(id).len(), id));
        for cid in people {
            let kind_of = |w: &World, i| w.items.get(i).map(|i| i.kind);
            let wanted = free
                .iter()
                .position(|&i| kind_of(self, i).is_some_and(|k| self.lacks_jewel(cid, k)));
            if let Some(n) = wanted {
                self.wear_jewel(cid, free.remove(n));
            }
        }
    }

    /// How glad `cid` is of what they wear: twice as glad of a piece with a
    /// gem in it.
    pub(super) fn jewel_joy(&self, cid: CitizenId) -> i8 {
        let pieces = self.jewels_of(cid).iter();
        let joy = pieces.map(|&i| match self.gem_in(i) {
            Some(_) => 2 * JOY_PER_PIECE,
            None => JOY_PER_PIECE,
        });
        joy.sum::<i8>().min(JOY_MOST)
    }

    /// The gem a crafter of `level` cuts from `rough` at the bench at `at`.
    pub(super) fn cut_gem(&self, at: Pos, rough: MaterialId, level: u8) -> MaterialId {
        let place = (at.x as u64) << 40 ^ (at.y as u64) << 20 ^ at.z as u64;
        let roll = Rng::mixed(self.tick ^ place ^ CUT_SALT).next_u64() % 100;
        let quality = Quality::from_roll(shift_roll(roll as u32, level));
        material::cut_of(rough, cut_by(quality))
    }
}

#[cfg(test)]
mod tests;
