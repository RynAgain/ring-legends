//! Finished goods. Raw materials lie in bulk piles, but what a workshop
//! makes from them can be an item: one chair, one pick, each with its
//! material and a quality rolled when it is made. Items lie on tiles,
//! any number on open ground and up to [`ITEMS_PER_TILE`] on a stockpile
//! tile, beside whatever pile is there. Haulers carry them one at a time
//! to stockpiles, like bulk goods.

use std::collections::{BTreeMap, BTreeSet};

use super::{CitizenId, World};
use crate::{Event, Id, Labors, MaterialId, Pos, Rng, Store};

/// Items one stockpile tile holds.
pub const ITEMS_PER_TILE: usize = 4;
/// Item carries one assignment pass hands out.
pub const CARRY_TRIPS_PER_PASS: usize = 8;
/// Mixed into the tick and place to seed each quality roll.
const QUALITY_SALT: u64 = 0x3c6e_f372_fe94_f82b;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    Chair,
    Table,
    Barrel,
    Pick,
    Axe,
}

impl ItemKind {
    pub const ALL: [ItemKind; 5] = [
        ItemKind::Chair,
        ItemKind::Table,
        ItemKind::Barrel,
        ItemKind::Pick,
        ItemKind::Axe,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quality {
    Plain,
    Good,
    Fine,
    Superior,
    Masterwork,
}

impl Quality {
    pub const ALL: [Quality; 5] = [
        Quality::Plain,
        Quality::Good,
        Quality::Fine,
        Quality::Superior,
        Quality::Masterwork,
    ];

    /// The quality a roll of `0..100` gives. Skills do not exist yet, so
    /// every maker rolls on the same table.
    pub fn from_roll(roll: u32) -> Quality {
        match roll {
            0..50 => Quality::Plain,
            50..75 => Quality::Good,
            75..89 => Quality::Fine,
            89..97 => Quality::Superior,
            _ => Quality::Masterwork,
        }
    }
}

pub type ItemId = Id<Item>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub quality: Quality,
    /// Where it lies, or where it was picked up while carried.
    pub at: Pos,
    /// The hauler who claimed it.
    pub carrier: Option<CitizenId>,
}

/// One item on its way to a stockpile tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Carry {
    pub item: ItemId,
    pub to: Pos,
    /// Picked up and on the way to `to`.
    pub carrying: bool,
}

impl World {
    pub fn items(&self) -> &Store<Item> {
        &self.items
    }

    /// Items lying on each tile.
    pub fn item_tiles(&self) -> &BTreeMap<Pos, Vec<ItemId>> {
        &self.item_at
    }

    /// Items lying on `p`.
    pub fn items_at(&self, p: Pos) -> &[ItemId] {
        self.item_at.get(&p).map_or(&[], Vec::as_slice)
    }

    /// Items on the ground or carried, of one kind and material.
    pub fn item_count(&self, kind: ItemKind, material: MaterialId) -> usize {
        self.items
            .iter()
            .filter(|(_, i)| i.kind == kind && i.material == material)
            .count()
    }

