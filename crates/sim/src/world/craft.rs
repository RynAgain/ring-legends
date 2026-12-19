//! Workshops. A workshop is furniture, planned and built like a bed. It
//! holds a count of orders. A citizen with the crafting labor fetches the
//! recipe's input a load at a time, works it at the bench and leaves the
//! product there, where haulers pick it up like any loose goods. A
//! workshop's profile can name who may work there, and links can tie
//! it to stockpiles it takes input from or gives products to. A standing
//! order keeps a stock of the product: whenever the colony has fewer
//! units than that, the workshop gets orders to make up the gap. A
//! workshop knows a few recipes and works one at a time. Some make bulk
//! goods, others finished items.

use std::collections::{BTreeMap, BTreeSet};

use super::haul::Waiting;
use super::{CitizenId, Fetch, Furniture, ItemFetch, ItemId, ItemKind, World};
use crate::{Event, Labors, MaterialId, Pos, material};

/// Crafters one assignment pass sends out.
pub const CRAFT_TRIPS_PER_PASS: usize = 8;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum WorkshopKind {
    Stonecutter,
    Smelter,
    Carpenter,
    Forge,
    Butcher,
    Smokehouse,
    Kitchen,
    Brewery,
}

/// What an order makes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Product {
    Bulk {
        material: MaterialId,
        makes: u16,
    },
    /// One item made of the recipe's input.
    Item(ItemKind),
    /// Fills an empty barrel with `makes` units of brew.
    Brew {
        makes: u16,
    },
}

/// Units of brew a batch puts in a barrel, by what it is brewed from.
const SUNROOT_BREW: u16 = 3;
const DIMCAP_BREW: u16 = 2;

/// A kind of thing the colony keeps a count of.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Stock {
    Bulk(MaterialId),
    Item(ItemKind, MaterialId),
}

/// What one order takes and makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub input: MaterialId,
    pub cost: u16,
    pub ticks: u32,
    pub product: Product,
}

impl Recipe {
    const fn bulk(
        input: MaterialId,
        cost: u16,
        ticks: u32,
        output: MaterialId,
        makes: u16,
    ) -> Recipe {
        Recipe {
            input,
            cost,
            ticks,
            product: Product::Bulk {
                material: output,
                makes,
            },
        }
    }

    const fn item(input: MaterialId, cost: u16, ticks: u32, kind: ItemKind) -> Recipe {
        Recipe {
            input,
            cost,
            ticks,
            product: Product::Item(kind),
        }
    }

    const fn brew(input: MaterialId, cost: u16, ticks: u32, makes: u16) -> Recipe {
        Recipe {
            input,
            cost,
            ticks,
            product: Product::Brew { makes },
        }
    }

    pub fn stock(&self) -> Stock {
        match self.product {
            Product::Bulk { material, .. } => Stock::Bulk(material),
            Product::Brew { .. } => Stock::Bulk(material::BREW),
            Product::Item(kind) => Stock::Item(kind, self.input),
        }
    }

    /// Units one order makes.
    pub fn makes(&self) -> u16 {
        match self.product {
            Product::Bulk { makes, .. } | Product::Brew { makes } => makes,
            Product::Item(_) => 1,
        }
    }
}

const STONECUTTER: &[Recipe] = &[
    Recipe::bulk(material::STONE, 2, 60, material::BLOCK, 2),
    Recipe::item(material::STONE, 1, 80, ItemKind::Chair),
    Recipe::item(material::STONE, 2, 100, ItemKind::Table),
    Recipe::item(material::STONE, 3, 100, ItemKind::Bed),
    Recipe::item(material::STONE, 1, 80, ItemKind::Mechanism),
];
const SMELTER: &[Recipe] = &[Recipe::bulk(material::ORE, 2, 80, material::METAL, 1)];
const CARPENTER: &[Recipe] = &[
    Recipe::item(material::WOOD, 1, 60, ItemKind::Chair),
    Recipe::item(material::WOOD, 2, 80, ItemKind::Table),
    Recipe::item(material::WOOD, 3, 90, ItemKind::Bed),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Barrel),
    Recipe::item(material::WOOD, 1, 50, ItemKind::Stool),
    Recipe::item(material::WOOD, 2, 70, ItemKind::Ladder),
];
const FORGE: &[Recipe] = &[
    Recipe::item(material::METAL, 1, 90, ItemKind::Pick),
    Recipe::item(material::METAL, 1, 90, ItemKind::Axe),
];

