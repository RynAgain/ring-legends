//! Finished goods. Raw materials lie in bulk piles, but what a workshop
//! makes from them can be an item: one chair, one pick, each with its
//! material and a quality rolled when it is made. Items lie on tiles,
//! any number on open ground and up to [`ITEMS_PER_TILE`] on a stockpile
//! tile, beside whatever pile is there. Haulers carry them one at a time
//! to stockpiles, like bulk goods. A chair or table can be set up as
//! furniture: a builder brings the item to the site, and the item stays
//! with the piece, given back when the piece goes.

use std::collections::{BTreeMap, BTreeSet};

use super::{CitizenId, World};
use crate::book::Drift;
use crate::skills::shift_roll;
use crate::{Book, Event, Happened, Id, Labors, MaterialId, PersonId, Pos, Rng, Store, Subject};

/// Items one stockpile tile holds.
pub const ITEMS_PER_TILE: usize = 4;
/// Item carries one assignment pass hands out.
pub const CARRY_TRIPS_PER_PASS: usize = 8;
/// Mixed into the tick and place to seed each quality roll.
/// Per mille chance a history entry slips in a copy by a copyist with no
/// skill, and what each level of the WRITING skill takes off it.
const COPY_SLIP: u64 = 350;
const COPY_SKILL: u64 = 30;
const COPY_SALT: u64 = 0x7f4a_7c15_9e37_79b9;
const QUALITY_SALT: u64 = 0x3c6e_f372_fe94_f82b;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ItemKind {
    Chair,
    Table,
    Bed,
    Barrel,
    Pick,
    Axe,
    /// A trigger and catch cut from stone, set into every lever, bridge
    /// and trap.
    Mechanism,
    /// Lifts the worker one level to a job above.
    Stool,
    /// Lifts the worker up to two levels.
    Ladder,
    /// Played at a tavern; one people's instrument.
    Drum,
    /// Played at a tavern; one people's instrument.
    Pipe,
    /// One of a kind; its words are in the lore's book registry.
    Book,
    /// Arms and armour. Stats are in [`super::arms`].
    Sword,
    Spear,
    Bow,
    Shield,
    Helm,
    Mail,
    Greaves,
    /// Ammunition. Items do not stack, so each arrow or bolt is its own
    /// item, made one to an order.
    Arrow,
    Bolt,
    /// Ammunition for a ballista. See [`super::engines`].
    BallistaBolt,
    /// A set of clothes. See [`super::clothes`].
    Clothes,
    /// The One. There is only one, it never breaks and no one takes it
    /// from a pile; see [`super::ring`].
    Ring,
    /// Forged with magic; see [`crate::Magic`].
    MagicRing,
    Amulet,
}

