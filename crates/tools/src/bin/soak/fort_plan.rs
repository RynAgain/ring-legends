//! `--fort-plan true`: the fixed 250-person fort plan (`sim::fortplan`) on
//! the fort-stress embarks, with the auto fort off. Two tables a seed:
//! where each phase's cells do not fit the ground, and how far the
//! colonists get building the phases one after another.

use super::Args;
use super::fort_stress::{MONTH_TICKS, embark};
use sim::fortplan::{self, Phase};
use sim::{Command, Event, Furniture, Pos, Preset, Priority, Shape, World, material};
use std::collections::BTreeMap;

/// Where the fort frame sits on this embark: its centre under the embark
/// centre, its surface level the ground there.
pub fn origin(world: &World) -> Option<Pos> {
    let map = world.map();
    let (sx, sy, _) = map.size();
    let top = map.top(sx / 2, sy / 2)?;
    let (ox, oy) = (top.x - fortplan::CENTRE.0, top.y - fortplan::CENTRE.1);
    let (lo, hi) = fortplan::YARD;
    let mut z = top.z;
    for y in lo..=hi {
        for x in lo..=hi {
            if let Some(t) = map.top(ox + x, oy + y) {
                z = z.min(t.z);
            }
        }
    }
    Some(Pos::new(ox, oy, z))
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
    "other"
}

const REASONS: [&str; 7] = [
    "off map",
    "water",
    "aquifer",
    "air/cavern",
    "near cavern",
    "near water",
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
}

pub fn fit(seed: u64, args: &Args) -> Fit {
    let (world, _) = embark(seed, args);
    let phases = fortplan::plan();
    let mut out = Fit {
        origin: origin(&world),
        cells: vec![0; phases.len()],
        blocked: vec![BTreeMap::new(); phases.len()],
        cavern: None,
    };
    let Some(at) = out.origin else {
        return out;
    };
    let map = world.map();
    out.cavern = (0..at.z).rev().find(|&z| {
        map.get(Pos::new(
            at.x + fortplan::CENTRE.0,
            at.y + fortplan::CENTRE.1,
            z,
        ))
        .is_some_and(|t| material::cavern_layer(t.material()).is_some())
    });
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
}

pub fn build(seed: u64, args: &Args) -> Build {
    let (mut world, _) = embark(seed, args);
    world.submit(Command::SetAutoPreset {
        preset: Preset::Manual,
    });
    world.apply_pending();
    let phases = fortplan::plan();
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
    };
    let Some(at) = origin(&world) else {
        out.first_blocker = Some("no ground at the embark centre".into());
        return out;
    };
    let ticks = args.years * sim::YEAR_TICKS;
    let mut next = 0usize;
    let mut wave = 0u8;
    let mut placed = false;
    let mut seen = open_work(&world);
    let mut moved = 0u64;
    for tick in 0..ticks {
        let now = open_work(&world);
        if now != seen {
            seen = now;
            moved = tick;
        }
        let empty = now.iter().all(|&n| n == 0);
        let quiet = placed && (empty || tick - moved >= MONTH_TICKS);
        if let Some(phase) = phases.get(next) {
            if !placed {
                place(&mut world, phase, 0, at, &mut out, tick, true);
                placed = true;
            } else if quiet {
                wave += 1;
                if wave >= phase.waves() {
                    for e in phase.extras.iter().filter(|e| e.after_dig()) {
                        world.submit(e.command(at));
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
            world.submit(Command::MakeSiteItems {
                area: sim::Area::new(
                    at.offset(0, 0, fortplan::BAND_BOTTOM),
                    at.offset(fortplan::SIZE - 1, fortplan::SIZE - 1, 3),
                ),
            });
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
        let (sx, sy, sz) = world.map().size();
        world.submit(Command::MarkTrees {
            area: sim::Area::new(Pos::new(0, 0, 0), Pos::new(sx - 1, sy - 1, sz - 1)),
            on: true,
        });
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
        println!("      end: {}", b.stuck);
    }
    std::process::ExitCode::SUCCESS
}
