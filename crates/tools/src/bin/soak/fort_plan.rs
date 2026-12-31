//! `--fort-plan true`: the fixed 250-person fort plan (`sim::fortplan`) on
//! the fort-stress embarks, with the auto fort off. Two tables a seed:
//! where each phase's cells do not fit the ground, and how far the
//! colonists get building the phases one after another.

use super::Args;
use super::fort_stress::{MONTH_TICKS, RUN_YEAR, admit, embark};
use sim::fortplan::{self, Order, Phase};
use sim::{Command, Event, Furniture, Pos, Preset, Shape, World, material};
use std::collections::BTreeMap;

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

/// The plan on this seed's ground, as the sim fits it: the well court
/// where open water is in its reach, else the court left out and a cistern
/// with a hand-cranked screw pump at the nearest shore.
pub fn layout(world: &World) -> Option<Layout> {
    let fit = world.fort_fit()?;
    Some(Layout {
        water: water_site(world, fit.origin),
        phases: fit.phases(),
        origin: fit.origin,
        shore: fit.shore,
        orders: fit.orders,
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
    let abs = |o: &sim::fortplan::Order| at.offset(o.at.0, o.at.1, o.at.2);
    if lay.shore.is_some() {
        // The screw pump needs a metal bar; the embark kit has none.
        world.submit(Command::AddGoods {
            at: world
                .map()
                .top(at.x + fortplan::CORE_A.0, at.y + fortplan::CORE_A.1)
                .unwrap_or(at),
            material: material::IRON_BAR,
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
    let dry: Vec<bool> = (0..world.map().volume())
        .map(|i| world.water_depth(world.map().pos_of(i)) == 0)
        .collect();
    let ticks = args.years * RUN_YEAR;
    for tick in 0..ticks {
        let run = world.fort_run();
        let placed = run.placed();
        let ask = placed < phases.len() && run.hold().is_none() && run.finished().len() == placed;
        let phase = run.hold().map_or(placed, |h| usize::from(h.phase));
        let fell = world.fort_fell_due(phase);
        if ask {
            world.submit(Command::PlaceFortPhase {
                phase: placed as u8,
            });
        }
        if let Some(try_no) = fell.filter(|_| ask || world.fort_run().hold().is_some()) {
            arm_woodcutters(&mut world, at, try_no);
        }
        if tick % (MONTH_TICKS / 4) == 0 && tick > 0 {
            out.first_blocker = out
                .first_blocker
                .take()
                .or_else(|| world.fort_run().first_blocker().map(String::from));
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
        world.step();
        admit(&mut world);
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
    let run = world.fort_run();
    out.done = run.finished().iter().map(|f| (f.tick, f.stuck)).collect();
    out.timeouts = run.notes().to_vec();
    (out.ramps, out.ramp_ticks) = (run.ramps().0, run.ramps().1.unwrap_or(0));
    out.tree_waits = run.tree_holds();
    if out.first_blocker.is_none() {
        out.first_blocker = run.first_blocker().map(String::from);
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
    if run.finished().len() < phases.len() {
        let (next, wave) = run.current().unwrap_or((run.placed(), 0));
        out.left = Some(format!(
            "phase {next} {}: wave {wave}, {} dig jobs, {} sites, {} planned sites, {} planned roofs",
            phases.get(next).map_or("", |p| p.name),
            world.jobs().len(),
            world.sites().len(),
            world.planned_sites().len(),
            world.planned_roofs().len()
        ));
    }
    out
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
        "BUILD: {} years of {RUN_YEAR} ticks, auto fort off, phase N+1 ordered when phase N is quiet",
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