const BUTCHER: &[Recipe] = &[Recipe::bulk(material::CARCASS, 1, 50, material::MEAT, 3)];
const SMOKEHOUSE: &[Recipe] = &[Recipe::bulk(material::MEAT, 3, 80, material::CURED, 3)];
const KITCHEN: &[Recipe] = &[
    Recipe::bulk(material::SUNROOT, 2, 60, material::MEAL, 2),
    Recipe::bulk(material::DIMCAP, 2, 60, material::MEAL, 2),
    Recipe::bulk(material::MEAT, 2, 60, material::MEAL, 3),
];
const BREWERY: &[Recipe] = &[
    Recipe::brew(material::SUNROOT, 2, 90, SUNROOT_BREW),
    Recipe::brew(material::DIMCAP, 2, 90, DIMCAP_BREW),
];

impl WorkshopKind {
    pub const ALL: [WorkshopKind; 8] = [
        WorkshopKind::Stonecutter,
        WorkshopKind::Smelter,
        WorkshopKind::Carpenter,
        WorkshopKind::Forge,
        WorkshopKind::Butcher,
        WorkshopKind::Smokehouse,
        WorkshopKind::Kitchen,
        WorkshopKind::Brewery,
    ];

    /// What the workshop can make. The first is what a new one works.
    pub fn recipes(self) -> &'static [Recipe] {
        match self {
            WorkshopKind::Stonecutter => STONECUTTER,
            WorkshopKind::Smelter => SMELTER,
            WorkshopKind::Carpenter => CARPENTER,
            WorkshopKind::Forge => FORGE,
            WorkshopKind::Butcher => BUTCHER,
            WorkshopKind::Smokehouse => SMOKEHOUSE,
            WorkshopKind::Kitchen => KITCHEN,
            WorkshopKind::Brewery => BREWERY,
        }
    }
}

/// Which way a stockpile is linked to a workshop.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Link {
    /// Input comes only from linked tiles.
    TakeFrom,
    /// Products lying on the workshop go only to linked tiles.
    GiveTo,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Workshop {
    pub kind: WorkshopKind,
    /// Index into the kind's recipes of the one it works.
    pub recipe: u8,
    /// Orders still to make.
    pub orders: u16,
    /// Input brought for the current order.
    pub held: u16,
    pub worker: Option<CitizenId>,
    pub progress: u32,
    /// The citizens who may work here. Empty lets in every crafter.
    pub allowed: BTreeSet<CitizenId>,
    /// Stockpile tiles input comes from. Empty takes from anywhere.
    pub take_from: BTreeSet<Pos>,
    /// Stockpile tiles products go to. Empty sends them anywhere.
    pub give_to: BTreeSet<Pos>,
    /// Units of the product to keep. 0 is no standing order.
    pub keep: u16,
    /// The empty barrel a brewery has brought for the batch it works.
    pub barrel: Option<ItemId>,
    /// Ingredients this workshop will not take. Only inputs of its own
    /// recipes can be named, so seeds never are.
    pub refused: BTreeSet<MaterialId>,
}

impl Workshop {
    fn new(kind: WorkshopKind) -> Workshop {
        Workshop {
            kind,
            recipe: 0,
            orders: 0,
            held: 0,
            worker: None,
            progress: 0,
            allowed: BTreeSet::new(),
            take_from: BTreeSet::new(),
            give_to: BTreeSet::new(),
            keep: 0,
            barrel: None,
            refused: BTreeSet::new(),
        }
    }

    /// Whether the recipe at `index` takes an ingredient the workshop
    /// allows.
    pub fn allows(&self, index: usize) -> bool {
        !self.refused.contains(&self.kind.recipes()[index].input)
    }

    /// Whether the batch about to start still wants an empty barrel.
    fn wants_barrel(&self) -> bool {
        matches!(self.recipe().product, Product::Brew { .. }) && self.barrel.is_none()
    }

    pub fn recipe(&self) -> Recipe {
        self.kind.recipes()[usize::from(self.recipe)]
    }

    pub fn links(&self, link: Link) -> &BTreeSet<Pos> {
        match link {
            Link::TakeFrom => &self.take_from,
            Link::GiveTo => &self.give_to,
        }
    }

