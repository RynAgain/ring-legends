//! `--fort-plan true`: the fixed 250-person fort plan (`sim::fortplan`) on
//! the fort-stress embarks, with the auto fort off. Two tables a seed:
//! where each phase's cells do not fit the ground, and how far the
//! colonists get building the phases one after another.

use super::Args;
use super::fort_stress::{MONTH_TICKS, embark};
use sim::fortplan::{self, Order, Phase, Step};
use sim::{Command, Event, Furniture, Pos, Preset, Priority, Shape, World, material};
use std::collections::BTreeMap;

/// Where the fort frame sits on this embark: its centre under the embark
/// centre, its surface level the ground there.
pub fn origin(world: &World) -> Option<Pos> {
    let map = world.map();
    let (sx, sy, _) = map.size();
    let (cx, cy) = (sx / 2 - fortplan::CENTRE.0, sy / 2 - fortplan::CENTRE.1);
    let phases = fortplan::plan();
    let mut best: Option<(usize, i32, Pos)> = None;
    for dy in -SEARCH..=SEARCH {
        for dx in -SEARCH..=SEARCH {
            let (ox, oy) = (cx + dx, cy + dy);
            let core = fortplan::CORE_A;
            let Some(top) = map.top(ox + core.0, oy + core.1) else {
                continue;
            };
            let at = Pos::new(ox, oy, top.z);
            let refused: usize = phases
                .iter()
                .flat_map(|ph| ph.parts.iter())
                .map(|part| {
                    world
                        .plan_stamp(&part.stamp, part.anchor(at))
                        .refused()
                        .len()
                })
                .sum();
            let key = (refused, dx.abs() + dy.abs());
            if best.is_none_or(|(r, d, _)| key < (r, d)) {
                best = Some((key.0, key.1, at));
            }
        }
    }
    best.map(|(_, _, at)| at)
}

/// How far from the embark centre, in tiles each way, the fort may be
/// moved to find flat ground.
const SEARCH: i32 = 14;

