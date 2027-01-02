//! What the Food, Clothing and Bedroom quality parts of the auto fort
//! would do. Like the other plans they read the world and change nothing.
//! Whatever the player placed, assigned or ordered by hand is left alone,
//! and each part works with the others at any level.

use std::collections::BTreeSet;

use super::autofort::{AutoPart, PartCfg, Proposal};
use super::autoplan::{advice, cancel, dig, distance, open_side, window};
use super::autoplan_ops::WOOD_LOW;
use super::craft::{Product, Recipe, Workshop, WorkshopKind};
use super::needs::Need;
use super::needs_report::StockRow;
use super::{CitizenId, World, Zone, ZoneId, ZoneKind};
use crate::{Area, Command, CropKind, Furniture, ItemKind, Pos, Select, Shape, material};

/// Days of food and of drink the Food part keeps (REVIEW 268 guess).
const FOOD_DAYS: u32 = 10;
const DRINK_DAYS: u32 = 10;
/// Bounds of a standing order for food or drink.
const KEEP_MIN: u32 = 10;
const KEEP_MAX: u32 = 120;
/// Seeds of a crop under which no plot of it is added.
const SEEDS_MIN: u32 = 2;
/// Side of a farm box.
const FARM_BOX: i32 = 3;
/// Days a kind of Food action waits before it is made again.
const FOOD_WAIT_DAYS: u64 = 2;
/// Days between soil cellars dug for dimcap, so one is dug out first.
const CELLAR_WAIT_DAYS: u64 = 6;
/// Crop stock under which a bench that cooks or brews crops asks for a
/// farm, however much food is stored.
const CROPS_MIN: u32 = 10;

/// Sets of clothes kept over those due, and the most kept in all.
const CLOTHES_SPARE: usize = 2;
const CLOTHES_CAP: usize = 30;

/// Value a bedroom is taken to, and the noble's.
const ROOM_TARGET: u32 = super::mood::FINE_ROOM;
const NOBLE_TARGET: u32 = 2 * ROOM_TARGET;
/// Engravings added to a room in one step.
const ENGRAVE_STEP: usize = 4;

/// Replaces `keep` of the bench at `at`, with its old keep as the inverse.
fn keep_change(at: Pos, recipe: u8, keep: u16, old: u16, label: String) -> Proposal {
    Proposal {
        label,
        at: Some(at),
        commands: vec![Command::KeepSet { at, recipe, keep }],
        undo: vec![Command::KeepSet {
            at,
            recipe,
            keep: old,
        }],
    }
}

fn is_drink(r: &Recipe) -> bool {
    match r.product {
        Product::Brew { .. } => true,
        Product::Bulk { material, .. } => Need::Thirst.relief().contains(&material),
        Product::Item(_) | Product::Set(_) => false,
    }
}

fn is_meal(r: &Recipe) -> bool {
    matches!(
        r.product,
        Product::Bulk { material, .. }
            if Need::Hunger.relief().contains(&material) && material != r.input
    )
}

/// Farm plots, and standing orders for meals and drink, so the colony
/// keeps its days of stock. Seeds are never made into food: the benches
/// work crops, and no plot is added for a crop with no seeds.
pub(super) fn plan_food(world: &World, cfg: &PartCfg) -> Vec<Proposal> {
    plan_food_for(world, cfg, true, true)
}

/// [`plan_food`] for the food side, the drink side or both.
pub(super) fn plan_food_for(
    world: &World,
    cfg: &PartCfg,
    food: bool,
    drink: bool,
) -> Vec<Proposal> {
    let report = world.needs_report();
    let mut out = Vec::new();
    if food {
        plan_plots(world, cfg, &report.food, report.beds.people, &mut out);
    }
    if drink {
        // A moved order is raised at the next pass, not in the same one.
        let moved = plan_brew_crop(world, &report.food);
        if moved.is_empty() {
            let days = DRINK_DAYS;
            plan_keep(
                world,
                &report.drink,
                "drink",
                "brewery",
                is_drink,
                days,
                &mut out,
            );
        }
        out.extend(moved);
    }
    if food {
        let days = FOOD_DAYS;
        plan_keep(
            world,
            &report.food,
            "food",
            "kitchen",
            is_meal,
            days,
            &mut out,
        );
    }
    if drink {
        plan_barrels(world, &report.drink, &mut out);
    }
    out
}

/// Whether the plot at `p` can grow its crop now: a sunroot plot on
/// frozen ground, or a crop in the wrong light, feeds nobody.
fn plot_grows(world: &World, p: Pos) -> bool {
    !world.crop_stalled(p)
        && world
            .crop_for(p)
            .is_some_and(|k| k != CropKind::Sunroot || !world.ground_frozen(p))
}

fn plots_of(world: &World, crop: CropKind) -> usize {
    world
        .farms()
        .keys()
        .filter(|&&p| world.crop_for(p) == Some(crop))
        .count()
}

/// The crop to plant now: one that sows in this season and has seeds in
/// stock or plots already, the one with fewer plots first.
fn crop_choice(world: &World) -> Option<CropKind> {
    let season = world.season();
    [CropKind::Sunroot, CropKind::Dimcap]
        .into_iter()
        .filter(|c| c.plants_in(season))
        .filter(|&c| c != CropKind::Sunroot || !world.frost())
        .filter(|c| world.stock(c.seed()) >= SEEDS_MIN || plots_of(world, *c) > 0)
        .min_by_key(|&c| (plots_of(world, c), c))
}

impl World {
    /// Whether a bench works crops (a kitchen or brewery) and the colony
    /// has under [`CROPS_MIN`] of them: stored food can last all year with
    /// no farm, and then those benches get nothing to work.
    pub(super) fn benches_want_crops(&self) -> bool {
        let crops = [CropKind::Sunroot, CropKind::Dimcap].map(CropKind::material);
        let uses = self.workshops.values().any(|w| {
            w.kind
                .recipes()
                .iter()
                .any(|r| crops.iter().any(|&c| material::matches(r.input, c)))
        });
        uses && crops.iter().map(|&m| self.stock(m)).sum::<u32>() < CROPS_MIN
    }

