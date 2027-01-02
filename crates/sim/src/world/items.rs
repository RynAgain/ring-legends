//! Finished goods. Raw materials lie in bulk piles, but what a workshop
//! makes from them can be an item: one chair, one pick, each with its
//! material and a quality rolled when it is made. Items lie on tiles,
//! any number on open ground and up to [`ITEMS_PER_TILE`] on a stockpile
//! tile, beside whatever pile is there. Haulers carry them one at a time
//! to stockpiles, like bulk goods. A chair or table can be set up as
//! furniture: a builder brings the item to the site, and the item stays
//! with the piece, given back when the piece goes.

use std::collections::{BTreeMap, BTreeSet};

use super::stores::{Stored, room, tile_holds};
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
    /// The First Star. There is only one, it never breaks and no one takes it
    /// from a pile; see [`super::ring`].
    Ring,
    /// Forged with magic; see [`crate::Magic`].
    MagicRing,
    Amulet,
    /// A war hammer, which crushes.
    Hammer,
    /// Holds one of the dead in a tomb.
    Coffin,
    /// Lets a stockpile tile hold more; see [`super::stores`].
    Box,
    /// Shows a person, a beast or a deed.
    Statue,
    /// Jewellery with no magic in it; see [`super::jewels`].
    PlainRing,
    PlainAmulet,
    Crown,
    /// Holds what its owner has of their own; see [`super::belongings`].
    Chest,
    /// Holds its owner's spare clothes; see [`super::belongings`]. Saves
    /// keep a kind's place in this list: a new one goes last.
    Wardrobe,
    /// A set of clothes for the cold part of the year. Saves store kinds by
    /// place, so this stays last.
    WinterClothes,
}

