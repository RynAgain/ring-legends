//! Boxes and barrels in the stores. One standing on a stockpile tile lets
//! the tile hold three times as much, of one kind. Each store says how many
//! it wants; haulers bring empty ones and fill those tiles first.
//!
//! How much a tile holds is asked here and nowhere else.

use std::collections::{BTreeMap, BTreeSet};

use super::haul::Pile;
use super::{CARRY_TRIPS_PER_PASS, Carry, ITEMS_PER_TILE, STOCKPILE_CAPACITY, World};
use crate::{CitizenId, Item, ItemId, ItemKind, Labors, MaterialId, Pos, Store, material};

/// Units one stockpile tile holds with a box or barrel on it.
pub const BOXED_GOODS: u16 = 120;
/// Items one stockpile tile holds with a box on it.
pub const BOXED_ITEMS: usize = 12;

/// What makes a stockpile tile hold more.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum StoreBin {
    /// Dry goods and finished items.
    Box,
    /// Food, seed and drink. The same barrel a brewery fills.
    Barrel,
}

impl StoreBin {
    pub const ALL: [StoreBin; 2] = [StoreBin::Box, StoreBin::Barrel];

    pub fn item(self) -> ItemKind {
        match self {
            StoreBin::Box => ItemKind::Box,
            StoreBin::Barrel => ItemKind::Barrel,
        }
    }

    /// What `item` can serve as; a barrel only while it is empty.
    fn of(item: &Item) -> Option<StoreBin> {
        let bin = StoreBin::ALL.into_iter().find(|b| b.item() == item.kind)?;
        (item.brew == 0).then_some(bin)
    }

    /// What bulk goods of `m` go in.
    pub fn for_goods(m: MaterialId) -> StoreBin {
        use material::*;
        let seed = matches!(
            m,
            SUNROOT_SEED
                | DIMCAP_SEED
                | GOLDGRAIN_SEED
                | FLAX_SEED
                | HOPVINE_SEED
                | MIRECAP_SEED
                | PALEMALT_SEED
                | SILKCAP_SEED
        );
        let food = matches!(
            m,
            FOOD | DRINK | BREW | WATER | CARCASS | CURED | FLOUR | HOPVINE | PALEMALT
        );
        if seed || food || is_base_food(m) || meal_tier(m) > 0 {
            StoreBin::Barrel
        } else {
            StoreBin::Box
        }
    }

    /// What items of `kind` go in; the big pieces go in nothing.
    pub fn for_item(kind: ItemKind) -> Option<StoreBin> {
        let big = matches!(
            kind,
            ItemKind::Chair
                | ItemKind::Table
                | ItemKind::Bed
                | ItemKind::Barrel
                | ItemKind::Stool
                | ItemKind::Ladder
                | ItemKind::BallistaBolt
                | ItemKind::Box
                | ItemKind::Coffin
                | ItemKind::Statue
                | ItemKind::Chest
                | ItemKind::Wardrobe
        );
        (!big).then_some(StoreBin::Box)
    }
}

/// Something a stockpile tile may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Goods(MaterialId),
    Item(ItemKind),
}

/// How much of `what` a stockpile tile with `bin` on it holds in all.
pub fn tile_holds(bin: Option<StoreBin>, what: Stored) -> usize {
    match (bin, what) {
        (None, Stored::Goods(_)) => usize::from(STOCKPILE_CAPACITY),
        (None, Stored::Item(_)) => ITEMS_PER_TILE,
        (Some(bin), Stored::Goods(m)) if bin == StoreBin::for_goods(m) => BOXED_GOODS.into(),
        (Some(bin), Stored::Item(kind)) if StoreBin::for_item(kind) == Some(bin) => BOXED_ITEMS,
        _ => 0,
    }
}

/// What decides the room left on a stockpile tile. Borrows only what it
/// reads, so a search can ask it.
#[derive(Clone, Copy)]
pub(super) struct Room<'a> {
    pub bins: &'a BTreeMap<Pos, ItemId>,
    pub items: &'a Store<Item>,
    pub item_at: &'a BTreeMap<Pos, Vec<ItemId>>,
    pub bound: &'a BTreeMap<Pos, usize>,
    pub piles: &'a BTreeMap<Pos, Pile>,
}