    /// A farm box of soil walls with ground or rock over every tile, one
    /// revealed tile beside ground the colony walks, nearest the core: dug
    /// out it is roofed soil, where Dimcap grows in any weather. Like a
    /// stone tunnel, the dig runs on into soil not seen yet.
    fn find_cellar(&self, cfg: &PartCfg, core: Pos) -> Option<Area> {
        // Boxes overlap, so each tile's answer is worked out once.
        let known = std::cell::RefCell::new(std::collections::HashMap::new());
        let soil_wall = |p: Pos| {
            *known.borrow_mut().entry(p).or_insert_with(|| {
                self.map.get(p).is_some_and(|t| {
                    material::kind(t.material()) == material::Kind::Soil && self.diggable(p, t)
                }) && self
                    .map
                    .get(p.up())
                    .is_some_and(|t| matches!(t.shape(), Shape::Wall | Shape::Floor))
            })
        };
        let mut best: Option<((i64, Pos), Area)> = None;
        for z in self.site_levels(core) {
            for (x, y) in window(self, core) {
                let at = Pos::new(x, y, z);
                let area = Area::new(at, at.offset(FARM_BOX - 1, FARM_BOX - 1, 0));
                let inside = cfg
                    .area
                    .is_none_or(|a| a.contains(area.min()) && a.contains(area.max()));
                if inside
                    && area.positions().all(soil_wall)
                    && area.positions().any(|p| {
                        open_side(self, p).is_some()
                            && self.map.get(p).is_some_and(|t| t.revealed())
                    })
                {
                    let key = (distance(at, core), at);
                    if best.as_ref().is_none_or(|(k, _)| key < *k) {
                        best = Some((key, area));
                    }
                }
            }
        }
        best.map(|(_, area)| area)
    }

    /// The free farm box nearest the core that grows `crop`, touching
    /// existing plots first. The part's area, if set, must hold all of it.
    fn find_farm_box(&self, cfg: &PartCfg, core: Pos, crop: CropKind) -> Option<Area> {
        let beside: BTreeSet<Pos> = self.farms().keys().copied().collect();
        let mut best: Option<((bool, i64, Pos), Area)> = None;
        for z in self.site_levels(core) {
            for (x, y) in window(self, core) {
                let at = Pos::new(x, y, z);
                let area = Area::new(at, at.offset(FARM_BOX - 1, FARM_BOX - 1, 0));
                let inside = cfg
                    .area
                    .is_none_or(|a| a.contains(area.min()) && a.contains(area.max()));
                if !inside
                    || !area
                        .positions()
                        .all(|p| self.floor_is_free(p, true) && self.crop_for(p) == Some(crop))
                {
                    continue;
                }
                let touches = area.positions().any(|p| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| beside.contains(&p.offset(dx, dy, 0)))
                });
                let key = (!touches, distance(at, core), at);
                if best.as_ref().is_none_or(|(k, _)| key < *k) {
                    best = Some((key, area));
                }
            }
        }
        best.map(|(_, area)| area)
    }
}

fn plan_plots(
    world: &World,
    cfg: &PartCfg,
    food: &StockRow,
    people: usize,
    out: &mut Vec<Proposal>,
) {
    let plots = world
        .farms()
        .keys()
        .filter(|&&p| plot_grows(world, p))
        .count();
    let short = food.days_left.is_none_or(|d| d < FOOD_DAYS) || world.benches_want_crops();
    if plots >= people || !short || world.did_lately(AutoPart::Food, "Farm", FOOD_WAIT_DAYS) {
        return;
    }
    let Some(core) = world.colony_core() else {
        return;
    };
    let label = format!("Farm: {plots} plots for {people} people");
    let Some(crop) = crop_choice(world) else {
        out.push(advice(format!("{label}, no seeds to sow now"), None));
        return;
    };
    match world.find_farm_box(cfg, core, crop) {
        Some(area) => out.push(Proposal {
            label: format!("{label} ({crop:?})"),
            at: Some(area.min()),
            commands: vec![Command::SetFarm { area, on: true }],
            undo: vec![Command::SetFarm { area, on: false }],
        }),
        None if crop == CropKind::Dimcap => {
            if world.did_lately(AutoPart::Food, "Farm cellar", CELLAR_WAIT_DAYS) {
                return;
            }
            match world.find_cellar(cfg, core) {
                Some(area) => out.push(Proposal {
                    label: format!(
                        "Farm cellar: {plots} plots for {people} people, dig soil for Dimcap"
                    ),
                    at: Some(area.min()),
                    commands: vec![dig(area, Select::All)],
                    undo: vec![cancel(area)],
                }),
                None => out.push(advice(format!("{label}, no soil to dig for Dimcap"), None)),
            }
        }
        None => out.push(advice(format!("{label}, no room for {crop:?}"), None)),
    }
}

/// The recipe the bench already keeps `first`'s product with, else `first`.
pub(super) fn order_line(shop: &Workshop, first: u8) -> u8 {
    let recipes = shop.kind.recipes();
    let stock = |r: u8| recipes[usize::from(r)].stock();
    let mut kept = shop.keeps.iter().map(|k| k.recipe);
    kept.find(|&r| stock(r) == stock(first)).unwrap_or(first)
}

/// Moves a brewery's standing order to a crop it can brew: sunroot while
/// there is any, else the first other one with [`CROPS_MIN`] in store, as
/// long as `food` is not short, so the kitchen is left some. No seed is
/// brewed, seeds being goods of their own.
pub(super) fn plan_brew_crop(world: &World, food: &StockRow) -> Vec<Proposal> {
    let fed = food.days_left.is_none_or(|d| d >= FOOD_DAYS);
    let mut out = Vec::new();
    for (&at, w) in &world.workshops {
        if w.kind != WorkshopKind::Brewery || world.is_manual(at) {
            continue;
        }
        let Some(keep) = w.keeps.iter().map(|k| k.keep).max() else {
            continue;
        };
        let recipes = w.kind.recipes();
        let has = |i: usize, n: u32| w.allows(i) && world.stock(recipes[i].input) >= n;
        let other = || (1..recipes.len()).find(|&i| has(i, CROPS_MIN));
        let pick = if has(0, u32::from(recipes[0].cost)) {
            0
        } else {
            fed.then(other).flatten().unwrap_or(0) as u8
        };
        if w.keeps.len() == 1 && w.keeps[0].recipe == pick {
            continue;
        }
        let set = |recipe, keep| Command::KeepSet { at, recipe, keep };
        let old = w.keeps.iter().filter(|k| k.recipe != pick);
        let mut commands: Vec<Command> = old.clone().map(|k| set(k.recipe, 0)).collect();
        commands.push(set(pick, keep));
        let mut undo = vec![set(pick, w.keep_of(pick))];
        undo.extend(old.map(|k| set(k.recipe, k.keep)));
        let input = recipes[usize::from(pick)].input;
        out.push(Proposal {
            label: format!("Brewery: keep drink from {}", crop_name(input)),
            at: Some(at),
            commands,
            undo,
        });
    }
    out
}

fn crop_name(m: crate::MaterialId) -> &'static str {
    match m {
        material::BERRIES => "berries",
        material::APPLES => "apples",
        material::PEARS => "pears",
        _ => CropKind::ALL
            .into_iter()
            .find(|c| c.material() == m)
            .map_or("crops", CropKind::name),
    }
}

