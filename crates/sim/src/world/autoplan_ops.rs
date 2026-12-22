//! What the Zones, Jobs and Production parts of the auto fort would do.
//! Like the other plans they read the world and change nothing. Zones and
//! Jobs pick their own sites and citizens near the colony core; the part's
//! area, if set, only limits them. Whatever the player painted, assigned
//! or ordered by hand is never touched.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::autofort::{AutoPart, PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use super::craft::{Product, Recipe, Workshop};
use super::needs::Need;
use super::needs_report::{NeedsReport, StockRow, StoreTier};
use super::{Citizen, CitizenId, World, ZoneKind};
use crate::skills::LABORS;
use crate::{
    Area, Command, DAY_TICKS, ItemKind, Labors, LifeStage, Pos, Priority, Shape, material,
};

/// Side of the stockpile and farm boxes.
const BOX: i32 = 3;
/// A stockpile this full (percent) gets a box beside it.
const STORE_FULL: u8 = 75;
/// Free grave tiles under which a tomb is added.
const GRAVES_MIN: usize = 2;
/// Size of a tomb box.
const TOMB_SIZE: (i32, i32) = (3, 2);
/// Days a kind of zone waits before the part adds another.
const ZONE_WAIT_DAYS: u64 = 2;
/// Food stock (days) under which a farm box is added, if plots are short.
const FARM_DAYS: u32 = 10;

/// Adults under which Jobs leaves everyone as they are.
const JOBS_MIN_ADULTS: usize = 4;
/// Share of the adults kept on hauling first (REVIEW 293 guess).
const HAULER_PERCENT: usize = 20;
/// A citizen who takes a labor first at or under this level counts as its
/// specialist.
const SPECIALIST_LEVEL: u8 = 2;
/// Open dig jobs, build sites, farm plots and queued orders one
/// specialist is asked to cover.
const MINER_JOBS: usize = 6;
const BUILDER_SITES: usize = 8;
const FARMER_PLOTS: usize = 6;
const CRAFTER_ORDERS: usize = 4;

/// Days of food or drink under which Production sets a standing order.
const STOCK_DAYS: u32 = 5;
/// Days of use a standing order for food or drink keeps, and its bounds
/// (the per-good cap).
const KEEP_DAYS: u32 = 6;
const KEEP_MIN: u32 = 10;
const KEEP_MAX: u32 = 120;
/// Ammo: below LOW the workshop keeps AMMO_KEEP (also the per-good cap).
const AMMO_LOW: usize = 20;
const AMMO_KEEP: u16 = 40;
/// Cap of a standing order made for an input another bench lacks.
const INPUT_KEEP_MAX: u32 = 60;
/// Advice lines about inputs per pass.
const INPUT_ADVICE_MAX: usize = 2;
/// Wood in stock under which Production marks trees to fell.
const WOOD_LOW: u32 = 40;
/// Marked trees nobody has felled yet that Production keeps.
const TREES_MARKED: usize = 6;
/// Most items one order for build sites asks of a bench.
const SITE_ORDERS_MAX: u16 = 6;
/// Steps kept while a site can only be reached from one.
const STEPS_FOR_SITES: usize = 2;

impl World {
    /// Whether this part has a pending or recent action starting with
    /// `prefix`.
    pub(super) fn did_lately(&self, part: AutoPart, prefix: &str, days: u64) -> bool {
        let since = self.tick.saturating_sub(days * DAY_TICKS);
        self.auto_pending()
            .iter()
            .any(|p| p.part == part && p.label.starts_with(prefix))
            || self
                .auto_log()
                .any(|d| d.part == part && d.tick >= since && d.label.starts_with(prefix))
    }

    /// A bare floor tile nobody has claimed: no zone, furniture, site,
    /// tree or hand edit on it.
    pub(super) fn floor_is_free(&self, p: Pos, farm: bool) -> bool {
        let Some(t) = self.map.get(p) else {
            return false;
        };
        t.shape() == Shape::Floor
            && t.walkable()
            && t.revealed()
            && !t.designated()
            && !self.in_any_zone(p)
            && !self.is_manual(p)
            && !self.furniture.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
            && !self.trees.contains_key(&p)
            && !self.workshops.contains_key(&p)
            && (!farm || self.crop_for(p).is_some())
    }