/// Where the fort goes, which phases to build there and how it gets water.
pub struct Layout {
    pub origin: Pos,
    pub phases: Vec<Phase>,
    pub water: Option<WaterSite>,
    /// The shore tile of the pump house when the well court cannot be used.
    pub shore: Option<(Pos, Pos)>,
    /// The pump house orders, relative to the origin.
    pub orders: Vec<Order>,
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The nearest shore spot that takes the pump house (see
/// `fortplan::pump_house`): bare ground with open water on a side of the
/// pump tile, and bare ground for the wall block and the ramp, all with open
/// air above. Nothing is dug. Outside the walled yard. Returns the pump
/// tile, the cistern tile and the orders relative to the origin.
fn shore_spot(world: &World, at: Pos) -> Option<(Pos, Pos, Vec<Order>)> {
    let map = world.map();
    let (sx, sy, sz) = map.size();
    let core = at.offset(fortplan::CORE_A.0, fortplan::CORE_A.1, 0);
    let wet = |p: Pos| {
        map.get(p)
            .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER)
    };
    let ground = |p: Pos| {
        map.get(p)
            .is_some_and(|t| t.shape() == Shape::Floor && t.material() != material::ICE)
            && map.get(p.up()).is_some_and(|t| t.shape() == Shape::Open)
            && map
                .get(p.up().up())
                .is_some_and(|t| t.shape() == Shape::Open)
            && !wet(p)
    };
    let (lo, hi) = fortplan::YARD;
    let mut found = Vec::new();
    for z in 0..sz {
        for y in 0..sy {
            for x in 0..sx {
                let p = Pos::new(x, y, z);
                let inside = (at.x + lo - 2..=at.x + hi + 2).contains(&x)
                    && (at.y + lo - 2..=at.y + hi + 2).contains(&y);
                if inside || !ground(p) {
                    continue;
                }
                if !DIRS
                    .iter()
                    .any(|&(dx, dy)| wet(p.offset(dx, dy, 0)) || wet(p.offset(dx, dy, -1)))
                {
                    continue;
                }
                for wd in DIRS {
                    let w = p.offset(wd.0, wd.1, 0);
                    if !ground(w) {
                        continue;
                    }
                    for rd in DIRS {
                        let r = w.offset(rd.0, rd.1, 0);
                        if r != p && ground(r) {
                            let d = (p.x - core.x).abs().max((p.y - core.y).abs());
                            found.push((d, p, wd, rd));
                        }
                    }
                }
            }
        }
    }
    found.sort_by_key(|&(d, p, wd, rd)| (d, p.x, p.y, p.z, wd, rd));
    let (d, p, wd, rd) = *found.first()?;
    let _ = d;
    let rel = |q: Pos| (q.x - at.x, q.y - at.y, q.z - at.z);
    let orders = fortplan::pump_house(rel(p), wd, rd);
    let cistern = p.offset(wd.0, wd.1, 1);
    Some((p, cistern, orders))
}

/// The plan on this seed's ground: the well court where open water is in
/// its reach, else the court left out and a cistern with a hand-cranked
/// screw pump at the nearest shore.
pub fn layout(world: &World) -> Option<Layout> {
    let origin = origin(world)?;
    let water = water_site(world, origin);
    let mut phases = fortplan::plan();
    let mut shore = None;
    let mut orders = Vec::new();
    if !water.is_some_and(|w| w.fits) {
        for phase in &mut phases {
            phase.parts.retain(|p| !p.wet);
        }
        if let Some((p, c, o)) = shore_spot(world, origin) {
            shore = Some((p, c));
            orders = o;
        }
    }
    Some(Layout {
        origin,
        phases,
        water,
        shore,
        orders,
    })
}

/// Why a refused cell is refused, in the words of the report.
fn why(world: &World, p: Pos, reason: &str) -> &'static str {
    let map = world.map();
    let Some(t) = map.get(p) else {
        return "off map";
    };
    if reason == "Off the map" {
        return "off map";
    }
    if t.shape() == Shape::Liquid || reason == "Water here" {
        return "water";
    }
    if t.aquifer() != sim::Aquifer::None {
        return "aquifer";
    }
    if t.shape() == Shape::Open || material::cavern_layer(t.material()).is_some() {
        return "air/cavern";
    }
    let near = |f: &dyn Fn(sim::Tile) -> bool| {
        (-1..=1).any(|dz| {
            (-2..=2).any(|dy| (-2..=2).any(|dx| map.get(p.offset(dx, dy, dz)).is_some_and(f)))
        })
    };
    if near(&|t| {
        material::cavern_layer(t.material()).is_some() || t.material() == material::DEEP_ROCK
    }) {
        return "near cavern";
    }
    if near(&|t| t.shape() == Shape::Liquid) {
        return "near water";
    }
    match map.top(p.x, p.y) {
        Some(t) if t.z > p.z => "ground above",
        Some(t) if t.z < p.z => "ground below",
        Some(_) => "other",
        None => "no ground",
    }
}

const REASONS: [&str; 10] = [
    "off map",
    "water",
    "aquifer",
    "air/cavern",
    "near cavern",
    "near water",
    "ground above",
    "ground below",
    "no ground",
    "other",
];

/// One seed's fit: per phase, how many cells there are and how many are
/// refused, by reason, and the stone levels the origin gave.
pub struct Fit {
    pub origin: Option<Pos>,
    pub cells: Vec<usize>,
    pub blocked: Vec<BTreeMap<&'static str, usize>>,
    /// First cavern roof level under the origin column, if any.
    pub cavern: Option<i32>,
    /// The court's well tile and what water is near it.
    pub water: Option<WaterSite>,
    /// The pump house's shore tile and the way it faces, if it is used.
    pub shore: Option<(Pos, Pos)>,
}

/// Where water is, seen from the well court.
#[derive(Clone, Copy)]
pub struct WaterSite {
    pub well: Pos,
    /// `World::well_fits` at the well tile, worked out the same way.
    pub fits: bool,
    /// The nearest open water: the tile, and tiles across to it.
    pub nearest: Option<(Pos, i32)>,
}