    fn links_mut(&mut self, link: Link) -> &mut BTreeSet<Pos> {
        match link {
            Link::TakeFrom => &mut self.take_from,
            Link::GiveTo => &mut self.give_to,
        }
    }

    pub fn takes_from(&self, p: Pos) -> bool {
        self.take_from.is_empty() || self.take_from.contains(&p)
    }

    pub fn supplied(&self) -> bool {
        self.held >= self.recipe().cost
    }

    pub fn admits(&self, cid: CitizenId) -> bool {
        self.allowed.is_empty() || self.allowed.contains(&cid)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Craft {
    pub shop: Pos,
    pub fetch: Option<Fetch>,
    /// An empty barrel on its way to the workshop. A craft has at most
    /// one of a fetch and a barrel.
    pub barrel: Option<ItemFetch>,
}

impl World {
    pub fn workshops(&self) -> &BTreeMap<Pos, Workshop> {
        &self.workshops
    }

    /// Adds the workshop record for a piece put at `at`.
    pub(super) fn add_workshop(&mut self, at: Pos, piece: Furniture) {
        if let Furniture::Workshop(kind) = piece {
            self.workshops.insert(at, Workshop::new(kind));
        }
    }

    /// Removes the workshop at `at`, sending its crafter off and putting
    /// the input it held back on the ground.
    pub(super) fn drop_workshop(&mut self, at: Pos) {
        let Some(worker) = self.workshops.get(&at).map(|w| w.worker) else {
            return;
        };
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
        let shop = self.workshops.remove(&at).expect("checked");
        self.drop_goods(at, shop.recipe().input, shop.held);
        if let Some(barrel) = shop.barrel {
            self.place_item(barrel, at);
        }
    }

    pub(super) fn set_orders(&mut self, at: Pos, orders: u16) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        shop.orders = orders;
        let worker = shop.worker.filter(|_| orders == 0);
        self.rooms_version += 1;
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
    }

    /// Adds `citizen` to or takes them off the profile of the workshop at
    /// `at`. A crafter the profile no longer admits stops.
    pub(super) fn set_allowed(&mut self, at: Pos, citizen: CitizenId, allowed: bool) {
        if allowed && self.citizens.get(citizen).is_none() {
            return;
        }
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if allowed {
            shop.allowed.insert(citizen);
        } else {
            shop.allowed.remove(&citizen);
        }
        self.rooms_version += 1;
        if let Some(cid) = shop.worker.filter(|&cid| !shop.admits(cid)) {
            self.drop_craft(cid);
        }
    }

    /// The stockpile tiles joined to `p` side by side on its level, or
    /// none when `p` is not stockpile.
    pub fn stockpile_patch(&self, p: Pos) -> BTreeSet<Pos> {
        let mut patch = BTreeSet::new();
        let mut open = vec![p];
        while let Some(q) = open.pop() {
            if self.stockpile.contains(&q) && patch.insert(q) {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    open.push(q.offset(dx, dy, 0));
                }
            }
        }
        patch
    }

    /// Links the stockpile joined to `tile` to the workshop at `at`, or
    /// unlinks it. Tiles added to the stockpile later are not linked
    /// until it is linked again.
    pub(super) fn link_stockpile(&mut self, at: Pos, tile: Pos, link: Link, on: bool) {
        let patch = self.stockpile_patch(tile);
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if patch.is_empty() {
            return;
        }
        let links = shop.links_mut(link);
        if on {
            links.extend(patch);
        } else {
            links.retain(|p| !patch.contains(p));
        }
        self.rooms_version += 1;
        self.release_unlinked_fetches();
    }

    /// Unlinks tiles that are no longer stockpile.
    pub(super) fn prune_links(&mut self) {
        let stockpile = &self.stockpile;
        let mut changed = false;
        for shop in self.workshops.values_mut() {
            for link in [Link::TakeFrom, Link::GiveTo] {
                let links = shop.links_mut(link);
                let before = links.len();
                links.retain(|p| stockpile.contains(p));
                changed |= links.len() != before;
            }
        }
        if changed {
            self.rooms_version += 1;
            self.release_unlinked_fetches();
        }
    }