    /// The free box of `size` nearest the core, on the levels citizens
    /// stand on; boxes touching `beside` come first. The part's area, if
    /// set, must hold the whole box.
    fn find_box(
        &self,
        cfg: &PartCfg,
        core: Pos,
        size: (i32, i32),
        beside: Option<&BTreeSet<Pos>>,
        farm: bool,
        taken: &[Area],
    ) -> Option<Area> {
        let mut best: Option<((bool, i64, Pos), Area)> = None;
        for z in self.site_levels(core) {
            for (x, y) in window(self, core) {
                let at = Pos::new(x, y, z);
                let area = Area::new(at, at.offset(size.0 - 1, size.1 - 1, 0));
                let inside = cfg
                    .area
                    .is_none_or(|a| a.contains(area.min()) && a.contains(area.max()));
                let free = inside
                    && area.positions().all(|p| {
                        self.floor_is_free(p, farm) && !taken.iter().any(|t| t.contains(p))
                    });
                if !free {
                    continue;
                }
                let touches = beside.is_some_and(|set| {
                    area.positions().any(|p| {
                        [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .iter()
                            .any(|&(dx, dy)| set.contains(&p.offset(dx, dy, 0)))
                    })
                });
                let key = (!touches, distance(at, core), at);
                if best.as_ref().is_none_or(|(k, _)| key < *k) {
                    best = Some((key, area));
                }
            }
        }
        best.map(|(_, area)| area)
    }

    fn free_graves(&self) -> usize {
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Tomb)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|p| self.map.walkable(*p) && !self.tombs.contains_key(p))
            .count()
    }
}

/// A box proposal: the commands that make it and take it back.
fn box_proposal(label: String, area: Area, make: Command, undo: Command) -> Proposal {
    Proposal {
        label,
        at: Some(area.min()),
        commands: vec![make],
        undo: vec![undo],
    }
}

/// A tomb, stockpile and farm where the needs report asks for one.
pub(super) fn plan_zones(world: &World, cfg: &PartCfg) -> Vec<Proposal> {
    let Some(core) = world.colony_core() else {
        return Vec::new();
    };
    let report = world.needs_report();
    let mut out = Vec::new();
    let mut taken: Vec<Area> = Vec::new();

    let graves = world.free_graves();
    if graves < GRAVES_MIN && !world.did_lately(AutoPart::Zones, "Tomb", ZONE_WAIT_DAYS) {
        let label = format!("Tomb: {graves} graves free");
        match world.find_box(cfg, core, TOMB_SIZE, None, false, &taken) {
            Some(area) => {
                let zone = Some(ZoneKind::Tomb);
                let make = Command::SetZone { area, zone };
                let undo = Command::SetZone { area, zone: None };
                out.push(box_proposal(label, area, make, undo));
                taken.push(area);
            }
            None => out.push(advice(format!("{label}, no room"), None)),
        }
    }

    let plain = report
        .stores
        .iter()
        .find(|s| s.tier == StoreTier::Stockpile);
    let any_store = report.stores.iter().any(|s| s.tiles > 0);
    let label = match plain {
        Some(s) if s.tiles > 0 && s.fill_percent >= STORE_FULL => {
            Some(format!("Stockpile {}% full", s.fill_percent))
        }
        _ if !any_store => Some("Stockpile: none".to_string()),
        _ => None,
    };
    if let Some(label) =
        label.filter(|_| !world.did_lately(AutoPart::Zones, "Stockpile", ZONE_WAIT_DAYS))
    {
        match world.find_box(cfg, core, (BOX, BOX), Some(&world.stockpile), false, &taken) {
            Some(area) => {
                let make = Command::SetStockpile { area, on: true };
                let undo = Command::SetStockpile { area, on: false };
                out.push(box_proposal(label, area, make, undo));
                taken.push(area);
            }
            None => out.push(advice(format!("{label}, no room"), None)),
        }
    }

    if world.auto_level(AutoPart::Food) == 0 {
        plan_farm_box(world, cfg, core, &report, &taken, &mut out);
    }
    out
}