    /// Makes an item at `at` with a quality rolled from the tick and place.
    pub(super) fn make_item(&mut self, at: Pos, kind: ItemKind, material: MaterialId) -> ItemId {
        let place = (at.x as u64) << 40 ^ (at.y as u64) << 20 ^ at.z as u64;
        let mut rng = Rng::new(self.tick ^ place ^ QUALITY_SALT);
        let quality = Quality::from_roll((rng.next_u64() % 100) as u32);
        let item = self.items.insert(Item {
            kind,
            material,
            quality,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.events.push(Event::ItemMade {
            at,
            item,
            kind,
            quality,
        });
        item
    }

    fn item_room(&self, p: Pos) -> bool {
        has_room(&self.item_at, &self.items_bound, p)
    }

    /// Lays an item on `p`, or on the nearest tile that takes it when `p`
    /// is a full stockpile tile or cannot be stood on.
    fn place_item(&mut self, item: ItemId, p: Pos) {
        let (map, stockpile) = (&self.map, &self.stockpile);
        let (item_at, bound) = (&self.item_at, &self.items_bound);
        let fits =
            |q: Pos| map.walkable(q) && (!stockpile.contains(&q) || has_room(item_at, bound, q));
        let mut at = p;
        if !fits(p) {
            let mut path = std::mem::take(&mut self.scratch_path);
            let found = self
                .search
                .best(map, p, &mut path, 0, |q| fits(q).then_some((0, ())));
            self.scratch_path = path;
            at = found.map_or(p, |(q, _)| q);
        }
        let i = self.items.get_mut(item).expect("live");
        i.at = at;
        i.carrier = None;
        self.item_at.entry(at).or_default().push(item);
        self.goods_version += 1;
    }

    fn lift_item(&mut self, item: ItemId) {
        let at = self.items.get(item).expect("live").at;
        let here = self
            .item_at
            .get_mut(&at)
            .expect("items on the ground are listed");
        here.retain(|&i| i != item);
        if here.is_empty() {
            self.item_at.remove(&at);
        }
        self.goods_version += 1;
    }

    /// Ends a citizen's carry. A carried item goes down where they stand.
    pub(super) fn drop_carry(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(carry) = citizen.carry.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        let bound = self
            .items_bound
            .get_mut(&carry.to)
            .expect("carries are bound");
        *bound -= 1;
        if *bound == 0 {
            self.items_bound.remove(&carry.to);
        }
        if carry.carrying {
            self.place_item(carry.item, at);
        } else {
            self.items.get_mut(carry.item).expect("live").carrier = None;
        }
        self.goods_version += 1;
    }

    pub(super) fn release_carries(&mut self, affected: impl Fn(&World, &Carry) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.carry.as_ref().is_some_and(|k| affected(self, k)))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_carry(cid);
        }
    }

    /// Moves the items on `p` to `to`, cancelling carries that touch `p`.
    pub(super) fn displace_items(&mut self, p: Pos, to: Pos) {
        self.release_carries(|w, k| {
            k.to == p || (!k.carrying && w.items.get(k.item).expect("live").at == p)
        });
        for item in self.item_at.remove(&p).unwrap_or_default() {
            self.place_item(item, to);
        }
    }