macro_rules! room {
    ($w:expr) => {
        crate::world::stores::Room {
            bins: &$w.store_bins,
            items: &$w.items,
            item_at: &$w.item_at,
            bound: &$w.items_bound,
            piles: &$w.piles,
        }
    };
}
pub(super) use room;

impl Room<'_> {
    pub fn bin(self, p: Pos) -> Option<StoreBin> {
        let item = self.items.get(*self.bins.get(&p)?)?;
        StoreBin::ALL.into_iter().find(|b| b.item() == item.kind)
    }

    #[inline]
    fn items_due(self, p: Pos) -> usize {
        self.item_at.get(&p).map_or(0, Vec::len) + self.bound.get(&p).copied().unwrap_or(0)
    }

    /// Whether goods of `material` may lie on `p`: a box or barrel takes
    /// only what goes in it, and not beside items.
    pub fn takes(self, p: Pos, material: MaterialId) -> bool {
        self.piles.get(&p).is_none_or(|q| q.accepts(material))
            && self
                .bin(p)
                .is_none_or(|bin| bin == StoreBin::for_goods(material) && self.items_due(p) == 0)
    }

    /// Units of `material` the stockpile tile `p` still takes, those on
    /// their way counted.
    #[inline]
    pub fn goods(self, p: Pos, material: MaterialId) -> u16 {
        let due = match self.piles.get(&p) {
            Some(q) if !q.accepts(material) => return 0,
            Some(q) => q.amount + q.incoming,
            None => 0,
        };
        self.goods_over(p, material, due)
    }

    /// The same for a tile known to take `material` and to have `due`
    /// units there or on their way.
    #[inline]
    pub fn goods_over(self, p: Pos, material: MaterialId, due: u16) -> u16 {
        if due >= BOXED_GOODS || (due >= STOCKPILE_CAPACITY && self.bins.is_empty()) {
            return 0;
        }
        let bin = self.bin(p);
        if bin.is_some() && self.items_due(p) > 0 {
            return 0;
        }
        (tile_holds(bin, Stored::Goods(material)) as u16).saturating_sub(due)
    }

    /// Items of `kind` the stockpile tile `p` still takes, those on their
    /// way counted.
    pub fn items(self, p: Pos, kind: ItemKind) -> usize {
        let bin = self.bin(p);
        let due = self.items_due(p);
        if bin.is_some() && due > 0 && self.boxed_kind(p) != Some(kind) {
            return 0;
        }
        if bin.is_some() && self.piles.get(&p).is_some_and(|q| !q.idle()) {
            return 0;
        }
        tile_holds(bin, Stored::Item(kind)).saturating_sub(due)
    }

    /// The kind of the items lying on `p`, when there are any.
    fn boxed_kind(self, p: Pos) -> Option<ItemKind> {
        let first = *self.item_at.get(&p)?.first()?;
        self.items.get(first).map(|i| i.kind)
    }

    /// How early an item of `kind` goes to `p`: a box begun with its kind,
    /// then an empty one, then the open floor. `None` without room.
    pub fn rank(self, p: Pos, kind: ItemKind) -> Option<u8> {
        if self.items(p, kind) == 0 {
            return None;
        }
        Some(match self.bin(p) {
            None => OPEN_FLOOR,
            Some(_) if self.items_due(p) == 0 => EMPTY_BOX,
            Some(_) => BEGUN_BOX,
        })
    }

    /// Units of goods `p` holds in all, as far as it is there for goods.
    fn whole(self, p: Pos) -> u32 {
        u32::from(match self.bin(p) {
            None => STOCKPILE_CAPACITY,
            Some(_) if self.items_due(p) > 0 => 0,
            Some(_) => BOXED_GOODS,
        })
    }
}

const BEGUN_BOX: u8 = 0;
const EMPTY_BOX: u8 = 1;
const OPEN_FLOOR: u8 = 2;