fn plan_farm_box(
    world: &World,
    cfg: &PartCfg,
    core: Pos,
    report: &NeedsReport,
    taken: &[Area],
    out: &mut Vec<Proposal>,
) {
    let plots = world.farms.len();
    let people = report.beds.people;
    let short = report.food.days_left.is_none_or(|d| d < FARM_DAYS) || world.benches_want_crops();
    if plots >= people || !short || world.did_lately(AutoPart::Zones, "Farm", ZONE_WAIT_DAYS) {
        return;
    }
    let label = format!("Farm: {plots} plots for {people} people");
    let beside: BTreeSet<Pos> = world.farms.keys().copied().collect();
    match world.find_box(cfg, core, (BOX, BOX), Some(&beside), true, taken) {
        Some(area) => {
            let make = Command::SetFarm { area, on: true };
            let undo = Command::SetFarm { area, on: false };
            out.push(box_proposal(label, area, make, undo));
        }
        None => out.push(advice(format!("{label}, no farmable room"), None)),
    }
}

/// One labor Jobs can hand out, and how many specialists the colony's
/// work calls for.
struct Want {
    labor: Labors,
    name: &'static str,
    count: usize,
}

fn is_specialist(c: &Citizen, labor: Labors) -> bool {
    c.labors.contains(labor) && c.priority(labor).level() <= SPECIALIST_LEVEL
}

/// Citizens Jobs may change: adults with no role, no labor edit by hand
/// and no labor already first. Idle ones and new arrivals come first.
fn free_citizens(world: &World, adults: &[CitizenId]) -> Vec<CitizenId> {
    let mut pool: Vec<CitizenId> = adults
        .iter()
        .copied()
        .filter(|&id| {
            let c = world.citizens.get(id).expect("live");
            c.roles.is_empty()
                && !world.is_manual_citizen(id)
                && LABORS.iter().all(|&l| !is_specialist(c, l))
        })
        .collect();
    pool.sort_by_key(|&id| {
        let c = world.citizens.get(id).expect("live");
        (!c.idle(), Reverse(c.joined), id)
    });
    pool
}

/// Hauling first for a share of the adults, and the labors with the most
/// waiting work get their own specialists.
pub(super) fn plan_jobs(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let adults: Vec<CitizenId> = world
        .citizens
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| world.stage_of(id) == LifeStage::Adult)
        .collect();
    let n = adults.len();
    if n < JOBS_MIN_ADULTS {
        return Vec::new();
    }
    let queued_for = |labor: Labors| -> usize {
        world
            .workshops
            .values()
            .filter(|w| w.kind.labor() == labor)
            .map(|w| usize::from(w.orders))
            .sum()
    };
    let hurt = world
        .citizens
        .iter()
        .filter(|(_, c)| c.body.needs_doctor())
        .count();
    let wants = [
        Want {
            labor: Labors::HAULING,
            name: "hauling",
            count: (n * HAULER_PERCENT).div_ceil(100),
        },
        Want {
            labor: Labors::MINING,
            name: "mining",
            count: world.open_jobs().div_ceil(MINER_JOBS).min(n / 4),
        },
        Want {
            labor: Labors::BUILDING,
            name: "building",
            count: world.sites.len().div_ceil(BUILDER_SITES).min(n / 4),
        },
        Want {
            labor: Labors::FARMING,
            name: "farming",
            count: world.farms.len().div_ceil(FARMER_PLOTS).min(n / 3),
        },
        Want {
            labor: Labors::CRAFTING,
            name: "crafting",
            count: queued_for(Labors::CRAFTING)
                .div_ceil(CRAFTER_ORDERS)
                .min(n / 4),
        },
        Want {
            labor: Labors::SMITHING,
            name: "smithing",
            count: queued_for(Labors::SMITHING)
                .div_ceil(CRAFTER_ORDERS)
                .min(n / 4),
        },
        Want {
            labor: Labors::MEDICINE,
            name: "medicine",
            count: hurt.min(n / 4),
        },
    ];
    let mut pool = free_citizens(world, &adults).into_iter();
    let mut out = Vec::new();
    for want in &wants {
        let have = adults
            .iter()
            .filter(|&&id| is_specialist(world.citizens.get(id).expect("live"), want.labor))
            .count();
        for short in 0..want.count.saturating_sub(have) {
            let Some(id) = pool.next() else {
                let left = want.count - have - short;
                let label = format!("{left} more on {} wanted, nobody free", want.name);
                out.push(advice(label, None));
                break;
            };
            let c = world.citizens.get(id).expect("live");
            out.push(Proposal {
                label: format!("{} takes {} first", world.name_of(id), want.name),
                at: Some(c.pos),
                commands: vec![Command::SetLaborPriority {
                    citizen: id,
                    labor: want.labor,
                    priority: Priority::HIGHEST,
                }],
                undo: vec![Command::SetLaborPriority {
                    citizen: id,
                    labor: want.labor,
                    priority: c.priority(want.labor),
                }],
            });
        }
    }
    out
}

