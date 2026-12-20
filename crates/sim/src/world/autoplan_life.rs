//! What the Food, Clothing and Bedroom quality parts of the auto fort
//! would do. Like the other plans they read the world and change nothing.
//! Whatever the player placed, assigned or ordered by hand is left alone,
//! and each part works with the others at any level.

use std::collections::BTreeSet;

use super::autofort::{AutoPart, PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use super::craft::{Product, Recipe, Workshop};
use super::needs::Need;
use super::needs_report::StockRow;
use super::{CitizenId, World, Zone, ZoneId, ZoneKind};
use crate::{Area, Command, CropKind, Furniture, ItemKind, Pos};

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

/// Sets of clothes kept over those due, and the most kept in all.
const CLOTHES_SPARE: usize = 2;
const CLOTHES_CAP: usize = 30;

/// Value a bedroom is taken to, and the noble's.
const ROOM_TARGET: u32 = super::mood::FINE_ROOM;
const NOBLE_TARGET: u32 = 2 * ROOM_TARGET;
/// Engravings added to a room in one step.
const ENGRAVE_STEP: usize = 4;

/// Replaces `keep` of the bench at `at`, with its old keep as the inverse.
fn keep_change(at: Pos, keep: u16, old: u16, label: String) -> Proposal {
    Proposal {
        label,
        at: Some(at),
        commands: vec![Command::SetKeep { at, keep }],
        undo: vec![Command::SetKeep { at, keep: old }],
    }
}

fn is_drink(r: &Recipe) -> bool {
    match r.product {
        Product::Brew { .. } => true,
        Product::Bulk { material, .. } => Need::Thirst.relief().contains(&material),
        Product::Item(_) => false,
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
    out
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
        .filter(|c| world.stock(c.seed()) >= SEEDS_MIN || plots_of(world, *c) > 0)
        .min_by_key(|&c| (plots_of(world, c), c))
}

impl World {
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
    let plots = world.farms().len();
    let short = food.days_left.is_none_or(|d| d < FOOD_DAYS);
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
        None => out.push(advice(format!("{label}, no room for {crop:?}"), None)),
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
    let shops: Vec<(&Pos, &Workshop)> = world
        .workshops
        .iter()
        .filter(|(_, w)| makes(&w.recipe()))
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
    let have: u32 = shops.iter().map(|(_, w)| u32::from(w.keep)).sum();
    if have >= u32::from(want) * 3 / 4 {
        return;
    }
    let pick = shops
        .iter()
        .find(|(_, w)| w.keep == 0)
        .or_else(|| shops.first());
    if let Some(&(&at, w)) = pick {
        let label = format!("{left} days of {what} left: keep {want}");
        out.push(keep_change(at, want, w.keep, label));
    }
}

/// The recipe a bench would make clothes with, if it can.
fn clothes_recipe(shop: &Workshop) -> Option<u8> {
    shop.kind
        .recipes()
        .iter()
        .position(|r| r.product == Product::Item(ItemKind::Clothes))
        .map(|i| i as u8)
}

/// Sets of clothes kept ahead of the citizens who are due one.
pub(super) fn plan_clothing(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let mut out = Vec::new();
    let (due, tattered, spare) = (
        world.due_clothes_count(),
        world.tattered_count(),
        world.spare_clothes(),
    );
    let target = (due + CLOTHES_SPARE).min(CLOTHES_CAP);
    let benches: Vec<(Pos, &Workshop)> = world
        .workshops
        .iter()
        .filter(|(_, w)| clothes_recipe(w).is_some())
        .map(|(&at, w)| (at, w))
        .collect();
    if benches.is_empty() {
        if tattered > 0 {
            let label = format!("{tattered} citizens in tattered clothes, no loom or tannery");
            out.push(advice(label, None));
        }
        return out;
    }
    if spare >= target {
        plan_clothes_stop(world, &benches, &mut out);
        return out;
    }
    let on = |w: &Workshop| clothes_recipe(w) == Some(w.recipe);
    if let Some(&(at, w)) = benches.iter().find(|(_, w)| on(w)) {
        if usize::from(w.keep) < target {
            let label = format!("{tattered} in tattered clothes: keep {target} sets");
            out.push(keep_change(at, target as u16, w.keep, label));
        }
        return out;
    }
    let ready = benches.iter().find(|(at, w)| {
        let recipe = w.kind.recipes()[usize::from(clothes_recipe(w).expect("filtered"))];
        w.keep == 0
            && w.orders == 0
            && !world.is_manual(*at)
            && world.stock(recipe.input) >= u32::from(recipe.cost)
    });
    match ready {
        Some(&(at, w)) => out.push(clothes_switch(at, w, target)),
        None => {
            let label =
                format!("{tattered} citizens in tattered clothes, no cloth or leather to spare");
            out.push(advice(label, None));
        }
    }
    out
}

/// Turns a bench to clothes with a standing order, and back again.
fn clothes_switch(at: Pos, shop: &Workshop, target: usize) -> Proposal {
    let recipe = clothes_recipe(shop).expect("filtered");
    Proposal {
        label: format!("Clothes: keep {target} sets, {:?} makes them", shop.kind),
        at: Some(at),
        commands: vec![
            Command::SetRecipe { at, recipe },
            Command::SetKeep {
                at,
                keep: target as u16,
            },
        ],
        undo: vec![
            Command::SetKeep { at, keep: 0 },
            Command::SetRecipe {
                at,
                recipe: shop.recipe,
            },
        ],
    }
}

/// With enough clothes in stock, a bench this part turned to clothes goes
/// back to its first recipe.
fn plan_clothes_stop(world: &World, benches: &[(Pos, &Workshop)], out: &mut Vec<Proposal>) {
    for &(at, w) in benches {
        let ours = world
            .auto_log()
            .any(|d| d.part == AutoPart::Clothing && d.at == Some(at));
        if clothes_recipe(w) == Some(w.recipe) && w.keep > 0 && ours {
            out.push(Proposal {
                label: format!("Clothes enough: {:?} back to cloth work", w.kind),
                at: Some(at),
                commands: vec![
                    Command::SetKeep { at, keep: 0 },
                    Command::SetRecipe { at, recipe: 0 },
                ],
                undo: vec![
                    Command::SetRecipe {
                        at,
                        recipe: w.recipe,
                    },
                    Command::SetKeep { at, keep: w.keep },
                ],
            });
            return;
        }
    }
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

    /// The next step to raise a room's value, or `None` when nothing is
    /// left to do or smoothing is still being done there.
    fn room_step(&self, z: &Zone, owner: &str) -> Option<Proposal> {
        let area = self.room_box(z);
        if area.positions().any(|p| self.smooth_marks().contains(&p)) {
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