/// Where items can go, by region, so that none searches a region that has
/// no room for it.
pub(super) struct ItemSpace {
    open: Vec<bool>,
    empty: BTreeSet<u32>,
    begun: BTreeSet<(u32, ItemKind)>,
}

impl ItemSpace {
    /// The best [`Room::rank`] `region` offers an item of `kind`.
    pub fn best(&self, region: u32, kind: ItemKind) -> Option<u8> {
        if self.begun.contains(&(region, kind)) {
            Some(BEGUN_BOX)
        } else if StoreBin::for_item(kind).is_some() && self.empty.contains(&region) {
            Some(EMPTY_BOX)
        } else {
            self.open[region as usize].then_some(OPEN_FLOOR)
        }
    }
}

impl World {
    /// The boxes and barrels standing on stockpile tiles.
    pub fn store_bins(&self) -> &BTreeMap<Pos, ItemId> {
        &self.store_bins
    }

    /// What stands on the stockpile tile `p`.
    pub fn store_bin(&self, p: Pos) -> Option<StoreBin> {
        room!(self).bin(p)
    }

    /// Boxes or barrels the store joined to `p` is told to hold.
    pub fn store_wants(&self, p: Pos, bin: StoreBin) -> u16 {
        if self.store_wants.is_empty() {
            return 0;
        }
        let patch = self.stockpile_patch(p);
        patch
            .iter()
            .filter(|q| self.store_wants.get(q) == Some(&bin))
            .count() as u16
    }