fn keep_proposal(at: Pos, keep: u16, label: String) -> Proposal {
    Proposal {
        label,
        at: Some(at),
        commands: vec![Command::SetKeep { at, keep }],
        undo: vec![Command::SetKeep { at, keep: 0 }],
    }
}

/// A standing order at a workshop that makes `row`'s good, when it runs
/// short; advice when none can.
fn plan_stock(
    world: &World,
    row: &StockRow,
    what: &str,
    maker: &str,
    makes: impl Fn(&Recipe) -> bool,
    out: &mut Vec<Proposal>,
) {
    let Some(days) = row.days_left.filter(|&d| d < STOCK_DAYS) else {
        return;
    };
    let shops: Vec<(&Pos, &Workshop)> = world
        .workshops
        .iter()
        .filter(|(_, w)| makes(&w.recipe()))
        .collect();
    if shops.is_empty() {
        out.push(advice(
            format!("{days} days of {what} left, no {maker}"),
            None,
        ));
        return;
    }
    let keep = (row.used_last_day * KEEP_DAYS).clamp(KEEP_MIN, KEEP_MAX) as u16;
    if let Some((at, _)) = shops.iter().find(|(_, w)| w.keep == 0) {
        let label = format!("{days} days of {what} left: keep {keep}");
        out.push(keep_proposal(**at, keep, label));
    }
}

/// A bench with orders and no input, where another bench makes that input.
pub(super) fn plan_inputs(world: &World, out: &mut Vec<Proposal>) {
    let mut advised = 0;
    let mut asked: BTreeSet<Pos> = BTreeSet::new();
    for shop in world.workshops.values().filter(|w| w.orders > 0) {
        let recipe = shop.recipe();
        if world.stock(recipe.input) >= u32::from(recipe.cost) {
            continue;
        }
        let maker = world.workshops.iter().find(|(at, w)| {
            let makes = matches!(
                w.recipe().product,
                Product::Bulk { material, .. } if material == recipe.input
            );
            makes && w.keep == 0 && w.orders == 0 && !asked.contains(*at)
        });
        match maker {
            Some((&at, _)) => {
                asked.insert(at);
                let keep = (u32::from(recipe.cost) * u32::from(shop.orders)).min(INPUT_KEEP_MAX);
                let label = format!("{:?} waits on input: keep {keep}", shop.kind);
                out.push(keep_proposal(at, keep as u16, label));
            }
            None if advised < INPUT_ADVICE_MAX => {
                advised += 1;
                let label = format!("{:?} has {} orders and no input", shop.kind, shop.orders);
                out.push(advice(label, None));
            }
            None => {}
        }
    }
}

/// Arrows, and ballista bolts if there is an engine, once a squad or an
/// engine can use them.
fn plan_ammo(world: &World, out: &mut Vec<Proposal>) {
    if world.squads.is_empty() && world.engines.is_empty() {
        return;
    }
    let mut kinds = vec![(ItemKind::Arrow, "arrows")];
    if !world.engines.is_empty() {
        kinds.push((ItemKind::BallistaBolt, "bolts"));
    }
    for (kind, name) in kinds {
        let have = world
            .items
            .iter()
            .filter(|(_, i)| i.kind == kind && i.carrier.is_none())
            .count();
        if have >= AMMO_LOW {
            continue;
        }
        let makes = |w: &Workshop| w.recipe().product == Product::Item(kind);
        let shop = world
            .workshops
            .iter()
            .find(|(_, w)| makes(w) && w.keep == 0);
        if let Some((&at, _)) = shop {
            let label = format!("{have} {name} left: keep {AMMO_KEEP}");
            out.push(keep_proposal(at, AMMO_KEEP, label));
        } else if !world.workshops.values().any(makes) {
            out.push(advice(
                format!("{have} {name} left, no bench makes them"),
                None,
            ));
        }
    }
}