fn is_water(t: sim::Tile) -> bool {
    (t.material() == material::WATER && t.shape() == Shape::Liquid)
        || (t.material() == material::ICE && t.shape() == Shape::Floor)
}

/// The well court's well tile in the world, with the origin at `at`.
fn well_tile(at: Pos) -> Option<Pos> {
    fortplan::plan()
        .iter()
        .flat_map(|ph| ph.parts.iter())
        .flat_map(|part| part.cells().map(|(p, c)| (p, c.furniture)))
        .find(|(_, f)| *f == Some(Furniture::Well))
        .map(|((x, y, z), _)| at.offset(x, y, z))
}

pub fn water_site(world: &World, at: Pos) -> Option<WaterSite> {
    let map = world.map();
    let well = well_tile(at)?;
    let (r, d) = (sim::WELL_REACH, sim::WELL_DEPTH);
    let fits = (-r..=r).any(|dy| {
        (-r..=r).any(|dx| (0..=d).any(|dz| map.get(well.offset(dx, dy, -dz)).is_some_and(is_water)))
    });
    let nearest = (0..map.volume())
        .map(|i| map.pos_of(i))
        .filter(|&p| map.get(p).is_some_and(is_water))
        .map(|p| (p, (p.x - well.x).abs().max((p.y - well.y).abs())))
        .min_by_key(|&(p, d)| (d, p.z));
    Some(WaterSite {
        well,
        fits,
        nearest,
    })
}

pub fn fit(seed: u64, args: &Args) -> Fit {
    let (world, _) = embark(seed, args);
    let lay = layout(&world);
    let phases = lay
        .as_ref()
        .map_or_else(fortplan::plan, |l| l.phases.clone());
    let mut out = Fit {
        origin: lay.as_ref().map(|l| l.origin),
        shore: lay.as_ref().and_then(|l| l.shore),
        cells: vec![0; phases.len()],
        blocked: vec![BTreeMap::new(); phases.len()],
        cavern: None,
        water: None,
    };
    let Some(at) = out.origin else {
        return out;
    };
    out.water = lay.and_then(|l| l.water);
    for (i, phase) in phases.iter().enumerate() {
        for part in &phase.parts {
            out.cells[i] += part.cells().count();
            let plan = world.plan_stamp(&part.stamp, part.anchor(at));
            let mut seen = std::collections::BTreeSet::new();
            for &(p, reason) in plan.refused() {
                if seen.insert(p) {
                    *out.blocked[i].entry(why(&world, p, reason)).or_insert(0) += 1;
                }
            }
        }
    }
    out
}

/// The command that orders one pump house step at a tile.
fn order_command(o: &Order, p: Pos) -> Command {
    let area = sim::Area::single(p);
    match o.step {
        Step::Wall => Command::PlanWall {
            area,
            material: None,
        },
        Step::Ramp => Command::PlanRamp { area },
        Step::Floor => Command::PlanFloor {
            area,
            material: None,
        },
        Step::Cistern => Command::PlanFurniture {
            area,
            furniture: Furniture::Cistern,
        },
        Step::ScrewPump => Command::PlanFurniture {
            area,
            furniture: Furniture::ScrewPump,
        },
    }
}

/// What is still waiting to be worked: dig jobs, build sites, planned
/// sites, roofs and stockpiles.
fn open_work(world: &World) -> [usize; 5] {
    [
        world.jobs().len(),
        world.sites().len(),
        world.planned_sites().len(),
        world.planned_roofs().len(),
        world.planned_stockpile().len(),
    ]
}