/// A standing order at a bench that makes `row`'s good, sized to cover
/// `days` of use, set when none is and raised when use outgrows it.
fn plan_keep(
    world: &World,
    row: &StockRow,
    what: &str,
    maker: &str,
    makes: impl Fn(&Recipe) -> bool,
    days: u32,
    out: &mut Vec<Proposal>,
) {
    let left = row.days_left.unwrap_or(days);
    let shops: Vec<(&Pos, &Workshop, u8)> = world
        .workshops
        .iter()
        .filter_map(|(at, w)| Some((at, w, order_line(w, w.recipe_for(&makes)?))))
        .collect();
    if shops.is_empty() {
        if left < days {
            out.push(advice(
                format!("{left} days of {what} left, no {maker}"),
                None,
            ));
        }
        return;
    }
    let want = (row.used_last_day * days).clamp(KEEP_MIN, KEEP_MAX) as u16;
    let have: u32 = shops.iter().map(|(_, w, r)| u32::from(w.keep_of(*r))).sum();
    if have >= u32::from(want) * 3 / 4 {
        return;
    }
    let pick = shops
        .iter()
        .find(|(_, w, r)| w.keep_of(*r) == 0)
        .or_else(|| shops.first());
    if let Some(&(&at, w, r)) = pick {
        let label = format!("{left} days of {what} left: keep {want}");
        out.push(keep_change(at, r, want, w.keep_of(r), label));
    }
}

fn is_barrel(r: &Recipe) -> bool {
    r.product == Product::Item(ItemKind::Barrel)
}

/// Barrels the breweries' keep lines and orders ask for, and whether one
/// of them has none to fill. Drink is one stock, so the keep lines of two
/// breweries do not add up; each order in a queue takes a barrel of its own.
pub(super) fn barrels_for_drink(world: &World) -> (u32, bool) {
    let (mut kept, mut queued, mut waiting) = (0, 0, false);
    for (&at, w) in &world.workshops {
        if w.kind != WorkshopKind::Brewery {
            continue;
        }
        let recipes = w.kind.recipes();
        let keeps: u32 = w
            .keeps
            .iter()
            .map(|k| u32::from(k.keep).div_ceil(u32::from(recipes[usize::from(k.recipe)].makes())))
            .sum();
        let orders: u32 = w.queue.iter().map(|l| u32::from(l.left())).sum();
        kept = kept.max(keeps);
        queued += orders;
        waiting |= keeps + orders > 0 && world.bench_stock(at).no_barrel;
    }
    (kept + queued, waiting)
}

/// Barrels for the drink the breweries are meant to keep, ordered at a
/// carpenter once a brewery has none to fill. Barrels already made, full
/// or not, and those on order count, so the fort is not filled with them.
pub(super) fn plan_barrels(world: &World, drink: &StockRow, out: &mut Vec<Proposal>) {
    let (wanted, waiting) = barrels_for_drink(world);
    if !waiting {
        return;
    }
    let have = world.barrels_about();
    let carpenters: Vec<(Pos, &Workshop, u8)> = world
        .workshops
        .iter()
        .filter_map(|(&at, w)| Some((at, w, w.recipe_for(is_barrel)?)))
        .collect();
    let ordered: u32 = carpenters
        .iter()
        .map(|&(_, w, r)| {
            let lines = w.queue.iter().filter(|l| l.recipe == r);
            let once: u32 = lines.map(|l| u32::from(l.left())).sum();
            once + u32::from(w.keep_of(r)).saturating_sub(have)
        })
        .sum();
    let short = wanted.saturating_sub(have + ordered);
    if short == 0 {
        return;
    }
    let label = format!("{short} barrels short for drink");
    let Some(&(_, bench, r)) = carpenters.first() else {
        out.push(advice(format!("{label}, no carpenter"), None));
        return;
    };
    let cost = u32::from(bench.kind.recipes()[usize::from(r)].cost);
    let wood = world.stock(material::WOOD);
    if wood < cost {
        out.push(advice(format!("{label}, no wood"), None));
        return;
    }
    if carpenters.iter().all(|&(at, ..)| world.is_manual(at)) {
        out.push(advice(format!("{label}, no free carpenter"), None));
        return;
    }
    let free = carpenters
        .iter()
        .find(|&&(at, w, _)| !world.is_manual(at) && w.queue.is_empty());
    let Some(&(at, _, recipe)) = free else {
        return;
    };
    // Beds and doors come before barrels while there is drink.
    // A fort that has run out logs no use, so the stock is looked at too.
    let short_of_drink = drink.stock < KEEP_MIN || drink.days_left.is_some_and(|d| d < DRINK_DAYS);
    let spare = if short_of_drink {
        wood
    } else {
        wood.saturating_sub(WOOD_LOW)
    };
    let count = short.min(spare / cost) as u16;
    if count == 0 {
        return;
    }
    out.push(Proposal {
        label: format!("{label}: make {count}"),
        at: Some(at),
        commands: vec![Command::QueueAdd { at, recipe, count }],
        undo: vec![Command::QueueClear { at }],
    });
}

/// The recipe a bench would make clothes of this kind with, if it can.
fn clothes_recipe(shop: &Workshop, kind: ItemKind) -> Option<u8> {
    shop.kind
        .recipes()
        .iter()
        .position(|r| r.product == Product::Item(kind))
        .map(|i| i as u8)
}

/// What the part knows of one kind of clothes.
struct Clothing {
    kind: ItemKind,
    /// Starts the labels.
    title: &'static str,
    /// What is wrong, for the labels.
    wrong: String,
    /// Whether anything is wrong that is worth a word without a bench.
    bad: bool,
    due: usize,
    spare: usize,
}

/// Sets of clothes kept ahead of the citizens who are due one: normal ones
/// first, and once nobody lacks one the winter ones, where it gets cold.
pub(super) fn plan_clothing(world: &World, cfg: &PartCfg) -> Vec<Proposal> {
    let tattered = world.tattered_count();
    let normal = Clothing {
        kind: ItemKind::Clothes,
        title: "Clothes",
        wrong: format!("{tattered} citizens in tattered clothes"),
        bad: tattered > 0,
        due: world.due_clothes_count(),
        spare: world.spare_clothes(),
    };
    let mut out = plan_sets(world, cfg, &normal);
    let lacks = normal.due > normal.spare;
    if lacks || !world.gets_cold() || out.iter().any(|p| !p.commands.is_empty()) {
        return out;
    }
    let due = world.due_winter_clothes_count();
    let winter = Clothing {
        kind: ItemKind::WinterClothes,
        title: "Winter clothes",
        wrong: format!("{due} citizens without winter clothes"),
        bad: due > 0,
        due,
        spare: world.spare_winter_clothes(),
    };
    out.extend(plan_sets(world, cfg, &winter));
    out
}