/// Picks and axes the colony lacks: one pick per miner, one axe per
/// woodcutter.
pub(super) fn tools_short(world: &World) -> Vec<(ItemKind, &'static str, usize)> {
    let mut out = Vec::new();
    for (kind, labor, name) in [
        (ItemKind::Pick, Labors::MINING, "picks"),
        (ItemKind::Axe, Labors::WOODCUTTING, "axes"),
    ] {
        let workers = world
            .citizens
            .iter()
            .filter(|(_, c)| c.labors.contains(labor))
            .count();
        let have = world.items.iter().filter(|(_, i)| i.kind == kind).count();
        if let Some(short) = workers.checked_sub(have).filter(|&n| n > 0) {
            out.push((kind, name, short));
        }
    }
    out
}

/// One pick per miner and one axe per woodcutter, from a bench that makes
/// them. A forge works one recipe at a time, so an idle one is switched to
/// the tool that is short.
fn plan_tools(world: &World, out: &mut Vec<Proposal>) {
    let short = tools_short(world);
    let mut busy: BTreeSet<Pos> = BTreeSet::new();
    for &(kind, name, n) in &short {
        let product = Product::Item(kind);
        let label = format!("{n} {name} short: keep {n}");
        let making = world
            .workshops
            .iter()
            .find(|(_, w)| w.recipe().product == product && w.keep == 0);
        if let Some((&at, _)) = making {
            busy.insert(at);
            out.push(keep_proposal(at, n as u16, label));
            continue;
        }
        let other_short = |w: &Workshop| {
            short
                .iter()
                .any(|&(k, ..)| w.recipe().product == Product::Item(k))
        };
        let idle = world.workshops.iter().find(|(at, w)| {
            w.orders == 0
                && !busy.contains(*at)
                && !world.is_manual(**at)
                && !other_short(w)
                && w.kind.recipes().iter().any(|r| r.product == product)
        });
        if let Some((&at, shop)) = idle {
            busy.insert(at);
            let recipe = shop
                .kind
                .recipes()
                .iter()
                .position(|r| r.product == product)
                .expect("checked") as u8;
            out.push(Proposal {
                label,
                at: Some(at),
                commands: vec![
                    Command::SetRecipe { at, recipe },
                    Command::SetKeep { at, keep: n as u16 },
                ],
                undo: vec![Command::SetKeep { at, keep: 0 }],
            });
        } else if !world
            .workshops
            .values()
            .any(|w| w.kind.recipes().iter().any(|r| r.product == product))
        {
            out.push(advice(format!("{n} {name} short, no forge"), None));
        }
    }
}

/// What build sites wait for that nobody has made: the furniture they
/// take, and a step when a site can only be worked from one. Most short
/// first; steps come first, as one serves every high site in turn.
fn site_wants(world: &World, area: Option<Area>) -> Vec<(ItemKind, usize)> {
    let mut short: Vec<(ItemKind, usize)> = Vec::new();
    let free = |kind: ItemKind| {
        world
            .items
            .iter()
            .filter(|(_, i)| i.kind == kind && i.carrier.is_none())
            .count()
    };
    if area.is_none() && world.sites_needing_steps() > 0 {
        let steps = free(ItemKind::Stool) + free(ItemKind::Ladder);
        if let Some(n) = STEPS_FOR_SITES.checked_sub(steps).filter(|&n| n > 0) {
            short.push((ItemKind::Stool, n));
        }
    }
    let mut waiting: Vec<(ItemKind, usize)> = Vec::new();
    let inside = |at: &Pos| area.is_none_or(|a| a.contains(*at));
    let sites = world
        .sites
        .iter()
        .filter(|(at, _)| inside(at))
        .filter_map(|(_, s)| s.wanted_item());
    // Furniture waiting on a dig is a plan, not yet a site, but its item
    // can be made ahead.
    let planned = world
        .planned_sites
        .iter()
        .filter(|(at, _)| inside(at))
        .filter_map(|(_, choices)| choices.first()?.item());
    for kind in sites.chain(planned) {
        match waiting.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => waiting.push((kind, 1)),
        }
    }
    waiting.sort_by_key(|&(kind, n)| (Reverse(n), kind));
    for (kind, n) in waiting {
        let queued: usize = world
            .workshops
            .values()
            .filter(|w| w.recipe().product == Product::Item(kind))
            .map(|w| usize::from(w.orders))
            .sum();
        if let Some(n) = n.checked_sub(free(kind) + queued).filter(|&n| n > 0) {
            short.push((kind, n));
        }
    }
    short
}