    /// Drops crafts still on the way to input their workshop no longer
    /// takes from.
    fn release_unlinked_fetches(&mut self) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.craft.is_some_and(|craft| {
                    craft.fetch.is_some_and(|f| {
                        !f.carrying && !self.workshops[&craft.shop].takes_from(f.from)
                    })
                })
            })
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_craft(cid);
        }
    }

    /// The tiles goods lying on a workshop at `from` must go to, when it
    /// gives only to linked stockpiles.
    pub(super) fn gives_to(&self, from: Pos) -> Option<&BTreeSet<Pos>> {
        self.workshops
            .get(&from)
            .map(|w| &w.give_to)
            .filter(|g| !g.is_empty())
    }

    /// Switches the workshop at `at` to another of its recipes. Its
    /// orders were for the old product, so they end, and the input it
    /// held goes back on the ground.
    pub(super) fn set_recipe(&mut self, at: Pos, recipe: u8) {
        let Some(shop) = self.workshops.get(&at) else {
            return;
        };
        if shop.recipe == recipe || usize::from(recipe) >= shop.kind.recipes().len() {
            return;
        }
        if let Some(cid) = shop.worker {
            self.drop_craft(cid);
        }
        let shop = self.workshops.get_mut(&at).expect("checked");
        let (input, held) = (shop.recipe().input, shop.held);
        let barrel = shop.barrel.take();
        shop.recipe = recipe;
        shop.orders = 0;
        shop.held = 0;
        shop.progress = 0;
        self.rooms_version += 1;
        if held > 0 {
            self.goods_version += 1;
            self.drop_goods(at, input, held);
        }
        if let Some(barrel) = barrel {
            self.place_item(barrel, at);
        }
    }

    /// Lets the workshop at `at` take an ingredient, or stops it. A
    /// crafter working a recipe that uses it stops.
    pub(super) fn set_ingredient(&mut self, at: Pos, material: MaterialId, allowed: bool) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if !shop.kind.recipes().iter().any(|r| r.input == material) {
            return;
        }
        if allowed {
            shop.refused.remove(&material);
        } else {
            shop.refused.insert(material);
        }
        self.rooms_version += 1;
        let worker = shop
            .worker
            .filter(|_| !shop.allows(usize::from(shop.recipe)));
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
    }

    pub(super) fn set_keep(&mut self, at: Pos, keep: u16) {
        if let Some(shop) = self.workshops.get_mut(&at) {
            shop.keep = keep;
            self.rooms_version += 1;
        }
    }

    /// Raises the orders of each workshop with a standing order until
    /// what it will make covers the gap between the colony's stock and
    /// what it should keep. Orders are never lowered, so a workshop
    /// finishes what it started even if stock comes back another way.
    fn top_up_orders(&mut self) {
        if self.workshops.values().all(|w| w.keep == 0) {
            return;
        }
        let mut stock: BTreeMap<Stock, u32> = BTreeMap::new();
        for pile in self.piles.values() {
            *stock.entry(Stock::Bulk(pile.material)).or_default() += u32::from(pile.amount);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(h) = c.haul {
                let in_hand = if h.carrying { h.amount } else { h.held };
                *stock.entry(Stock::Bulk(h.material)).or_default() += u32::from(in_hand);
            }
        }
        let used = self.items_in_use();
        for (_, item) in self.items.iter().filter(|(id, _)| !used.contains(id)) {
            *stock.entry(Stock::Bulk(material::BREW)).or_default() += u32::from(item.brew);
            *stock
                .entry(Stock::Item(item.kind, item.material))
                .or_default() += 1;
        }
        for shop in self.workshops.values_mut().filter(|w| w.keep > 0) {
            let recipe = shop.recipe();
            let have = stock.get(&recipe.stock()).copied().unwrap_or(0);
            let gap = u32::from(shop.keep).saturating_sub(have);
            let needed = gap
                .div_ceil(u32::from(recipe.makes()))
                .min(u32::from(u16::MAX)) as u16;
            if shop.orders < needed {
                shop.orders = needed;
                self.rooms_version += 1;
            }
            // Two workshops making the same product share one gap.
            *stock.entry(recipe.stock()).or_default() +=
                u32::from(shop.orders) * u32::from(recipe.makes());
        }
    }

    /// Takes a citizen who is gone off every workshop profile.
    pub(super) fn forget_crafter(&mut self, cid: CitizenId) {
        for shop in self.workshops.values_mut() {
            if shop.allowed.remove(&cid) {
                self.rooms_version += 1;
            }
        }
    }

    /// Ends a citizen's craft, releasing the workshop and any load.
    pub(super) fn drop_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(craft) = citizen.craft.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(shop) = self.workshops.get_mut(&craft.shop) {
            shop.worker = None;
        }
        if let Some(fetch) = craft.fetch {
            self.release_fetch(at, fetch);
        }
        if let Some(f) = craft.barrel {
            self.release_item(f.item, at, f.carrying);
        }
    }

    pub(super) fn release_crafts(&mut self, affected: impl Fn(&Craft) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.craft.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_craft(cid);
        }
    }

    /// Sends idle crafters to workshops with orders and nobody working.
    /// A supplied workshop gets its nearest crafter. One still short
    /// looks for its nearest pile of input, and the crafter nearest that
    /// pile fetches from it. As with builds, regions with no crafter or
    /// no input left are skipped without a search, and so are workshops
    /// whose profile admits nobody waiting there.
    pub(super) fn assign_crafts(&mut self) {
        if self.workshops.is_empty() {
            return;
        }
        self.top_up_orders();
        let open: Vec<Pos> = self
            .workshops
            .iter()
            .filter(|(_, w)| w.orders > 0 && w.worker.is_none())
            .map(|(&p, _)| p)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::CRAFTING);
        if waiting.is_empty() {
            return;
        }
        let mut supplies = self.unreserved_by_region();
        let mut free = if open.iter().any(|p| self.workshops[p].wants_barrel()) {
            self.free_items_by_region()
        } else {
            BTreeMap::new()
        };
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == CRAFT_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !self.choose_recipe(p, region, &supplies) {
                continue;
            }
            let shop = &self.workshops[&p];
            let (recipe, supplied, held) = (shop.recipe(), shop.supplied(), shop.held);
            let wants_barrel = shop.wants_barrel();
            let allowed = shop.allowed.clone();
            let take_from = shop.take_from.clone();
            if !waiting.any_in(region) || !self.admits_waiting(&allowed, region, &waiting) {
                continue;
            }
            let (meet, fetch, barrel) = if supplied && wants_barrel {
                let Some(left) = free
                    .get_mut(&(region, ItemKind::Barrel))
                    .filter(|l| **l > 0)
                else {
                    continue;
                };
                *left -= 1;
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.item_for(p, ItemKind::Barrel, &mut path);
                self.scratch_path = path;
                let (at, item) = found.expect("the region has an empty barrel");
                (
                    at,
                    None,
                    Some(ItemFetch {
                        item,
                        carrying: false,
                    }),
                )
            } else if supplied {
                (p, None, None)
            } else {
                let input = recipe.input;
                if !self.input_in(&self.workshops[&p], region, input, &supplies) {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let want = recipe.cost - held;
                let found = self.supply_for(
                    p,
                    |m| if m == input { want } else { 0 },
                    |q| take_from.is_empty() || take_from.contains(&q),
                    &mut path,
                );
                self.scratch_path = path;
                let fetch = found.expect("the region has unreserved input");
                *supplies.get_mut(&(region, input)).expect("counted") -= u32::from(fetch.amount);
                (fetch.from, Some(fetch), None)
            };
            let found = if allowed.is_empty() {
                self.nearest_waiting_for(p, meet, &mut waiting)
            } else {
                self.nearest_allowed(p, meet, &allowed, &mut waiting)
            };
            let Some((cid, path)) = found else {
                continue;
            };
            trips += 1;
            if let Some(fetch) = fetch {
                self.reserve(fetch);
            }
            if let Some(f) = barrel {
                self.claim_item(f.item, cid);
            }
            self.workshops.get_mut(&p).expect("open").worker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft {
                shop: p,
                fetch,
                barrel,
            });
        }
    }

    /// Whether `input` can be had for the workshop: unreserved in the
    /// region, or on a stockpile tile it takes from.
    fn input_in(
        &self,
        shop: &Workshop,
        region: u32,
        input: MaterialId,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> bool {
        if shop.take_from.is_empty() {
            return supplies.get(&(region, input)).is_some_and(|&l| l > 0);
        }
        shop.take_from.iter().any(|q| {
            self.piles
                .get(q)
                .is_some_and(|pile| pile.material == input && pile.amount > pile.reserved)
                && self.reach.region(&self.map, *q) == Some(region)
        })
    }

    /// Settles which recipe the idle workshop at `p` works next: the one
    /// it has, or else the first other recipe whose ingredient it allows
    /// and can be had. False when it has nothing to work. A workshop
    /// holding input for a batch keeps its recipe.
    fn choose_recipe(
        &mut self,
        p: Pos,
        region: u32,
        supplies: &BTreeMap<(u32, MaterialId), u32>,
    ) -> bool {
        let shop = &self.workshops[&p];
        let (count, now) = (shop.kind.recipes().len(), usize::from(shop.recipe));
        if shop.held > 0 {
            return shop.allows(now);
        }
        let pick = (0..count).map(|step| (now + step) % count).find(|&i| {
            shop.allows(i) && self.input_in(shop, region, shop.kind.recipes()[i].input, supplies)
        });
        let Some(pick) = pick else {
            return false;
        };
        self.workshops.get_mut(&p).expect("open").recipe = pick as u8;
        true
    }

    /// Picks up, delivers, fetches again or works for a crafter at the
    /// end of a path.
    pub(super) fn work_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, craft) = (citizen.pos, citizen.craft.expect("called for crafters"));
        if let Some(f) = craft.barrel {
            self.work_craft_barrel(cid, craft, f);
            return;
        }
        match craft.fetch {
            Some(fetch) if !fetch.carrying => {
                if at != fetch.from {
                    self.drop_craft(cid);
                    return;
                }
                let found = self.pick_up(cid, fetch, craft.shop);
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..craft
                });
                if !found {
                    self.drop_craft(cid);
                }
            }
            _ if at != craft.shop => self.drop_craft(cid),
            Some(fetch) => {
                let shop = self
                    .workshops
                    .get_mut(&craft.shop)
                    .expect("crafts keep their workshop");
                shop.held += fetch.amount;
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: None,
                    ..craft
                });
            }
            None => {
                let shop = &self.workshops[&craft.shop];
                let (recipe, held) = (shop.recipe(), shop.held);
                if !shop.supplied() {
                    let take_from = shop.take_from.clone();
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let input = recipe.input;
                    let want = recipe.cost - held;
                    let found = self.supply_for(
                        at,
                        |m| if m == input { want } else { 0 },
                        |q| take_from.is_empty() || take_from.contains(&q),
                        &mut path,
                    );
                    self.citizens.get_mut(cid).expect("live").path = path;
                    match found {
                        Some(fetch) => {
                            self.reserve(fetch);
                            self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                                fetch: Some(fetch),
                                ..craft
                            });
                        }
                        None => self.drop_craft(cid),
                    }
                    return;
                }
                if shop.wants_barrel() {
                    self.fetch_barrel(cid, craft);
                    return;
                }
                let level = self
                    .citizens
                    .get(cid)
                    .map_or(0, |c| c.skills.level(Labors::CRAFTING));
                let needed = self.work_ticks(cid, Labors::CRAFTING, recipe.ticks);
                self.practice(cid, Labors::CRAFTING);
                let shop = self.workshops.get_mut(&craft.shop).expect("live");
                shop.progress += 1;
                if shop.progress < needed {
                    return;
                }
                shop.progress = 0;
                shop.held -= recipe.cost;
                shop.orders -= 1;
                shop.worker = None;
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").craft = None;
                match recipe.product {
                    Product::Bulk { material, makes } => {
                        self.goods_version += 1;
                        self.drop_goods(craft.shop, material, makes);
                        self.events.push(Event::Crafted {
                            at: craft.shop,
                            material,
                            amount: makes,
                        });
                    }
                    Product::Item(kind) => {
                        self.make_item(craft.shop, kind, recipe.input, level);
                    }
                    Product::Brew { makes } => {
                        let barrel = self
                            .workshops
                            .get_mut(&craft.shop)
                            .and_then(|w| w.barrel.take());
                        if let Some(barrel) = barrel {
                            self.items.get_mut(barrel).expect("live").brew = makes as u8;
                            self.place_item(barrel, craft.shop);
                        }
                        self.events.push(Event::Crafted {
                            at: craft.shop,
                            material: material::BREW,
                            amount: makes,
                        });
                    }
                }
            }
        }
    }

    /// Sends a crafter at a supplied brewery to the nearest empty barrel.
    fn fetch_barrel(&mut self, cid: CitizenId, craft: Craft) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.item_for(at, ItemKind::Barrel, &mut path);
        self.citizens.get_mut(cid).expect("live").path = path;
        let Some((_, item)) = found else {
            self.drop_craft(cid);
            return;
        };
        self.claim_item(item, cid);
        self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
            barrel: Some(ItemFetch {
                item,
                carrying: false,
            }),
            ..craft
        });
    }

    /// Picks up the barrel a crafter fetches, or sets it in the brewery.
    fn work_craft_barrel(&mut self, cid: CitizenId, craft: Craft, f: ItemFetch) {
        let at = self.citizens.get(cid).expect("live").pos;
        if !f.carrying {
            if at != self.items.get(f.item).expect("claimed items stay").at {
                self.drop_craft(cid);
                return;
            }
            self.lift_item(f.item);
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = craft.shop;
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft {
                barrel: Some(ItemFetch {
                    carrying: true,
                    ..f
                }),
                ..craft
            });
            if found.is_none() {
                self.drop_craft(cid);
            }
        } else if at == craft.shop {
            let item = self.items.get_mut(f.item).expect("live");
            item.at = craft.shop;
            item.carrier = None;
            self.workshops
                .get_mut(&craft.shop)
                .expect("crafts keep their workshop")
                .barrel = Some(f.item);
            self.rooms_version += 1;
            self.goods_version += 1;
            self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                barrel: None,
                ..craft
            });
        } else {
            self.drop_craft(cid);
        }
    }

    /// Whether a citizen the profile admits waits in `region`. An open
    /// profile admits anyone.
    fn admits_waiting(
        &self,
        allowed: &BTreeSet<CitizenId>,
        region: u32,
        waiting: &Waiting,
    ) -> bool {
        allowed.is_empty()
            || allowed.iter().any(|&cid| {
                self.citizens.get(cid).is_some_and(|c| {
                    waiting.holds(c.pos, cid) && self.reach.region(&self.map, c.pos) == Some(region)
                })
            })
    }

    /// A workshop record for every workshop piece and no other, input
    /// within the recipe, each crafter and workshop pointing at each
    /// other, profiles naming only live citizens and admitting the
    /// crafter, links naming only stockpile tiles and input on the way
    /// coming from a linked one.
    pub(super) fn workshops_consistent(&self) -> Result<(), Pos> {
        for (&p, piece) in &self.furniture {
            let kind = match piece {
                Furniture::Workshop(kind) => Some(*kind),
                _ => None,
            };
            if self.workshops.get(&p).map(|w| w.kind) != kind {
                return Err(p);
            }
        }
        for (&p, shop) in &self.workshops {
            let Some(&recipe) = shop.kind.recipes().get(usize::from(shop.recipe)) else {
                return Err(p);
            };
            let worker = shop.worker.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.craft)
                    .is_some_and(|c| c.shop == p)
            });
            let admitted = shop.worker.is_none_or(|cid| shop.admits(cid))
                && shop
                    .allowed
                    .iter()
                    .all(|&cid| self.citizens.get(cid).is_some())
                && shop
                    .take_from
                    .iter()
                    .chain(&shop.give_to)
                    .all(|p| self.stockpile.contains(p));
            let known = usize::from(shop.recipe) < shop.kind.recipes().len();
            if !self.furniture.contains_key(&p)
                || !known
                || shop.held > recipe.cost
                || !worker
                || !admitted
            {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            let Some(craft) = c.craft else { continue };
            let fits = self.workshops.get(&craft.shop).is_some_and(|w| {
                let recipe = w.recipe();
                w.worker == Some(cid)
                    && w.orders > 0
                    && craft.barrel.is_none_or(|b| {
                        craft.fetch.is_none() && w.barrel.is_none() && w.wants_barrel() && {
                            self.items
                                .get(b.item)
                                .is_some_and(|i| i.kind == ItemKind::Barrel && i.brew == 0)
                        }
                    })
                    && craft.fetch.is_none_or(|f| {
                        (f.carrying || w.takes_from(f.from))
                            && f.amount > 0
                            && f.material == recipe.input
                            && w.held + f.amount <= recipe.cost
                    })
            });
            if !fits {
                return Err(craft.shop);
            }
        }
        Ok(())
    }
}