impl ItemKind {
    pub const ALL: [ItemKind; 36] = [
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
        ItemKind::Hammer,
        ItemKind::Coffin,
        ItemKind::Box,
        ItemKind::Statue,
        ItemKind::PlainRing,
        ItemKind::PlainAmulet,
        ItemKind::Crown,
        ItemKind::Chest,
        ItemKind::Wardrobe,
        ItemKind::WinterClothes,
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
            ItemKind::Amulet => "magic amulet",
            ItemKind::Hammer => "war hammer",
            ItemKind::Coffin => "coffin",
            ItemKind::Box => "box",
            ItemKind::Statue => "statue",
            ItemKind::PlainRing => "plain ring",
            ItemKind::PlainAmulet => "plain amulet",
            ItemKind::Crown => "crown",
            ItemKind::Chest => "chest",
            ItemKind::Wardrobe => "wardrobe",
            ItemKind::WinterClothes => "winter clothes",
        }
    }

    /// Whether a forge makes it with magic, which takes arcane skill.
    pub fn is_magic(self) -> bool {
        matches!(self, ItemKind::MagicRing | ItemKind::Amulet)
    }

    /// Whether people wear it for show.
    pub fn is_jewellery(self) -> bool {
        matches!(
            self,
            ItemKind::PlainRing | ItemKind::PlainAmulet | ItemKind::Crown
        )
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
    /// The lore artifact it is, by index in the lore's artifacts.
    pub artifact: Option<u16>,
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

    /// Items set up as furniture, brought to a site, held by a brewery or
    /// standing in a store.
    pub(super) fn items_in_use(&self) -> BTreeSet<ItemId> {
        self.placed
            .values()
            .copied()
            .chain(self.sites.values().filter_map(|s| s.item))
            .chain(self.workshops.values().filter_map(|w| w.barrel))
            .chain(self.store_bins.values().copied())
            .chain(self.first_star.item)
            .chain(self.jewels.worn.values().flatten().copied())
            .collect()
    }

    /// Unclaimed items lying on the ground, by region and kind.
    pub(super) fn free_items_by_region(&self) -> BTreeMap<(u32, ItemKind), u32> {
        self.free_by_region(|_, _| true)
    }

    /// Those a bench can work on: an empty barrel, a thing to set a gem in.
    pub(super) fn bench_items_by_region(&self) -> BTreeMap<(u32, ItemKind), u32> {
        self.free_by_region(|id, item| takes_gem(&self.jewels, id, item))
    }

    fn free_by_region(
        &self,
        fits: impl Fn(ItemId, &Item) -> bool,
    ) -> BTreeMap<(u32, ItemKind), u32> {
        let mut out = BTreeMap::new();
        for (&p, ids) in &self.item_at {
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            for &i in ids {
                let item = self.items.get(i).expect("listed items are live");
                if item.carrier.is_none() && item.brew == 0 && fits(i, item) {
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
        self.nearest_item(start, path, |_, _, item| item.kind == kind)
    }

    /// The nearest a bench can work on; see
    /// [`World::bench_items_by_region`].
    pub(super) fn bench_item_for(
        &mut self,
        start: Pos,
        kind: ItemKind,
        path: &mut Vec<Pos>,
    ) -> Option<(Pos, ItemId)> {
        self.nearest_item(start, path, |jewels, id, item| {
            item.kind == kind && takes_gem(jewels, id, item)
        })
    }

    fn nearest_item(
        &mut self,
        start: Pos,
        path: &mut Vec<Pos>,
        fits: impl Fn(&super::jewels::Jewels, ItemId, &Item) -> bool,
    ) -> Option<(Pos, ItemId)> {
        let (items, item_at, jewels) = (&self.items, &self.item_at, &self.jewels);
        let found = self.search.best(&self.map, start, path, 0, |p| {
            let ids = item_at.get(&p)?;
            ids.iter()
                .copied()
                .find(|&i| {
                    let item = items.get(i).expect("listed items are live");
                    item.brew == 0 && item.carrier.is_none() && fits(jewels, i, item)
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
            artifact: None,
            at,
            carrier: None,
        });
        if kind == ItemKind::Statue {
            self.carve_statue(item);
        }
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

    /// Lays an item on `p`, or on the nearest tile that takes it when `p`
    /// is a full stockpile tile or cannot be stood on.
    pub(super) fn place_item(&mut self, item: ItemId, p: Pos) {
        let (map, stockpile) = (&self.map, &self.stockpile);
        let room = room!(self);
        let kind = self.items.get(item).expect("live").kind;
        let fits = |q: Pos| map.walkable(q) && (!stockpile.contains(&q) || room.items(q, kind) > 0);
        // A bookcase takes its books whatever else the tile is.
        let shelved = self.items.get(item).expect("live").book.is_some()
            && self
                .furniture
                .get(&p)
                .is_some_and(|f| f.book_capacity() > 0);
        let mut at = p;
        if !fits(p) && !(shelved && map.walkable(p)) {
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
        // Moving the item frees it, so a claim left standing lets a second
        // citizen take it too.
        let lies_here = |i: ItemId| self.items.get(i).is_some_and(|i| i.at == p);
        let tool_fetchers: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.tool.is_some_and(|t| !t.held && lies_here(t.item)))
            .map(|(id, _)| id)
            .collect();
        let loaders: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.crew
                    .is_some_and(|k| !k.carrying && k.item.is_some_and(lies_here))
            })
            .map(|(id, _)| id)
            .collect();
        for cid in tool_fetchers {
            self.drop_tool(cid);
            self.citizens.get_mut(cid).expect("live").path.clear();
        }
        for cid in loaders {
            self.drop_crew(cid);
        }
        for item in self.item_at.remove(&p).unwrap_or_default() {
            self.place_item(item, to);
        }
    }

    /// Gives idle haulers items to carry. A loose book looks for a library
    /// bookcase with room, then any other bookcase. What finds no shelf, and
    /// is off the stockpiles, looks for the nearest stockpile tile with room.
    /// Then each finds its nearest idle hauler. Regions with no room are
    /// known up front and skipped without a search. A book lying in water
    /// goes anywhere dry, by ways nobody has to wade deep.
    pub(super) fn assign_carries(&mut self) {
        if !self.item_at.is_empty() {
            self.carry_items(self.waiting(Labors::HAULING), false);
        }
    }

    /// The librarian's own rounds, before any hauler's: wet books to any
    /// dry place first, then loose ones to the shelves of a library.
    pub(super) fn assign_librarian(&mut self) {
        if !self.item_at.is_empty()
            && let Some(librarian) = self.free_librarian()
        {
            let waiting = self.waiting_where(|cid, _| cid == librarian);
            self.carry_items(waiting, true);
        }
    }

    fn carry_items(&mut self, mut waiting: super::haul::Waiting, librarian: bool) {
        if waiting.is_empty() {
            return;
        }
        let mut shelves = self.open_shelves();
        let no_shelf = shelves.iter().all(BTreeMap::is_empty);
        if no_shelf && self.stockpile.is_empty() {
            return;
        }
        let mut shelf_room = [0, 1].map(|tier: usize| {
            let mut room = vec![false; self.reach.labels()];
            for &p in shelves[tier].keys() {
                if let Some(r) = self.reach.region(&self.map, p) {
                    room[r as usize] = true;
                }
            }
            room
        });
        // Each with the shelf ranks it may go to and whether a stockpile
        // will do.
        let mut sources: Vec<(Pos, ItemId, usize, bool)> = Vec::new();
        // One way too deep is enough looking for a pass.
        let mut too_deep = false;
        for (&p, ids) in &self.item_at {
            let stocked = self.stockpile.contains(&p);
            if stocked && no_shelf && self.water_depth(p) == 0 {
                continue;
            }
            let mut books = 0;
            for &i in ids {
                let item = self.items.get(i).expect("live");
                let (ranks, stock) = match item.book {
                    Some(book) => {
                        books += 1;
                        match self.book_moves(p, book, books) {
                            (ranks, _) if librarian && !self.soaking(p, book) => {
                                (ranks.min(1), false)
                            }
                            moves => moves,
                        }
                    }
                    None => (0, !stocked && !librarian),
                };
                if item.carrier.is_none() && (stock || (ranks > 0 && !no_shelf)) {
                    sources.push((p, i, ranks, stock));
                }
            }
        }
        if sources.is_empty() {
            return;
        }
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % sources.len();
        sources.rotate_left(first);
        if librarian {
            sources.sort_by_key(|&(p, _, _, stock)| !(stock && self.water_depth(p) > 0));
        }
        let mut space = self.item_space();
        let mut trips = 0;
        for &(from, item, ranks, stock) in &sources {
            let Some(region) = self.reach.region(&self.map, from) else {
                continue;
            };
            let r = region as usize;
            if !waiting.any_in(region) {
                continue;
            }
            let book = self.items.get(item).expect("live").book;
            let soaking = book.is_some_and(|b| self.soaking(from, b));
            if soaking && (too_deep || !self.wadeable(&[from])) {
                continue;
            }
            let mut shelved = None;
            for rank in 0..ranks {
                if !shelf_room[rank][r] {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let open = &shelves[rank];
                let found = self.search.best(&self.map, from, &mut path, 0, |q| {
                    open.contains_key(&q).then_some((0, ()))
                });
                self.scratch_path = path;
                if let Some((to, _)) = found {
                    shelved = Some((rank, to));
                    break;
                }
                shelf_room[rank][r] = false;
            }
            let to = if let Some((_, to)) = shelved {
                to
            } else {
                let kind = self.items.get(item).expect("live").kind;
                if !stock {
                    continue;
                }
                let only: Option<BTreeSet<Pos>> = self.gives_to(from).cloned();
                let left = room!(self);
                let best = match &only {
                    Some(only) => only
                        .iter()
                        .filter(|&&q| self.reach.region(&self.map, q) == Some(region))
                        .filter_map(|&q| left.rank(q, kind))
                        .min(),
                    None => space.best(region, kind),
                };
                let Some(best) = best else {
                    continue;
                };
                let mut path = std::mem::take(&mut self.scratch_path);
                let (stockpile, flooded) = (&self.stockpile, &self.fluid.depth);
                let found = self.search.best(&self.map, from, &mut path, best, |q| {
                    let linked = only.as_ref().is_none_or(|o| o.contains(&q));
                    let dry = book.is_none() || !flooded.contains_key(&q);
                    (linked && dry && stockpile.contains(&q))
                        .then(|| Some((left.rank(q, kind)?, ())))?
                });
                self.scratch_path = path;
                let Some((to, _)) = found else {
                    continue;
                };
                to
            };
            if soaking && !self.wadeable(&self.scratch_path) {
                too_deep = true;
                continue;
            }
            let Some((cid, path)) = self.nearest_waiting(from, 1, &mut waiting).pop() else {
                continue;
            };
            if soaking && !self.wadeable(&path) {
                too_deep = true;
                continue;
            }
            trips += 1;
            self.begin_carry(cid, path, item, to);
            if let Some((rank, to)) = shelved {
                let left = shelves[rank].get_mut(&to).expect("open");
                *left -= 1;
                if *left == 0 {
                    shelves[rank].remove(&to);
                    shelf_room[rank][r] = shelves[rank]
                        .keys()
                        .any(|&q| self.reach.region(&self.map, q) == Some(region));
                }
            } else {
                self.item_sent(&mut space, to, region);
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
            if !self.stand_bin(carry.item, at) {
                self.place_item(carry.item, at);
            }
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
    /// counts matching the carries, each carry ending on a stockpile or,
    /// for a book, on a shelf, and no stockpile tile holding more than it
    /// takes.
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
        // A box or barrel may be on its way to stand on a full tile.
        let mut bins: BTreeMap<Pos, usize> = BTreeMap::new();
        for (cid, c) in self.citizens.iter() {
            if let Some(k) = c.carry {
                *bound.entry(k.to).or_default() += 1;
                if self
                    .items
                    .get(k.item)
                    .is_some_and(|i| matches!(i.kind, ItemKind::Box | ItemKind::Barrel))
                {
                    *bins.entry(k.to).or_default() += 1;
                }
                let shelf = self
                    .furniture
                    .get(&k.to)
                    .is_some_and(|f| f.book_capacity() > 0)
                    && self.items.get(k.item).is_some_and(|i| i.book.is_some());
                if !self.stockpile.contains(&k.to) && !shelf {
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
            if let Some(t) = c.tool
                && c.item_claim() != Some((t.item, t.held))
            {
                let fits = self
                    .items
                    .get(t.item)
                    .is_some_and(|i| i.carrier == Some(cid))
                    && listed.contains_key(&t.item) != t.held;
                if !fits {
                    return Err(c.pos);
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
        // What a bench was brought sits on its tile, a barrel empty.
        let mut held: BTreeMap<ItemId, Pos> = BTreeMap::new();
        for (&p, shop) in &self.workshops {
            let Some(i) = shop.barrel else { continue };
            let fits = self.items.get(i).is_some_and(|item| {
                item.at == p
                    && item.carrier.is_none()
                    && shop.recipe().brings() == Some(item.kind)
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
            if !fits || used.insert(i, p).is_some() {
                return Err(p);
            }
        }
        used.extend(held);
        self.stores_consistent()?;
        for (&p, &i) in &self.store_bins {
            if used.insert(i, p).is_some() {
                return Err(p);
            }
        }
        if let (Some(item), Some(cid)) = (self.first_star.item, self.first_star.wearer) {
            let Some(c) = self.citizens.get(cid) else {
                return Err(Pos::default());
            };
            if used.insert(item, c.pos).is_some() {
                return Err(c.pos);
            }
        }
        for (_, c) in self.citizens.iter() {
            for &worn in &c.charms {
                let magic = self
                    .items
                    .get(worn)
                    .is_some_and(|i| i.carrier.is_none() && i.kind.is_magic() && i.magic.is_some());
                if !magic || used.insert(worn, c.pos).is_some() {
                    return Err(c.pos);
                }
            }
        }
        for (&cid, pieces) in &self.jewels.worn {
            let at = self.citizens.get(cid).map_or(Pos::default(), |c| c.pos);
            for &worn in pieces {
                let plain = self
                    .items
                    .get(worn)
                    .is_some_and(|i| i.carrier.is_none() && i.kind.is_jewellery());
                if !self.citizens.contains(cid) || !plain || used.insert(worn, at).is_some() {
                    return Err(at);
                }
            }
        }
        for (id, item) in self.items.iter() {
            let claim = item
                .carrier
                .and_then(|cid| self.citizens.get(cid))
                .and_then(|c| {
                    let tool = c.tool.map(|t| (t.item, t.held));
                    c.item_claim().filter(|&(i, _)| i == id).or(tool)
                })
                .filter(|&(i, _)| i == id);
            let bagged = self.bagged(id);
            if item.carrier.is_some() && claim.is_none() && !bagged {
                return Err(item.at);
            }
            let carried = claim.is_some_and(|(_, carrying)| carrying);
            let places = [
                listed.contains_key(&id),
                carried,
                used.contains_key(&id),
                bagged,
            ];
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
            let shelf = self
                .furniture
                .get(&p)
                .is_some_and(|f| f.book_capacity() > 0);
            let here = self.items_at(p);
            let n = n - bins.get(&p).copied().unwrap_or(0);
            let kind = here.first().and_then(|&i| self.items.get(i));
            let what = Stored::Item(kind.map_or(ItemKind::Ring, |i| i.kind));
            if !shelf && n > 0 && here.len() + n > tile_holds(self.store_bin(p), what) {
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

/// Whether a gem can still go in the item. One with a name or power of its
/// own is left as it is.
pub(super) fn takes_gem(jewels: &super::jewels::Jewels, id: ItemId, item: &Item) -> bool {
    item.artifact.is_none() && item.magic.is_none() && !jewels.set.contains_key(&id)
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
            taught_level: 0,
        });
        self.chronicle(Happened::BookWritten { book: id, author });
        self.note_books();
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
        self.note_books();
        Some(self.book_item(at, id))
    }

    /// Each entry of a new copy that tells of somebody or somewhere slips
    /// with a chance of `COPY_SLIP - skill * COPY_SKILL` per mille: one of
    /// its people, places or realms is swapped for another of the same kind
    /// the colony knows.
    fn drift_copy(&self, copy: &mut Book, id: crate::BookId, skill: u8) {
        let chance = COPY_SLIP.saturating_sub(u64::from(skill) * COPY_SKILL);
        if chance == 0 {
            return;
        }
        let known = self.colony_known();
        let entries = self.people.history.entries();
        for at in 0..copy.contents.len() {
            let named = match copy.contents[at] {
                crate::Knowledge::History(index) => match entries.get(index as usize) {
                    Some(entry) => entry.what.subjects(),
                    None => continue,
                },
                crate::Knowledge::Own(fact) => fact.subjects(),
                _ => continue,
            };
            let mut rng = Rng::mixed(self.tick ^ u64::from(id) << 20 ^ at as u64 ^ COPY_SALT);
            if rng.next_u64() % 1000 >= chance {
                continue;
            }
            let subjects: Vec<Subject> = named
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
            artifact: None,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.goods_version += 1;
        item
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{Area, Furniture, Piece, Shape, Tile, WorkshopKind, ZoneKind, material};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn stool(w: &mut World, p: Pos) -> ItemId {
        w.make_item(p, ItemKind::Stool, material::WOOD, 0, None)
    }

    /// `cid` is sent for `item` to bring to `to`.
    fn claim(w: &mut World, cid: CitizenId, item: ItemId, to: Pos, carrying: bool) {
        if carrying {
            w.lift_item(item);
        }
        w.items.get_mut(item).expect("live").carrier = Some(cid);
        *w.items_bound.entry(to).or_default() += 1;
        w.citizens.get_mut(cid).expect("live").carry = Some(Carry { item, to, carrying });
    }

    #[test]
    fn free_items_are_the_unclaimed_unbrewing_ones() {
        let mut w = hall();
        let c = citizen(&mut w, 1, 1);
        let region = w.reach.region(&w.map, at(5, 5)).expect("floor");
        let claimed = stool(&mut w, at(5, 5));
        stool(&mut w, at(6, 5));
        let brewing = w.make_item(at(7, 5), ItemKind::Barrel, material::WOOD, 0, None);
        w.items.get_mut(brewing).expect("live").brew = 3;
        let both = w.make_item(at(8, 5), ItemKind::Barrel, material::WOOD, 0, None);
        w.items.get_mut(both).expect("live").brew = 3;
        claim(&mut w, c, claimed, at(20, 5), false);
        w.items.get_mut(both).expect("live").carrier = Some(c);
        let free = w.free_items_by_region();
        assert_eq!(free.get(&(region, ItemKind::Stool)), Some(&1));
        assert_eq!(free.get(&(region, ItemKind::Barrel)), None);
        w.items.get_mut(brewing).expect("live").brew = 0;
        assert_eq!(
            w.free_items_by_region().get(&(region, ItemKind::Barrel)),
            Some(&1)
        );
    }

    #[test]
    fn displacing_items_ends_only_the_carries_that_touch_the_tile() {
        let mut w = hall();
        let (a, b, d, e) = (
            citizen(&mut w, 1, 1),
            citizen(&mut w, 2, 1),
            citizen(&mut w, 3, 1),
            citizen(&mut w, 4, 1),
        );
        let p = at(10, 5);
        w.stockpile.extend([p, at(20, 5), at(21, 5), at(22, 5)]);
        let (on_p, elsewhere, brought, lifted) = (
            stool(&mut w, p),
            stool(&mut w, at(12, 5)),
            stool(&mut w, at(14, 5)),
            stool(&mut w, p),
        );
        claim(&mut w, a, on_p, at(20, 5), false);
        claim(&mut w, b, elsewhere, at(21, 5), false);
        claim(&mut w, d, brought, p, false);
        claim(&mut w, e, lifted, at(22, 5), true);
        w.items.get_mut(lifted).expect("live").at = p;
        assert_eq!(w.items_consistent(), Ok(()));
        w.displace_items(p, at(11, 5));
        assert!(w.citizens.get(a).expect("live").carry.is_none());
        assert!(w.citizens.get(b).expect("live").carry.is_some());
        assert!(w.citizens.get(d).expect("live").carry.is_none());
        assert!(w.citizens.get(e).expect("live").carry.is_some());
        assert_eq!(w.items.get(on_p).expect("live").at, at(11, 5));
    }

    #[test]
    fn displacing_items_ends_only_barrel_fetches_that_head_for_the_tile() {
        use crate::world::{Craft, ItemFetch};
        let mut w = hall();
        let p = at(10, 5);
        let shop = at(30, 5);
        let crafter = |w: &mut World, x: i32, item_at: Pos, carrying: bool| {
            let c = citizen(w, x, 1);
            let barrel = w.make_item(item_at, ItemKind::Barrel, material::WOOD, 0, None);
            w.claim_item(barrel, c);
            if carrying {
                w.lift_item(barrel);
                w.items.get_mut(barrel).expect("live").at = item_at;
            }
            w.citizens.get_mut(c).expect("live").craft = Some(Craft {
                shop,
                fetch: None,
                barrel: Some(ItemFetch {
                    item: barrel,
                    carrying,
                }),
                writing: false,
            });
            c
        };
        let heading = crafter(&mut w, 1, p, false);
        let elsewhere = crafter(&mut w, 2, at(12, 5), false);
        let carrying_here = crafter(&mut w, 3, p, true);
        let carrying_away = crafter(&mut w, 4, at(12, 5), true);
        w.displace_items(p, at(11, 5));
        let has = |w: &World, c| w.citizens.get(c).expect("live").craft.is_some();
        assert!(!has(&w, heading));
        assert!(has(&w, elsewhere));
        assert!(has(&w, carrying_here));
        assert!(has(&w, carrying_away));
    }

    // Seed 9 on the fort plan: the floor under an axe was dug out while one
    // citizen walked to it. A second then claimed it too, and lifted it after
    // the first had it in hand.
    #[test]
    fn displacing_an_item_ends_tool_and_load_fetches_for_it() {
        use crate::world::{Crew, CrewRole, Tool};
        let mut w = hall();
        let p = at(10, 5);
        let tool = |w: &mut World, x: i32, from: Pos, held: bool| {
            let c = citizen(w, x, 1);
            let item = w.make_item(from, ItemKind::Axe, material::STONE, 0, None);
            w.claim_item(item, c);
            if held {
                w.lift_item(item);
            }
            let citizen = w.citizens.get_mut(c).expect("live");
            citizen.tool = Some(Tool { item, held });
            citizen.path = vec![from];
            c
        };
        let load = |w: &mut World, x: i32, from: Pos, carrying: bool| {
            let c = citizen(w, x, 1);
            let item = w.make_item(from, ItemKind::Sword, material::STONE, 0, None);
            w.claim_item(item, c);
            if carrying {
                w.lift_item(item);
            }
            w.citizens.get_mut(c).expect("live").crew = Some(Crew {
                role: CrewRole::Operator,
                engine: at(30, 5),
                from,
                carrying,
                item: Some(item),
                idle: 0,
            });
            c
        };
        let fetching = tool(&mut w, 1, p, false);
        let elsewhere = tool(&mut w, 2, at(12, 5), false);
        let in_hand = tool(&mut w, 3, p, true);
        let loading = load(&mut w, 4, p, false);
        let loading_elsewhere = load(&mut w, 5, at(12, 5), false);
        assert_eq!(w.items_consistent(), Ok(()));
        // Added after the check, which reads a carried load as still lying.
        let hauling = load(&mut w, 6, p, true);
        w.displace_items(p, at(11, 5));
        let c = |id| w.citizens.get(id).expect("live");
        assert!(c(fetching).tool.is_none() && c(fetching).path.is_empty());
        assert!(c(elsewhere).tool.is_some());
        assert!(c(in_hand).tool.is_some());
        assert!(c(loading).crew.is_none());
        assert!(c(loading_elsewhere).crew.is_some());
        assert!(c(hauling).crew.is_some());
        w.drop_crew(hauling);
        assert_eq!(w.items_consistent(), Ok(()));
    }

    #[test]
    fn a_carry_must_end_on_stockpile() {
        let mut w = hall();
        let c = citizen(&mut w, 1, 1);
        let s = stool(&mut w, at(5, 5));
        assert_eq!(w.items_consistent(), Ok(()));
        claim(&mut w, c, s, at(20, 5), false);
        assert_eq!(w.items_consistent(), Err(at(20, 5)));
        w.stockpile.insert(at(20, 5));
        assert_eq!(w.items_consistent(), Ok(()));
        w.stockpile.remove(&at(20, 5));
        assert_eq!(w.items_consistent(), Err(at(20, 5)));
    }

    fn brewery(w: &mut World, p: Pos) -> ItemId {
        w.add_workshop(p, Furniture::Workshop(WorkshopKind::Brewery));
        let barrel = w.make_item(p, ItemKind::Barrel, material::WOOD, 0, None);
        w.lift_item(barrel);
        w.workshops.get_mut(&p).expect("shop").barrel = Some(barrel);
        barrel
    }

    #[test]
    fn a_brewery_barrel_sits_on_its_tile_empty() {
        let mut w = hall();
        let p = at(10, 5);
        let barrel = brewery(&mut w, p);
        assert_eq!(w.items_consistent(), Ok(()));
        w.items.get_mut(barrel).expect("live").at = at(11, 5);
        assert_eq!(w.items_consistent(), Err(p));
        w.items.get_mut(barrel).expect("live").at = p;
        w.items.get_mut(barrel).expect("live").brew = 2;
        assert_eq!(w.items_consistent(), Err(p));
        w.items.get_mut(barrel).expect("live").brew = 0;
        w.items.get_mut(barrel).expect("live").kind = ItemKind::Stool;
        assert_eq!(w.items_consistent(), Err(p));
    }

    #[test]
    fn items_brought_to_a_site_sit_on_its_tile() {
        let mut w = hall();
        let p = at(10, 5);
        w.add_site(p, Piece::Furniture(Furniture::Bed));
        let bed = w.make_item(p, ItemKind::Bed, material::WOOD, 0, None);
        w.lift_item(bed);
        w.sites.get_mut(&p).expect("site").item = Some(bed);
        assert_eq!(w.items_consistent(), Ok(()));
        w.items.get_mut(bed).expect("live").at = at(11, 5);
        assert_eq!(w.items_consistent(), Err(p));
        w.items.get_mut(bed).expect("live").at = p;
        w.items.get_mut(bed).expect("live").kind = ItemKind::Chair;
        assert_eq!(w.items_consistent(), Err(p));
    }

    #[test]
    fn an_item_may_not_be_in_two_places() {
        let mut w = hall();
        let p = at(10, 5);
        w.add_site(p, Piece::Furniture(Furniture::Bed));
        let bed = w.make_item(p, ItemKind::Bed, material::WOOD, 0, None);
        w.sites.get_mut(&p).expect("site").item = Some(bed);
        assert_eq!(w.items_consistent(), Err(p));
        w.lift_item(bed);
        assert_eq!(w.items_consistent(), Ok(()));
        w.add_workshop(p, Furniture::Workshop(WorkshopKind::Brewery));
        w.workshops.get_mut(&p).expect("shop").barrel = Some(bed);
        assert_eq!(w.items_consistent(), Err(p));
    }

    fn zone(w: &mut World, kind: Option<ZoneKind>, from: Pos, to: Pos) {
        w.set_zone(Area::new(from, to), kind);
    }

    /// A hall with two haulers and a library bookcase at 20, 5.
    fn reading_hall() -> World {
        let mut w = hall();
        citizen(&mut w, 1, 1);
        citizen(&mut w, 2, 1);
        w.furniture.insert(at(20, 5), Furniture::Bookcase);
        zone(&mut w, Some(ZoneKind::Library), at(18, 3), at(24, 7));
        w
    }

    fn book(w: &mut World, p: Pos) -> ItemId {
        w.write_book(
            p,
            "Notes".into(),
            None,
            crate::Medium::Scroll,
            crate::Folk::Men,
            Vec::new(),
        )
    }

    /// Steps on, checking the items and that no shelf takes an eleventh
    /// book, those on their way counted.
    fn run(w: &mut World, ticks: u32) {
        for _ in 0..ticks {
            w.step();
            assert_eq!(w.items_consistent(), Ok(()));
            for (&p, f) in &w.furniture {
                if f.book_capacity() > 0 {
                    assert!(w.books_for(p) <= usize::from(f.book_capacity()));
                }
            }
        }
    }

    fn lies(w: &World, item: ItemId) -> Pos {
        let i = w.items.get(item).expect("never lost");
        assert_eq!(i.carrier, None);
        i.at
    }

    /// Runs until a hauler is sent to `to`.
    fn until_bound(w: &mut World, to: Pos) {
        for _ in 0..200 {
            if w.items_bound.contains_key(&to) {
                return;
            }
            run(w, 1);
        }
        panic!("nobody sent to {to:?}");
    }

    #[test]
    fn loose_books_reach_a_library_shelf_from_a_stockpile_a_bench_and_another_level() {
        let mut w = reading_hall();
        let stair = at(30, 10);
        for p in [stair, stair.offset(0, 0, 1)] {
            w.map.set(p, Tile::new(material::STONE, Shape::Stair));
        }
        w.reach.rebuild(&w.map);
        w.stockpile.insert(at(5, 5));
        let bench = Furniture::Workshop(WorkshopKind::Scriptorium);
        w.furniture.insert(at(8, 8), bench);
        w.add_workshop(at(8, 8), bench);
        let books = [
            book(&mut w, at(5, 5)),
            book(&mut w, at(8, 8)),
            book(&mut w, Pos::new(10, 5, Z + 1)),
        ];
        run(&mut w, 800);
        for b in books {
            assert_eq!(lies(&w, b), at(20, 5));
        }
    }

    #[test]
    fn a_full_shelf_gets_no_eleventh_and_the_rest_are_stocked_until_one_frees() {
        let mut w = reading_hall();
        w.stockpile.extend((0..4).map(|x| at(x, 10)));
        let books: Vec<ItemId> = (0..13).map(|x| book(&mut w, at(x, 8))).collect();
        run(&mut w, 1500);
        assert_eq!(w.items_at(at(20, 5)).len(), 10);
        let left: Vec<ItemId> = books
            .iter()
            .copied()
            .filter(|&b| lies(&w, b) != at(20, 5))
            .collect();
        assert!(left.iter().all(|&b| w.stockpile.contains(&lies(&w, b))));
        w.furniture.insert(at(22, 5), Furniture::Bookcase);
        run(&mut w, 800);
        assert!(left.iter().all(|&b| lies(&w, b) == at(22, 5)));
    }

    #[test]
    fn shelved_books_and_books_on_a_library_floor_never_go_to_a_stockpile() {
        let mut w = reading_hall();
        w.stockpile.insert(at(5, 5));
        let other = at(30, 5);
        w.furniture.insert(other, Furniture::Bookcase);
        for _ in 0..10 {
            book(&mut w, at(20, 5));
        }
        let floor = book(&mut w, at(19, 5));
        let outside: Vec<ItemId> = (0..10).map(|_| book(&mut w, other)).collect();
        run(&mut w, 400);
        assert_eq!(w.items_at(at(20, 5)).len(), 10);
        assert_eq!(lies(&w, floor), at(19, 5));
        assert!(outside.iter().all(|&b| lies(&w, b) == other));
        assert!(w.items_bound.is_empty());
    }

    #[test]
    fn a_library_shelf_comes_before_a_nearer_one_outside() {
        let mut w = reading_hall();
        let other = at(4, 8);
        w.furniture.insert(other, Furniture::Bookcase);
        let first = book(&mut w, at(3, 8));
        run(&mut w, 400);
        assert_eq!(lies(&w, first), at(20, 5));
        zone(&mut w, None, at(18, 3), at(24, 7));
        w.drop_furniture(at(20, 5));
        w.stockpile.insert(at(10, 10));
        let second = book(&mut w, at(3, 9));
        run(&mut w, 400);
        assert_eq!(lies(&w, second), other);
    }

    #[test]
    fn a_book_is_not_lost_when_its_shelf_or_library_goes_mid_trip() {
        for bookcase in [true, false] {
            for carrying in [false, true] {
                let mut w = reading_hall();
                let b = book(&mut w, at(6, 12));
                until_bound(&mut w, at(20, 5));
                while carrying && w.items_at(at(6, 12)).contains(&b) {
                    run(&mut w, 1);
                }
                if bookcase {
                    w.drop_furniture(at(20, 5));
                    assert_eq!(w.items_consistent(), Ok(()));
                } else {
                    zone(&mut w, None, at(18, 3), at(24, 7));
                }
                run(&mut w, 400);
                let end = lies(&w, b);
                assert!(w.items_at(end).contains(&b));
                if !bookcase {
                    assert_eq!(end, at(20, 5));
                }
            }
        }
    }

    #[test]
    fn a_guild_book_stays_in_its_hall_and_other_books_leave_it() {
        let mut w = reading_hall();
        zone(&mut w, Some(ZoneKind::Guildhall), at(2, 10), at(6, 14));
        let guild = book(&mut w, at(3, 11));
        let id = w.items.get(guild).and_then(|i| i.book).expect("a book");
        w.people.lore.books[id as usize].taught_level = 3;
        let plain = book(&mut w, at(4, 11));
        run(&mut w, 400);
        assert_eq!(lies(&w, guild), at(3, 11));
        assert_eq!(lies(&w, plain), at(20, 5));
    }

    #[test]
    fn a_bookcase_on_a_stockpile_takes_ten_books_and_new_books_count_those_coming() {
        let mut w = reading_hall();
        w.stockpile.insert(at(20, 5));
        for x in 0..9 {
            book(&mut w, at(x, 8));
        }
        let bench = at(22, 5);
        assert_eq!(w.shelf_for(bench), at(20, 5));
        until_bound(&mut w, at(20, 5));
        while w.books_for(at(20, 5)) < 9 {
            run(&mut w, 1);
        }
        book(&mut w, at(20, 5));
        assert_eq!(w.shelf_for(bench), bench);
        run(&mut w, 1000);
        assert_eq!(w.items_at(at(20, 5)).len(), 10);
    }
}