/// Orders at an idle bench for what build sites wait on, switching its
/// recipe when it makes something else, from stuff the colony has.
fn plan_site_items(world: &World, out: &mut Vec<Proposal>) {
    out.extend(site_item_orders(world, None, false));
}

/// The orders [`plan_site_items`] gives for the build sites and planned
/// pieces inside `area`, or for all of them with none. Benches the player
/// handles by hand, or that are busy, are left alone; items already free
/// or on order count, so asking twice queues nothing new.
pub(super) fn site_item_orders(
    world: &World,
    area: Option<Area>,
    ignore_manual: bool,
) -> Vec<Proposal> {
    let mut out = Vec::new();
    let mut busy: BTreeSet<Pos> = BTreeSet::new();
    for (kind, n) in site_wants(world, area) {
        let bench = world.workshops.iter().find_map(|(&at, w)| {
            let idle = w.orders == 0 && w.keep == 0 && !busy.contains(&at);
            if !idle || (world.is_manual(at) && !ignore_manual) {
                return None;
            }
            let recipe = w.kind.recipes().iter().position(|r| {
                r.product == Product::Item(kind) && world.stock(r.input) >= u32::from(r.cost)
            })?;
            Some((at, w, recipe as u8))
        });
        let Some((at, shop, recipe)) = bench else {
            continue;
        };
        busy.insert(at);
        let orders = (n as u16).min(SITE_ORDERS_MAX);
        let mut commands = Vec::new();
        if shop.recipe != recipe {
            commands.push(Command::SetRecipe { at, recipe });
        }
        commands.push(Command::SetOrders { at, orders });
        out.push(Proposal {
            label: format!("{:?} for build sites: make {orders}", kind),
            at: Some(at),
            commands,
            undo: vec![Command::SetOrders { at, orders: 0 }],
        });
    }
    out
}

impl World {
    /// Furniture inside `area` still waiting for an item nobody has made.
    pub fn furniture_waiting(&self, area: Area) -> usize {
        site_wants(self, Some(area)).iter().map(|&(_, n)| n).sum()
    }

    /// Orders at idle workshops for the furniture waiting inside `area`,
    /// as [`site_item_orders`] works them out. A placed stamp keeps to
    /// benches the player has not touched; the player's own ask (the
    /// button on a room's page) may use any idle bench.
    pub fn make_site_items(&mut self, area: Area, ignore_manual: bool) {
        let commands: Vec<Command> = site_item_orders(self, Some(area), ignore_manual)
            .into_iter()
            .flat_map(|p| p.commands)
            .collect();
        for command in commands {
            self.apply(command);
        }
    }
}