fn plan_sets(world: &World, cfg: &PartCfg, sets: &Clothing) -> Vec<Proposal> {
    let mut out = Vec::new();
    let recipe_of = |w: &Workshop| clothes_recipe(w, sets.kind);
    let target = (sets.due + CLOTHES_SPARE).min(CLOTHES_CAP);
    let benches: Vec<(Pos, &Workshop, u8)> = world
        .workshops
        .iter()
        .filter_map(|(&at, w)| Some((at, w, recipe_of(w)?)))
        .collect();
    let Clothing { title, wrong, .. } = sets;
    if benches.is_empty() {
        if sets.spare < sets.due
            && let Some(bench) = clothes_bench(world, cfg, sets.kind)
        {
            out.push(bench);
        } else if sets.bad {
            out.push(advice(format!("{wrong}, no loom or tannery"), None));
        }
        return out;
    }
    if sets.spare >= target {
        out.extend(clothes_stop(world, sets, &benches));
        return out;
    }
    if let Some(&(at, w, r)) = benches.iter().find(|&&(_, w, r)| w.keep_of(r) > 0) {
        if usize::from(w.keep_of(r)) < target {
            let label = format!("{wrong}: keep {target} sets");
            out.push(keep_change(at, r, target as u16, w.keep_of(r), label));
        }
        return out;
    }
    // A bench that keeps the other kind of clothes may keep both.
    let clothes_only = |w: &Workshop| {
        let makes = |r: u8| w.kind.recipes()[usize::from(r)].product;
        let kinds = [ItemKind::Clothes, ItemKind::WinterClothes].map(Product::Item);
        w.queue.is_empty()
            && w.orders == 0
            && w.keeps.iter().all(|k| kinds.contains(&makes(k.recipe)))
    };
    let ready = |at: Pos, w: &Workshop, r: u8| {
        let recipe = w.kind.recipes()[usize::from(r)];
        !world.is_manual(at) && world.stock(recipe.input) >= u32::from(recipe.cost)
    };
    let mut free = benches.iter().filter(|&&(at, w, r)| ready(at, w, r));
    let bench = free
        .clone()
        .find(|(_, w, _)| w.is_idle())
        .or_else(|| free.find(|(_, w, _)| clothes_only(w)));
    out.push(match bench {
        Some(&(at, w, r)) => {
            let label = format!("{title}: keep {target} sets, {:?} makes them", w.kind);
            keep_change(at, r, target as u16, 0, label)
        }
        None => advice(format!("{wrong}, no cloth or leather to spare"), None),
    });
    out
}

/// A loom for the cloth in stock or a tannery for the leather, in a colony
/// with neither.
fn clothes_bench(world: &World, cfg: &PartCfg, kind: ItemKind) -> Option<Proposal> {
    let both = [WorkshopKind::Loom, WorkshopKind::Tannery];
    if both.into_iter().any(|k| world.has_bench(k)) {
        return None;
    }
    let fed = both.into_iter().find(|k| {
        let mut recipes = k.recipes().iter();
        recipes
            .any(|r| r.product == Product::Item(kind) && world.stock(r.input) >= u32::from(r.cost))
    })?;
    world.new_bench((AutoPart::Clothing, cfg), world.colony_core()?, fed)
}

/// With enough sets in stock, a bench this part turned to them goes back to
/// its first recipe.
fn clothes_stop(
    world: &World,
    sets: &Clothing,
    benches: &[(Pos, &Workshop, u8)],
) -> Option<Proposal> {
    let ours = |at: Pos| {
        world
            .auto_log()
            .any(|d| d.part == AutoPart::Clothing && d.at == Some(at))
    };
    let &(at, w, recipe) = benches
        .iter()
        .find(|&&(at, w, r)| w.keep_of(r) > 0 && ours(at))?;
    let label = format!("{} enough: {:?} back to cloth work", sets.title, w.kind);
    Some(keep_change(at, recipe, 0, w.keep_of(recipe), label))
}

impl World {
    /// A bedroom the part may change: owned, not locked, nothing in it
    /// or around it placed or assigned by hand.
    fn upgradable(&self, id: ZoneId, z: &Zone) -> bool {
        z.kind == ZoneKind::Bedroom
            && z.owner.is_some()
            && !z.locked
            && !self.is_manual_zone(id)
            && !self.room_box(z).positions().any(|p| self.is_manual(p))
    }

    /// The value a room is raised to: higher for the noble's.
    fn room_target(&self, z: &Zone) -> u32 {
        let noble = self.noble();
        if noble.is_some() && z.owner == noble {
            NOBLE_TARGET
        } else {
            ROOM_TARGET
        }
    }

    /// Whether somebody in the room could get to where `p` is worked on.
    fn reached_from(&self, room: Area, p: Pos) -> bool {
        let region = |q| self.reach.region(&self.map, q);
        self.engrave_stands(p)
            .filter_map(region)
            .any(|r| room.positions().any(|q| region(q) == Some(r)))
    }

    /// The next step to raise a room's value, or `None` when nothing is
    /// left to do or smoothing is still being done there.
    fn room_step(&self, z: &Zone, owner: &str) -> Option<Proposal> {
        let area = self.room_box(z);
        if area
            .positions()
            .any(|p| self.smooth_marks().contains(&p) && self.reached_from(z.area, p))
        {
            return None;
        }
        let rough = area.positions().any(|p| self.smooth_open(p));
        if rough {
            return Some(Proposal {
                label: format!("Smooth {owner}'s room"),
                at: Some(z.area.min()),
                commands: vec![Command::MarkSmooth { area, on: true }],
                undo: vec![Command::MarkSmooth { area, on: false }],
            });
        }
        self.furnish_step(z, owner)
            .or_else(|| self.engrave_step(z, area, owner))
    }

    /// A chair, then a table, on a free tile of the room.
    fn furnish_step(&self, z: &Zone, owner: &str) -> Option<Proposal> {
        let has = |f: Furniture| {
            self.furniture
                .iter()
                .any(|(&p, &g)| g == f && z.area.contains(p))
                || self
                    .sites
                    .iter()
                    .any(|(&p, s)| z.area.contains(p) && s.piece == crate::Piece::Furniture(f))
        };
        let (furniture, name) = [(Furniture::Chair, "chair"), (Furniture::Table, "table")]
            .into_iter()
            .find(|&(f, _)| !has(f))?;
        let tile = z.area.positions().find(|&p| self.floor_is_free(p, false))?;
        let area = Area::single(tile);
        Some(Proposal {
            label: format!("Add a {name} to {owner}'s room"),
            at: Some(tile),
            commands: vec![Command::PlanFurniture { area, furniture }],
            undo: vec![Command::CancelDesignation { area }],
        })
    }

    /// Engravings on smoothed wall beside the room.
    fn engrave_step(&self, z: &Zone, area: Area, owner: &str) -> Option<Proposal> {
        let tiles: Vec<Pos> = area
            .positions()
            .filter(|&p| {
                !z.area.contains(p)
                    && self.is_smoothed(p)
                    && !self.engrave_marks().contains(&p)
                    && self.engraving(p).is_none()
            })
            .take(ENGRAVE_STEP)
            .collect();
        let first = *tiles.first()?;
        let one = |on| {
            tiles
                .iter()
                .map(|&p| Command::MarkEngrave {
                    area: Area::single(p),
                    on,
                })
                .collect()
        };
        Some(Proposal {
            label: format!("Engrave {owner}'s room"),
            at: Some(first),
            commands: one(true),
            undo: one(false),
        })
    }
}