/// How one seed's build went.
pub struct Build {
    /// The tick each finished phase was done at.
    pub done: Vec<(u64, bool)>,
    pub deaths: u64,
    pub citizens: usize,
    pub beds: usize,
    pub workshops: usize,
    pub first_blocker: Option<String>,
    pub ticks: u64,
    pub built: u64,
    pub stuck: String,
    /// What was left over when the run ended, if a phase was not finished.
    pub left: Option<String>,
    /// Most tiles holding loose water that were dry at embark, at the
    /// start of any month.
    pub loose: usize,
    /// The shore pump's last report: rate, why, water in its cistern.
    pub pump: Option<String>,
    /// Phases that were moved on by the timeout, with what was left.
    pub timeouts: Vec<String>,
    /// Surface slope tiles in the footprint, which no dig order takes (only
    /// `Remove` does), and the tick they were all gone.
    pub ramps: usize,
    pub ramp_ticks: u64,
    /// Times a phase was held back to fell trees standing on its cells.
    pub tree_waits: u32,
    /// One letter a month for the shore pump: P pumping, F cistern full, W no water, H waiting for a hand, - not built.
    pub pump_trace: String,
    pub pump_state: String,
}

/// Cells of the phase that a tree stands on.
fn trees_in_way(world: &World, phase: &Phase, at: Pos) -> usize {
    in_way(world, phase, at, false).len()
}

/// Cells of the phase that a tree stands on: the first wave's, or every
/// wave's with `all`.
fn in_way(world: &World, phase: &Phase, at: Pos, all: bool) -> Vec<Pos> {
    phase
        .parts
        .iter()
        .filter(|p| all || p.wave == 0)
        .flat_map(|p| p.cells().map(|(c, _)| at.offset(c.0, c.1, c.2)))
        .filter(|&p| world.tree_base_at(p).is_some())
        .collect()
}

/// Marks the trees on the phase's cells and no others, so the few axes
/// go to the cells the plan needs.
fn mark_in_way(world: &mut World, phase: &Phase, at: Pos, all: bool) {
    for p in in_way(world, phase, at, all) {
        world.submit(Command::MarkTrees {
            area: sim::Area::new(p, p),
            on: true,
        });
    }
}

/// What a player short of axes does while trees hold the wall ring: sets a
/// forge up on clear ground near the embark (the plan's own forge comes
/// phases later) and keeps axes at it, one for every woodcutter.
fn arm_woodcutters(world: &mut World, at: Pos, tries: u32) {
    let cutters = world
        .citizens()
        .iter()
        .filter(|(_, c)| c.labors.contains(sim::Labors::WOODCUTTING))
        .count();
    let axes = |w: &World| {
        w.items()
            .iter()
            .filter(|(_, i)| i.kind == sim::ItemKind::Axe)
            .count()
    };
    if cutters <= axes(world) {
        return;
    }
    let forge = world
        .workshops()
        .iter()
        .find(|(_, w)| w.kind == sim::WorkshopKind::Forge)
        .map(|(&p, _)| p);
    let Some(forge) = forge else {
        if tries % 3 != 1 {
            return;
        }
        let size = fortplan::SIZE;
        let mut spots: Vec<(i32, i32)> = (-24..size + 24)
            .flat_map(|dy| (-24..size + 24).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| !(-2..size + 2).contains(&dx) || !(-2..size + 2).contains(&dy))
            .collect();
        spots.sort_by_key(|&(dx, dy)| (dx.abs() + dy.abs(), dx, dy));
        let spot = spots
            .into_iter()
            .filter_map(|(dx, dy)| world.map().top(at.x + dx, at.y + dy))
            .find(|&p| world.bench_misfit(p, sim::WorkshopKind::Forge).is_none());
        if let Some(spot) = spot {
            world.submit(Command::PlanFurniture {
                area: sim::Area::single(spot),
                furniture: Furniture::Workshop(sim::WorkshopKind::Forge),
            });
        }
        return;
    };
    let recipe = sim::WorkshopKind::Forge
        .recipes()
        .iter()
        .position(|r| r.product == sim::Product::Item(sim::ItemKind::Axe))
        .expect("the forge makes axes") as u8;
    world.submit(Command::KeepSet {
        at: forge,
        recipe,
        keep: cutters as u16,
    });
}