/// Marks the grown trees nearest the core that the citizens can reach
/// when wood runs low, keeping a few marked at a time.
fn plan_wood(world: &World, out: &mut Vec<Proposal>) {
    if world.stock(material::WOOD) >= WOOD_LOW {
        return;
    }
    let marked = world.trees.values().filter(|t| t.marked).count();
    let Some(want) = TREES_MARKED.checked_sub(marked).filter(|&n| n > 0) else {
        return;
    };
    let Some(core) = world.colony_core() else {
        return;
    };
    let ours: BTreeSet<u32> = world
        .citizens
        .iter()
        .filter_map(|(_, c)| world.reach.region(&world.map, c.pos))
        .collect();
    let mut trees: Vec<Pos> = world
        .trees
        .iter()
        .filter(|(p, t)| {
            t.grown()
                && !t.marked
                && !world.is_manual(**p)
                && world
                    .reach
                    .region(&world.map, **p)
                    .is_some_and(|r| ours.contains(&r))
        })
        .map(|(&p, _)| p)
        .collect();
    if trees.is_empty() {
        if marked == 0 {
            out.push(advice(
                "Wood is low and no tree is in reach".to_string(),
                None,
            ));
        }
        return;
    }
    trees.sort_by_key(|&p| (distance(p, core), p));
    trees.truncate(want);
    let mark = |on: bool| -> Vec<Command> {
        trees
            .iter()
            .map(|&p| Command::MarkTrees {
                area: Area::single(p),
                on,
            })
            .collect()
    };
    out.push(Proposal {
        label: format!("Wood is low: fell {} trees", trees.len()),
        at: Some(trees[0]),
        commands: mark(true),
        undo: mark(false),
    });
}