    /// Gives idle haulers items to carry. Each unclaimed item off the
    /// stockpiles looks for the nearest stockpile tile with room, then
    /// for its nearest idle hauler. Regions with no room are known up
    /// front and skipped without a search.
    pub(super) fn assign_carries(&mut self) {
        if self.stockpile.is_empty() || self.item_at.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        if waiting.is_empty() {
            return;
        }
        let mut room = vec![false; self.reach.labels()];
        for &p in &self.stockpile {
            if self.item_room(p)
                && let Some(r) = self.reach.region(&self.map, p)
            {
                room[r as usize] = true;
            }
        }
        let sources: Vec<(Pos, ItemId)> = self
            .item_at
            .iter()
            .filter(|(p, _)| !self.stockpile.contains(p))
            .flat_map(|(&p, ids)| ids.iter().map(move |&i| (p, i)))
            .filter(|&(_, i)| self.items.get(i).expect("live").carrier.is_none())
            .collect();
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % sources.len().max(1);
        let mut trips = 0;
        for &(from, item) in sources[first..].iter().chain(&sources[..first]) {
            let Some(region) = self.reach.region(&self.map, from) else {
                continue;
            };
            if !room[region as usize] || !waiting.any_in(region) {
                continue;
            }
            let only: Option<BTreeSet<Pos>> = self.gives_to(from).cloned();
            if let Some(only) = &only
                && !only
                    .iter()
                    .any(|&q| self.item_room(q) && self.reach.region(&self.map, q) == Some(region))
            {
                continue;
            }
            let mut path = std::mem::take(&mut self.scratch_path);
            let (stockpile, item_at, bound) = (&self.stockpile, &self.item_at, &self.items_bound);
            let found = self.search.best(&self.map, from, &mut path, 0, |q| {
                let linked = only.as_ref().is_none_or(|o| o.contains(&q));
                (linked && stockpile.contains(&q) && has_room(item_at, bound, q)).then_some((0, ()))
            });
            self.scratch_path = path;
            let Some((to, _)) = found else {
                if only.is_none() {
                    room[region as usize] = false;
                }
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting(from, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            *self.items_bound.entry(to).or_default() += 1;
            self.items.get_mut(item).expect("live").carrier = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.carry = Some(Carry {
                item,
                to,
                carrying: false,
            });
            if !self.item_room(to) {
                room[region as usize] = self
                    .stockpile
                    .iter()
                    .any(|&q| self.item_room(q) && self.reach.region(&self.map, q) == Some(region));
            }
            if waiting.is_empty() || trips == CARRY_TRIPS_PER_PASS {
                break;
            }
        }
    }

    /// Picks up or puts down for a hauler carrying an item at the end of
    /// a path.
    pub(super) fn work_carry(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, carry) = (citizen.pos, citizen.carry.expect("called for carriers"));
        if !carry.carrying {
            if at != self.items.get(carry.item).expect("live").at {
                self.drop_carry(cid);
                return;
            }
            self.lift_item(carry.item);
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = carry.to;
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.carry = Some(Carry {
                carrying: true,
                ..carry
            });
            if found.is_none() {
                self.drop_carry(cid);
            }
        } else if at == carry.to {
            let bound = self.items_bound.get_mut(&at).expect("carries are bound");
            *bound -= 1;
            if *bound == 0 {
                self.items_bound.remove(&at);
            }
            self.citizens.get_mut(cid).expect("live").carry = None;
            self.place_item(carry.item, at);
            self.events.push(Event::ItemStored {
                item: carry.item,
                at,
            });
        } else {
            self.drop_carry(cid);
        }
    }

    /// Each item on the ground listed once on its tile, carried ones on
    /// no tile, each carrier and item pointing at each other, bound
    /// counts matching the carries, and no stockpile tile holding more
    /// than it takes.
    pub(super) fn items_consistent(&self) -> Result<(), Pos> {
        let mut listed: BTreeMap<ItemId, Pos> = BTreeMap::new();
        for (&p, ids) in &self.item_at {
            if ids.is_empty() || !self.map.walkable(p) {
                return Err(p);
            }
            for &i in ids {
                let lies = self.items.get(i).is_some_and(|item| item.at == p);
                if !lies || listed.insert(i, p).is_some() {
                    return Err(p);
                }
            }
        }
        let mut bound: BTreeMap<Pos, usize> = BTreeMap::new();
        for (cid, c) in self.citizens.iter() {
            let Some(k) = c.carry else { continue };
            *bound.entry(k.to).or_default() += 1;
            let fits = self.items.get(k.item).is_some_and(|i| {
                i.carrier == Some(cid) && listed.contains_key(&k.item) != k.carrying
            });
            if !fits || !self.stockpile.contains(&k.to) {
                return Err(k.to);
            }
        }
        for (id, item) in self.items.iter() {
            let carried = item.carrier.is_some_and(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.carry)
                    .is_some_and(|k| k.item == id && k.carrying)
            });
            let claimed = item.carrier.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.carry)
                    .is_some_and(|k| k.item == id)
            });
            if !claimed || listed.contains_key(&id) == carried {
                return Err(item.at);
            }
        }
        if bound != self.items_bound {
            return Err(bound.keys().next().copied().unwrap_or_default());
        }
        // A tile made stockpile under a heap can hold more than it
        // takes, but nobody brings more to it.
        for (&p, &n) in &bound {
            if self.items_at(p).len() + n > ITEMS_PER_TILE {
                return Err(p);
            }
        }
        Ok(())
    }
}

fn has_room(item_at: &BTreeMap<Pos, Vec<ItemId>>, bound: &BTreeMap<Pos, usize>, p: Pos) -> bool {
    item_at.get(&p).map_or(0, Vec::len) + bound.get(&p).copied().unwrap_or(0) < ITEMS_PER_TILE
}
