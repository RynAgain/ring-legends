//! What the Zones, Jobs and Production parts of the auto fort would do.
//! Like the other plans they read the world and change nothing. Zones and
//! Jobs pick their own sites and citizens near the colony core; the part's
//! area, if set, only limits them. Whatever the player painted, assigned
//! or ordered by hand is never touched.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::autofort::{AutoPart, PartCfg, Proposal};
use super::autoplan::{advice, distance, window};
use super::autoplan_life::order_line;
use super::craft::{Product, Recipe, Workshop};
use super::needs::Need;
use super::needs_report::{NeedsReport, StockRow, StoreTier};
use super::{Citizen, CitizenId, Slot, World, ZoneKind};
use crate::skills::LABORS;
use crate::{
    Area, Command, DAY_TICKS, ItemKind, Labors, LifeStage, MaterialId, Pos, Priority, Shape,
    WorkshopKind, material,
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
/// Spears or swords the colony keeps in hand or lying about, and the name
/// of the squad that wears them.
const ARMED_WANTED: usize = 3;
const GUARD: &str = "Guard";
/// Cap of a standing order made for an input another bench lacks.
const INPUT_KEEP_MAX: u32 = 60;
/// Advice lines about inputs per pass.
const INPUT_ADVICE_MAX: usize = 2;
/// Wood in stock under which Production marks trees to fell.
pub(super) const WOOD_LOW: u32 = 40;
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
            .filter(|p| {
                self.map.walkable(*p) && !self.tombs.contains_key(p) && !self.pits().contains_key(p)
            })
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

fn keep_proposal(at: Pos, recipe: u8, keep: u16, label: String) -> Proposal {
    Proposal {
        label,
        at: Some(at),
        commands: vec![Command::KeepSet { at, recipe, keep }],
        undo: vec![Command::KeepSet {
            at,
            recipe,
            keep: 0,
        }],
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
    let shops: Vec<(&Pos, &Workshop, u8)> = world
        .workshops
        .iter()
        .filter_map(|(at, w)| Some((at, w, order_line(w, w.recipe_for(&makes)?))))
        .collect();
    if shops.is_empty() {
        out.push(advice(
            format!("{days} days of {what} left, no {maker}"),
            None,
        ));
        return;
    }
    let keep = (row.used_last_day * KEEP_DAYS).clamp(KEEP_MIN, KEEP_MAX) as u16;
    if let Some((at, _, r)) = shops.iter().find(|(_, w, r)| w.keep_of(*r) == 0) {
        let label = format!("{days} days of {what} left: keep {keep}");
        out.push(keep_proposal(**at, *r, keep, label));
    }
}

/// A bench with orders and no input, where another bench makes that input.
pub(super) fn plan_inputs(world: &World, out: &mut Vec<Proposal>) {
    let mut advised = 0;
    let mut asked: BTreeSet<Pos> = BTreeSet::new();
    let working = |&(&at, w): &(&Pos, &Workshop)| w.orders > 0 && !world.magma_out(at);
    for (_, shop) in world.workshops.iter().filter(working) {
        let recipe = shop.recipe();
        if world.stock(recipe.input) >= u32::from(recipe.cost) {
            continue;
        }
        let makes_input = |r: &Recipe| {
            matches!(
                r.product,
                Product::Bulk { material, .. } if material == recipe.input
            )
        };
        let maker = world
            .workshops
            .iter()
            .filter(|(at, w)| w.is_idle() && !asked.contains(*at) && !world.magma_out(**at))
            .find_map(|(at, w)| Some((at, w.recipe_for(makes_input)?)));
        match maker {
            Some((&at, mk_recipe)) => {
                asked.insert(at);
                let keep = (u32::from(recipe.cost) * u32::from(shop.orders)).min(INPUT_KEEP_MAX);
                let label = format!("{:?} waits on input: keep {keep}", shop.kind);
                out.push(keep_proposal(at, mk_recipe, keep as u16, label));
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

/// Arrows once a bow can use them. A ballista makes its own bolts from
/// stocked wood, so it asks for none.
fn plan_ammo(world: &World, out: &mut Vec<Proposal>) {
    let bows = world.items.iter().any(|(_, i)| i.kind == ItemKind::Bow)
        || world
            .citizens
            .iter()
            .any(|(_, c)| c.arms.worn.iter().any(|w| w.kind == ItemKind::Bow));
    if !bows {
        return;
    }
    let kinds = [(ItemKind::Arrow, "arrows")];
    for (kind, name) in kinds {
        let have = world
            .items
            .iter()
            .filter(|(_, i)| i.kind == kind && i.carrier.is_none())
            .count();
        if have >= AMMO_LOW {
            continue;
        }
        let makes = |r: &Recipe| r.product == Product::Item(kind);
        let shop = world.workshops.iter().find_map(|(&at, w)| {
            let r = w.recipe_for(makes)?;
            (w.keep_of(r) == 0).then_some((at, r))
        });
        if let Some((at, r)) = shop {
            let label = format!("{have} {name} left: keep {AMMO_KEEP}");
            out.push(keep_proposal(at, r, AMMO_KEEP, label));
        } else if !world
            .workshops
            .values()
            .any(|w| w.recipe_for(makes).is_some())
        {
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

/// A good the colony lacks, and the bench input that makes it when the
/// kind alone does not say (a wooden spear or a metal one).
struct Short {
    kind: ItemKind,
    name: &'static str,
    n: usize,
    /// What a keep line holds: the stock counts what the hands already
    /// hold, so a line of just the shortfall would read "enough".
    keep: usize,
    input: Option<MaterialId>,
    maker: &'static str,
}

impl Short {
    fn makes(&self, r: &Recipe) -> bool {
        r.product == Product::Item(self.kind) && self.input.is_none_or(|m| r.input == m)
    }
}

/// Metal spears once a forge and metal are at hand, wooden ones before.
fn spear_input(world: &World) -> MaterialId {
    let forge = world.workshops.iter().any(|(&at, w)| match w.kind {
        WorkshopKind::Forge => true,
        WorkshopKind::MagmaForge => !world.magma_out(at),
        _ => false,
    });
    if forge && world.stock(material::METAL) > 0 {
        material::METAL
    } else {
        material::WOOD
    }
}

/// Spears, swords or hammers the colony lacks of [`ARMED_WANTED`]: any count while
/// spears are wooden, only metal ones once they can be metal.
fn arms_short(world: &World) -> Option<Short> {
    let input = spear_input(world);
    let held = world
        .citizens
        .iter()
        .flat_map(|(_, c)| c.arms.worn.iter().map(|w| (w.kind, w.material)));
    let lying = world.items.iter().map(|(_, i)| (i.kind, i.material));
    let have = held
        .chain(lying)
        .filter(|&(k, m)| {
            matches!(k, ItemKind::Spear | ItemKind::Sword | ItemKind::Hammer)
                && (input == material::WOOD || material::class(m) == input)
        })
        .count();
    let n = ARMED_WANTED.checked_sub(have).filter(|&n| n > 0)?;
    let maker = if input == material::WOOD {
        "carpenter"
    } else {
        "forge"
    };
    Some(Short {
        kind: ItemKind::Spear,
        name: "spears",
        n,
        keep: n,
        input: Some(input),
        maker,
    })
}

/// One pick per miner, one axe per woodcutter and spears to arm a few,
/// from a bench that makes them. A bench works one recipe at a time, so an
/// idle one is switched to the good that is short.
fn plan_tools(world: &World, out: &mut Vec<Proposal>) {
    let mut short: Vec<Short> = tools_short(world)
        .into_iter()
        .map(|(kind, name, n)| Short {
            kind,
            name,
            n,
            keep: n + world.items.iter().filter(|(_, i)| i.kind == kind).count(),
            input: None,
            maker: "forge",
        })
        .collect();
    short.extend(arms_short(world));
    let mut busy: BTreeSet<Pos> = BTreeSet::new();
    for s in &short {
        let (n, keep) = (s.n, s.keep);
        let label = format!("{n} {} short: keep {keep}", s.name);
        let making = world.workshops.iter().find_map(|(&at, w)| {
            let r = w.recipe_for(|r| s.makes(r))?;
            (usize::from(w.keep_of(r)) < keep && !world.magma_out(at)).then_some((at, r))
        });
        if let Some((at, r)) = making {
            busy.insert(at);
            out.push(keep_proposal(at, r, keep as u16, label));
            continue;
        }
        let other_short =
            |w: &Workshop| short.iter().any(|o| w.recipe_for(|r| o.makes(r)).is_some());
        let idle = world.workshops.iter().find(|(at, w)| {
            w.is_idle()
                && !busy.contains(*at)
                && !world.is_manual(**at)
                && !world.magma_out(**at)
                && !other_short(w)
                && w.kind.recipes().iter().any(|r| s.makes(r))
        });
        if let Some((&at, shop)) = idle {
            busy.insert(at);
            let recipe = shop
                .kind
                .recipes()
                .iter()
                .position(|r| s.makes(r))
                .expect("checked") as u8;
            out.push(Proposal {
                label,
                at: Some(at),
                commands: vec![Command::KeepSet {
                    at,
                    recipe,
                    keep: keep as u16,
                }],
                undo: vec![Command::KeepSet {
                    at,
                    recipe,
                    keep: 0,
                }],
            });
        } else if !world
            .workshops
            .values()
            .any(|w| w.kind.recipes().iter().any(|r| s.makes(r)))
        {
            out.push(advice(
                format!("{n} {} short, no {}", s.name, s.maker),
                None,
            ));
        }
    }
}

/// A squad of a few able adults, hunters first, that wears the spears,
/// swords and hammers the colony has; made when there is one to wear, topped up as
/// members die, and sent to fetch what lies about.
fn plan_guard(world: &World, out: &mut Vec<Proposal>) {
    let free_arms = world.items.iter().any(|(_, i)| {
        matches!(i.kind, ItemKind::Spear | ItemKind::Sword | ItemKind::Hammer)
            && i.carrier.is_none()
    });
    let guard = world.squads.iter().position(|s| s.name == GUARD);
    if guard.is_none() && (!free_arms || world.squads.len() >= crate::MAX_SQUADS) {
        return;
    }
    let members = guard.map_or(0, |g| world.squads[g].members.len());
    let mut pool: Vec<CitizenId> = world
        .citizens
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| world.stage_of(id) == LifeStage::Adult && world.squad_of(id).is_none())
        .filter(|&id| world.squad_can_fight(id) && !world.is_keeper(id))
        .collect();
    if guard.is_none() && pool.len() < JOBS_MIN_ADULTS {
        return;
    }
    pool.sort_by_key(|&id| {
        let hunts = world
            .citizens
            .get(id)
            .expect("live")
            .labors
            .contains(Labors::HUNTING);
        (!hunts, id)
    });
    pool.truncate(ARMED_WANTED.saturating_sub(members));
    let at = guard.unwrap_or(world.squads.len()) as u32;
    let unarmed = |id: &CitizenId| {
        let c = world.citizens.get(*id).expect("live");
        !c.arms
            .worn
            .iter()
            .any(|w| w.kind.slot() == Some(Slot::Hand))
    };
    let fetching = guard.is_some_and(|g| world.squads[g].equipping);
    let any_unarmed = guard.is_some_and(|g| world.squads[g].members.iter().any(unarmed));
    let equip = free_arms && !fetching && (guard.is_none() || !pool.is_empty() || any_unarmed);
    let mut commands = Vec::new();
    let mut undo = Vec::new();
    if guard.is_none() {
        commands.push(Command::AddSquad);
        commands.push(Command::RenameSquad {
            squad: at,
            name: GUARD.to_string(),
        });
        commands.push(Command::SetLoadout {
            squad: at,
            slot: Slot::Hand,
            want: super::Want::Any,
        });
        undo.push(Command::RemoveSquad { squad: at });
    }
    for &citizen in &pool {
        commands.push(Command::JoinSquad { squad: at, citizen });
        if guard.is_some() {
            undo.push(Command::LeaveSquad { citizen });
        }
    }
    if equip {
        commands.push(Command::EquipSquad { squad: at });
    }
    if commands.is_empty() {
        return;
    }
    let label = if guard.is_none() {
        format!("Arm a guard of {} with the spears made", pool.len())
    } else {
        "Guard fetches the arms lying about".to_string()
    };
    out.push(Proposal {
        label,
        at: None,
        commands,
        undo,
    });
}

/// What build sites wait for that nobody has made: the furniture they
/// take, and a step when a site can only be worked from one. Most short
/// first; steps come first, as one serves every high site in turn.
fn site_wants(world: &World, area: Option<Area>) -> Vec<(ItemKind, usize)> {
    let mut short: Vec<(ItemKind, usize)> = Vec::new();
    // Furniture already set up, or brought to a site, is not stock to build
    // the next site from.
    let used = world.items_in_use();
    let free = |kind: ItemKind| {
        world
            .items
            .iter()
            .filter(|(id, i)| i.kind == kind && i.carrier.is_none() && !used.contains(id))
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
            let idle = w.is_idle() && !busy.contains(&at) && !world.magma_out(at);
            if !idle || (world.is_manual(at) && !ignore_manual) {
                return None;
            }
            let recipe = w.kind.recipes().iter().position(|r| {
                r.product == Product::Item(kind) && world.stock(r.input) >= u32::from(r.cost)
            })?;
            Some((at, w, recipe as u8))
        });
        let Some((at, _, recipe)) = bench else {
            continue;
        };
        busy.insert(at);
        let orders = (n as u16).min(SITE_ORDERS_MAX);
        out.push(Proposal {
            label: format!("{:?} for build sites: make {orders}", kind),
            at: Some(at),
            commands: vec![Command::QueueAdd {
                at,
                recipe,
                count: orders,
            }],
            undo: vec![Command::QueueClear { at }],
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

/// Batches of a meal tier's ingredients the stock must hold before the
/// standing order asks for it, so a tier never stalls the kitchen for want
/// of a food group.
const TIER_BATCHES: u32 = 3;

/// The meal the kitchen should be kept making: the best tier whose
/// ingredients, food groups included, the stock holds for several batches;
/// basic meals when none.
fn meal_tier(world: &World) -> crate::MaterialId {
    let have: Vec<u32> = material::BASE_FOODS
        .iter()
        .map(|&m| world.stock(m))
        .collect();
    let total: u32 = have.iter().sum();
    let groups = material::BASE_FOODS
        .iter()
        .zip(&have)
        .filter(|&(_, &n)| n > 0)
        .map(|(&m, _)| material::food_group(m))
        .collect::<BTreeSet<_>>()
        .len();
    WorkshopKind::Kitchen
        .recipes()
        .iter()
        .filter(|r| r.mixed())
        .filter(|r| total >= u32::from(r.cost) * TIER_BATCHES && groups >= usize::from(r.kinds))
        .filter_map(|r| match r.product {
            Product::Bulk { material, .. } => Some(material),
            _ => None,
        })
        .next_back()
        .unwrap_or(material::MEAL)
}

/// Whether a recipe turns base food into the meal `tier`.
fn makes_meal(tier: MaterialId) -> impl Fn(&Recipe) -> bool {
    move |r| r.mixed() && matches!(r.product, Product::Bulk { material, .. } if material == tier)
}

/// Standing orders for food, drink, inputs and ammo.
pub(super) fn plan_production(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let report = world.needs_report();
    let mut out = Vec::new();
    let drink = |r: &Recipe| match r.product {
        Product::Brew { .. } => true,
        Product::Bulk { material, .. } => Need::Thirst.relief().contains(&material),
        Product::Item(_) | Product::Set(_) => false,
    };
    let food = makes_meal(meal_tier(world));
    if world.auto_level(AutoPart::Food) == 0 {
        let moved = super::autoplan_life::plan_brew_crop(world, &report.food);
        if moved.is_empty() {
            plan_stock(world, &report.drink, "drink", "brewery", drink, &mut out);
        }
        out.extend(moved);
        plan_stock(world, &report.food, "food", "kitchen", food, &mut out);
        super::autoplan_life::plan_barrels(world, &report.drink, &mut out);
    }
    plan_inputs(world, &mut out);
    plan_site_items(world, &mut out);
    plan_wood(world, &mut out);
    plan_ammo(world, &mut out);
    plan_tools(world, &mut out);
    plan_guard(world, &mut out);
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
        assert!(matches!(picks.commands[..], [Command::KeepSet { .. }]));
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
            [Command::KeepSet { recipe: 1, .. }]
        ));
        assert_eq!(keeps(&out).len(), 1);
    }

    #[test]
    fn the_axe_keep_counts_the_axes_in_hand_so_the_forge_makes_the_missing_ones() {
        let (mut w, at) = forge_world();
        for x in 4..10 {
            testkit::citizen(&mut w, x, 3);
        }
        let hand = Pos::new(3, 3, Z);
        for _ in 0..7 {
            w.make_item(hand, ItemKind::Pick, crate::material::METAL, 0, None);
        }
        for _ in 0..4 {
            w.make_item(hand, ItemKind::Axe, crate::material::METAL, 0, None);
        }
        w.add_goods(Pos::new(12, 5, Z), crate::material::METAL, 10);
        let mut out = Vec::new();
        plan_tools(&w, &mut out);
        let axes = out.iter().find(|p| p.label.contains("axes short"));
        let axes = axes.expect("an axe order");
        assert_eq!(axes.label, "3 axes short: keep 7");
        w.submit(axes.commands[0].clone());
        w.apply_pending();
        assert_ne!(
            w.workshop_wait(at),
            Some(crate::world::craft::Wait::Enough),
            "a keep of the shortfall alone reads as enough against axes in hand"
        );
        let mut again = Vec::new();
        plan_tools(&w, &mut again);
        assert!(
            again.iter().all(|p| !p.label.contains("axes")),
            "{:?}",
            keeps(&again)
        );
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
    fn furniture_already_set_up_does_not_stand_in_for_the_next_one() {
        let (mut w, bench, table) = table_world();
        let set_up = w.make_item(
            Pos::new(20, 20, Z),
            ItemKind::Table,
            crate::material::WOOD,
            0,
            None,
        );
        w.placed.insert(Pos::new(20, 20, Z), set_up);
        w.make_item(
            Pos::new(22, 20, Z),
            ItemKind::Chair,
            crate::material::WOOD,
            0,
            None,
        );
        w.make_site_items(Area::new(table, table.offset(2, 2, 0)), false);
        assert_eq!(
            w.workshops[&bench].orders, 1,
            "a placed table is not free, and a loose chair is no table"
        );
    }

    #[test]
    fn making_furniture_skips_other_rooms_and_hand_managed_benches() {
        let (mut w, bench, table) = table_world();
        w.make_site_items(Area::single(table.offset(5, 0, 0)), true);
        assert_eq!(w.workshops[&bench].orders, 0);
        w.submit(Command::QueueClear { at: bench });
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

    fn carpenter_world(adults: i32) -> (World, Pos) {
        let mut w = testkit::hall();
        for i in 0..adults {
            testkit::citizen(&mut w, 3 + i, 3);
        }
        let at = Pos::new(10, 5, Z);
        let piece = Furniture::Workshop(WorkshopKind::Carpenter);
        w.furniture.insert(at, piece);
        w.add_workshop(at, piece);
        (w, at)
    }

    fn short_spears(w: &World) -> Vec<Proposal> {
        let mut out = Vec::new();
        plan_tools(w, &mut out);
        out.retain(|p| p.label.contains("spears"));
        out
    }

    #[test]
    fn no_spears_orders_three_wooden_ones_at_an_idle_carpenter() {
        let (w, at) = carpenter_world(2);
        let out = short_spears(&w);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].label, "3 spears short: keep 3");
        let spear = WorkshopKind::Carpenter
            .recipes()
            .iter()
            .position(|r| r.product == Product::Item(ItemKind::Spear))
            .unwrap() as u8;
        assert_eq!(
            out[0].commands,
            vec![Command::KeepSet {
                at,
                recipe: spear,
                keep: 3
            }]
        );
    }

    #[test]
    fn spears_in_hand_or_lying_about_count_towards_three() {
        let (mut w, at) = carpenter_world(2);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.make_item(at, ItemKind::Sword, crate::material::METAL, 0, None);
        assert_eq!(short_spears(&w)[0].label, "1 spears short: keep 1");
        let (id, _) = w.citizens.iter().next().unwrap();
        w.citizens
            .get_mut(id)
            .unwrap()
            .arms
            .worn
            .push(crate::world::Worn {
                kind: ItemKind::Spear,
                material: crate::material::WOOD,
                quality: crate::Quality::Fine,
            });
        assert!(short_spears(&w).is_empty());
    }

    #[test]
    fn no_carpenter_for_spears_is_advice_and_a_busy_one_takes_a_keep_line() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 3, 3);
        let out = short_spears(&w);
        assert!(out[0].commands.is_empty());
        assert!(out[0].label.ends_with("no carpenter"));
        let (mut w, at) = carpenter_world(2);
        w.submit(Command::QueueAdd {
            at,
            recipe: 0,
            count: 2,
        });
        w.apply_pending();
        let out = short_spears(&w);
        assert_eq!(out.len(), 1, "a busy bench takes another keep line");
        assert!(matches!(out[0].commands[..], [Command::KeepSet { .. }]));
        w.submit(out[0].commands[0].clone());
        w.apply_pending();
        assert!(short_spears(&w).is_empty(), "a bench with the keep waits");
    }

    #[test]
    fn metal_in_stock_and_a_forge_make_the_spears_metal() {
        let (mut w, _) = forge_world();
        w.make_item(
            Pos::new(3, 3, Z),
            ItemKind::Pick,
            crate::material::METAL,
            0,
            None,
        );
        w.make_item(
            Pos::new(3, 3, Z),
            ItemKind::Axe,
            crate::material::METAL,
            0,
            None,
        );
        let bench = Pos::new(12, 5, Z);
        let piece = Furniture::Workshop(WorkshopKind::Carpenter);
        w.furniture.insert(bench, piece);
        w.add_workshop(bench, piece);
        let wood = w.make_item(bench, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.make_item(bench, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.make_item(bench, ItemKind::Spear, crate::material::WOOD, 0, None);
        assert!(
            short_spears(&w).is_empty(),
            "wood spears are enough without metal"
        );
        w.add_goods(Pos::new(30, 10, Z), crate::material::METAL, 5);
        let out = short_spears(&w);
        assert_eq!(out[0].label, "3 spears short: keep 3");
        assert_eq!(out[0].at, Some(Pos::new(10, 5, Z)), "the forge");
        w.items.remove(wood);
        assert_eq!(short_spears(&w)[0].at, Some(Pos::new(10, 5, Z)));
    }

    fn ready(w: &World) -> Vec<Proposal> {
        let mut out = Vec::new();
        plan_guard(w, &mut out);
        out
    }

    #[test]
    fn a_free_spear_and_four_adults_form_a_guard_of_three_hunters_first() {
        let (mut w, at) = carpenter_world(5);
        assert!(ready(&w).is_empty(), "nothing to wear yet");
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        for &id in &ids {
            w.citizens.get_mut(id).unwrap().labors = Labors::HAULING;
        }
        let hunter = ids[4];
        w.citizens.get_mut(hunter).unwrap().labors = Labors::HUNTING;
        let out = ready(&w);
        assert_eq!(out.len(), 1);
        let c = &out[0].commands;
        assert!(matches!(c[0], Command::AddSquad));
        assert!(matches!(&c[1], Command::RenameSquad { name, .. } if name == GUARD));
        assert!(matches!(
            c[2],
            Command::SetLoadout {
                slot: Slot::Hand,
                want: crate::world::Want::Any,
                ..
            }
        ));
        assert!(matches!(c[3], Command::JoinSquad { citizen, .. } if citizen == hunter));
        assert!(matches!(c.last(), Some(Command::EquipSquad { squad: 0 })));
        assert_eq!(c.len(), 7);
        assert_eq!(out[0].undo, vec![Command::RemoveSquad { squad: 0 }]);
    }

    #[test]
    fn too_few_adults_or_a_full_squad_list_form_no_guard() {
        let (mut w, at) = carpenter_world(3);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        assert!(ready(&w).is_empty());
        let (mut w, at) = carpenter_world(5);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        for _ in 0..crate::MAX_SQUADS {
            w.submit(Command::AddSquad);
        }
        w.apply_pending();
        assert!(ready(&w).is_empty());
    }

    #[test]
    fn a_guard_short_of_members_is_topped_up_and_told_to_fetch() {
        let (mut w, at) = carpenter_world(5);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.submit(Command::AddSquad);
        w.submit(Command::RenameSquad {
            squad: 0,
            name: GUARD.into(),
        });
        let first = w.citizens.iter().next().unwrap().0;
        w.submit(Command::JoinSquad {
            squad: 0,
            citizen: first,
        });
        w.apply_pending();
        let out = ready(&w);
        let c = &out[0].commands;
        assert_eq!(c.len(), 3, "two more join, then equip: {c:?}");
        assert!(matches!(c[2], Command::EquipSquad { squad: 0 }));
        assert_eq!(out[0].undo.len(), 2);
        w.submit(Command::EquipSquad { squad: 0 });
        w.apply_pending();
        assert!(
            !ready(&w)[0]
                .commands
                .iter()
                .any(|c| matches!(c, Command::EquipSquad { .. }))
        );
    }

    #[test]
    fn a_hand_made_squad_is_not_the_guard() {
        let (mut w, at) = carpenter_world(5);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.submit(Command::AddSquad);
        w.apply_pending();
        let out = ready(&w);
        assert!(matches!(out[0].commands[..], [Command::AddSquad, ..]));
        assert!(out[0].undo == vec![Command::RemoveSquad { squad: 1 }]);
    }

    #[test]
    fn metal_in_stock_without_a_forge_leaves_the_spears_wooden() {
        let (mut w, bench) = carpenter_world(2);
        w.add_goods(Pos::new(30, 10, Z), crate::material::METAL, 5);
        let out = short_spears(&w);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].at, Some(bench), "the carpenter, not advice");
    }

    #[test]
    fn spears_nobody_can_pick_up_do_not_form_a_guard() {
        let (mut w, at) = carpenter_world(5);
        w.make_item(at, ItemKind::Stool, crate::material::WOOD, 0, None);
        assert!(ready(&w).is_empty(), "a stool is not arms");
        let spear = w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        let carrier = w.citizens.iter().next().unwrap().0;
        w.items.get_mut(spear).unwrap().carrier = Some(carrier);
        assert!(ready(&w).is_empty(), "a carried spear is not free");
    }

    #[test]
    fn the_guard_pool_takes_free_adults_who_can_fight_and_wants_four() {
        let (mut w, at) = carpenter_world(4);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        assert_eq!(ready(&w).len(), 1, "exactly four adults is enough");
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        w.add_squad();
        w.join_squad(0, ids[0]);
        assert!(ready(&w).is_empty(), "one is in a squad already");
        w.leave_squad(ids[0]);
        assert_eq!(ready(&w).len(), 1);
        for (part, n) in [
            (crate::BodyPart::Torso, 5),
            (crate::BodyPart::Head, 2),
            (crate::BodyPart::Leg, 1),
        ] {
            let c = w.citizens.get_mut(ids[0]).unwrap();
            c.body.hurt_part(part, crate::Wound::Burn, n);
        }
        assert!(ready(&w).is_empty(), "one is too hurt to fight");
    }

    fn guard_of(members: usize, armed: usize) -> World {
        let (mut w, at) = carpenter_world(6);
        w.make_item(at, ItemKind::Spear, crate::material::WOOD, 0, None);
        w.submit(Command::AddSquad);
        w.submit(Command::RenameSquad {
            squad: 0,
            name: GUARD.into(),
        });
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        for (i, &id) in ids.iter().take(members).enumerate() {
            w.submit(Command::JoinSquad {
                squad: 0,
                citizen: id,
            });
            if i < armed {
                w.citizens
                    .get_mut(id)
                    .unwrap()
                    .arms
                    .worn
                    .push(crate::world::Worn {
                        kind: ItemKind::Spear,
                        material: crate::material::WOOD,
                        quality: crate::Quality::Plain,
                    });
            }
        }
        w.apply_pending();
        w
    }

    fn equips(w: &World) -> bool {
        ready(w).first().is_some_and(|p| {
            p.commands
                .iter()
                .any(|c| matches!(c, Command::EquipSquad { .. }))
        })
    }

    #[test]
    fn a_full_armed_guard_has_nothing_to_fetch() {
        let w = guard_of(3, 3);
        assert!(ready(&w).is_empty());
    }

    #[test]
    fn a_full_guard_with_one_bare_hand_fetches_for_it() {
        let w = guard_of(3, 2);
        assert!(equips(&w));
        assert_eq!(ready(&w)[0].commands.len(), 1);
    }

    #[test]
    fn an_armed_guard_short_of_members_fetches_for_the_new_ones() {
        let w = guard_of(1, 1);
        assert!(equips(&w));
        assert_eq!(ready(&w)[0].commands.len(), 3, "two join, then equip");
    }

    #[test]
    fn arrows_wait_for_a_bow() {
        let (mut w, at) = carpenter_world(2);
        w.submit(Command::AddSquad);
        w.apply_pending();
        let mut out = Vec::new();
        plan_ammo(&w, &mut out);
        assert!(out.is_empty(), "a squad without a bow needs no arrows");
        w.make_item(at, ItemKind::Bow, crate::material::WOOD, 0, None);
        plan_ammo(&w, &mut out);
        assert!(out.iter().any(|p| p.label.contains("arrows left")));
    }

    #[test]
    fn a_worn_bow_also_calls_for_arrows() {
        let (mut w, _) = carpenter_world(2);
        let (id, _) = w.citizens.iter().next().unwrap();
        w.citizens
            .get_mut(id)
            .unwrap()
            .arms
            .worn
            .push(crate::world::Worn {
                kind: ItemKind::Bow,
                material: crate::material::WOOD,
                quality: crate::Quality::Fine,
            });
        let mut out = Vec::new();
        plan_ammo(&w, &mut out);
        assert!(out.iter().any(|p| p.label.contains("arrows left")));
    }

    #[test]
    fn the_full_auto_fort_orders_spears_and_the_guard_ends_up_holding_them() {
        let (mut w, bench) = carpenter_world(6);
        for m in [
            crate::material::WOOD,
            crate::material::FOOD,
            crate::material::DRINK,
        ] {
            w.submit(Command::AddGoods {
                at: Pos::new(14, 8, Z),
                material: m,
                amount: 200,
            });
        }
        w.submit(Command::SetAutoPreset {
            preset: crate::Preset::FullAuto,
        });
        let mut ordered = false;
        for _ in 0..12_000 {
            w.step();
            ordered |= !w.workshops[&bench].keeps.is_empty();
        }
        w.check_invariants().unwrap();
        assert!(ordered, "the carpenter was asked for spears");
        let armed = w
            .citizens
            .iter()
            .filter(|(_, c)| c.arms.worn.iter().any(|a| a.kind == ItemKind::Spear))
            .count();
        assert!(armed >= 1, "somebody holds a spear");
        assert_eq!(w.squads()[0].name, GUARD);
    }

    fn stock_row(used: u32, days_left: u32) -> StockRow {
        StockRow {
            stock: 0,
            used_last_day: used,
            days_left: Some(days_left),
            trend: crate::world::needs_report::Trend::Flat,
        }
    }

    fn bench(w: &mut World, x: i32, kind: WorkshopKind) -> Pos {
        let at = Pos::new(x, 5, Z);
        let piece = Furniture::Workshop(kind);
        w.furniture.insert(at, piece);
        w.add_workshop(at, piece);
        at
    }

    fn keep_line(w: &mut World, at: Pos, recipe: u8, keep: u16) {
        let line = crate::world::craft::KeepLine { recipe, keep };
        w.workshops.get_mut(&at).unwrap().keeps.push(line);
    }

    fn keep_commands(out: &[Proposal]) -> Vec<Command> {
        out.iter().flat_map(|p| p.commands.clone()).collect()
    }

    #[test]
    fn a_short_stock_is_kept_at_the_bench_with_no_standing_order() {
        let mut w = testkit::hall();
        let (a, b) = (
            bench(&mut w, 10, WorkshopKind::Kitchen),
            bench(&mut w, 20, WorkshopKind::Kitchen),
        );
        let meal = |r: &Recipe| matches!(r.product, Product::Bulk { material, .. } if material == crate::material::MEAL);
        let recipe = w.workshops[&a].recipe_for(meal).expect("meals");
        let mut out = Vec::new();
        plan_stock(&w, &stock_row(5, 2), "food", "kitchen", meal, &mut out);
        assert_eq!(
            keep_commands(&out),
            vec![Command::KeepSet {
                at: a,
                recipe,
                keep: 30
            }]
        );
        assert_eq!(out[0].label, "2 days of food left: keep 30");
        keep_line(&mut w, a, recipe, 1);
        let mut out = Vec::new();
        plan_stock(&w, &stock_row(5, 2), "food", "kitchen", meal, &mut out);
        assert_eq!(out[0].at, Some(b));
        let mut out = Vec::new();
        plan_stock(
            &w,
            &stock_row(5, STOCK_DAYS),
            "food",
            "kitchen",
            meal,
            &mut out,
        );
        assert!(out.is_empty(), "enough days left");
    }

    #[test]
    fn the_food_order_asks_for_the_best_tier_the_stock_can_make() {
        use crate::world::haul::Pile;
        let mut w = testkit::hall();
        let at = bench(&mut w, 10, WorkshopKind::Kitchen);
        fn pile(w: &mut World, x: i32, m: MaterialId, amount: u16) {
            let p = Pile {
                material: m,
                amount,
                reserved: 0,
                incoming: 0,
                age: 0,
            };
            w.piles.insert(Pos::new(x, 2, Z), p);
        }
        assert_eq!(meal_tier(&w), material::MEAL, "nothing stored");
        pile(&mut w, 1, material::SUNROOT, 3);
        assert_eq!(
            meal_tier(&w),
            material::MEAL,
            "too little for a batch of good"
        );
        pile(&mut w, 2, material::SUNROOT, 30);
        assert_eq!(meal_tier(&w), material::GOOD_MEAL, "one food group");
        pile(&mut w, 3, material::DIMCAP, 30);
        assert_eq!(meal_tier(&w), material::FINE_MEAL, "two groups");
        pile(&mut w, 4, material::APPLES, 30);
        assert_eq!(meal_tier(&w), material::EXTRAVAGANT_MEAL, "three groups");
        let mut out = Vec::new();
        let tier = meal_tier(&w);
        plan_stock(
            &w,
            &stock_row(5, 2),
            "food",
            "kitchen",
            makes_meal(tier),
            &mut out,
        );
        let want = w.workshops[&at].recipe_for(|r| r.mixed() && r.makes() == 2 && r.cost == 6);
        assert_eq!(
            keep_commands(&out),
            vec![Command::KeepSet {
                at,
                recipe: want.unwrap(),
                keep: 30
            }]
        );
    }

    #[test]
    fn a_tier_needs_three_batches_of_its_input_in_stock_not_three_more() {
        use crate::world::haul::Pile;
        let mut w = testkit::hall();
        bench(&mut w, 10, WorkshopKind::Kitchen);
        let p = Pile {
            material: material::SUNROOT,
            amount: 8,
            reserved: 0,
            incoming: 0,
            age: 0,
        };
        w.piles.insert(Pos::new(1, 2, Z), p);
        assert_eq!(
            meal_tier(&w),
            material::MEAL,
            "8 is under three batches of 3"
        );
        w.piles.insert(Pos::new(2, 2, Z), Pile { amount: 1, ..p });
        assert_eq!(meal_tier(&w), material::GOOD_MEAL, "9 is three batches");
    }

    #[test]
    fn a_bench_short_of_input_asks_one_idle_maker_once() {
        let mut w = testkit::hall();
        let (f1, f2, smelter) = (
            bench(&mut w, 10, WorkshopKind::Forge),
            bench(&mut w, 18, WorkshopKind::Forge),
            bench(&mut w, 26, WorkshopKind::Smelter),
        );
        for f in [f1, f2] {
            w.workshops.get_mut(&f).unwrap().orders = 1;
        }
        let mut out = Vec::new();
        plan_inputs(&w, &mut out);
        assert_eq!(
            keep_commands(&out),
            vec![Command::KeepSet {
                at: smelter,
                recipe: 0,
                keep: 1
            }]
        );
        assert_eq!(out.len(), 2, "the second bench is advised, not asked");
    }

    #[test]
    fn a_maker_with_orders_of_its_own_is_not_asked_for_input() {
        let mut w = testkit::hall();
        let forge = bench(&mut w, 10, WorkshopKind::Forge);
        let smelter = bench(&mut w, 20, WorkshopKind::Smelter);
        for p in [forge, smelter] {
            w.workshops.get_mut(&p).unwrap().orders = 1;
        }
        let mut out = Vec::new();
        plan_inputs(&w, &mut out);
        assert!(keep_commands(&out).is_empty(), "{out:?}");
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn arrows_are_kept_on_the_arrow_recipe_and_only_advised_when_no_bench_makes_them() {
        let (mut w, at) = carpenter_world(2);
        w.make_item(at, ItemKind::Bow, crate::material::WOOD, 0, None);
        let arrow = w.workshops[&at]
            .recipe_for(|r| r.product == Product::Item(ItemKind::Arrow))
            .expect("arrows");
        let input = w.workshops[&at].kind.recipes()[usize::from(arrow)].input;
        assert_eq!(input, crate::material::WOOD, "not of bone");
        let mut out = Vec::new();
        plan_ammo(&w, &mut out);
        assert_eq!(
            keep_commands(&out),
            vec![Command::KeepSet {
                at,
                recipe: arrow,
                keep: AMMO_KEEP
            }]
        );
        keep_line(&mut w, at, arrow, AMMO_KEEP);
        let mut out = Vec::new();
        plan_ammo(&w, &mut out);
        assert!(out.is_empty(), "a bench keeps them already: {out:?}");
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 3, 3);
        w.make_item(
            Pos::new(4, 4, Z),
            ItemKind::Bow,
            crate::material::WOOD,
            0,
            None,
        );
        bench(&mut w, 10, WorkshopKind::Smelter);
        let mut out = Vec::new();
        plan_ammo(&w, &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].commands.is_empty());
        assert!(out[0].label.contains("no bench makes them"));
    }
}