/// Standing orders for food, drink, inputs and ammo.
pub(super) fn plan_production(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let report = world.needs_report();
    let mut out = Vec::new();
    let drink = |r: &Recipe| match r.product {
        Product::Brew { .. } => true,
        Product::Bulk { material, .. } => Need::Thirst.relief().contains(&material),
        Product::Item(_) => false,
    };
    let food = |r: &Recipe| {
        matches!(
            r.product,
            Product::Bulk { material, .. }
                if Need::Hunger.relief().contains(&material) && material != r.input
        )
    };
    if world.auto_level(AutoPart::Food) == 0 {
        plan_stock(world, &report.drink, "drink", "brewery", drink, &mut out);
        plan_stock(world, &report.food, "food", "kitchen", food, &mut out);
    }
    plan_inputs(world, &mut out);
    plan_site_items(world, &mut out);
    plan_wood(world, &mut out);
    plan_ammo(world, &mut out);
    plan_tools(world, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::world::trees::Tree;
    use crate::{Area, Furniture, WorkshopKind};

    fn forge_world() -> (World, Pos) {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 3, 3);
        let at = Pos::new(10, 5, Z);
        let piece = Furniture::Workshop(WorkshopKind::Forge);
        w.furniture.insert(at, piece);
        w.add_workshop(at, piece);
        (w, at)
    }

    fn keeps(out: &[Proposal]) -> Vec<&str> {
        out.iter()
            .filter(|p| !p.commands.is_empty())
            .map(|p| p.label.as_str())
            .collect()
    }

    #[test]
    fn a_pick_shortage_keeps_picks_at_a_forge_on_the_pick_recipe() {
        let (w, at) = forge_world();
        let mut out = Vec::new();
        plan_tools(&w, &mut out);
        let picks = out.iter().find(|p| p.label.contains("picks short"));
        let picks = picks.expect("a pick order");
        assert_eq!(picks.at, Some(at));
        assert!(matches!(picks.commands[..], [Command::SetKeep { .. }]));
    }

    #[test]
    fn an_axe_shortage_switches_an_idle_forge_to_axes() {
        let (mut w, at) = forge_world();
        // Picks are in hand, so only axes are short.
        w.make_item(at, ItemKind::Pick, crate::material::METAL, 0, None);
        let mut out = Vec::new();
        plan_tools(&w, &mut out);
        let axes = out.iter().find(|p| p.label.contains("axes short"));
        let axes = axes.expect("an axe order");
        assert!(matches!(
            axes.commands[..],
            [
                Command::SetRecipe { recipe: 1, .. },
                Command::SetKeep { .. }
            ]
        ));
        assert_eq!(keeps(&out).len(), 1);
    }

    #[test]
    fn a_tool_shortage_without_any_forge_is_advice() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 3, 3);
        let mut out = Vec::new();
        plan_tools(&w, &mut out);
        assert!(keeps(&out).is_empty());
        assert!(out.iter().any(|p| p.label.ends_with("no forge")));
    }

    fn table_world() -> (World, Pos, Pos) {
        let mut w = testkit::hall();
        let bench = Pos::new(10, 5, Z);
        let piece = Furniture::Workshop(WorkshopKind::Carpenter);
        w.furniture.insert(bench, piece);
        w.add_workshop(bench, piece);
        w.submit(Command::AddGoods {
            at: Pos::new(12, 5, Z),
            material: crate::material::WOOD,
            amount: 20,
        });
        let table = Pos::new(4, 4, Z);
        w.submit(Command::PlanFurniture {
            area: Area::single(table),
            furniture: Furniture::Table,
        });
        w.apply_pending();
        (w, bench, table)
    }

    #[test]
    fn making_a_rooms_furniture_orders_it_once_at_an_idle_bench() {
        let (mut w, bench, table) = table_world();
        let room = Area::new(table, table.offset(2, 2, 0));
        w.make_site_items(room, false);
        let shop = &w.workshops[&bench];
        assert_eq!(shop.orders, 1);
        assert_eq!(shop.recipe().product, Product::Item(ItemKind::Table));
        w.make_site_items(room, false);
        assert_eq!(w.workshops[&bench].orders, 1, "asking twice orders once");
    }

    #[test]
    fn making_furniture_skips_other_rooms_and_hand_managed_benches() {
        let (mut w, bench, table) = table_world();
        w.make_site_items(Area::single(table.offset(5, 0, 0)), true);
        assert_eq!(w.workshops[&bench].orders, 0);
        w.submit(Command::SetOrders {
            at: bench,
            orders: 0,
        });
        w.apply_pending();
        w.make_site_items(Area::single(table), false);
        assert_eq!(w.workshops[&bench].orders, 0, "the bench was set by hand");
    }

    #[test]
    fn placing_a_stamp_orders_its_furniture_at_an_idle_bench() {
        let (mut w, bench, _) = table_world();
        let stamp =
            crate::Stamp::from_text(include_str!("../../../../assets/stamps/dining-hall.txt"))
                .unwrap();
        assert_eq!(w.workshops[&bench].orders, 0);
        w.submit(Command::PlaceStamp {
            stamp,
            at: Pos::new(14, 8, Z),
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        w.apply_pending();
        assert!(w.workshops[&bench].orders > 0);
    }

    fn tree(w: &mut World, x: i32, y: i32, growth: u16) -> Pos {
        let p = Pos::new(x, y, Z);
        w.trees.insert(
            p,
            Tree {
                growth,
                marked: false,
                feller: None,
            },
        );
        p
    }

    #[test]
    fn low_wood_marks_the_nearest_grown_trees_and_leaves_saplings() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 2, 1);
        let near = tree(&mut w, 4, 1, crate::GROWN_AT);
        let far = tree(&mut w, 20, 8, crate::GROWN_AT);
        let sapling = tree(&mut w, 3, 2, 0);
        let mut out = Vec::new();
        plan_wood(&w, &mut out);
        assert_eq!(out.len(), 1);
        let marks: Vec<Pos> = out[0]
            .commands
            .iter()
            .map(|c| match c {
                Command::MarkTrees { area, on: true } => area.min(),
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(marks, vec![near, far]);
        assert!(!marks.contains(&sapling));
        assert_eq!(out[0].undo.len(), 2);
    }

    #[test]
    fn plenty_of_wood_or_enough_marked_trees_marks_nothing() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 2, 1);
        for i in 0..8 {
            tree(&mut w, 4 + i, 1, crate::GROWN_AT);
        }
        w.add_goods(Pos::new(30, 10, Z), crate::material::WOOD, WOOD_LOW as u16);
        let mut out = Vec::new();
        plan_wood(&w, &mut out);
        assert!(out.is_empty(), "wood is not low");
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 2, 1);
        for i in 0..8 {
            let p = tree(&mut w, 4 + i, 1, crate::GROWN_AT);
            w.trees.get_mut(&p).unwrap().marked = i < TREES_MARKED as i32;
        }
        plan_wood(&w, &mut out);
        assert!(out.is_empty(), "enough are marked already");
    }

    #[test]
    fn low_wood_with_no_tree_in_reach_gives_advice() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 2, 1);
        let mut out = Vec::new();
        plan_wood(&w, &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].commands.is_empty());
        assert!(out[0].label.contains("no tree"));
    }
}