/// Raises one bedroom a day: smooth its stone, furnish it, then engrave
/// it, the noble's room first and the roughest after.
pub(super) fn plan_bedroom(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let noble = world.noble();
    let mut rooms: Vec<(bool, u32, ZoneId, &Zone)> = world
        .zones()
        .iter()
        .filter(|&(id, z)| world.upgradable(id, z))
        .map(|(id, z)| (z.owner != noble, world.room_value(z), id, z))
        .filter(|&(_, value, _, z)| value < world.room_target(z))
        .collect();
    rooms.sort_by_key(|&(plain, value, id, _)| (plain, value, id));
    for &(_, _, _, z) in &rooms {
        let owner = z
            .owner
            .map_or_else(String::new, |c: CitizenId| world.name_of(c));
        if let Some(step) = world.room_step(z, &owner) {
            return vec![step];
        }
    }
    if let Some(&(_, value, _, z)) = rooms.first() {
        let owner = z.owner.map_or_else(String::new, |c| world.name_of(c));
        let label = format!("{owner}'s room is worth {value}, nothing left to improve");
        return vec![advice(label, Some(z.area.min()))];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{Z, citizen, hall};
    use super::*;
    use crate::material;
    use crate::world::craft::Wait;
    use crate::world::haul::Pile;

    fn pile(w: &mut World, x: i32, m: crate::MaterialId, amount: u16) {
        let pile = Pile {
            material: m,
            amount,
            reserved: 0,
            incoming: 0,
            age: 0,
        };
        w.piles.insert(Pos::new(x, 2, Z), pile);
    }

    fn farms(w: &World) -> usize {
        plan_food(w, &PartCfg::new(AutoPart::Food))
            .iter()
            .filter(|p| p.label.starts_with("Farm"))
            .count()
    }

    /// Plenty of stored meals keep the Food part from farming, but a
    /// brewery with no crops to brew still gets a farm, and stops asking
    /// once crops are in.
    #[test]
    fn a_brewery_with_no_crops_gets_a_farm_however_much_food_is_stored() {
        let mut w = hall();
        for x in 10..14 {
            citizen(&mut w, x, 8);
        }
        pile(&mut w, 1, material::MEAL, 400);
        for _ in 0..4 {
            w.log_use(Need::Hunger);
        }
        pile(&mut w, 2, material::SUNROOT_SEED, 10);
        assert_eq!(farms(&w), 0, "food for many days, no bench to feed");
        w.add_workshop(
            Pos::new(30, 10, Z),
            Furniture::Workshop(WorkshopKind::Brewery),
        );
        assert!(w.benches_want_crops());
        assert_eq!(farms(&w), 1, "the brewery has nothing to brew");
        pile(&mut w, 3, material::SUNROOT, CROPS_MIN as u16);
        assert!(!w.benches_want_crops());
        assert_eq!(farms(&w), 0, "crops in store");
    }

    /// A kitchen takes any base food, so it wants crops like a brewery.
    #[test]
    fn a_kitchen_with_no_crops_wants_a_farm() {
        let mut w = hall();
        for x in 10..14 {
            citizen(&mut w, x, 8);
        }
        pile(&mut w, 1, material::MEAL, 400);
        pile(&mut w, 2, material::SUNROOT_SEED, 10);
        assert!(!w.benches_want_crops(), "no bench");
        w.add_workshop(
            Pos::new(30, 10, Z),
            Furniture::Workshop(WorkshopKind::Kitchen),
        );
        assert!(w.benches_want_crops());
        pile(&mut w, 3, material::DIMCAP, CROPS_MIN as u16);
        assert!(!w.benches_want_crops(), "crops in store");
    }

    /// In a hard frost no sunroot grows, so with stone floors only the
    /// Food part digs a soil cellar under a roof for dimcap.
    #[test]
    fn in_a_frost_the_food_part_digs_a_soil_cellar_for_dimcap() {
        let mut map = crate::Map::new(4, 4, 1, crate::Tile::new(material::STONE, Shape::Wall));
        for z in [Z, Z + 1] {
            for y in 0..16 {
                for x in 0..40 {
                    let p = Pos::new(x, y, z);
                    map.set(p, crate::Tile::new(material::STONE, Shape::Floor));
                }
            }
        }
        let cellar = Area::new(Pos::new(20, 6, Z), Pos::new(22, 8, Z));
        for p in cellar.positions() {
            map.set(p, crate::Tile::new(material::SOIL, Shape::Wall));
        }
        map.reveal_from([Pos::new(0, 0, Z), Pos::new(0, 0, Z + 1)]);
        let mut w = World::new(map);
        for x in 10..14 {
            citizen(&mut w, x, 2);
        }
        pile(&mut w, 1, material::SUNROOT_SEED, 10);
        pile(&mut w, 2, material::DIMCAP_SEED, 10);
        w.add_workshop(
            Pos::new(30, 10, Z),
            Furniture::Workshop(WorkshopKind::Brewery),
        );
        w.world_map.climate = Some(crate::Climate {
            temperature: -40,
            rain: 0,
        });
        assert!(w.frost());
        assert_eq!(crop_choice(&w), Some(CropKind::Dimcap));
        let plans = plan_food(&w, &PartCfg::new(AutoPart::Food));
        let dig = plans
            .iter()
            .find(|p| p.label.starts_with("Farm cellar"))
            .expect("a cellar to dig");
        assert_eq!(dig.at, Some(cellar.min()));
    }

    fn row(used: u32, days_left: Option<u32>) -> StockRow {
        StockRow {
            stock: 0,
            used_last_day: used,
            days_left,
            trend: crate::world::needs_report::Trend::Flat,
        }
    }

    fn bench(w: &mut World, x: i32, kind: WorkshopKind) -> Pos {
        let at = Pos::new(x, 5, Z);
        w.add_workshop(at, Furniture::Workshop(kind));
        at
    }

    fn keep_line(w: &mut World, at: Pos, recipe: u8, keep: u16) {
        let line = crate::world::craft::KeepLine { recipe, keep };
        w.workshops.get_mut(&at).unwrap().keeps.push(line);
    }

    fn keeps_of(out: &[Proposal]) -> Vec<(Option<Pos>, Vec<Command>)> {
        out.iter()
            .filter(|p| !p.commands.is_empty())
            .map(|p| (p.at, p.commands.clone()))
            .collect()
    }

    /// A standing order is sized to the days of use, and set at a bench
    /// that has none before one that has.
    #[test]
    fn a_standing_order_is_sized_to_the_days_of_use_and_set_where_none_is() {
        let mut w = hall();
        let (a, b) = (
            bench(&mut w, 10, WorkshopKind::Kitchen),
            bench(&mut w, 20, WorkshopKind::Kitchen),
        );
        let r = w.workshops[&a].recipe_for(is_meal).expect("a meal");
        let mut out = Vec::new();
        plan_keep(
            &w,
            &row(5, Some(3)),
            "food",
            "kitchen",
            is_meal,
            10,
            &mut out,
        );
        assert_eq!(
            keeps_of(&out),
            vec![(
                Some(a),
                vec![Command::KeepSet {
                    at: a,
                    recipe: r,
                    keep: 50
                }]
            )]
        );
        assert_eq!(out[0].label, "3 days of food left: keep 50");

        keep_line(&mut w, a, r, 1);
        let mut out = Vec::new();
        plan_keep(
            &w,
            &row(5, Some(3)),
            "food",
            "kitchen",
            is_meal,
            10,
            &mut out,
        );
        assert_eq!(out[0].at, Some(b), "the bench with no order takes it");
    }

    const SUNROOT_BREW: u8 = 0;
    const BARREL: u8 = 3;

    /// A brewery with a standing order for 10 drink (4 batches), a
    /// carpenter and `wood`.
    fn brew_world(wood: u16) -> (World, Pos, Pos) {
        let mut w = hall();
        let brewery = bench(&mut w, 10, WorkshopKind::Brewery);
        let carpenter = bench(&mut w, 20, WorkshopKind::Carpenter);
        keep_line(&mut w, brewery, SUNROOT_BREW, 10);
        if wood > 0 {
            pile(&mut w, 1, material::WOOD, wood);
        }
        (w, brewery, carpenter)
    }

    fn barrels(w: &World, days_left: Option<u32>) -> Vec<Proposal> {
        let mut out = Vec::new();
        let stock = StockRow {
            stock: KEEP_MIN,
            ..row(1, days_left)
        };
        plan_barrels(w, &stock, &mut out);
        out
    }

    fn made(w: &World) -> Option<(u16, Pos)> {
        match barrels(w, Some(100)).first()?.commands[..] {
            [Command::QueueAdd { at, recipe, count }] => {
                assert_eq!(recipe, BARREL);
                Some((count, at))
            }
            _ => None,
        }
    }

    fn lay_barrels(w: &mut World, n: usize, brew: u8) {
        for x in 0..n {
            let p = Pos::new(25 + x as i32, 5 + i32::from(brew), Z);
            let id = w.make_item(p, ItemKind::Barrel, material::WOOD, 0, None);
            w.items.get_mut(id).unwrap().brew = brew;
        }
    }

    #[test]
    fn a_brewery_with_no_barrel_gets_them_made_for_the_drink_it_keeps() {
        let (w, _, carpenter) = brew_world(60);
        let out = barrels(&w, Some(100));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].label, "4 barrels short for drink: make 4");
        assert_eq!(made(&w), Some((4, carpenter)));
        assert_eq!(out[0].undo, vec![Command::QueueClear { at: carpenter }]);
    }

    #[test]
    fn full_barrels_come_free_and_count() {
        let (mut w, ..) = brew_world(60);
        lay_barrels(&mut w, 2, 3);
        assert_eq!(made(&w).map(|m| m.0), Some(2));
        lay_barrels(&mut w, 2, 1);
        assert!(barrels(&w, Some(100)).is_empty());
    }

    #[test]
    fn a_free_barrel_orders_nothing() {
        let (mut w, ..) = brew_world(60);
        lay_barrels(&mut w, 1, 0);
        assert!(barrels(&w, Some(100)).is_empty());
    }

    #[test]
    fn barrels_on_order_count_whoever_ordered_them() {
        let (mut w, _, carpenter) = brew_world(60);
        let other = bench(&mut w, 30, WorkshopKind::Carpenter);
        w.queue_add(carpenter, BARREL, 3);
        assert_eq!(made(&w), Some((1, other)));
        w.queue_add(other, BARREL, 1);
        assert!(barrels(&w, Some(100)).is_empty());

        let (mut w, _, carpenter) = brew_world(60);
        keep_line(&mut w, carpenter, BARREL, 4);
        assert!(barrels(&w, Some(100)).is_empty());
    }

    #[test]
    fn a_carpenter_with_a_queue_is_waited_for() {
        let (mut w, _, carpenter) = brew_world(60);
        w.queue_add(carpenter, 0, 1);
        assert!(barrels(&w, Some(100)).is_empty());
    }

    /// Orders in a brewery's queue take a barrel each, and two breweries
    /// keeping the same drink share the barrels.
    #[test]
    fn queued_brews_add_to_the_largest_standing_order() {
        let (mut w, ..) = brew_world(90);
        let second = bench(&mut w, 30, WorkshopKind::Brewery);
        keep_line(&mut w, second, SUNROOT_BREW, 16);
        assert_eq!(made(&w).map(|m| m.0), Some(6));
        w.queue_add(second, SUNROOT_BREW, 5);
        assert_eq!(made(&w).map(|m| m.0), Some(11));
    }

    #[test]
    fn another_bench_keeping_stock_asks_for_no_barrel() {
        let (mut w, ..) = brew_world(90);
        let loom = bench(&mut w, 30, WorkshopKind::Loom);
        keep_line(&mut w, loom, 0, 30);
        assert_eq!(made(&w).map(|m| m.0), Some(4));
    }

    #[test]
    fn a_carpenter_the_player_runs_is_left_for_another() {
        let (mut w, _, first) = brew_world(60);
        let other = bench(&mut w, 30, WorkshopKind::Carpenter);
        w.note_manual(&Command::QueueClear { at: first });
        assert_eq!(made(&w), Some((4, other)));
        w.queue_add(other, 0, 1);
        assert!(barrels(&w, Some(100)).is_empty(), "busy, not missing");
    }

    #[test]
    fn no_brewery_or_no_drink_order_makes_no_barrel() {
        let mut w = hall();
        bench(&mut w, 20, WorkshopKind::Carpenter);
        pile(&mut w, 1, material::WOOD, 60);
        assert!(barrels(&w, Some(0)).is_empty());
        bench(&mut w, 10, WorkshopKind::Brewery);
        assert!(barrels(&w, Some(0)).is_empty());
    }

    #[test]
    fn barrels_wait_for_spare_wood_until_drink_is_short() {
        let (w, _, carpenter) = brew_world(WOOD_LOW as u16 + 5);
        assert_eq!(made(&w), Some((2, carpenter)));
        let (w, ..) = brew_world(7);
        assert!(barrels(&w, Some(DRINK_DAYS)).is_empty());
        assert!(barrels(&w, None).is_empty());
        let short = barrels(&w, Some(DRINK_DAYS - 1));
        assert_eq!(short[0].label, "4 barrels short for drink: make 3");
        let mut out = Vec::new();
        plan_barrels(&w, &row(0, None), &mut out);
        assert_eq!(out.len(), 1, "a fort that ran out logs no use");
    }

    #[test]
    fn no_carpenter_or_no_wood_is_advised() {
        let said = |w: &World| {
            let out = barrels(w, Some(100));
            assert!(out.iter().all(|p| p.commands.is_empty()), "{out:?}");
            out.iter().map(|p| p.label.clone()).collect::<Vec<_>>()
        };
        let (mut w, _, carpenter) = brew_world(1);
        assert_eq!(said(&w), ["4 barrels short for drink, no wood"]);
        w.workshops.remove(&carpenter);
        assert_eq!(said(&w), ["4 barrels short for drink, no carpenter"]);
        let (mut w, _, carpenter) = brew_world(60);
        w.note_manual(&Command::QueueClear { at: carpenter });
        assert_eq!(said(&w), ["4 barrels short for drink, no free carpenter"]);
    }

    #[test]
    fn production_orders_barrels_when_the_food_part_is_off() {
        let (mut w, ..) = brew_world(60);
        let has = |w: &World| {
            super::super::autoplan_ops::plan_production(w, &PartCfg::new(AutoPart::Production))
                .iter()
                .any(|p| p.label.contains("barrels short"))
        };
        assert!(has(&w));
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Food,
            level: 3,
        });
        w.apply_pending();
        assert!(!has(&w));
    }

    fn brew_moves(w: &World, food_days: Option<u32>) -> Vec<Vec<Command>> {
        let moves = plan_brew_crop(w, &row(1, food_days));
        moves.into_iter().map(|p| p.commands).collect()
    }

    fn order(at: Pos, recipe: u8, keep: u16) -> Command {
        Command::KeepSet { at, recipe, keep }
    }

    const DIMCAP_BREW: u8 = 1;
    const BERRY_BREW: u8 = 2;

    #[test]
    fn a_brewery_with_no_sunroot_moves_its_order_to_a_crop_in_store() {
        let (mut w, brewery, _) = brew_world(0);
        pile(&mut w, 2, material::DIMCAP, CROPS_MIN as u16 - 1);
        assert!(brew_moves(&w, None).is_empty(), "the kitchen is left some");
        pile(&mut w, 2, material::DIMCAP, CROPS_MIN as u16);
        assert!(brew_moves(&w, Some(FOOD_DAYS - 1)).is_empty(), "food short");
        let moves = plan_brew_crop(&w, &row(1, Some(FOOD_DAYS)));
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].label, "Brewery: keep drink from dimcap");
        assert_eq!(moves[0].at, Some(brewery));
        assert_eq!(
            moves[0].commands,
            [
                order(brewery, SUNROOT_BREW, 0),
                order(brewery, DIMCAP_BREW, 10)
            ]
        );
        assert_eq!(
            moves[0].undo,
            [
                order(brewery, DIMCAP_BREW, 0),
                order(brewery, SUNROOT_BREW, 10)
            ]
        );
        pile(&mut w, 3, material::SUNROOT, 2);
        assert!(brew_moves(&w, None).is_empty(), "sunroot as before");
    }

    #[test]
    fn a_moved_order_is_the_one_raised_and_goes_back_to_sunroot() {
        let (mut w, brewery, _) = brew_world(0);
        w.workshops.get_mut(&brewery).unwrap().keeps.clear();
        keep_line(&mut w, brewery, BERRY_BREW, 30);
        pile(&mut w, 2, material::BERRIES, CROPS_MIN as u16);
        assert!(brew_moves(&w, None).is_empty(), "berries still in store");
        let mut out = Vec::new();
        plan_keep(
            &w,
            &row(5, Some(3)),
            "drink",
            "brewery",
            is_drink,
            10,
            &mut out,
        );
        assert_eq!(
            keeps_of(&out),
            [(Some(brewery), vec![order(brewery, BERRY_BREW, 50)])]
        );
        pile(&mut w, 3, material::SUNROOT, 2);
        let back = vec![
            order(brewery, BERRY_BREW, 0),
            order(brewery, SUNROOT_BREW, 30),
        ];
        assert_eq!(brew_moves(&w, Some(0)), [back]);
    }

    #[test]
    fn production_moves_the_brewery_order_when_the_food_part_is_off() {
        let (mut w, brewery, _) = brew_world(0);
        pile(&mut w, 2, material::DIMCAP, 20);
        let plans =
            super::super::autoplan_ops::plan_production(&w, &PartCfg::new(AutoPart::Production));
        let moved = order(brewery, DIMCAP_BREW, 10);
        assert!(plans.iter().any(|p| p.commands.contains(&moved)));
    }

    /// A brewery, barrel and drinkers with dimcap in store and no sunroot,
    /// run under the Food part.
    fn dimcap_fort(by_hand: bool) -> (World, Pos) {
        let (mut w, brewery, carpenter) = brew_world(0);
        for (at, kind) in [
            (brewery, WorkshopKind::Brewery),
            (carpenter, WorkshopKind::Carpenter),
        ] {
            w.furniture.insert(at, Furniture::Workshop(kind));
        }
        for x in 3..7 {
            citizen(&mut w, x, 8);
        }
        lay_barrels(&mut w, 4, 0);
        pile(&mut w, 2, material::DIMCAP, 30);
        pile(&mut w, 3, material::DRINK, 50);
        pile(&mut w, 4, material::MEAL, 50);
        if by_hand {
            w.submit(order(brewery, SUNROOT_BREW, 10));
        }
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Food,
            level: 3,
        });
        for _ in 0..3000 {
            w.step();
        }
        (w, brewery)
    }

    #[test]
    fn the_auto_fort_brews_dimcap_when_there_is_no_sunroot() {
        let (w, _) = dimcap_fort(false);
        assert!(w.stock(material::BREW) > 0);
    }

    #[test]
    fn a_standing_order_the_player_set_is_left_alone() {
        let (w, brewery) = dimcap_fort(true);
        let keeps: Vec<(u8, u16)> = w.workshops[&brewery]
            .keeps
            .iter()
            .map(|k| (k.recipe, k.keep))
            .collect();
        assert_eq!(keeps, [(SUNROOT_BREW, 10)]);
        assert_eq!(w.stock(material::BREW), 0);
    }

    #[test]
    fn a_dry_fort_has_barrels_made_and_then_brews() {
        let (mut w, brewery, carpenter) = brew_world(60);
        for (at, kind) in [
            (brewery, WorkshopKind::Brewery),
            (carpenter, WorkshopKind::Carpenter),
        ] {
            w.furniture.insert(at, Furniture::Workshop(kind));
        }
        for x in 3..7 {
            citizen(&mut w, x, 8);
        }
        pile(&mut w, 2, material::SUNROOT, 20);
        pile(&mut w, 3, material::DRINK, 50);
        pile(&mut w, 4, material::MEAL, 50);
        assert_eq!(w.workshop_wait(brewery), Some(Wait::NoBarrel));
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Food,
            level: 3,
        });
        for _ in 0..3000 {
            w.step();
        }
        assert!(w.stock(material::BREW) > 0);
    }

    fn loom_world() -> (World, Pos) {
        let mut w = hall();
        let c = citizen(&mut w, 3, 3);
        w.citizens.get_mut(c).unwrap().clothes = 0;
        let loom = bench(&mut w, 10, WorkshopKind::Loom);
        (w, loom)
    }

    fn clothing(w: &World) -> Vec<Proposal> {
        plan_clothing(w, &PartCfg::new(AutoPart::Clothing))
    }

    const CLOTHES: u8 = 2;

    #[test]
    fn an_idle_bench_with_cloth_to_spare_is_turned_to_clothes() {
        let (mut w, loom) = loom_world();
        pile(&mut w, 1, material::CLOTH, 2);
        let out = clothing(&w);
        assert_eq!(out.len(), 1);
        assert!(out[0].label.starts_with("Clothes: keep 3 sets"), "{out:?}");
        assert_eq!(
            out[0].commands,
            vec![Command::KeepSet {
                at: loom,
                recipe: CLOTHES,
                keep: 3
            }]
        );
    }

    #[test]
    fn a_bench_already_keeping_clothes_is_raised_only_while_short_of_the_target() {
        let (mut w, loom) = loom_world();
        keep_line(&mut w, loom, CLOTHES, 1);
        let out = clothing(&w);
        assert_eq!(out.len(), 1);
        assert!(out[0].label.contains("tattered clothes: keep 3 sets"));
        assert_eq!(
            out[0].commands,
            vec![Command::KeepSet {
                at: loom,
                recipe: CLOTHES,
                keep: 3
            }]
        );
        w.workshops.get_mut(&loom).unwrap().keeps[0].keep = 3;
        assert!(clothing(&w).is_empty(), "already at the target");
    }

    #[test]
    fn a_busy_bench_is_not_turned_to_clothes_even_with_cloth_in_store() {
        let (mut w, loom) = loom_world();
        pile(&mut w, 1, material::CLOTH, 2);
        w.workshops.get_mut(&loom).unwrap().orders = 1;
        let out = clothing(&w);
        assert_eq!(out.len(), 1);
        assert!(out[0].commands.is_empty(), "advice only: {out:?}");
        pile(&mut w, 1, material::CLOTH, 1);
        w.workshops.get_mut(&loom).unwrap().orders = 0;
        let out = clothing(&w);
        assert!(out[0].commands.is_empty(), "too little cloth: {out:?}");
    }

    /// With enough clothes in stock, only a bench this part turned to
    /// clothes goes back, and only while it still keeps them.
    #[test]
    fn a_bench_the_part_turned_to_clothes_goes_back_once_there_are_enough() {
        let (mut w, ours) = loom_world();
        pile(&mut w, 1, material::CLOTH, 2);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Clothing,
            level: 3,
        });
        w.apply_pending();
        let day = |w: &mut World, n: u64| {
            for t in 0..crate::DAY_TICKS {
                w.tick = n * crate::DAY_TICKS + t;
                w.run_auto_fort();
            }
        };
        day(&mut w, 0);
        assert_eq!(w.workshops[&ours].keep_of(CLOTHES), 3);
        assert_eq!(w.auto_log().count(), 1);

        let hand = bench(&mut w, 6, WorkshopKind::Loom);
        keep_line(&mut w, hand, CLOTHES, 1);
        for i in 0..3 {
            w.make_item(
                Pos::new(2 + i, 8, Z),
                ItemKind::Clothes,
                material::CLOTH,
                0,
                None,
            );
        }
        day(&mut w, 1);
        assert_eq!(w.workshops[&ours].keep_of(CLOTHES), 0, "enough, back");
        assert_eq!(w.workshops[&hand].keep_of(CLOTHES), 1, "not ours");
        assert_eq!(w.auto_log().count(), 2);

        day(&mut w, 2);
        assert_eq!(w.auto_log().count(), 2, "nothing left to put back");
    }

    #[test]
    fn winter_clothes_are_kept_where_it_gets_cold_once_nobody_lacks_normal_ones() {
        const WINTER: u8 = 5;
        let (mut w, loom) = loom_world();
        w.world_map.climate = Some(crate::Climate {
            temperature: 6,
            rain: 50,
        });
        pile(&mut w, 1, material::CLOTH, 8);
        let first = clothing(&w);
        assert_eq!(first.len(), 1, "normal ones first: {first:?}");
        assert!(first[0].label.starts_with("Clothes:"), "{first:?}");

        let c = w.citizens.iter().next().unwrap().0;
        w.citizens.get_mut(c).unwrap().clothes = 60;
        keep_line(&mut w, loom, CLOTHES, 2);
        let out = clothing(&w);
        assert!(
            out[0].label.starts_with("Winter clothes: keep 3 sets"),
            "{out:?}"
        );
        let keep = |keep| Command::KeepSet {
            at: loom,
            recipe: WINTER,
            keep,
        };
        assert_eq!(out[0].commands, [keep(3)]);
        assert_eq!(out[0].undo, [keep(0)]);

        w.world_map.climate = Some(crate::Climate {
            temperature: 13,
            rain: 50,
        });
        assert!(clothing(&w).is_empty(), "never where it is mild");
    }

    #[test]
    fn a_colony_with_cloth_and_no_bench_for_it_gets_a_loom() {
        let mut w = hall();
        let c = citizen(&mut w, 3, 3);
        w.citizens.get_mut(c).unwrap().clothes = 0;
        let none = clothing(&w);
        assert!(none[0].commands.is_empty(), "no cloth: {none:?}");
        pile(&mut w, 1, material::CLOTH, 2);
        let out = clothing(&w);
        assert_eq!(out[0].label, "Loom workshop: the colony has none");
        assert!(
            matches!(out[0].commands[..], [Command::PlanFurniture { .. }]),
            "{out:?}"
        );
        w.citizens.get_mut(c).unwrap().clothes = 60;
        assert!(clothing(&w).is_empty(), "nobody lacks a set");
    }

    /// Six people of an older save, each with one set, at the end of spring.
    #[test]
    fn a_fort_with_cloth_has_both_sets_for_everyone_before_the_frost() {
        let mut w = hall();
        for x in 3..9 {
            citizen(&mut w, x, 3);
        }
        w.submit(Command::PlaceFurniture {
            area: crate::Area::single(Pos::new(10, 5, 5)),
            furniture: crate::Furniture::Workshop(WorkshopKind::Loom),
        });
        w.world_map.climate = Some(crate::Climate {
            temperature: 8,
            rain: 50,
        });
        w.tick = 30 * crate::DAY_TICKS;
        pile(&mut w, 1, material::CLOTH, 400);
        pile(&mut w, 2, material::MEAL, 4000);
        pile(&mut w, 3, material::DRINK, 4000);
        w.submit(Command::SetAutoPreset {
            preset: crate::Preset::FullAuto,
        });
        w.step();
        w.forget_hand_areas();
        assert_eq!(w.due_winter_clothes_count(), 6);
        while !w.winter_wear() {
            w.step();
        }
        for (id, c) in w.citizens.iter() {
            assert!(w.normal_left(id) > 0 && w.winter_left(id) > 0, "{c:?}");
        }
        assert_eq!(w.citizens.len(), 6);
        assert!(w.spare_winter_clothes() <= CLOTHES_SPARE, "no heap of them");
    }
}