impl ItemKind {
    pub const ALL: [ItemKind; 26] = [
        ItemKind::Chair,
        ItemKind::Table,
        ItemKind::Bed,
        ItemKind::Barrel,
        ItemKind::Pick,
        ItemKind::Axe,
        ItemKind::Mechanism,
        ItemKind::Stool,
        ItemKind::Ladder,
        ItemKind::Drum,
        ItemKind::Pipe,
        ItemKind::Book,
        ItemKind::Sword,
        ItemKind::Spear,
        ItemKind::Bow,
        ItemKind::Shield,
        ItemKind::Helm,
        ItemKind::Mail,
        ItemKind::Greaves,
        ItemKind::Arrow,
        ItemKind::Bolt,
        ItemKind::BallistaBolt,
        ItemKind::Clothes,
        ItemKind::Ring,
        ItemKind::MagicRing,
        ItemKind::Amulet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Chair => "chair",
            ItemKind::Table => "table",
            ItemKind::Bed => "bed",
            ItemKind::Barrel => "barrel",
            ItemKind::Pick => "pick",
            ItemKind::Axe => "axe",
            ItemKind::Mechanism => "mechanism",
            ItemKind::Stool => "stool",
            ItemKind::Ladder => "ladder",
            ItemKind::Drum => "drum",
            ItemKind::Pipe => "pipe",
            ItemKind::Book => "book",
            ItemKind::Sword => "sword",
            ItemKind::Spear => "spear",
            ItemKind::Bow => "bow",
            ItemKind::Shield => "shield",
            ItemKind::Helm => "helm",
            ItemKind::Mail => "mail",
            ItemKind::Greaves => "greaves",
            ItemKind::Arrow => "arrow",
            ItemKind::Bolt => "bolt",
            ItemKind::BallistaBolt => "ballista bolt",
            ItemKind::Clothes => "clothes",
            ItemKind::Ring => "ring",
            ItemKind::MagicRing => "magic ring",
            ItemKind::Amulet => "amulet",
        }
    }

    /// Whether a forge makes it with magic, which takes arcane skill.
    pub fn is_magic(self) -> bool {
        matches!(self, ItemKind::MagicRing | ItemKind::Amulet)
    }

    /// Levels the item lifts a worker; 0 for anything that is no step.
    pub fn reach(self) -> u8 {
        match self {
            ItemKind::Stool => 1,
            ItemKind::Ladder => 2,
            _ => 0,
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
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

    /// The quality a roll of `0..100` gives. A maker's skill lifts the
    /// roll first, so every maker rolls on the same table.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub quality: Quality,
    /// Units of brew inside. Only a barrel holds any; one with none is
    /// empty and free to be filled again.
    pub brew: u8,
    /// The colonist who made it, when someone of the history did.
    pub maker: Option<PersonId>,
    /// The book a Book item is, by id in the lore's registry.
    pub book: Option<crate::BookId>,
    /// What a forged ring or amulet holds; see [`crate::Magic`].
    pub magic: Option<crate::Magic>,
    /// Where it lies, or where it was picked up while carried.
    pub at: Pos,
    /// The hauler who claimed it.
    pub carrier: Option<CitizenId>,
}

/// One item on its way to a stockpile tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

    /// Items on the ground or carried, of one kind and material. Items
    /// set up as furniture or brought to a site are not counted.
    pub fn item_count(&self, kind: ItemKind, material: MaterialId) -> usize {
        let used = self.items_in_use();
        self.items
            .iter()
            .filter(|(id, i)| i.kind == kind && i.material == material && !used.contains(id))
            .count()
    }

    /// The item each piece of furniture was set up from.
    pub fn placed_items(&self) -> &BTreeMap<Pos, ItemId> {
        &self.placed
    }

    /// Items set up as furniture, brought to a site or held by a brewery.
    pub(super) fn items_in_use(&self) -> BTreeSet<ItemId> {
        self.placed
            .values()
            .copied()
            .chain(self.sites.values().filter_map(|s| s.item))
            .chain(self.workshops.values().filter_map(|w| w.barrel))
            .chain(self.the_one.item)
            .collect()
    }

    /// Unclaimed items lying on the ground, by region and kind.
    pub(super) fn free_items_by_region(&self) -> BTreeMap<(u32, ItemKind), u32> {
        let mut out = BTreeMap::new();
        for (&p, ids) in &self.item_at {
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            for &i in ids {
                let item = self.items.get(i).expect("listed items are live");
                if item.carrier.is_none() && item.brew == 0 {
                    *out.entry((region, item.kind)).or_default() += 1;
                }
            }
        }
        out
    }

    /// The nearest unclaimed item of `kind` from `start`, with its tile and
    /// the path to it.
    pub(super) fn item_for(
        &mut self,
        start: Pos,
        kind: ItemKind,
        path: &mut Vec<Pos>,
    ) -> Option<(Pos, ItemId)> {
        let (items, item_at) = (&self.items, &self.item_at);
        let found = self.search.best(&self.map, start, path, 0, |p| {
            let ids = item_at.get(&p)?;
            ids.iter()
                .copied()
                .find(|&i| {
                    let item = items.get(i).expect("listed items are live");
                    item.kind == kind && item.brew == 0 && item.carrier.is_none()
                })
                .map(|i| (0, i))
        });
        found.map(|(p, (_, i))| (p, i))
    }

    pub(super) fn claim_item(&mut self, item: ItemId, cid: CitizenId) {
        self.items.get_mut(item).expect("live").carrier = Some(cid);
        self.goods_version += 1;
    }

    /// Puts down an item carried to `at`, or frees one still to be
    /// picked up.
    pub(super) fn release_item(&mut self, item: ItemId, at: Pos, carrying: bool) {
        if carrying {
            self.place_item(item, at);
        } else {
            self.items.get_mut(item).expect("live").carrier = None;
            self.goods_version += 1;
        }
    }

    /// Makes an item at `at` with a quality rolled from the tick and place,
    /// lifted by the maker's crafting level.
    pub(super) fn make_item(
        &mut self,
        at: Pos,
        kind: ItemKind,
        material: MaterialId,
        level: u8,
        maker: Option<PersonId>,
    ) -> ItemId {
        self.make_item_capped(at, kind, material, level, maker, Quality::Masterwork)
    }

    /// Like [`World::make_item`], but never better than `cap`.
    pub(super) fn make_item_capped(
        &mut self,
        at: Pos,
        kind: ItemKind,
        material: MaterialId,
        level: u8,
        maker: Option<PersonId>,
        cap: Quality,
    ) -> ItemId {
        let place = (at.x as u64) << 40 ^ (at.y as u64) << 20 ^ at.z as u64;
        let mut rng = Rng::new(self.tick ^ place ^ QUALITY_SALT);
        let quality = Quality::from_roll(shift_roll((rng.next_u64() % 100) as u32, level)).min(cap);
        let item = self.items.insert(Item {
            kind,
            material,
            quality,
            brew: 0,
            maker,
            book: None,
            magic: None,
            at,
            carrier: None,
        });
        if let (Quality::Masterwork, Some(maker)) = (quality, maker) {
            self.chronicle(Happened::MasterworkMade { maker, kind });
        }
        self.place_item(item, at);
        self.events.push(Event::ItemMade {
            at,
            item,
            kind,
            quality,
        });
        item
    }

    pub(super) fn item_room(&self, p: Pos) -> bool {
        has_room(&self.item_at, &self.items_bound, p)
    }

    /// Lays an item on `p`, or on the nearest tile that takes it when `p`
    /// is a full stockpile tile or cannot be stood on.
    pub(super) fn place_item(&mut self, item: ItemId, p: Pos) {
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

    pub(super) fn lift_item(&mut self, item: ItemId) {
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
        self.release_item(carry.item, at, carry.carrying);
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
        self.release_climbs_at(p);
        let items = &self.items;
        let fetching: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.build
                    .and_then(|b| b.item)
                    .is_some_and(|f| !f.carrying && items.get(f.item).expect("live").at == p)
            })
            .map(|(id, _)| id)
            .collect();
        for cid in fetching {
            self.drop_build(cid);
        }
        let barrel_fetchers: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.craft
                    .and_then(|k| k.barrel)
                    .is_some_and(|f| !f.carrying && self.items.get(f.item).expect("live").at == p)
            })
            .map(|(id, _)| id)
            .collect();
        for cid in barrel_fetchers {
            self.drop_craft(cid);
        }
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
            if let Some(k) = c.carry {
                *bound.entry(k.to).or_default() += 1;
                if !self.stockpile.contains(&k.to) {
                    return Err(k.to);
                }
            }
            if let Some(b) = c.build
                && let Some(f) = b.item
            {
                let wanted = self.sites.get(&b.site).and_then(|s| s.wanted_item());
                let kind = self.items.get(f.item).map(|i| i.kind);
                if b.fetch.is_some() || wanted.is_none() || wanted != kind {
                    return Err(b.site);
                }
            }
            if let Some((item, carrying)) = c.item_claim() {
                let fits = self.items.get(item).is_some_and(|i| i.carrier == Some(cid))
                    && listed.contains_key(&item) != carrying;
                if !fits {
                    return Err(c.pos);
                }
            }
        }
        // A barrel held by a brewery sits on its tile, empty.
        let mut held: BTreeMap<ItemId, Pos> = BTreeMap::new();
        for (&p, shop) in &self.workshops {
            let Some(i) = shop.barrel else { continue };
            let fits = self.items.get(i).is_some_and(|item| {
                item.at == p
                    && item.carrier.is_none()
                    && item.kind == ItemKind::Barrel
                    && item.brew == 0
            });
            if !fits || held.insert(i, p).is_some() {
                return Err(p);
            }
        }
        // Items set up as furniture or brought to a site sit on its tile,
        // unlisted and unclaimed, and are of the kind the piece takes.
        let mut used: BTreeMap<ItemId, Pos> = BTreeMap::new();
        let sites = self
            .sites
            .iter()
            .filter_map(|(&p, s)| Some((p, s.item?, s.piece)));
        let placed = self.placed.iter().map(|(&p, &i)| {
            let piece = self.furniture.get(&p).map(|&f| crate::Piece::Furniture(f));
            (p, i, piece.unwrap_or(crate::Piece::Wall))
        });
        for (p, i, piece) in sites.chain(placed) {
            let fits = self.items.get(i).is_some_and(|item| {
                item.at == p && item.carrier.is_none() && piece.item() == Some(item.kind)
            });
            if !fits || used.insert(i, p).is_some() || held.contains_key(&i) {
                return Err(p);
            }
        }
        used.extend(held);
        if let (Some(item), Some(cid)) = (self.the_one.item, self.the_one.wearer) {
            let Some(c) = self.citizens.get(cid) else {
                return Err(Pos::default());
            };
            if used.insert(item, c.pos).is_some() {
                return Err(c.pos);
            }
        }
        for (id, item) in self.items.iter() {
            let claim = item
                .carrier
                .and_then(|cid| self.citizens.get(cid))
                .and_then(|c| c.item_claim())
                .filter(|&(i, _)| i == id);
            if item.carrier.is_some() && claim.is_none() {
                return Err(item.at);
            }
            let carried = claim.is_some_and(|(_, carrying)| carrying);
            let places = [listed.contains_key(&id), carried, used.contains_key(&id)];
            if places.iter().filter(|&&b| b).count() != 1 {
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

/// A barrel with brew in it lying free on `p`.
pub(super) fn full_barrel_in(
    items: &Store<Item>,
    item_at: &BTreeMap<Pos, Vec<ItemId>>,
    p: Pos,
) -> Option<ItemId> {
    item_at.get(&p)?.iter().copied().find(|&i| {
        let item = items.get(i).expect("listed items are live");
        item.brew > 0 && item.carrier.is_none()
    })
}

pub(super) fn has_room(
    item_at: &BTreeMap<Pos, Vec<ItemId>>,
    bound: &BTreeMap<Pos, usize>,
    p: Pos,
) -> bool {
    item_at.get(&p).map_or(0, Vec::len) + bound.get(&p).copied().unwrap_or(0) < ITEMS_PER_TILE
}

impl World {
    /// Writes a book and lays it at `at`. The registry and the history
    /// both keep it, and `lore.fingerprint` already covers the registry.
    pub fn write_book(
        &mut self,
        at: Pos,
        title: String,
        author: Option<PersonId>,
        medium: crate::Medium,
        language: crate::Folk,
        contents: Vec<crate::Knowledge>,
    ) -> ItemId {
        let id = self.new_book(Book {
            title,
            author,
            medium,
            language,
            contents: Book::capped(contents),
            destroyed: false,
            copy_of: None,
            drift: Vec::new(),
        });
        self.chronicle(Happened::BookWritten { book: id, author });
        self.book_item(at, id)
    }

    /// Copies a book to a new item at `at`. A copyist of little skill
    /// slips: see `drift_copy`.
    pub fn copy_book(
        &mut self,
        at: Pos,
        original: crate::BookId,
        copyist: Option<PersonId>,
        skill: u8,
    ) -> Option<ItemId> {
        self.copy_changed(at, original, copyist, skill, |_| {})
    }

    /// Copies a book into another tongue, under the title `title`. It
    /// drifts like any copy.
    pub fn translate_book(
        &mut self,
        at: Pos,
        original: crate::BookId,
        to: crate::Folk,
        title: String,
        translator: Option<PersonId>,
        skill: u8,
    ) -> Option<ItemId> {
        self.copy_changed(at, original, translator, skill, |b| {
            b.language = to;
            b.title = title;
        })
    }

    fn copy_changed(
        &mut self,
        at: Pos,
        original: crate::BookId,
        copyist: Option<PersonId>,
        skill: u8,
        change: impl FnOnce(&mut Book),
    ) -> Option<ItemId> {
        let from = self.people.lore.books.get(original as usize)?;
        if from.destroyed {
            return None;
        }
        let mut copy = Book {
            copy_of: Some(original),
            ..from.clone()
        };
        change(&mut copy);
        let id = self.people.lore.books.len() as crate::BookId;
        self.drift_copy(&mut copy, id, skill);
        let id = self.new_book(copy);
        self.chronicle(Happened::BookCopied {
            book: id,
            original,
            copyist,
        });
        Some(self.book_item(at, id))
    }

    /// Each history entry of a new copy slips with a chance of
    /// `COPY_SLIP - skill * COPY_SKILL` per mille: one of its people, places
    /// or realms is swapped for another of the same kind the colony knows.
    fn drift_copy(&self, copy: &mut Book, id: crate::BookId, skill: u8) {
        let chance = COPY_SLIP.saturating_sub(u64::from(skill) * COPY_SKILL);
        if chance == 0 {
            return;
        }
        let known = self.colony_known();
        let entries = self.people.history.entries();
        for at in 0..copy.contents.len() {
            let crate::Knowledge::History(index) = copy.contents[at] else {
                continue;
            };
            let Some(entry) = entries.get(index as usize) else {
                continue;
            };
            let mut rng = Rng::mixed(self.tick ^ u64::from(id) << 20 ^ at as u64 ^ COPY_SALT);
            if rng.next_u64() % 1000 >= chance {
                continue;
            }
            let subjects: Vec<Subject> = entry
                .what
                .subjects()
                .into_iter()
                .filter(|s| {
                    matches!(
                        s,
                        Subject::Person(_) | Subject::Place(_) | Subject::Realm(_)
                    )
                })
                .collect();
            if subjects.is_empty() {
                continue;
            }
            let original = subjects[(rng.next_u64() % subjects.len() as u64) as usize];
            let shown_now = copy
                .drift
                .iter()
                .find(|d| d.entry as usize == at && d.original == original)
                .map(|d| d.shown);
            let swaps: Vec<Subject> = known
                .known_like(original)
                .into_iter()
                .filter(|s| !subjects.contains(s) && Some(*s) != shown_now)
                .collect();
            if swaps.is_empty() {
                continue;
            }
            let shown = swaps[(rng.next_u64() % swaps.len() as u64) as usize];
            copy.drift
                .retain(|d| !(d.entry as usize == at && d.original == original));
            copy.drift.push(Drift {
                entry: at as u8,
                original,
                shown,
            });
        }
    }

    fn new_book(&mut self, book: Book) -> crate::BookId {
        self.people.lore.books.push(book);
        (self.people.lore.books.len() - 1) as crate::BookId
    }

    pub(super) fn book_item(&mut self, at: Pos, book: crate::BookId) -> ItemId {
        let item = self.items.insert(Item {
            kind: ItemKind::Book,
            material: 0,
            quality: Quality::Plain,
            brew: 0,
            maker: self.people.lore.books[book as usize].author,
            book: Some(book),
            magic: None,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.goods_version += 1;
        item
    }
}