    /// Units of bulk goods on `tiles`, and how many they hold in all.
    pub fn store_fill<'a>(&self, tiles: impl IntoIterator<Item = &'a Pos>) -> (u32, u32) {
        let room = room!(self);
        tiles.into_iter().fold((0, 0), |(held, whole), p| {
            let here = self.piles.get(p).map_or(0, |pile| u32::from(pile.amount));
            (held + here, whole + room.whole(*p))
        })
    }

    pub(super) fn item_space(&self) -> ItemSpace {
        let mut space = ItemSpace {
            open: vec![false; self.reach.labels()],
            empty: BTreeSet::new(),
            begun: BTreeSet::new(),
        };
        for &p in &self.stockpile {
            if !self.store_bins.contains_key(&p)
                && self.open_room(p)
                && let Some(r) = self.reach.region(&self.map, p)
            {
                space.open[r as usize] = true;
            }
        }
        self.box_space(&mut space);
        space
    }

    fn box_space(&self, space: &mut ItemSpace) {
        space.empty.clear();
        space.begun.clear();
        let room = room!(self);
        for &p in self.store_bins.keys() {
            let Some(r) = self.reach.region(&self.map, p) else {
                continue;
            };
            match room.boxed_kind(p) {
                Some(kind) if room.items(p, kind) > 0 => {
                    space.begun.insert((r, kind));
                }
                // Any small thing tells whether the box stands empty.
                None if room.items(p, ItemKind::Ring) > 0 => {
                    space.empty.insert(r);
                }
                _ => {}
            }
        }
    }

    /// Whether the open stockpile tile `p` takes another item.
    fn open_room(&self, p: Pos) -> bool {
        room!(self).items_due(p) < tile_holds(None, Stored::Item(ItemKind::Chair))
    }

    /// Keeps `space` right after an item was sent to `to`.
    pub(super) fn item_sent(&self, space: &mut ItemSpace, to: Pos, region: u32) {
        if self.store_bins.contains_key(&to) {
            self.box_space(space);
        } else if !self.open_room(to) {
            space.open[region as usize] = self.stockpile.iter().any(|&q| {
                !self.store_bins.contains_key(&q)
                    && self.open_room(q)
                    && self.reach.region(&self.map, q) == Some(region)
            });
        }
    }

    /// Tells the store joined to `at` how many boxes or barrels to hold.
    /// What it has too many of goes back, the emptiest first.
    pub(super) fn set_store_bins(&mut self, at: Pos, bin: StoreBin, count: u16) {
        let patch = self.stockpile_patch(at);
        let mut told: Vec<Pos> = Vec::new();
        let mut open: Vec<Pos> = Vec::new();
        for &p in &patch {
            match self.store_wants.get(&p) {
                Some(&b) if b == bin => told.push(p),
                Some(_) => {}
                None => open.push(p),
            }
        }
        let count = usize::from(count);
        if let Some(more) = count.checked_sub(told.len()) {
            self.store_wants
                .extend(open.into_iter().take(more).map(|p| (p, bin)));
            return;
        }
        told.sort_by_key(|&p| (self.store_bins.contains_key(&p), self.held_on(p), p));
        for &p in &told[..told.len() - count] {
            self.store_wants.remove(&p);
            self.free_bin(p);
        }
    }

    /// How much lies on `p`, an item for as much as the goods it displaces.
    fn held_on(&self, p: Pos) -> usize {
        let goods = self.piles.get(&p).map_or(0, |q| q.amount + q.incoming);
        let share = usize::from(STOCKPILE_CAPACITY) / ITEMS_PER_TILE;
        usize::from(goods) + self.items_at(p).len() * share
    }

    /// Takes the box or barrel off `p` and lays it there as an item. What
    /// the tile no longer holds goes loose beside the store.
    pub(super) fn free_bin(&mut self, p: Pos) {
        if let Some(item) = self.lift_bin(p) {
            self.place_item(item, p);
        }
    }

    /// Destroys the box or barrel on `p`.
    pub(super) fn break_bin(&mut self, p: Pos) {
        if let Some(item) = self.lift_bin(p) {
            self.items.remove(item);
        }
    }

    fn lift_bin(&mut self, p: Pos) -> Option<ItemId> {
        let item = self.store_bins.remove(&p)?;
        self.goods_version += 1;
        if !self.stockpile.contains(&p) {
            return Some(item);
        }
        self.release_hauls(|h| h.to == p);
        self.release_carries(|_, k| k.to == p);
        if let Some(&pile) = self.piles.get(&p) {
            let over = pile.amount - pile.amount.min(pile.reserved.max(STOCKPILE_CAPACITY));
            if over > 0 && self.lay_loose(p, pile.material, over, pile.age) {
                self.piles.get_mut(&p).expect("still there").amount -= over;
            }
        }
        let over = self.items_at(p).len().saturating_sub(ITEMS_PER_TILE);
        let unclaimed = |i: &ItemId| self.items.get(*i).is_some_and(|i| i.carrier.is_none());
        let loose = self.items_at(p).iter().rev().copied().filter(unclaimed);
        for i in loose.take(over).collect::<Vec<_>>() {
            self.lift_item(i);
            self.place_item(i, p);
        }
        Some(item)
    }

    /// Lays goods on the nearest tile outside the stores that takes them.
    /// False when there is none.
    fn lay_loose(&mut self, from: Pos, m: MaterialId, amount: u16, age: u16) -> bool {
        let mut path = std::mem::take(&mut self.scratch_path);
        let (piles, stockpile) = (&self.piles, &self.stockpile);
        let found = self.search.best(&self.map, from, &mut path, 0, |q| {
            let free = !stockpile.contains(&q) && piles.get(&q).is_none_or(|o| o.accepts(m));
            free.then_some((0, ()))
        });
        self.scratch_path = path;
        let Some((q, _)) = found else {
            return false;
        };
        self.add_goods(q, m, amount);
        let pile = self.piles.get_mut(&q).expect("just laid");
        pile.age = pile.age.max(age);
        true
    }

    /// Moves a pile out of a box or barrel whose tile is gone: as much as
    /// fits to `to`, the rest loose.
    pub(super) fn tip_out(&mut self, to: Pos, pile: Pile) {
        let here = if self.stockpile.contains(&to) {
            room!(self).goods(to, pile.material).min(pile.amount)
        } else {
            pile.amount
        };
        self.drop_goods(to, pile.material, here);
        let rest = pile.amount - here;
        if rest > 0 && !self.lay_loose(to, pile.material, rest, pile.age) {
            self.drop_goods(to, pile.material, rest);
        }
    }

    /// Empty barrels outside the stores beyond what the breweries are
    /// told to fill; below zero when they lack some.
    fn spare_barrels(&self) -> i64 {
        let out = self.barrels_about();
        i64::from(out) - i64::from(super::autoplan_life::barrels_for_drink(self).0)
    }

    /// Barrels, full or not, that no store has taken.
    pub(super) fn barrels_about(&self) -> u32 {
        let all = self
            .items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Barrel)
            .count();
        let stored = self
            .store_bins
            .values()
            .filter(|&&i| {
                self.items
                    .get(i)
                    .is_some_and(|i| i.kind == ItemKind::Barrel)
            })
            .count();
        (all - stored) as u32
    }

    /// Sends idle haulers for the boxes and barrels the stores want, and
    /// gives a barrel back while the breweries lack one.
    pub(super) fn assign_bins(&mut self) {
        if self.store_wants.is_empty() {
            return;
        }
        let barrels = self.store_wants.values().any(|&b| b == StoreBin::Barrel);
        let mut spare = if barrels { self.spare_barrels() } else { 0 };
        if spare < 0
            && let Some(p) = self
                .store_bins
                .keys()
                .copied()
                .filter(|&p| self.store_bin(p) == Some(StoreBin::Barrel))
                .min_by_key(|&p| (self.held_on(p), p))
        {
            self.free_bin(p);
            return;
        }
        if self.store_bins.len() == self.store_wants.len() {
            return;
        }
        let used = self.items_in_use();
        let mut free: Vec<(StoreBin, Pos, ItemId)> = Vec::new();
        for (id, item) in self.items.iter() {
            if let Some(bin) = StoreBin::of(item)
                && item.carrier.is_none()
                && !used.contains(&id)
            {
                free.push((bin, item.at, id));
            }
        }
        if free.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        if waiting.is_empty() {
            return;
        }
        let coming: Vec<(StoreBin, Pos)> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| {
                let k = c.carry?;
                Some((StoreBin::of(self.items.get(k.item)?)?, k.to))
            })
            .collect();
        spare -= coming.iter().filter(|c| c.0 == StoreBin::Barrel).count() as i64;
        let mut trips = 0;
        let mut seen: BTreeSet<Pos> = BTreeSet::new();
        for p in self.store_wants.keys().copied().collect::<Vec<_>>() {
            if seen.contains(&p) {
                continue;
            }
            let patch = self.stockpile_patch(p);
            for bin in StoreBin::ALL {
                let short = patch
                    .iter()
                    .filter(|q| self.store_wants.get(q) == Some(&bin))
                    .filter(|q| !self.store_bins.contains_key(q))
                    .count();
                let due = coming
                    .iter()
                    .filter(|(b, to)| *b == bin && patch.contains(to));
                let short = short.saturating_sub(due.count());
                if short == 0 || !free.iter().any(|f| f.0 == bin) {
                    continue;
                }
                for to in self.bin_spots(&patch, bin).into_iter().take(short) {
                    if bin == StoreBin::Barrel && spare <= 0 {
                        break;
                    }
                    let region = self.reach.region(&self.map, to);
                    let far =
                        |p: Pos| (p.x - to.x).abs() + (p.y - to.y).abs() + 4 * (p.z - to.z).abs();
                    let near = free
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.0 == bin && self.reach.region(&self.map, f.1) == region)
                        .min_by_key(|(_, f)| (far(f.1), f.1, f.2))
                        .map(|(i, f)| (i, f.1, f.2));
                    let Some((i, from, item)) = near else {
                        break;
                    };
                    let Some((cid, path)) = self.nearest_waiting(from, 1, &mut waiting).pop()
                    else {
                        continue;
                    };
                    free.swap_remove(i);
                    self.begin_carry(cid, path, item, to);
                    spare -= i64::from(bin == StoreBin::Barrel);
                    trips += 1;
                    if trips == CARRY_TRIPS_PER_PASS || waiting.is_empty() {
                        return;
                    }
                }
            }
            seen.extend(patch);
        }
    }

    pub(super) fn begin_carry(&mut self, cid: CitizenId, path: Vec<Pos>, item: ItemId, to: Pos) {
        *self.items_bound.entry(to).or_default() += 1;
        self.items.get_mut(item).expect("live").carrier = Some(cid);
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path = path;
        citizen.carry = Some(Carry {
            item,
            to,
            carrying: false,
        });
    }

    /// The tiles of `patch` where a `bin` may stand, the fullest first.
    fn bin_spots(&self, patch: &BTreeSet<Pos>, bin: StoreBin) -> Vec<Pos> {
        let mut spots: Vec<(usize, Pos)> = patch
            .iter()
            .filter(|&&p| !self.items_bound.contains_key(&p) && self.bin_fits(p, bin))
            .map(|&p| (self.held_on(p), p))
            .collect();
        spots.sort_by_key(|&(held, p)| (std::cmp::Reverse(held), p));
        spots.into_iter().map(|(_, p)| p).collect()
    }

    /// Whether what lies on `p` is of one kind that goes in `bin`, and
    /// nothing else stands there.
    fn bin_fits(&self, p: Pos, bin: StoreBin) -> bool {
        if self.store_bins.contains_key(&p)
            || self.furniture.contains_key(&p)
            || self.sites.contains_key(&p)
        {
            return false;
        }
        let pile = self.piles.get(&p).filter(|q| q.amount > 0);
        let mut kinds = self
            .items_at(p)
            .iter()
            .filter_map(|&i| self.items.get(i))
            .map(|i| i.kind);
        match (pile, kinds.next()) {
            (None, None) => true,
            (Some(q), None) => StoreBin::for_goods(q.material) == bin,
            (None, Some(kind)) => StoreBin::for_item(kind) == Some(bin) && kinds.all(|k| k == kind),
            (Some(_), Some(_)) => false,
        }
    }

    /// Stands `item`, just carried to `p`, on the tile when its store
    /// still wants it. False when it is to lie there like any item.
    pub(super) fn stand_bin(&mut self, item: ItemId, p: Pos) -> bool {
        let Some(bin) = self.items.get(item).and_then(StoreBin::of) else {
            return false;
        };
        if self.store_wants.len() == self.store_bins.len()
            || !self.stockpile.contains(&p)
            || !self.bin_fits(p, bin)
            || (bin == StoreBin::Barrel && self.spare_barrels() <= 0)
        {
            return false;
        }
        let open =
            |q: &&Pos| self.store_wants.get(q) == Some(&bin) && !self.store_bins.contains_key(q);
        let told = if open(&&p) {
            Some(p)
        } else {
            self.stockpile_patch(p).iter().find(open).copied()
        };
        let Some(told) = told else {
            return false;
        };
        // The order stays with the tile the box stands on, so both go
        // together when the store is cut up.
        if told != p {
            match self.store_wants.insert(p, bin) {
                Some(other) => self.store_wants.insert(told, other),
                None => self.store_wants.remove(&told),
            };
        }
        let items = !self.items_at(p).is_empty();
        self.release_hauls(|h| h.to == p && (items || StoreBin::for_goods(h.material) != bin));
        self.release_carries(|_, k| k.to == p);
        let i = self.items.get_mut(item).expect("live");
        (i.at, i.carrier) = (p, None);
        self.store_bins.insert(p, item);
        self.goods_version += 1;
        true
    }

    /// Each box or barrel in a store stands on a stockpile tile told to
    /// hold one, empty of drink and claimed by nobody.
    pub(super) fn stores_consistent(&self) -> Result<(), Pos> {
        for &p in self.store_wants.keys() {
            if !self.stockpile.contains(&p) {
                return Err(p);
            }
        }
        for (&p, &i) in &self.store_bins {
            let told = self.store_wants.get(&p);
            let fits = self.items.get(i).is_some_and(|item| {
                item.at == p && item.carrier.is_none() && StoreBin::of(item).as_ref() == told
            });
            if !fits {
                return Err(p);
            }
        }
        Ok(())
    }
}