/// Slope tiles on the footprint's top level.
fn ramps(world: &World, at: Pos) -> Vec<Pos> {
    let mut out = Vec::new();
    for y in 0..fortplan::SIZE {
        for x in 0..fortplan::SIZE {
            let p = at.offset(x, y, 0);
            if world.map().get(p).is_some_and(|t| t.shape() == Shape::Ramp) {
                out.push(p);
            }
        }
    }
    out
}

/// A phase that has not moved for this long is given up on and reported.
const TIMEOUT: u64 = 3 * MONTH_TICKS;
/// Half-months a phase waits for its trees to be felled before it goes on.
const TREE_HOLDS: u32 = 16;

pub fn build(seed: u64, args: &Args) -> Build {
    let (mut world, _) = embark(seed, args);
    world.submit(Command::SetAutoPreset {
        preset: Preset::Manual,
    });
    world.apply_pending();
    let lay = layout(&world);
    let phases = lay
        .as_ref()
        .map_or_else(fortplan::plan, |l| l.phases.clone());
    let mut out = Build {
        done: Vec::new(),
        deaths: 0,
        citizens: 0,
        beds: 0,
        workshops: 0,
        first_blocker: None,
        ticks: 0,
        built: 0,
        stuck: String::new(),
        left: None,
        loose: 0,
        pump: None,
        timeouts: Vec::new(),
        ramps: 0,
        ramp_ticks: 0,
        tree_waits: 0,
        pump_trace: String::new(),
        pump_state: String::new(),
    };
    let Some(lay) = lay else {
        out.first_blocker = Some("no ground at the embark centre".into());
        return out;
    };
    let at = lay.origin;
    if lay.shore.is_some() {
        // The screw pump needs a metal bar; the embark kit has none.
        world.submit(Command::AddGoods {
            at: world
                .map()
                .top(at.x + fortplan::CORE_A.0, at.y + fortplan::CORE_A.1)
                .unwrap_or(at),
            material: material::METAL,
            amount: 1,
        });
        // A floor over the wall block is built from a step.
        world.submit(Command::AddItem {
            at: world
                .map()
                .top(at.x + fortplan::CORE_A.0, at.y + fortplan::CORE_A.1)
                .unwrap_or(at),
            kind: sim::ItemKind::Stool,
            material: material::WOOD,
        });
    }
    let abs = |o: &Order| at.offset(o.at.0, o.at.1, o.at.2);
    let mut pump_wave = 0u8;
    let mut pump_started = false;
    let mut pump_moved = 0u64;
    let dry: Vec<bool> = (0..world.map().volume())
        .map(|i| world.water_depth(world.map().pos_of(i)) == 0)
        .collect();
    let ticks = args.years * sim::YEAR_TICKS;
    let mut next = 0usize;
    let mut wave = 0u8;
    let mut placed = false;
    let mut cleared = false;
    let mut trees_tries = 0u32;
    let mut retry_at = 0u64;
    let mut seen = open_work(&world);
    let mut moved = 0u64;
    for tick in 0..ticks {
        let now = open_work(&world);
        if now != seen {
            seen = now;
            moved = tick;
        }
        let empty = now.iter().all(|&n| n == 0);
        let timed_out = placed && !empty && tick - moved >= TIMEOUT;
        let quiet = placed && (empty || timed_out);
        let ready = cleared || {
            let left = ramps(&world, at);
            if tick == 0 {
                out.ramps = left.len();
                world.submit(Command::Designate {
                    area: sim::Area::new(at, at.offset(fortplan::SIZE - 1, fortplan::SIZE - 1, 0)),
                    order: sim::DigOrder::new(sim::DigKind::Remove).priority(Priority::HIGHEST),
                });
            }
            if left.is_empty() || tick >= TIMEOUT {
                cleared = true;
                out.ramp_ticks = tick;
                if !left.is_empty() {
                    out.timeouts.push(format!("ramps: {} left", left.len()));
                }
            }
            cleared
        };
        if let Some(phase) = phases.get(next).filter(|_| ready) {
            if !placed
                && wave == 0
                && next > 0
                && trees_in_way(&world, phase, at) > 0
                && trees_tries < TREE_HOLDS
            {
                if tick >= retry_at {
                    trees_tries += 1;
                    retry_at = tick + MONTH_TICKS / 2;
                    mark_in_way(&mut world, phase, at, false);
                    arm_woodcutters(&mut world, at, trees_tries);
                    out.tree_waits += 1;
                }
            } else if !placed {
                place(&mut world, phase, 0, at, &mut out, tick, true);
                placed = true;
            } else if quiet {
                wave += 1;
                if wave >= phase.waves() {
                    for e in phase.extras.iter().filter(|e| e.after_dig()) {
                        world.submit(e.command(at));
                    }
                    if timed_out {
                        out.timeouts.push(format!(
                            "{}: {} jobs, {} sites, {} planned sites, {} roofs, {} stockpiles",
                            phase.name, now[0], now[1], now[2], now[3], now[4]
                        ));
                    }
                    out.done.push((tick, !empty));
                    next += 1;
                    wave = 0;
                    placed = false;
                    moved = tick;
                } else {
                    moved = tick;
                    place(&mut world, phase, wave, at, &mut out, tick, false);
                }
            }
        }
        if placed && tick % (MONTH_TICKS / 4) == 0 {
            world.submit(Command::MarkTrees {
                area: sim::Area::new(
                    at.offset(-1, -1, -1),
                    at.offset(fortplan::SIZE, fortplan::SIZE, 12),
                ),
                on: true,
            });
            world.submit(Command::MakeSiteItems {
                area: sim::Area::new(
                    at.offset(0, 0, fortplan::BAND_BOTTOM),
                    at.offset(fortplan::SIZE - 1, fortplan::SIZE - 1, 3),
                ),
            });
        }
        if placed && !lay.orders.is_empty() && tick % (MONTH_TICKS / 4) == 0 {
            let lo = lay.orders.iter().map(&abs).fold(None::<Pos>, |a, p| {
                Some(a.map_or(p, |a| Pos::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z))))
            });
            let hi = lay.orders.iter().map(&abs).fold(None::<Pos>, |a, p| {
                Some(a.map_or(p, |a| Pos::new(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z))))
            });
            if let (Some(lo), Some(hi)) = (lo, hi) {
                world.submit(Command::MakeSiteItems {
                    area: sim::Area::new(lo, hi),
                });
            }
        }
        if tick % MONTH_TICKS == 0
            && let Some((pump, _)) = lay.shore
        {
            let w = world.pump_info(pump).map_or("-", |i| i.why);
            let tag = match w {
                "Pumping" => 'P',
                "Cistern full" => 'F',
                "No water to draw" => 'W',
                "No power, needs a hand" => 'H',
                "-" => '-',
                _ => '?',
            };
            out.pump_trace.push(tag);
        }
        if tick % MONTH_TICKS == 0 {
            let loose = (0..world.map().volume())
                .filter(|&i| dry[i] && world.water_depth(world.map().pos_of(i)) > 0)
                .count();
            out.loose = out.loose.max(loose);
        }
        if !lay.orders.is_empty() && placed {
            let last = lay.orders.iter().map(|o| o.wave).max().unwrap_or(0);
            let built = lay.orders.iter().filter(|o| o.wave == pump_wave).all(|o| {
                let (p, t) = (abs(o), world.map().get(abs(o)));
                match o.step {
                    Step::Wall => t.is_some_and(|t| t.shape() == Shape::Wall),
                    Step::Ramp => t.is_some_and(|t| t.shape() == Shape::Ramp),
                    Step::Floor => t.is_some_and(|t| t.shape() == Shape::Floor),
                    Step::Cistern => world.furniture().get(&p) == Some(&Furniture::Cistern),
                    Step::ScrewPump => world.furniture().get(&p) == Some(&Furniture::ScrewPump),
                }
            });
            if !pump_started || (built && pump_wave < last) {
                if pump_started {
                    pump_wave += 1;
                }
                pump_started = true;
                pump_moved = tick;
                for o in lay.orders.iter().filter(|o| o.wave == pump_wave) {
                    world.submit(order_command(o, abs(o)));
                }
            } else if !built
                && tick - pump_moved >= 6 * TIMEOUT
                && out.timeouts.iter().all(|t| !t.starts_with("pump house"))
            {
                out.timeouts
                    .push(format!("pump house: wave {pump_wave} not built"));
            }
        }
        world.step();
        for e in world.events() {
            match e {
                Event::CitizenDied { .. } => out.deaths += 1,
                Event::Built { .. } => out.built += 1,
                _ => {}
            }
        }
        out.ticks = tick + 1;
        if world.citizens().is_empty() {
            out.first_blocker
                .get_or_insert_with(|| format!("the fort died at tick {tick}"));
            break;
        }
    }
    out.citizens = world.citizens().len();
    out.beds = world
        .furniture()
        .values()
        .filter(|f| matches!(f, Furniture::Bed))
        .count();
    out.workshops = world.workshops().len();
    if let Some((pump, cistern)) = lay.shore {
        out.pump = Some(format!(
            "{:?} cistern {:?}",
            world.pump_info(pump).map(|i| (i.rate, i.why)),
            world.cistern_stored(cistern)
        ));
    }
    out.pump_state = lay
        .orders
        .iter()
        .map(|o| {
            let p = abs(o);
            format!(
                "{:?}:{:?}/{:?}",
                o.step,
                world.map().get(p).map(|t| t.shape()),
                world.sites().get(&p).map(|s| (s.piece, s.delivered))
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for site in world.sites().values() {
        *by.entry(format!(
            "{:?}{}",
            site.piece,
            if site.builder.is_some() { "+b" } else { "" }
        ))
        .or_insert(0) += 1;
    }
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for (_, it) in world.items().iter() {
        *kinds.entry(format!("{:?}", it.kind)).or_insert(0) += 1;
    }
    out.stuck = format!(
        "built {} items {kinds:?} wood {} stone {} sites {:?}",
        out.built,
        world.stock(material::WOOD),
        world.stock(material::STONE),
        by
    );
    if next < phases.len() {
        out.left = Some(format!(
            "phase {next} {}: wave {wave}, {} dig jobs, {} sites, {} planned sites, {} planned roofs",
            phases[next].name,
            world.jobs().len(),
            world.sites().len(),
            world.planned_sites().len(),
            world.planned_roofs().len()
        ));
    }
    out
}

/// Orders the parts of one wave, and with the first wave the mechanisms.
fn place(
    world: &mut World,
    phase: &Phase,
    wave: u8,
    at: Pos,
    out: &mut Build,
    tick: u64,
    first: bool,
) {
    for part in phase.parts.iter().filter(|p| p.wave == wave) {
        let anchor = part.anchor(at);
        if let Some(&(p, reason)) = world.plan_stamp(&part.stamp, anchor).refused().first() {
            out.first_blocker.get_or_insert_with(|| {
                format!(
                    "tick {tick} (month {}): {} {}: {reason} at {},{},{}",
                    tick / MONTH_TICKS,
                    phase.name,
                    part.name,
                    p.x - at.x,
                    p.y - at.y,
                    p.z - at.z
                )
            });
        }
        world.submit(Command::PlaceStamp {
            stamp: part.stamp.clone(),
            at: anchor,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
    }
    if first {
        mark_in_way(world, phase, at, true);
        for e in phase.extras.iter().filter(|e| !e.after_dig()) {
            world.submit(e.command(at));
        }
    }
}

/// Prints both tables.
pub fn main(args: &Args) -> std::process::ExitCode {
    let phases = fortplan::plan();
    let seeds = args.first_seed..args.first_seed + args.seeds;
    println!("FIT: refused cells / cells, per phase (origin = embark centre, surface level)");
    print!("seed  origin           cavern");
    for p in &phases {
        print!("  {:>9}", p.name);
    }
    println!("  why");
    for seed in seeds.clone() {
        let f = fit(seed, args);
        let o = f
            .origin
            .map_or("none".to_string(), |o| format!("{},{},{}", o.x, o.y, o.z));
        let c = f.cavern.map_or("-".to_string(), |z| {
            format!("{}", z - f.origin.map_or(0, |o| o.z))
        });
        print!("{seed:>4}  {o:<15}  {c:>6}");
        let mut why: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, b) in f.blocked.iter().enumerate() {
            let n: usize = b.values().sum();
            print!("  {:>9}", format!("{n}/{}", f.cells[i]));
            for (k, v) in b {
                *why.entry(k).or_insert(0) += v;
            }
        }
        let why: Vec<String> = REASONS
            .iter()
            .filter_map(|r| why.get(r).map(|n| format!("{r}:{n}")))
            .collect();
        println!("  {}", why.join(" "));
        if let Some(w) = f.water {
            let shift = f
                .origin
                .map_or(String::new(), |o| format!("origin {},{},{}", o.x, o.y, o.z));
            let near = w.nearest.map_or("none on the map".to_string(), |(p, d)| {
                format!(
                    "{d} tiles across, {} levels from the well, at {},{},{}",
                    p.z - w.well.z,
                    p.x,
                    p.y,
                    p.z
                )
            });
            let how = match f.shore {
                Some((p, c)) => format!(
                    "pump at {},{},{} cistern at {},{},{} ({} tiles from core A)",
                    p.x,
                    p.y,
                    p.z,
                    c.x,
                    c.y,
                    c.z,
                    f.origin.map_or(0, |o| (p.x - o.x - fortplan::CORE_A.0)
                        .abs()
                        .max((p.y - o.y - fortplan::CORE_A.1).abs())),
                ),
                None if w.fits => "well".to_string(),
                None => "NO SHORE SPOT".to_string(),
            };
            println!(
                "      {how}; water: {} well tile {},{},{} well_fits={} nearest water {near}",
                shift, w.well.x, w.well.y, w.well.z, w.fits
            );
        }
    }
    println!();
    println!(
        "BUILD: {} years, auto fort off, phase N+1 ordered when phase N is quiet",
        args.years
    );
    println!("(* = left work that stopped moving for a month)");
    println!(
        "seed  phases  months per phase                 deaths  citizens  beds  shops  first blocker / left over"
    );
    for seed in seeds {
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(seed, args)));
        let Ok(b) = caught else {
            println!("{seed:>4}  PANIC in the sim (see stderr), run lost");
            continue;
        };
        let mut prev = 0;
        let months: Vec<String> = b
            .done
            .iter()
            .map(|&(t, stuck)| {
                let m = (t - prev) as f64 / MONTH_TICKS as f64;
                prev = t;
                format!("{m:.1}{}", if stuck { "*" } else { "" })
            })
            .collect();
        println!(
            "{seed:>4}  {:>6}  {:<31}  {:>6}  {:>8}  {:>4}  {:>5}  {}{}",
            b.done.len(),
            months.join(" "),
            b.deaths,
            b.citizens,
            b.beds,
            b.workshops,
            b.first_blocker.as_deref().unwrap_or("none"),
            b.left
                .as_deref()
                .map_or(String::new(), |l| format!(" | left: {l}")),
        );
        println!(
            "      pump by month: {}; orders: {}; held back for trees {} times",
            b.pump_trace, b.pump_state, b.tree_waits
        );
        println!(
            "      slopes: {} ramp tiles in the footprint, all removed by tick {}",
            b.ramps, b.ramp_ticks
        );
        println!(
            "      water: loose water tiles made {}; pump {}",
            b.loose,
            b.pump.as_deref().unwrap_or("none (well, or no shore)")
        );
        for t in &b.timeouts {
            println!("      timeout, moved on with: {t}");
        }
        println!("      end: {}", b.stuck);
    }
    std::process::ExitCode::SUCCESS
}
