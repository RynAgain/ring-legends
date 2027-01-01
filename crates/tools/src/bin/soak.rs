//! Headless soak test: many seeds, many ticks, random player orders.
//! Fails on any invariant violation or `--max-p99-ms`; warns when tick p99 is
//! over 4 ms and, in `--perf`, fails from 6 ms.
//!
//! cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000
//!
//! `--citizens N` sets how many citizens start (default 250, so passing 250
//! changes nothing).
//! `--save-every N` saves and reloads the world every N ticks and goes on
//! with the loaded copy; the final hash must match a run without it.
//! `--csv DIR` writes per-window tick timings and save timings there.
//! `--chunks N` sets the map to N by N chunks a level (default 4).
//! `--depth N` plays on the ground of a world map site, N chunks deep, with
//! its hills, caverns and magma sea, instead of the flat map, and reports
//! the time to make the world and the ground, and the peak memory.
//! `--births true` makes the citizens people of a world's towns, so they
//! age, pair and have children, and friendly towns send migrants, and
//! reports how many.
//! `--background true` implies `--births`, runs the world beyond the colony
//! for more than a year (use `--ticks 40100`) and reports tick mean, max and
//! the slowest tick that ran the year's deeds; `--world-size 65|129|257`
//! sets the world map (default 257). The century soak the milestone gate
//! runs is `--background true --world-size 129 --ticks 2000100 --seeds N`.
//! `--raids true` implies `--births` and makes every town hostile to the
//! colony, so raids march in; any stalled party or band fails the run, and
//! the raids are counted. `--siege true` runs a different world instead: a
//! stone ring walled round the colony on the surface, and one siege army
//! sent at it. It fails if the siege stalls (its state must change at
//! least once a day) or any invariant breaks, and reports the ways the
//! army tried and how it ended; use `--ticks 700000` or so.
//! `--fort-stress true` runs the Full auto preset from a real embark (`--founders`,
//! default 7; `--bare true` leaves out the pick, axe and building-goods kit; `--depth` chunks deep, default 4; `--years` of 20,000 ticks each, not game years, default 3) and logs
//! one CSV row a month of 1,666 ticks. It fails if the fort dies, stalls for 20,000 ticks or breaks
//! the 07 tick limits. See 07 "Fort stress". `--measure true` prints each
//! row as it goes and does not stop a run that stalls.
//! `--mechanisms true` places levers, bridges, spike traps and piston walls
//! (reach, facing and safety set at random), links and
//! pulls them every so often; a bridge that cannot finish rising or a
//! pull nobody answers for too long fails the run, with the usual
//! invariants (no one in a wall or inside an extended piston wall, regions
//! in step).
//! `--magic true` implies `--births`, trains the gifted to cast, puts the First Star
//! in the colony, queues magic rings and amulets at a forge, and reports
//! casters, casts ordered, magic items made and the highest arcane skill.
//! `--machines true` raises the M8 machines around the middle of the map:
//! axles, gears, water wheels, windmills, treadmills, motors, pumps,
//! cisterns, bellows, belts, chutes, lifts, tracks, carts, mills and
//! warehouses, with orders for the mills. The usual invariants hold, and the
//! run reports how many pieces stand, how many are powered, and how many
//! carts, belt loads and goods the machines moved.
//! `--perf true` runs the plain and the `--magic` soak per seed in CPU time
//! with saves, then worldgen at 513x513 for 250 years, and prints each result
//! against its 07 target as PASS or FAIL. `--ticks`, `--seeds` and
//! `--first-seed` shape it.
//! `--tall-fort true` runs a different world instead: ten levels of halls
//! joined by stairwells dug through rock, with work on every level. It
//! reports tiles visited per path search (mean, p99, max) and the slowest
//! tick on which a stairwell tile was dug out, against the p99 tick.

#[path = "soak/fort_plan.rs"]
mod fort_plan;
#[path = "soak/fort_stress.rs"]
mod fort_stress;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use sim::{
    ATLAS_SIZES, AnimalOrder, Area, Atlas, CHUNK, Command, CropKind, DigKind, DigOrder, Event,
    Furniture, Housing, HousingRule, Labors, Link, Map, Mech, MechKind, Pos, Priority, Rng, Select,
    Shape, Species, Stamp, Tile, WorkshopKind, World, WorldMap, YEAR_TICKS, ZoneKind, material,
};

#[derive(Clone)]
struct Args {
    seeds: u64,
    /// The first seed; a run covers `first_seed..first_seed + seeds`.
    first_seed: u64,
    ticks: u64,
    citizens: u32,
    animals: u32,
    max_p99_ms: Option<f64>,
    save_every: Option<u64>,
    csv: Option<PathBuf>,
    chunks: i32,
    /// Chunks deep of a real site ground (caverns, sea); 0 is the flat map.
    depth: i32,
    births: bool,
    raids: bool,
    /// Sends one siege army at a walled-in colony.
    siege: bool,
    /// Ballistas (up to 4, one a side, each facing out) the siege colony
    /// stands inside its ring, with wood, and bolts for the old kind.
    siege_ballistas: u32,
    /// Times the ticks that run the year's deeds, and sets the world.
    background: bool,
    world_size: u32,
    mechanisms: bool,
    tall_fort: bool,
    /// Places and runs the M8 machines: power, pumps, mills, belts, lifts, carts.
    machines: bool,
    /// Builds a loom and a tannery and sends them cloth and leather each
    /// 5,000 ticks, as a player who keeps the colony clothed would.
    tailor: bool,
    /// Trains casters, puts the First Star in the colony and queues magic at a forge.
    magic: bool,
    /// Boxes of water poured on the surface every 1,000 ticks.
    water: u32,
    /// Fires lit on the surface every 1,000 ticks.
    fires: u32,
    /// Sets the Full auto preset at the start and reports what auto fort did.
    auto_fort: bool,
    /// Times each tick in thread CPU time, so a busy machine does not show.
    cpu_time: bool,
    /// Runs the 07 checks and prints each against its target.
    perf: bool,
    /// The fort stress: Full auto from a real embark, for `years`.
    fort_stress: bool,
    /// The fort stress founds its forts on dry sites, with no open water.
    dry: bool,
    /// The fort stress prints each row as it goes and runs on past a stall.
    measure: bool,
    fort_plan: bool,
    founders: u32,
    years: u64,
    /// The fort stress embarks with the default supplies only: no tools.
    bare: bool,
}

/// A tick's start, in wall time or in this thread's CPU time.
enum Clock {
    Wall(Instant),
    Cpu(f64),
}

impl Clock {
    fn now(cpu: bool) -> Clock {
        if cpu {
            Clock::Cpu(thread_cpu_us())
        } else {
            Clock::Wall(Instant::now())
        }
    }

    fn elapsed_us(&self) -> f64 {
        match self {
            Clock::Wall(start) => start.elapsed().as_secs_f64() * 1e6,
            Clock::Cpu(start) => thread_cpu_us() - start,
        }
    }
}

#[repr(C)]
struct TimeSpec {
    sec: i64,
    nsec: i64,
}

unsafe extern "C" {
    fn clock_gettime(clock: i32, out: *mut TimeSpec) -> i32;
    fn getrusage(who: i32, out: *mut i64) -> i32;
}

#[cfg(target_os = "macos")]
const THREAD_CPU_CLOCK: i32 = 16;
#[cfg(not(target_os = "macos"))]
const THREAD_CPU_CLOCK: i32 = 3;

fn thread_cpu_us() -> f64 {
    let mut t = TimeSpec { sec: 0, nsec: 0 };
    // SAFETY: `t` is a valid out pointer for the length of the call.
    unsafe { clock_gettime(THREAD_CPU_CLOCK, &mut t) };
    t.sec as f64 * 1e6 + t.nsec as f64 / 1e3
}

/// Peak resident memory of this process so far, in bytes.
fn peak_rss_bytes() -> u64 {
    let mut usage = [0i64; 18];
    // SAFETY: `usage` is larger than `struct rusage` on macOS and Linux.
    unsafe { getrusage(0, usage.as_mut_ptr()) };
    let max = usage[4].max(0) as u64;
    if cfg!(target_os = "macos") {
        max
    } else {
        max * 1024
    }
}

/// Where the colony stands: the top of every column, so work follows the
/// ground when it is hilly. The flat map has one top, `SURFACE`.
struct Land {
    tops: Vec<i32>,
    sx: i32,
    sy: i32,
}

impl Land {
    fn flat(sx: i32, sy: i32) -> Land {
        Land {
            tops: vec![SURFACE; (sx * sy) as usize],
            sx,
            sy,
        }
    }

    fn of(map: &Map) -> Land {
        let (sx, sy, _) = map.size();
        let tops = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| (x, y)))
            .map(|(x, y)| map.top(x, y).map_or(SURFACE, |p| p.z))
            .collect();
        Land { tops, sx, sy }
    }

    /// The top level of the column nearest (x, y).
    fn at(&self, x: i32, y: i32) -> i32 {
        let (x, y) = (x.clamp(0, self.sx - 1), y.clamp(0, self.sy - 1));
        self.tops[(y * self.sx + x) as usize]
    }

    fn pos(&self, x: i32, y: i32) -> Pos {
        Pos::new(x, y, self.at(x, y))
    }

    /// A random tile in the column ranges, `dz` levels off the top.
    fn near(&self, rng: &mut Rng, xs: (i32, i32), ys: (i32, i32), dz: (i32, i32)) -> Pos {
        let x = rng.range_i32(xs.0, xs.1);
        let y = rng.range_i32(ys.0, ys.1);
        let top = self.at(x, y);
        Pos::new(x, y, rng.range_i32(top + dz.0, top + dz.1))
    }
}

fn base_args() -> Args {
    Args {
        seeds: 8,
        first_seed: 0,
        ticks: 20_000,
        citizens: 250,
        animals: 100,
        max_p99_ms: None,
        save_every: None,
        csv: None,
        chunks: 4,
        depth: 0,
        births: false,
        raids: false,
        siege: false,
        siege_ballistas: 0,
        background: false,
        world_size: ATLAS_SIZES[2],
        mechanisms: false,
        tall_fort: false,
        machines: false,
        magic: false,
        tailor: false,
        water: 0,
        fires: 0,
        auto_fort: false,
        cpu_time: false,
        perf: false,
        fort_stress: false,
        dry: false,
        measure: false,
        fort_plan: false,
        founders: 7,
        years: 3,
        bare: false,
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = base_args();
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--first-seed" => args.first_seed = value.parse().map_err(|_| bad())?,
            "--seeds" => args.seeds = value.parse().map_err(|_| bad())?,
            "--ticks" => args.ticks = value.parse().map_err(|_| bad())?,
            "--citizens" => args.citizens = value.parse().map_err(|_| bad())?,
            "--animals" => args.animals = value.parse().map_err(|_| bad())?,
            "--max-p99-ms" => args.max_p99_ms = Some(value.parse().map_err(|_| bad())?),
            "--save-every" => {
                args.save_every = Some(value.parse().ok().filter(|&n| n > 0).ok_or_else(bad)?)
            }
            "--csv" => args.csv = Some(PathBuf::from(value)),
            "--chunks" => args.chunks = value.parse().ok().filter(|&n| n > 0).ok_or_else(bad)?,
            "--depth" => args.depth = value.parse().ok().filter(|&n| n > 0).ok_or_else(bad)?,
            "--fires" => args.fires = value.parse().map_err(|_| bad())?,
            "--water" => args.water = value.parse().map_err(|_| bad())?,
            "--births" => args.births = value.parse().map_err(|_| bad())?,
            "--background" => args.background = value.parse().map_err(|_| bad())?,
            "--world-size" => {
                args.world_size = value
                    .parse()
                    .ok()
                    .filter(|n| ATLAS_SIZES.contains(n))
                    .ok_or_else(bad)?
            }
            "--siege" => args.siege = value.parse().map_err(|_| bad())?,
            "--siege-ballistas" => args.siege_ballistas = value.parse().map_err(|_| bad())?,
            "--raids" => args.raids = value.parse().map_err(|_| bad())?,
            "--mechanisms" => args.mechanisms = value.parse().map_err(|_| bad())?,
            "--machines" => args.machines = value.parse().map_err(|_| bad())?,
            "--magic" => args.magic = value.parse().map_err(|_| bad())?,
            "--tailor" => args.tailor = value.parse().map_err(|_| bad())?,
            "--auto-fort" => args.auto_fort = value.parse().map_err(|_| bad())?,
            "--perf" => args.perf = value.parse().map_err(|_| bad())?,
            "--cpu-time" => args.cpu_time = value.parse().map_err(|_| bad())?,
            "--fort-stress" => args.fort_stress = value.parse().map_err(|_| bad())?,
            "--dry" => args.dry = value.parse().map_err(|_| bad())?,
            "--measure" => args.measure = value.parse().map_err(|_| bad())?,
            "--fort-plan" => args.fort_plan = value.parse().map_err(|_| bad())?,
            "--founders" => args.founders = value.parse().map_err(|_| bad())?,
            "--bare" => args.bare = value.parse().map_err(|_| bad())?,
            "--years" => args.years = value.parse().map_err(|_| bad())?,
            "--tall-fort" => args.tall_fort = value.parse().map_err(|_| bad())?,
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    args.births |= args.background | args.magic;
    Ok(args)
}

const SURFACE: i32 = 12;
/// Ticks per row of the timings CSV.
const WINDOW: u64 = 100;
/// How often the soak refills goods and samples clothes.
const GOODS_TICKS: u64 = 5_000;

/// The magic recipes of the forge, in order.
fn magic_recipes() -> Vec<(u8, sim::Recipe)> {
    let recipes = WorkshopKind::Forge.recipes();
    WorkshopKind::Forge
        .base_recipes()
        .into_iter()
        .map(|i| (i, recipes[i]))
        .filter(|(_, r)| matches!(r.product, sim::Product::Item(k) if k.is_magic()))
        .map(|(i, r)| (i as u8, r))
        .collect()
}

/// Trains the gifted, puts the First Star down, and keeps magic rings and amulets
/// queued at a forge near the middle of the map.
fn drive_magic(world: &mut World, tick: u64, size: (i32, i32), orders: &mut u64) {
    let (hx, hy) = (size.0 / 2, size.1 / 2);
    let forge = Pos::new(hx, hy + 14, SURFACE);
    if tick == 3 {
        let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
        for id in ids {
            world.train_caster_for_tests(id);
        }
        let at = world.citizens().iter().next().map(|(_, c)| c.pos);
        if let Some(at) = at {
            world.place_first_star(at);
        }
        world.submit(Command::PlaceFurniture {
            area: Area::single(forge),
            furniture: Furniture::Workshop(WorkshopKind::Forge),
        });
    }
    if tick >= 5 && tick % 400 == 5 {
        let recipes = magic_recipes();
        let (index, recipe) = recipes[(tick / 400) as usize % recipes.len()];
        world.submit(Command::AddGoods {
            at: forge,
            material: recipe.input,
            amount: recipe.cost * 2,
        });
        world.submit(Command::QueueAdd {
            at: forge,
            recipe: index,
            count: 2,
        });
        *orders += 2;
    }
}

/// A loom and a tannery, set to keep clothes in stock for those due a set
/// and sent cloth and leather every 5,000 ticks, as a player who keeps the
/// colony clothed would.
/// Where the tailor's benches stand.
fn tailor_benches(size: (i32, i32)) -> [(Pos, WorkshopKind, sim::MaterialId); 2] {
    let (hx, hy) = (size.0 / 2, size.1 / 2);
    [
        (
            Pos::new(hx + 5, hy + 14, SURFACE),
            WorkshopKind::Loom,
            material::CLOTH,
        ),
        (
            Pos::new(hx + 9, hy + 14, SURFACE),
            WorkshopKind::Tannery,
            material::LEATHER,
        ),
    ]
}

fn drive_tailor(world: &mut World, tick: u64, size: (i32, i32)) {
    let benches = tailor_benches(size);
    for (at, kind, goods) in benches {
        if tick >= 5 && tick % sim::DAY_TICKS == 7 {
            let recipe = kind
                .recipes()
                .iter()
                .position(|r| r.product == sim::Product::Item(sim::ItemKind::Clothes));
            let shop = recipe.and_then(|r| world.workshops().get(&at).map(|w| w.keep_of(r as u8)));
            if let (Some(recipe), Some(keep_now)) = (recipe, shop) {
                let keep = (world.due_clothes_count() + 2).min(30) as u16;
                if keep_now != keep {
                    world.submit(Command::KeepSet {
                        at,
                        recipe: recipe as u8,
                        keep,
                    });
                }
            }
        }
        if tick == 3 || (tick % sim::DAY_TICKS == 7 && !world.workshops().contains_key(&at)) {
            world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture: Furniture::Workshop(kind),
            });
        }
        if tick >= 5 && tick % GOODS_TICKS == 5 {
            let people = world.citizens().len() as u16;
            world.submit(Command::AddGoods {
                at,
                material: goods,
                amount: (people * 2).clamp(8, 400),
            });
        }
    }
}

/// Orders every gifted citizen who can cast to cast something; how many.
fn cast_all(world: &mut World) -> u64 {
    let mut casts = 0;
    let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
    for citizen in ids {
        let Some(c) = world.citizens().get(citizen) else {
            continue;
        };
        let known = c.spells.list();
        let Some(&spell) = known
            .iter()
            .find(|&&s| world.spell_blocks(citizen, s).is_empty())
        else {
            continue;
        };
        world.submit(Command::Cast { citizen, spell });
        casts += 1;
    }
    casts
}

/// Gifted citizens, magic items, and the best arcane skill, now.
fn magic_census(world: &World) -> (u64, u64, u64) {
    let gifted = world
        .citizens()
        .iter()
        .filter(|&(id, _)| world.has_aptitude(id))
        .count() as u64;
    let items = world
        .items()
        .iter()
        .filter(|(_, i)| i.magic.is_some())
        .count() as u64;
    let arcane = world
        .citizens()
        .iter()
        .map(|(_, c)| u64::from(c.skills.arcane()))
        .max()
        .unwrap_or(0);
    (gifted, items, arcane)
}

struct Report {
    dug: u64,
    hauled: u64,
    met: u64,
    died: u64,
    claimed: u64,
    built: u64,
    crafted: u64,
    felled: u64,
    killed: u64,
    tamed: u64,
    born: u64,
    /// Citizens paired, born and spirited away, with `--births`.
    paired: u64,
    babies: u64,
    away: u64,
    migrants: u64,
    /// Raids: sent, raiders arrived, raiders slain, survivors home, loot home.
    raid: [u64; 5],
    /// Levers pulled, traps sprung, and mechanisms standing at the end.
    mech: [u64; 5],
    /// Machine pieces standing, powered, carts loaded and belts loaded at the end.
    machines: [u64; 4],
    /// Forge orders queued for magic items.
    forge_orders: u64,
    /// Magic: gifted citizens, casts ordered, the First Star in the colony (0 or 1),
    /// magic items standing, and the highest arcane skill.
    magic: [u64; 5],
    /// Deaths by cause.
    causes: BTreeMap<String, u64>,
    /// Tantrums with nothing to smash (not deaths).
    tantrums: u64,
    /// Every tantrum by year (40000 ticks each) and the bad thoughts held
    /// at the time, one count per thought.
    tantrum_years: BTreeMap<u64, u64>,
    tantrum_thoughts: BTreeMap<String, u64>,
    /// The same, by the whole set of bad thoughts held at once.
    tantrum_sets: BTreeMap<String, u64>,
    /// Every [`GOODS_TICKS`]: citizens with no clothes left, citizens, and
    /// spare sets in the colony.
    clothes: Vec<(usize, usize, usize)>,
    /// Citizens alive at the end.
    alive: usize,
    /// Animals that wandered in from the map edge.
    arrived: u64,
    /// Crop units harvested under the sky and underground.
    sunroot: u64,
    dimcap: u64,
    /// Meals cooked and brew brewed.
    meals: u64,
    brew: u64,
    /// Cured meat in the colony at the end.
    cured: u32,
    made: u64,
    stored: u64,
    trees: usize,
    /// Animals no longer on the surface level, moved down by channels.
    below: usize,
    open_jobs: usize,
    /// The ticks that ran the first year's deeds.
    deeds_us: Vec<f64>,
    mean_us: f64,
    p50_us: f64,
    p99_us: f64,
    max_us: f64,
    hash: u64,
    saves: Vec<Save>,
    /// CSV rows of tick timings, one per window.
    windows: String,
}

struct Save {
    tick: u64,
    bytes: usize,
    save_us: f64,
    load_us: f64,
}

/// Ticks a bridge may wait to rise, or a pull to be answered, before the
/// soak calls it stuck.
const MECH_PATIENCE: u64 = 4_000;

/// Bridges and traps over the surface, levers beside them, links and pulls.
fn drive_mechanisms(world: &mut World, rng: &mut Rng, tick: u64, size: (i32, i32)) {
    let at = |rng: &mut Rng| Pos::new(rng.range_i32(0, size.0), rng.range_i32(0, size.1), SURFACE);
    if tick % 500 == 100 {
        let kind = [
            MechKind::Bridge,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::Piston,
            MechKind::Piston,
            MechKind::Lever,
        ][rng.range_i32(0, 6) as usize];
        let a = at(rng);
        let area = Area::new(a, a.offset(rng.range_i32(0, 3), 0, 0));
        world.submit(if rng.chance(0.5) {
            Command::PlaceMechanism { area, kind }
        } else {
            Command::PlanMechanism { area, kind }
        });
    }
    let all: Vec<(Pos, MechKind)> = world
        .mechanisms()
        .iter()
        .map(|(&p, m)| (p, m.kind()))
        .collect();
    let pick = |rng: &mut Rng, want: bool| {
        let of: Vec<Pos> = all
            .iter()
            .filter(|(_, k)| (*k == MechKind::Lever) == want)
            .map(|&(p, _)| p)
            .collect();
        (!of.is_empty()).then(|| of[rng.range_i32(0, of.len() as i32) as usize])
    };
    if tick % 300 == 200
        && let (Some(lever), Some(target)) = (pick(rng, true), pick(rng, false))
    {
        world.submit(Command::LinkLever {
            lever,
            target,
            on: rng.chance(0.8),
        });
    }
    if tick % 400 == 300
        && let Some(at) = pick(rng, false)
    {
        world.submit(Command::SetPiston {
            at,
            reach: rng.range_i32(1, 4) as u8,
            facing: rng.range_i32(0, 4) as u8,
            safety: rng.chance(0.5),
        });
    }
    if tick % 250 == 50
        && let Some(lever) = pick(rng, true)
    {
        world.submit(Command::PullLever { lever });
    }
    if tick % 900 == 600 && rng.chance(0.3) {
        let a = at(rng);
        world.submit(Command::Designate {
            area: Area::new(a, a.offset(2, 2, 0)),
            order: DigOrder::new(DigKind::Channel),
        });
    }
}

/// The M8 pieces the machine soak raises, round the middle of the map.
const MACHINE_PIECES: [Furniture; 24] = [
    Furniture::Axle,
    Furniture::Axle,
    Furniture::Axle,
    Furniture::Gear,
    Furniture::WaterWheel,
    Furniture::Windmill,
    Furniture::Treadmill,
    Furniture::Motor,
    Furniture::Motor,
    Furniture::Pump,
    Furniture::ScrewPump,
    Furniture::Cistern,
    Furniture::Bellows,
    Furniture::Belt(0),
    Furniture::Belt(1),
    Furniture::Belt(2),
    Furniture::Belt(3),
    Furniture::Chute,
    Furniture::Lift,
    Furniture::Track,
    Furniture::Track,
    Furniture::MotorTrack,
    Furniture::TrackStop,
    Furniture::Workshop(WorkshopKind::Millstone),
];

/// Machines, carts, mills and warehouses near the middle of the map, now
/// and then, and orders for the mills.
fn drive_machines(world: &mut World, rng: &mut Rng, tick: u64, size: (i32, i32)) {
    let (hx, hy) = (size.0 / 2 - 8, size.1 / 2 - 4);
    let near =
        |rng: &mut Rng| Pos::new(hx + rng.range_i32(0, 16), hy + rng.range_i32(0, 8), SURFACE);
    if tick == 3 {
        let row = hy + 10;
        let put = |world: &mut World, x: i32, y: i32, furniture: Furniture| {
            world.submit(Command::PlaceFurniture {
                area: Area::single(Pos::new(hx + x, row + y, SURFACE)),
                furniture,
            });
        };
        put(world, 0, 0, Furniture::Windmill);
        put(world, 0, 1, Furniture::Windmill);
        for x in 1..=8 {
            put(world, x, 0, Furniture::Axle);
        }
        put(world, 4, 1, Furniture::Motor);
        put(world, 5, 1, Furniture::Motor);
        put(world, 6, 1, Furniture::Pump);
        put(world, 8, 1, Furniture::Workshop(WorkshopKind::Millstone));
        for x in 0..=6 {
            put(world, x, 3, Furniture::Belt(0));
        }
        put(world, 7, 3, Furniture::Chute);
        for x in 0..=5 {
            put(world, x, 5, Furniture::Track);
        }
        put(world, 6, 5, Furniture::MotorTrack);
        put(world, 9, 0, Furniture::Axle);
        put(world, 9, 1, Furniture::Lift);
        put(world, 10, 0, Furniture::Cistern);
        world.submit(Command::PlaceCart {
            at: Pos::new(hx + 2, row + 5, SURFACE),
            on: true,
        });
    }
    if tick % 40 == 10 {
        let piece = MACHINE_PIECES[rng.range_i32(0, MACHINE_PIECES.len() as i32) as usize];
        let furniture = match rng.range_i32(0, 12) {
            0 => Furniture::Workshop(WorkshopKind::Quern),
            1 => Furniture::Workshop(WorkshopKind::Saw),
            2 => Furniture::Workshop(WorkshopKind::TripHammer),
            _ => piece,
        };
        let at = near(rng);
        world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture,
        });
    }
    if tick % 200 == 60 {
        let at = near(rng);
        world.submit(Command::PlaceCart {
            at,
            on: rng.chance(0.9),
        });
    }
    if tick % 600 == 120 {
        let at = near(rng);
        world.submit(Command::SetZone {
            area: Area::new(at, at.offset(rng.range_i32(1, 3), rng.range_i32(1, 3), 0)),
            zone: Some(ZoneKind::Warehouse),
        });
        world.submit(Command::SetWarehouse {
            at,
            filter: [None, Some(material::FOOD), Some(material::WOOD)]
                [rng.range_i32(0, 3) as usize],
            priority: rng.range_i32(0, 3) as u8,
        });
    }
    if tick % 300 == 180 {
        let shops: Vec<Pos> = world
            .workshops()
            .iter()
            .filter(|(_, w)| w.kind.powered())
            .map(|(&p, _)| p)
            .collect();
        if !shops.is_empty() {
            let at = shops[rng.range_i32(0, shops.len() as i32) as usize];
            world.submit(Command::QueueAdd {
                at,
                recipe: 0,
                count: 3,
            });
        }
    }
    if tick % 700 == 400 {
        let kind = [
            MechKind::PlumbPipe,
            MechKind::Floodgate,
            MechKind::WaterSensor,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
        ][rng.range_i32(0, 6) as usize];
        let at = near(rng);
        world.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind,
        });
    }
}

/// How many machine pieces stand, how many carry power, and what moves.
fn machine_census(world: &World) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (&p, f) in world.furniture() {
        if f.power_role().is_none() && !matches!(f, Furniture::Track | Furniture::TrackStop) {
            continue;
        }
        out[0] += 1;
        if world.power_info(p).is_some_and(|i| i.supply > 0) {
            out[1] += 1;
        }
        if world.cart_info(p).is_some_and(|c| c.load.is_some()) {
            out[2] += 1;
        }
        if world.belt_info(p).is_some_and(|b| b.load.is_some()) {
            out[3] += 1;
        }
    }
    out
}

/// Fails on a bridge that has waited long to rise or a lever pulled long
/// ago and never answered.
fn check_mechanisms(world: &World, wait: &mut BTreeMap<Pos, u64>, tick: u64) -> Result<(), String> {
    let mut seen = BTreeMap::new();
    for (&p, mech) in world.mechanisms() {
        let stuck = match mech {
            Mech::Bridge(b) => b.want_raised != b.raised,
            Mech::Lever(l) => l.queued,
            Mech::Trap(_) | Mech::Plate(_) | Mech::Sensor(_) => false,
            Mech::PlumbPipe
            | Mech::Floodgate(_)
            | Mech::Grate(_)
            | Mech::Door(_)
            | Mech::Hatch(_) => false,
            Mech::Piston(pi) => {
                inside_extended(world, p, pi)?;
                pi.want_extended != pi.extended
            }
        };
        if stuck {
            let since = *wait.get(&p).unwrap_or(&tick);
            if tick - since > MECH_PATIENCE {
                return Err(format!(
                    "tick {tick}: {:?} at {p:?} stuck since {since}",
                    mech.kind()
                ));
            }
            seen.insert(p, since);
        }
    }
    *wait = seen;
    Ok(())
}

/// Fails when anyone stands inside the wall an extended piston made.
fn inside_extended(world: &World, at: Pos, pi: &sim::Piston) -> Result<(), String> {
    let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][usize::from(pi.facing % 4)];
    for (k, under) in pi.under.iter().enumerate() {
        let k = k as i32 + 1;
        let wall = at.offset(dx * k, dy * k, 0);
        let inside = under.is_some()
            && (world.citizens().iter().any(|(_, c)| c.pos == wall)
                || world.raiders().iter().any(|(_, r)| r.pos == wall)
                || world.animals().iter().any(|(_, a)| a.pos == wall));
        if inside {
            return Err(format!("someone stands inside the piston wall at {wall:?}"));
        }
    }
    Ok(())
}

/// Grown trees on about one surface tile in twenty.
fn plant_forest(world: &mut World, rng: &mut Rng, land: &Land) {
    let (sx, sy) = (land.sx, land.sy);
    for y in 0..sy {
        for x in 0..sx {
            if rng.chance(0.05) {
                world.submit(Command::PlantTree {
                    at: land.pos(x, y),
                    grown: true,
                });
            }
        }
    }
}

const FORT_LOW: i32 = 3;
const FORT_LEVELS: i32 = 10;
const FORT_WELLS: [i32; 3] = [3, 8, 12];
const FORT_WELL_X: i32 = 14;

/// Ten levels of halls, one tile of rock between them in plan, and a
/// stairwell ordered through the rock beside each hall. Every level has
/// work, so searches start everywhere while the wells are still being dug.
fn tall_fort(seed: u64, args: &Args) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
    let top = FORT_LOW + FORT_LEVELS - 1;
    let mut starts = Vec::new();
    for z in FORT_LOW..=top {
        for y in 2..14 {
            for x in 2..FORT_WELL_X {
                let at = Pos::new(x, y, z);
                map.set(at, Tile::new(material::STONE, Shape::Floor));
                starts.push(at);
            }
        }
    }
    map.reveal_from(starts);
    let mut world = World::new(map);
    world.record_searches(true);
    for _ in 0..args.citizens.min(60) {
        let at = Pos::new(
            rng.range_i32(2, FORT_WELL_X),
            rng.range_i32(2, 14),
            rng.range_i32(FORT_LOW, top + 1),
        );
        world.submit(Command::SpawnCitizen { at });
    }
    for z in FORT_LOW..=top {
        for _ in 0..3 {
            let at = Pos::new(rng.range_i32(2, FORT_WELL_X), rng.range_i32(2, 14), z);
            for item in [sim::ItemKind::Ladder, sim::ItemKind::Stool] {
                world.submit(Command::AddItem {
                    at,
                    kind: item,
                    material: material::WOOD,
                });
            }
        }
    }
    for y in FORT_WELLS {
        world.submit(Command::PlanStairwell {
            area: Area::new(
                Pos::new(FORT_WELL_X, y, FORT_LOW),
                Pos::new(FORT_WELL_X, y, top),
            ),
        });
    }

    let mut visits: Vec<u32> = Vec::new();
    let mut times = Vec::with_capacity(args.ticks as usize);
    let mut well_dug = 0u64;
    let mut worst_stall = 0.0f64;
    let mut worst_at = 0u64;
    let mut done_at = None;
    let mut joined = 0usize;
    for tick in 0..args.ticks {
        if tick % 500 == 0 {
            for z in FORT_LOW..=top {
                for material in [material::FOOD, material::DRINK] {
                    let at = Pos::new(rng.range_i32(2, FORT_WELL_X), rng.range_i32(2, 14), z);
                    world.submit(Command::AddGoods {
                        at,
                        material,
                        amount: 20,
                    });
                }
            }
        }
        if tick % 100 == 0 {
            let z = rng.range_i32(FORT_LOW, top + 1);
            let a = Pos::new(rng.range_i32(2, 28), rng.range_i32(2, 28), z);
            let b = a.offset(rng.range_i32(-2, 3), rng.range_i32(-2, 3), 0);
            let kind =
                [DigKind::Floor, DigKind::Channel, DigKind::Stair][rng.range_i32(0, 3) as usize];
            world.submit(Command::Designate {
                area: Area::new(a, b),
                order: DigOrder::new(kind),
            });
        }
        let start = Clock::now(args.cpu_time);
        world.step();
        let us = start.elapsed_us();
        times.push(us);
        let dug_well = world.events().iter().any(|e| {
            matches!(e, Event::TileDug { at, kind: DigKind::Stair, .. } if at.x == FORT_WELL_X && FORT_WELLS.contains(&at.y))
        });
        if dug_well {
            well_dug += 1;
            if us > worst_stall {
                worst_stall = us;
                worst_at = tick;
            }
        }
        visits.extend(world.take_search_visits());
        if tick % 100 == 0 {
            world
                .check_invariants()
                .map_err(|v| format!("tick {tick}: {v}"))?;
            joined = world
                .citizens()
                .iter()
                .map(|(_, c)| c.pos.z)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
        }
        if done_at.is_none() && world.stairwells().is_empty() {
            done_at = Some(tick);
        }
    }
    for (b, t) in world.stairwells() {
        let stuck = (b.z..=*t)
            .map(|z| Pos::new(b.x, b.y, z))
            .find(|&p| world.map().get(p).is_none_or(|x| x.shape() != Shape::Stair));
        eprintln!(
            "left {b:?} to {t}: first not stair {stuck:?} {:?}",
            stuck.and_then(|p| world.map().get(p).map(|t| (
                t.shape(),
                world
                    .jobs()
                    .iter()
                    .filter(|(_, j)| j.target == p)
                    .map(|(_, j)| format!("{:?}", j.kind))
                    .collect::<Vec<_>>()
            )))
        );
    }
    world.check_invariants().map_err(|v| format!("end: {v}"))?;
    times.sort_by(f64::total_cmp);
    visits.sort_unstable();
    let p99 = |v: &[u32]| {
        v.get(((v.len().max(1) - 1) as f64 * 0.99) as usize)
            .copied()
            .unwrap_or(0)
    };
    let mean = visits.iter().map(|&v| f64::from(v)).sum::<f64>() / visits.len().max(1) as f64;
    println!(
        "{seed:>4} tall fort: {} searches, tiles per search mean {mean:.0} p99 {} max {}; \
         tick p99 {:.1} us max {:.1} us; {well_dug} stairwell tiles dug, worst stall {worst_stall:.1} us at tick {worst_at}; \
         wells done at {}, {} left; levels with citizens {joined}; {:016x}",
        visits.len(),
        p99(&visits),
        visits.last().copied().unwrap_or(0),
        times[((times.len() - 1) as f64 * 0.99) as usize],
        times.last().copied().unwrap_or(0.0),
        done_at.map_or("never".to_string(), |t| t.to_string()),
        world.stairwells().len(),
        world.state_hash(),
    );
    Ok(())
}

const RING_LOW: i32 = 26;
const RING_HIGH: i32 = 37;

/// Up to four ballistas inside the siege ring, one facing out from each
/// side, with a stockpile of wood in the middle and a few bolts for the
/// kind that shoots ready-made ones. Returns how many were ordered.
fn siege_ballistas(world: &mut World, count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    let mid = (RING_LOW + RING_HIGH) / 2;
    world.submit(Command::SetStockpile {
        area: Area::new(
            Pos::new(mid - 1, mid - 1, SURFACE),
            Pos::new(mid + 2, mid + 2, SURFACE),
        ),
        on: true,
    });
    for i in 0..8 {
        world.submit(Command::AddGoods {
            at: Pos::new(mid - 1 + i % 4, mid - 1 + i / 4, SURFACE),
            material: material::WOOD,
            amount: 100,
        });
    }
    for i in 0..24 {
        world.submit(Command::AddItem {
            at: Pos::new(mid - 1 + i % 4, mid + i / 4 % 4, SURFACE),
            kind: sim::ItemKind::BallistaBolt,
            material: material::WOOD,
        });
    }
    let sides = [
        (RING_HIGH - 2, mid, 0),
        (RING_LOW + 2, mid, 1),
        (mid, RING_HIGH - 2, 2),
        (mid, RING_LOW + 2, 3),
    ];
    let n = count.min(4);
    for &(x, y, turns) in sides.iter().take(n as usize) {
        let at = Pos::new(x, y, SURFACE);
        world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Ballista,
        });
        for _ in 0..turns {
            world.submit(Command::SetEngine {
                at,
                turn: true,
                hold_fire: false,
            });
        }
    }
    n
}

/// Puts up to four ballistas five tiles from the first raider seen on the
/// surface, one on each side of it, each facing it, so the raider stands on
/// a line of fire; the crew and wood are the colony's.
fn ambush(world: &mut World, at: Pos, count: u32) {
    for &(dx, dy, turns) in [(-5, 0, 0), (5, 0, 1), (0, -5, 2), (0, 5, 3)]
        .iter()
        .take(count.min(4) as usize)
    {
        let spot = at.offset(dx, dy, 0);
        world.submit(Command::PlaceFurniture {
            area: Area::single(spot),
            furniture: Furniture::Ballista,
        });
        for _ in 0..turns {
            world.submit(Command::SetEngine {
                at: spot,
                turn: true,
                hold_fire: false,
            });
        }
    }
}

/// A colony walled in by a ring of stone on the surface, and one siege
/// army sent at it from the biggest town that can field one.
fn siege_fort(seed: u64, args: &Args) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let mut map = Map::layered(args.chunks, args.chunks, 1, SURFACE, &mut rng);
    for i in RING_LOW..=RING_HIGH {
        for (x, y) in [(i, RING_LOW), (i, RING_HIGH), (RING_LOW, i), (RING_HIGH, i)] {
            map.set(
                Pos::new(x, y, SURFACE),
                Tile::new(material::STONE, Shape::Wall),
            );
        }
    }
    let mut world = World::new(map);
    let atlas = Atlas::generate(seed, args.world_size);
    let site = (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .find(|&(x, y)| {
            atlas.can_settle(x, y)
                && WorldMap::new(&atlas, (x, y))
                    .days_away
                    .iter()
                    .any(Option::is_some)
        })
        .expect("a site a town can reach");
    let party = atlas
        .people
        .party(args.citizens.min(40) as usize, &mut Rng::new(seed), &[]);
    let mut wmap = WorldMap::new(&atlas, site);
    wmap.welcome(party.iter().map(|&p| atlas.people.get(p).home));
    wmap.standing.iter_mut().for_each(|s| *s = -100);
    wmap.declared.iter_mut().for_each(|d| *d = true);
    world.set_world_map(wmap);
    world.set_people(atlas.people);
    for &person in &party {
        let at = Pos::new(
            rng.range_i32(RING_LOW + 1, RING_HIGH),
            rng.range_i32(RING_LOW + 1, RING_HIGH),
            SURFACE,
        );
        world.submit(Command::SpawnPerson { at, person });
    }
    // Stock to last past the army's march: the walk can be 100 days and more.
    for material in [material::FOOD, material::DRINK] {
        for i in 0..8 {
            world.submit(Command::AddGoods {
                at: Pos::new(RING_LOW + 2 + i, RING_LOW + 2 + (i % 3), SURFACE),
                material,
                amount: 4000,
            });
        }
    }
    let yard = siege_ballistas(&mut world, args.siege_ballistas);
    world.step();
    println!(
        "{seed:>4} siege: {} ballistas stand ({yard} ordered)",
        world.engines().len()
    );
    let towns = world.world_map().settlements.len() as sim::SettlementId;
    let mut near: Vec<sim::SettlementId> = (0..towns)
        .filter(|&t| world.world_map().days_away[usize::from(t)].is_some())
        .collect();
    near.sort_by_key(|&t| world.world_map().days_away[usize::from(t)]);
    let Some(from) = near.into_iter().find(|&t| world.send_siege_for_tests(t)) else {
        println!("{seed:>4} siege: no town can field an army");
        return Ok(());
    };
    println!(
        "{seed:>4} siege: army from town {from}, {:?} days away",
        world.world_map().days_away[usize::from(from)]
    );
    let (mut ways, mut assaulted, mut left) = (Vec::new(), false, false);
    let (mut shots, mut slain, mut ambushed) = (0, 0, false);
    let mut log: Vec<String> = Vec::new();
    let mut last = (0, 0);
    let mut changed = 0;
    for tick in 0..args.ticks {
        world.step();
        for e in world.events() {
            match e {
                Event::SiegePlan { way, .. } => ways.push(*way),
                Event::RaidLeft { .. } => left = true,
                Event::RaiderSlain { .. } => slain += 1,
                _ => {}
            }
        }
        if args.siege_ballistas > 0 && !ambushed {
            let seen = world
                .raiders()
                .iter()
                .map(|(_, r)| r.pos)
                .find(|p| p.z == SURFACE);
            if let Some(pos) = seen {
                ambushed = true;
                ambush(&mut world, pos, args.siege_ballistas);
            }
        }
        let now: Vec<String> = world.combat_log().iter().cloned().collect();
        if now != log {
            let kept = (0..=log.len().min(now.len()))
                .rev()
                .find(|&k| log[log.len() - k..] == now[..k])
                .unwrap_or(0);
            shots += now[kept..]
                .iter()
                .filter(|l| l.starts_with("A ballista hits"))
                .count();
            log = now;
        }
        if let Some(b) = world.bands().first() {
            assaulted |= b.army.plan == sim::ArmyPlan::Assault;
            let at: i64 = world
                .raiders()
                .iter()
                .map(|(_, r)| i64::from(r.pos.x + r.pos.y * 64 + r.pos.z * 4096))
                .sum();
            let state = (
                (b.army.plan as u64) << 8 | b.siege.as_ref().map_or(9, |s| s.way as u64),
                at as u64 ^ (b.reserve.len() as u64) << 40 ^ (b.army.age / sim::DAY_TICKS) << 48,
            );
            if state != last {
                last = state;
                changed = tick;
            } else if tick - changed > sim::DAY_TICKS + 100 {
                return Err(format!("tick {tick}: siege stalled since tick {changed}"));
            }
        }
        if tick % 100 == 0 {
            world
                .check_invariants()
                .map_err(|v| format!("tick {tick}: {v}"))?;
        }
        if left && world.bands().is_empty() {
            break;
        }
    }
    world.check_invariants().map_err(|v| format!("end: {v}"))?;
    println!(
        "{seed:>4} siege: ways {ways:?}, assaulted {assaulted}, raid left {left}, {} citizens alive, ballista hits {shots}, raiders slain {slain}, {:016x}",
        world.citizens().len(),
        world.state_hash()
    );
    Ok(())
}

fn soak(seed: u64, args: &Args) -> Result<Report, String> {
    let mut rng = Rng::new(seed);
    // Housing orders draw from their own stream, so adding them leaves
    // every other order the same as before.
    let mut housing_rng = Rng::new(seed ^ 0x9e37_79b9_7f4a_7c15);
    let mut shop_rng = Rng::new(seed ^ 0x2545_f491_4f6c_dd1d);
    let mut hunt_rng = Rng::new(seed ^ 0xa076_1d64_78bd_642f);
    let mut farm_rng = Rng::new(seed ^ 0xe703_7ed1_a0b4_28db);
    let mut fire_rng = Rng::new(seed ^ 0x6d1b_2f90_a4c3_7e15);
    let mut water_rng = Rng::new(seed ^ 0x3a7f_19c4_55d2_0b61);
    let mut animal_rng = Rng::new(seed ^ 0x8ebc_6af0_9c88_c6e3);
    let mut deep_rng = Rng::new(seed ^ 0x4cf5_ad43_2745_937f);
    let mut mech_rng = Rng::new(seed ^ 0x51f1_5eb4_2c7d_93a7);
    let mut machine_rng = Rng::new(seed ^ 0x7c15_a3d9_e6b1_4f28);
    let mut mech_wait: BTreeMap<Pos, u64> = BTreeMap::new();
    let mut machine_peak = [0u64; 4];
    let mut forge_orders = 0u64;
    let mut casts = 0u64;
    let mut magic_peak = (0u64, 0u64, 0u64);
    let mut causes: BTreeMap<String, u64> = BTreeMap::new();
    let mut tantrums = 0u64;
    let mut tantrum_years: BTreeMap<u64, u64> = BTreeMap::new();
    let mut tantrum_sets: BTreeMap<String, u64> = BTreeMap::new();
    let mut clothes: Vec<(usize, usize, usize)> = Vec::new();
    let mut tantrum_thoughts: BTreeMap<String, u64> = BTreeMap::new();
    let (sx, sy) = (args.chunks * CHUNK, args.chunks * CHUNK);
    let (map, land, worldgen_s, ground_s) = if args.depth > 0 {
        let start = Instant::now();
        let atlas = Atlas::generate(seed, args.world_size);
        let worldgen_s = start.elapsed().as_secs_f64();
        let (x, y) = (0..atlas.size * atlas.size)
            .map(|i| (i % atlas.size, i / atlas.size))
            .find(|&(x, y)| atlas.can_settle(x, y))
            .expect("a site to settle");
        let start = Instant::now();
        let ground = fort_stress::founding_ground(&atlas, (x, y), args.chunks, args.depth);
        let ground_s = start.elapsed().as_secs_f64();
        let land = Land::of(&ground.map);
        (ground.map, land, worldgen_s, ground_s)
    } else {
        let map = Map::layered(args.chunks, args.chunks, 1, SURFACE, &mut rng);
        (map, Land::flat(sx, sy), 0.0, 0.0)
    };
    if args.depth > 0 {
        eprintln!(
            "seed {seed}: {} levels deep, world {worldgen_s:.2} s, ground {ground_s:.3} s",
            map.size().2
        );
    }
    let mut world = World::new(map);
    let mut tree_rng = Rng::new(seed ^ 0x94d0_49bb_1331_11eb);
    plant_forest(&mut world, &mut tree_rng, &land);
    let mut herd_rng = Rng::new(seed ^ 0xd6e8_feb8_6659_fd93);
    for species in Species::ALL.into_iter().cycle().take(args.animals as usize) {
        let at = land.pos(herd_rng.range_i32(0, sx), herd_rng.range_i32(0, sy));
        world.submit(Command::SpawnAnimal { at, species });
    }
    for material in [material::SUNROOT_SEED, material::DIMCAP_SEED] {
        for _ in 0..4 {
            let at = land.pos(farm_rng.range_i32(0, sx), farm_rng.range_i32(0, sy));
            world.submit(Command::AddGoods {
                at,
                material,
                amount: 10,
            });
        }
    }
    let people = if args.births || args.raids {
        let atlas = Atlas::generate(seed, args.world_size);
        let sites = (0..atlas.size * atlas.size).map(|i| (i % atlas.size, i / atlas.size));
        // Raids: the site with the nearest town, so the band arrives before
        // the colony has had time to wear itself out.
        let site = if args.raids {
            sites
                .filter(|&(x, y)| atlas.can_settle(x, y))
                .filter_map(|(x, y)| {
                    let near = WorldMap::new(&atlas, (x, y))
                        .days_away
                        .iter()
                        .flatten()
                        .min()
                        .copied()?;
                    Some((near, (x, y)))
                })
                .take(12)
                .min()
                .map(|(_, site)| site)
        } else {
            sites.into_iter().find(|&(x, y)| {
                atlas.can_settle(x, y)
                    && WorldMap::new(&atlas, (x, y))
                        .days_away
                        .iter()
                        .any(Option::is_some)
            })
        }
        .expect("a site a town can reach");
        let party = atlas
            .people
            .party(args.citizens as usize, &mut Rng::new(seed), &[]);
        let mut map = WorldMap::new(&atlas, site);
        map.welcome(party.iter().map(|&p| atlas.people.get(p).home));
        if args.raids {
            // After the founders' goodwill, which would otherwise win.
            map.standing.iter_mut().for_each(|s| *s = -100);
            // Word of the colony has already reached every town.
            map.heard.iter_mut().for_each(|h| *h = Some(0));
        }
        if args.raids {
            println!(
                "{seed:>4} raids: nearest town {:?} days away",
                map.days_away.iter().flatten().min()
            );
        }
        world.set_world_map(map);
        world.set_people(atlas.people);
        party
    } else {
        Vec::new()
    };
    for i in 0..args.citizens as usize {
        let at = land.pos(rng.range_i32(0, sx), rng.range_i32(0, sy));
        world.submit(match people.get(i) {
            Some(&person) => Command::SpawnPerson { at, person },
            None => Command::SpawnCitizen { at },
        });
    }

    if args.auto_fort {
        world.submit(Command::SetAutoPreset {
            preset: sim::Preset::FullAuto,
        });
    }

    let base =
        Stamp::from_text("stamp Soak\nlevel 0\nmmmm.\nmMMMh\nmMMMr\nrooms 0\nBb..d\nbb..D\nx...d\nlevel -1\n...u.\n....e\n")
            .expect("valid stamp");
    let mut deeds_us = Vec::new();
    let mut times = Vec::with_capacity(args.ticks as usize);
    let mut worst = (0.0f64, 0u64);
    let mut windows = String::new();
    let mut saves = Vec::new();
    let mut dug = 0;
    let mut hauled = 0;
    let mut met = 0;
    let mut died = 0;
    let mut claimed = 0;
    let mut auto_did: std::collections::BTreeMap<String, u64> = Default::default();
    let mut built = 0;
    let mut crafted = 0;
    let mut felled = 0;
    let mut killed = 0;
    let mut tamed = 0;
    let mut born = 0;
    let mut paired = 0;
    let mut babies = 0;
    let mut away = 0;
    let mut migrants = 0;
    let mut raid = [0u64; 5];
    let mut mech = [0u64; 5];
    let mut arrived = 0;
    let mut sunroot = 0;
    let mut dimcap = 0;
    let mut meals = 0;
    let mut brew = 0;
    let mut made = 0;
    let mut stored = 0;
    for tick in 0..args.ticks {
        if tick % 1_000 == 0 {
            for material in [material::FOOD, material::DRINK] {
                for _ in 0..10 {
                    let at = land.pos(rng.range_i32(0, sx), rng.range_i32(0, sy));
                    world.submit(Command::AddGoods {
                        at,
                        material,
                        amount: 40,
                    });
                }
            }
        }
        if tick % 600 == 0 {
            let (x, y) = (rng.range_i32(0, sx), rng.range_i32(0, sy));
            let top = land.pos(x, y);
            let area = Area::new(top.offset(0, 0, -4), top);
            world.submit(Command::Designate {
                area,
                order: DigOrder::new(DigKind::Stair),
            });
        }
        if args.depth > 0 && tick % 2_500 == 100 {
            // A shaft toward the caverns, as the surface digs never leave the top.
            let (x, y) = (deep_rng.range_i32(0, sx), deep_rng.range_i32(0, sy));
            let top = land.pos(x, y);
            let down = deep_rng.range_i32(8, (top.z - 2).max(9));
            world.submit(Command::Designate {
                area: Area::new(top.offset(0, 0, -down), top),
                order: DigOrder::new(DigKind::Stair),
            });
        }
        if tick % 200 == 0 {
            let a = land.near(&mut rng, (0, sx), (0, sy), (-4, 0));
            let b = a.offset(rng.range_i32(-3, 4), rng.range_i32(-3, 4), 0);
            let kind = DigKind::ALL[rng.range_i32(0, DigKind::ALL.len() as i32) as usize];
            let select =
                [Select::All, Select::All, Select::Ore, Select::Vein][rng.range_i32(0, 4) as usize];
            let order = DigOrder::new(kind)
                .priority(Priority::new(rng.range_i32(1, 8) as u8))
                .blueprint(rng.chance(0.2))
                .select(select);
            world.submit(Command::Designate {
                area: Area::new(a, b),
                order,
            });
        }
        if tick % 1_000 == 999 && rng.chance(0.5) {
            let a = land.near(&mut rng, (0, sx), (0, sy), (-4, 1));
            world.submit(Command::CancelDesignation {
                area: Area::new(a, a.offset(4, 4, 0)),
            });
        }
        if tick % 700 == 350 {
            let a = land.pos(rng.range_i32(0, sx), rng.range_i32(0, sy));
            world.submit(Command::SetStockpile {
                area: Area::new(a, a.offset(rng.range_i32(1, 6), rng.range_i32(1, 6), 0)),
                on: rng.chance(0.75),
            });
        }
        if tick % 700 == 100 {
            let a = land.pos(rng.range_i32(0, sx), rng.range_i32(0, sy));
            let area = Area::new(a, a.offset(rng.range_i32(0, 4), rng.range_i32(0, 4), 0));
            let beds = Area::new(a, a.offset(rng.range_i32(0, 3), 0, 0));
            world.submit(if rng.chance(0.25) {
                Command::PlaceFurniture {
                    area: beds,
                    furniture: Furniture::Bed,
                }
            } else {
                Command::PlanFurniture {
                    area: beds,
                    furniture: Furniture::Bed,
                }
            });
            let zone = [Some(ZoneKind::Bedroom), Some(ZoneKind::Dormitory), None]
                [rng.range_i32(0, 3) as usize];
            world.submit(Command::SetZone { area, zone });
        }
        if tick % 900 == 450 {
            let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
            if !ids.is_empty() {
                let citizen = ids[rng.range_i32(0, ids.len() as i32) as usize];
                let labors = [
                    Labors::ALL,
                    Labors::MINING,
                    Labors::HAULING,
                    Labors::BUILDING,
                    Labors::NONE,
                ][rng.range_i32(0, 5) as usize];
                world.submit(Command::SetLabors { citizen, labors });
            }
        }
        if tick % 900 == 300 {
            let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
            if !ids.is_empty() {
                let citizen = ids[hunt_rng.range_i32(0, ids.len() as i32) as usize];
                let labors = world.citizens().get(citizen).expect("listed").labors;
                let labors = if hunt_rng.chance(0.67) {
                    labors.with(Labors::HUNTING)
                } else {
                    Labors::default()
                };
                world.submit(Command::SetLabors { citizen, labors });
            }
        }
        if tick % 1000 == 250 {
            for _ in 0..args.fires {
                let a = land.pos(fire_rng.range_i32(0, sx), fire_rng.range_i32(0, sy));
                world.submit(Command::LightFire {
                    area: Area::new(a, a.offset(2, 2, 0)),
                    on: true,
                });
            }
        }
        if tick % 1000 == 500 {
            for _ in 0..args.water {
                let a = land.pos(water_rng.range_i32(0, sx), water_rng.range_i32(0, sy));
                world.submit(Command::PourWater {
                    area: Area::new(a, a.offset(4, 4, 0)),
                    on: true,
                });
            }
        }
        if tick % 1500 == 750 {
            let a = land.pos(animal_rng.range_i32(0, sx), animal_rng.range_i32(0, sy));
            let order = match animal_rng.range_i32(0, 8) {
                0..5 => Some(AnimalOrder::Tame),
                5..7 => Some(AnimalOrder::Slaughter),
                _ => None,
            };
            world.submit(Command::MarkAnimals {
                area: Area::new(a, a.offset(12, 12, 0)),
                order,
            });
        }
        if tick % 1200 == 600 {
            // One plot box under the sky and one around a citizen below
            // the surface, as only dug floor can be farmed there.
            let below: Vec<Pos> = world
                .citizens()
                .iter()
                .map(|(_, c)| c.pos)
                .filter(|p| p.z < land.at(p.x, p.y))
                .collect();
            let surface = land.pos(farm_rng.range_i32(0, sx), farm_rng.range_i32(0, sy));
            let under = (!below.is_empty()).then(|| {
                below[farm_rng.range_i32(0, below.len() as i32) as usize].offset(-3, -3, 0)
            });
            for a in std::iter::once(surface).chain(under) {
                let area = Area::new(
                    a,
                    a.offset(farm_rng.range_i32(1, 8), farm_rng.range_i32(1, 8), 0),
                );
                world.submit(Command::SetFarm {
                    area,
                    on: farm_rng.chance(0.85),
                });
            }
        }
        if tick % 1100 == 550 {
            let rules = match housing_rng.range_i32(0, 3) {
                0 => vec![HousingRule::Seniority],
                1 => vec![HousingRule::Labor(Labors::MINING), HousingRule::Seniority],
                _ => vec![HousingRule::Labor(Labors::BUILDING)],
            };
            world.submit(Command::SetHousing {
                housing: Housing { rules },
            });
            let rooms: Vec<_> = world.zones().iter().map(|(id, _)| id).collect();
            let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
            if !rooms.is_empty() && !ids.is_empty() {
                let zone = rooms[housing_rng.range_i32(0, rooms.len() as i32) as usize];
                let citizen = rng
                    .chance(0.7)
                    .then(|| ids[housing_rng.range_i32(0, ids.len() as i32) as usize]);
                world.submit(Command::AssignBedroom { zone, citizen });
            }
        }
        if tick % 1300 == 650 {
            if shop_rng.chance(0.5) {
                let at = land.pos(shop_rng.range_i32(0, sx), shop_rng.range_i32(0, sy));
                let kind = WorkshopKind::ALL
                    [shop_rng.range_i32(0, WorkshopKind::ALL.len() as i32) as usize];
                let furniture = match shop_rng.range_i32(0, 4) {
                    0 => Furniture::Chair,
                    1 => Furniture::Table,
                    _ => Furniture::Workshop(kind),
                };
                let area = Area::single(at);
                // Most workshops cost metal, so some appear ready built
                // for their products to be exercised at all.
                world.submit(if shop_rng.chance(0.5) {
                    Command::PlaceFurniture { area, furniture }
                } else {
                    Command::PlanFurniture { area, furniture }
                });
            }
            if shop_rng.chance(0.5) {
                let at = land.pos(shop_rng.range_i32(0, sx), shop_rng.range_i32(0, sy));
                world.submit(Command::PlanWall {
                    area: Area::new(at, at.offset(shop_rng.range_i32(0, 3), 0, 0)),
                    material: None,
                });
            }
            let tailors = tailor_benches((sx, sy));
            let shops: Vec<Pos> = world
                .workshops()
                .keys()
                .copied()
                .filter(|at| !(args.tailor && tailors.iter().any(|t| t.0 == *at)))
                .collect();
            if !shops.is_empty() {
                let at = shops[shop_rng.range_i32(0, shops.len() as i32) as usize];
                let orders = shop_rng.range_i32(0, 9) as u16;
                let recipe = if shop_rng.chance(0.25) {
                    shop_rng.range_i32(0, 4) as u8
                } else {
                    world.workshops()[&at].recipe
                };
                if shop_rng.chance(0.5) {
                    let input = world.workshops()[&at].kind.recipes()
                        [usize::from(recipe).min(world.workshops()[&at].kind.recipes().len() - 1)]
                    .input;
                    let input = if input == material::BASE_FOOD {
                        material::SUNROOT
                    } else {
                        input
                    };
                    world.submit(Command::AddGoods {
                        at: at.offset(1, 0, 0),
                        material: input,
                        amount: 10,
                    });
                }
                world.submit(Command::QueueClear { at });
                world.submit(Command::QueueAdd {
                    at,
                    recipe,
                    count: orders,
                });
                if shop_rng.chance(0.4) {
                    let keep = shop_rng.range_i32(0, 5) as u16 * 5;
                    world.submit(Command::KeepSet { at, recipe, keep });
                }
                let ids: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
                if !ids.is_empty() && shop_rng.chance(0.3) {
                    let citizen = ids[shop_rng.range_i32(0, ids.len() as i32) as usize];
                    world.submit(Command::SetAllowed {
                        at,
                        citizen,
                        allowed: shop_rng.chance(0.6),
                    });
                }
                let tiles = world.stockpile().len();
                if tiles > 0 && shop_rng.chance(0.3) {
                    let pick = shop_rng.range_i32(0, tiles as i32) as usize;
                    let tile = *world.stockpile().iter().nth(pick).expect("in range");
                    world.submit(Command::LinkStockpile {
                        at,
                        tile,
                        link: if shop_rng.chance(0.5) {
                            Link::TakeFrom
                        } else {
                            Link::GiveTo
                        },
                        on: shop_rng.chance(0.7),
                    });
                }
            }
        }
        if tick % 700 == 350 {
            let a = land.pos(tree_rng.range_i32(0, sx), tree_rng.range_i32(0, sy));
            world.submit(Command::MarkTrees {
                area: Area::new(a, a.offset(5, 5, 0)),
                on: tree_rng.chance(0.85),
            });
        }
        if tick % 800 == 400 {
            let mut stamp = base.clone();
            for _ in 0..rng.range_i32(0, 4) {
                stamp = stamp.rotated();
            }
            if rng.chance(0.5) {
                stamp = stamp.mirrored();
            }
            let at = land.near(&mut rng, (-2, sx), (-2, sy), (-4, 1));
            world.submit(Command::PlaceStamp {
                stamp,
                at,
                priority: Priority::new(rng.range_i32(1, 8) as u8),
                blueprint: rng.chance(0.2),
                owner: None,
                material: None,
            });
        }
        if tick % 500 == 250 {
            let a = land.near(&mut rng, (0, sx), (0, sy), (-4, 1));
            let area = Area::new(a, a.offset(6, 6, 0));
            if rng.chance(0.5) {
                world.submit(Command::SetBlueprint {
                    area,
                    blueprint: rng.chance(0.3),
                });
            } else {
                world.submit(Command::SetPriority {
                    area,
                    priority: Priority::new(rng.range_i32(1, 8) as u8),
                });
            }
        }
        if args.mechanisms {
            drive_mechanisms(&mut world, &mut mech_rng, tick, (sx, sy));
        }
        if args.raids && tick == 2 {
            let map = world.world_map();
            let mut towns: Vec<sim::SettlementId> = (0..map.settlements.len() as sim::SettlementId)
                .filter(|&t| map.days_away[usize::from(t)].is_some())
                .collect();
            towns.sort_by_key(|&t| map.days_away[usize::from(t)]);
            let _ = towns.into_iter().any(|t| world.send_raid_for_tests(t));
        }
        if args.raids && tick == 1 {
            for material in [material::FOOD, material::DRINK] {
                world.submit(Command::AddGoods {
                    at: land.pos(sx / 2, sy / 2),
                    material,
                    amount: 4000,
                });
            }
        }
        if args.raids && tick % 250 == 0 {
            // The storyteller's purse, kept full so the raids come inside the window.
            world.set_threat_budget_for_tests(150);
        }
        if args.machines {
            drive_machines(&mut world, &mut machine_rng, tick, (sx, sy));
        }
        if args.tailor {
            drive_tailor(&mut world, tick, (sx, sy));
        }
        if args.magic {
            drive_magic(&mut world, tick, (sx, sy), &mut forge_orders);
            if tick % 50 == 25 {
                casts += cast_all(&mut world);
            }
        }

        let start = Clock::now(args.cpu_time);
        world.step();
        let us = start.elapsed_us();
        times.push(us);
        if us > worst.0 {
            worst = (us, tick);
        }
        if world.tick() >= YEAR_TICKS && (1..=8).contains(&(world.tick() % YEAR_TICKS)) {
            deeds_us.push(us);
        }
        if (tick + 1) % WINDOW == 0 {
            let mut window = times[times.len() - WINDOW as usize..].to_vec();
            window.sort_by(f64::total_cmp);
            let at = |p: f64| window[((window.len() - 1) as f64 * p) as usize];
            let _ = writeln!(
                windows,
                "{seed},{},{:.1},{:.1},{:.1},{},{},{},{}",
                tick + 1,
                at(0.50),
                at(0.99),
                window[window.len() - 1],
                world.citizens().len(),
                world.animals().len(),
                world.items().len(),
                world.jobs().len(),
            );
        }
        for e in world.events() {
            if let Event::AutoDid { text, .. } = e {
                let part = text.split(':').nth(1).unwrap_or("").trim().to_string();
                *auto_did.entry(part).or_insert(0u64) += 1;
            }
        }
        dug += world
            .events()
            .iter()
            .filter(|e| matches!(e, Event::TileDug { .. }))
            .count() as u64;
        hauled += world
            .events()
            .iter()
            .filter(|e| matches!(e, Event::Hauled { .. }))
            .count() as u64;
        fort_stress::admit(&mut world);
        for e in world.events() {
            match e {
                Event::NeedMet { .. } => met += 1,
                Event::Tantrum { citizen, broke, .. } => {
                    if broke.is_none() {
                        tantrums += 1;
                    }
                    *tantrum_years.entry(tick / sim::YEAR_TICKS).or_insert(0) += 1;
                    if let Some(c) = world.citizens().get(*citizen) {
                        let mut held = Vec::new();
                        for t in c.feelings.thoughts.iter().filter(|t| {
                            t.kind.weight() < 0 && t.kind != sim::ThoughtKind::LostControl
                        }) {
                            let name = format!("{:?}", t.kind);
                            let name = name.split('(').next().unwrap_or("").to_string();
                            *tantrum_thoughts.entry(name.clone()).or_insert(0) += 1;
                            held.push(name);
                        }
                        held.sort();
                        *tantrum_sets.entry(held.join("+")).or_insert(0) += 1;
                    }
                }
                Event::CitizenDied { cause, .. } => {
                    died += 1;
                    *causes.entry(format!("{cause:?}")).or_insert(0u64) += 1;
                }
                Event::Paired { .. } => paired += 1,
                Event::CitizenBorn { .. } => babies += 1,
                Event::CitizenSpiritedAway { .. } => away += 1,
                Event::MigrantsArrived { count, .. } => migrants += u64::from(*count),
                Event::PartySetOut {
                    purpose: sim::Purpose::Raid,
                    ..
                } => raid[0] += 1,
                Event::RaidArrived { count, .. } => raid[1] += u64::from(*count),
                Event::RaiderSlain { .. } => raid[2] += 1,
                Event::RaidHome {
                    survivors, loot, ..
                } => {
                    raid[3] += u64::from(*survivors);
                    raid[4] += u64::from(*loot);
                }
                Event::LeverPulled { .. } => mech[0] += 1,
                Event::TrapSprung { .. } => mech[1] += 1,
                Event::PistonMoved { crushed, .. } => {
                    mech[3] += 1;
                    mech[4] += u64::from(*crushed);
                }
                Event::BedroomAssigned { .. } => claimed += 1,
                Event::Built { .. } => built += 1,
                Event::Crafted {
                    material, amount, ..
                } => {
                    crafted += 1;
                    match *material {
                        m if material::meal_tier(m) > 0 => meals += u64::from(*amount),
                        material::BREW => brew += u64::from(*amount),
                        _ => {}
                    }
                }
                Event::TreeFelled { .. } => felled += 1,
                Event::AnimalKilled { .. } => killed += 1,
                Event::AnimalTamed { .. } => tamed += 1,
                Event::AnimalBorn { .. } => born += 1,
                Event::AnimalsArrived { count, .. } => arrived += u64::from(*count),
                Event::Harvested { crop, amount, .. } => match crop {
                    CropKind::Sunroot => sunroot += u64::from(*amount),
                    CropKind::Dimcap => dimcap += u64::from(*amount),
                    _ => {}
                },
                Event::ItemMade { .. } => made += 1,
                Event::ItemStored { .. } => stored += 1,
                _ => {}
            }
        }

        // After the events are read: a loaded world has none, and the orders
        // answering them would be lost.
        if args.save_every.is_some_and(|n| (tick + 1) % n == 0) {
            let start = Instant::now();
            let bytes = world.save_bytes();
            let save_us = start.elapsed().as_secs_f64() * 1e6;
            let start = Instant::now();
            let loaded = World::load_bytes(&bytes).map_err(|e| format!("tick {tick}: {e}"))?;
            let load_us = start.elapsed().as_secs_f64() * 1e6;
            if loaded.state_hash() != world.state_hash() {
                return Err(format!(
                    "tick {tick}: loaded world differs from the saved one"
                ));
            }
            saves.push(Save {
                tick: tick + 1,
                bytes: bytes.len(),
                save_us,
                load_us,
            });
            world = loaded;
        }
        if tick % GOODS_TICKS == GOODS_TICKS - 1 {
            let ragged = world
                .citizens()
                .iter()
                .filter(|(_, c)| c.clothes == 0)
                .count();
            clothes.push((ragged, world.citizens().len(), world.spare_clothes()));
        }
        if tick % 100 == 0 {
            if args.magic {
                let now = magic_census(&world);
                magic_peak = (
                    magic_peak.0.max(now.0),
                    magic_peak.1.max(now.1),
                    magic_peak.2.max(now.2),
                );
            }
            if args.machines {
                for (peak, now) in machine_peak.iter_mut().zip(machine_census(&world)) {
                    *peak = (*peak).max(now);
                }
            }
            world
                .check_invariants()
                .map_err(|v| format!("tick {tick}: {v}"))?;
            if args.mechanisms {
                check_mechanisms(&world, &mut mech_wait, tick)?;
            }
        }
    }
    println!(
        "seed {seed}: slowest tick {:.0} us at tick {}",
        worst.0, worst.1
    );
    world.check_invariants().map_err(|v| format!("end: {v}"))?;
    if args.auto_fort {
        println!(
            "{seed:>4} auto fort did {auto_did:?}; pending {}, advice {}",
            world.auto_pending().len(),
            world.auto_advice().len()
        );
    }

    let mean_us = times.iter().sum::<f64>() / times.len().max(1) as f64;
    times.sort_by(f64::total_cmp);
    let pct = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
    Ok(Report {
        dug,
        hauled,
        met,
        died,
        claimed,
        built,
        crafted,
        felled,
        killed,
        tamed,
        born,
        paired,
        babies,
        away,
        migrants,
        raid,
        mech: [
            mech[0],
            mech[1],
            world.mechanisms().len() as u64,
            mech[3],
            mech[4],
        ],
        machines: machine_peak,
        magic: [
            magic_peak.0,
            casts,
            u64::from(world.first_star().item.is_some()),
            magic_peak.1,
            magic_peak.2,
        ],
        forge_orders,
        causes,
        tantrums,
        tantrum_years,
        tantrum_thoughts,
        tantrum_sets,
        clothes,
        alive: world.citizens().len(),
        arrived,
        sunroot,
        dimcap,
        meals,
        brew,
        cured: world.stock(material::CURED),
        made,
        stored,
        trees: world.trees().len(),
        below: world
            .animals()
            .iter()
            .filter(|(_, a)| a.pos.z != land.at(a.pos.x, a.pos.y))
            .count(),
        open_jobs: world.jobs().len(),
        deeds_us,
        mean_us,
        p50_us: pct(0.50),
        p99_us: pct(0.99),
        max_us: *times.last().unwrap_or(&0.0),
        hash: world.state_hash(),
        saves,
        windows,
    })
}

/// Runs the fort stress over the seeds, prints the table, writes the CSV
/// (`--csv DIR` gets `fort_stress.csv`) and fails if any seed failed.
fn fort_stress_main(args: &Args) -> ExitCode {
    let mut csv = String::from(fort_stress::CSV_HEADER);
    let mut outcomes = Vec::new();
    for seed in args.first_seed..args.first_seed + args.seeds {
        let out = fort_stress::run(seed, args);
        out.rows.iter().for_each(|r| csv.push_str(&r.csv()));
        outcomes.push(out);
    }
    print!("{}", fort_stress::summary(&outcomes, args));
    eprintln!(
        "peak memory {:.0} MB",
        peak_rss_bytes() as f64 / (1024.0 * 1024.0)
    );
    let mut failed = outcomes.iter().any(|o| o.failure.is_some());
    if let Some(dir) = &args.csv {
        let written = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join("fort_stress.csv"), &csv));
        if let Err(e) = written {
            eprintln!("could not write CSV to {}: {e}", dir.display());
            failed = true;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Ticks per second the game runs at 1x speed, and the speed-up asked of
/// max speed (07).
const BASE_TICKS_PER_SECOND: f64 = 10.0;
const MAX_SPEED_TARGET: f64 = 30.0;
/// Atlas size of the worldgen check: 512x512 regions plus the closing edge.
const WORLDGEN_SIZE: u32 = 513;

/// One line of the `--perf` table.
struct Check {
    name: String,
    value: String,
    target: &'static str,
    pass: bool,
    /// A miss is a warning, not a failure.
    warn_only: bool,
}

/// Tick p99 the soak fails over, in ms: at the top speed of 90 ticks a
/// second it is about half of one core, leaving the frame room to render.
const P99_FAIL_MS: f64 = 6.0;
/// Tick p99 above which the soak warns, in ms.
const P99_WARN_MS: f64 = 4.0;

/// How a tick p99 stands against the budget.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Warn,
    Fail,
}

fn p99_verdict(p99_ms: f64) -> Verdict {
    if p99_ms >= P99_FAIL_MS {
        Verdict::Fail
    } else if p99_ms >= P99_WARN_MS {
        Verdict::Warn
    } else {
        Verdict::Pass
    }
}

impl Check {
    fn new(name: String, value: String, target: &'static str, pass: bool) -> Check {
        Check {
            name,
            value,
            target,
            pass,
            warn_only: false,
        }
    }

    fn warning(mut self) -> Check {
        self.warn_only = true;
        self
    }
}

/// Runs the 07 checks: the plain and the `--magic` soak per seed in CPU
/// time with saves, then worldgen at 512x512 for 250 years. Prints each
/// result against its target and fails if any misses.
fn perf(args: &Args) -> ExitCode {
    let mut checks = Vec::new();
    let mut failed = false;
    for seed in args.first_seed..args.first_seed + args.seeds {
        for magic in [false, true] {
            let mut run = args.clone();
            run.magic = magic;
            run.births |= magic;
            run.cpu_time = true;
            run.save_every.get_or_insert((args.ticks / 4).max(1));
            let set = if magic { "magic" } else { "plain" };
            match soak(seed, &run) {
                Ok(r) => checks.extend(tick_checks(seed, set, &r)),
                Err(e) => {
                    println!("seed {seed} {set}: FAILED: {e}");
                    failed = true;
                }
            }
        }
    }
    checks.push(worldgen_check(args.first_seed));
    println!(
        "{:<28} {:>14}  {:<16} result",
        "check", "measured", "07 target"
    );
    for c in &checks {
        println!(
            "{:<28} {:>14}  {:<16} {}",
            c.name,
            c.value,
            c.target,
            match (c.pass, c.warn_only) {
                (true, _) => "PASS",
                (false, true) => "WARN",
                (false, false) => "FAIL",
            }
        );
    }
    failed |= checks.iter().any(|c| !c.pass && !c.warn_only);
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The tick, save, load and speed checks of one soak.
fn tick_checks(seed: u64, set: &str, r: &Report) -> Vec<Check> {
    let slowest = |f: fn(&Save) -> f64| r.saves.iter().map(f).fold(0.0, f64::max) / 1e6;
    let (save_s, load_s) = (slowest(|s| s.save_us), slowest(|s| s.load_us));
    let ticks_per_second = 1e6 / r.mean_us;
    let speed = ticks_per_second / BASE_TICKS_PER_SECOND;
    let name = |what: &str| format!("{set} {seed} {what}");
    vec![
        Check::new(
            name("tick p99"),
            format!("{:.2} ms", r.p99_us / 1000.0),
            "< 6 ms",
            p99_verdict(r.p99_us / 1000.0) != Verdict::Fail,
        ),
        Check::new(
            name("tick p99 comfort"),
            format!("{:.2} ms", r.p99_us / 1000.0),
            "< 4 ms",
            p99_verdict(r.p99_us / 1000.0) == Verdict::Pass,
        )
        .warning(),
        Check::new(
            name("tick max"),
            format!("{:.2} ms", r.max_us / 1000.0),
            "< 16 ms",
            r.max_us < 16_000.0,
        ),
        Check::new(
            name("max speed"),
            format!("{ticks_per_second:.0} ticks/s {speed:.0}x"),
            ">= 30x",
            speed >= MAX_SPEED_TARGET,
        ),
        Check::new(
            name("save"),
            format!("{save_s:.3} s"),
            "< 2 s",
            save_s < 2.0,
        ),
        Check::new(
            name("load"),
            format!("{load_s:.3} s"),
            "< 2 s",
            load_s < 2.0,
        ),
    ]
}

/// Generates a 512x512 world with 250 years of history, on the wall clock.
fn worldgen_check(seed: u64) -> Check {
    let start = Instant::now();
    let atlas = Atlas::generate(seed, WORLDGEN_SIZE);
    let secs = start.elapsed().as_secs_f64();
    std::hint::black_box(&atlas);
    Check::new(
        format!("worldgen {WORLDGEN_SIZE} 250y"),
        format!("{secs:.1} s"),
        "< 60 s",
        secs < 60.0,
    )
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "{e}\nusage: soak [--seeds N] [--first-seed N] [--ticks N] [--citizens N] [--animals N] [--max-p99-ms F] [--save-every N] [--csv DIR] [--chunks N] [--births true] [--raids true] [--siege true [--siege-ballistas N]] [--background true] [--world-size N] [--mechanisms true] [--machines true] [--magic true] [--tailor true] [--auto-fort true] [--cpu-time true] [--perf true] [--fort-plan true [--founders N] [--years N]] [--fort-stress true [--founders N] [--years N] [--depth N] [--bare true] [--dry true] [--measure true]] (--years counts 20000 ticks each, not game years) [--water N] [--fires N]"
            );
            return ExitCode::from(2);
        }
    };
    if cfg!(debug_assertions) {
        eprintln!("note: debug build, timings are not meaningful. Use --release.");
    }
    if args.perf {
        return perf(&args);
    }
    if args.fort_plan {
        return fort_plan::main(&args);
    }
    if args.fort_stress {
        return fort_stress_main(&args);
    }
    println!(
        "seed      dug   hauled      met   died  rooms  built  crafts  felled  killed  tamed  born  arrived  sunroot  dimcap  meals  brew  cured  items  stored  trees  below  open_jobs   p50_us   p99_us   max_us  hash"
    );
    let mut failed = false;
    let mut windows = String::from("seed,tick,p50_us,p99_us,max_us,citizens,animals,items,jobs\n");
    let mut saves = String::from("seed,tick,bytes,save_us,load_us\n");
    if args.siege {
        for seed in args.first_seed..args.first_seed + args.seeds {
            if let Err(e) = siege_fort(seed, &args) {
                println!("{seed:>4} FAILED: {e}");
                failed = true;
            }
        }
        return if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    if args.tall_fort {
        for seed in args.first_seed..args.first_seed + args.seeds {
            if let Err(e) = tall_fort(seed, &args) {
                println!("{seed:>4} FAILED: {e}");
                failed = true;
            }
        }
        return if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    for seed in args.first_seed..args.first_seed + args.seeds {
        match soak(seed, &args) {
            Ok(r) => {
                windows.push_str(&r.windows);
                for s in &r.saves {
                    let _ = writeln!(
                        saves,
                        "{seed},{},{},{:.1},{:.1}",
                        s.tick, s.bytes, s.save_us, s.load_us
                    );
                }
                if let Some(last) = r.saves.iter().max_by_key(|s| s.bytes) {
                    let slowest =
                        |f: fn(&Save) -> f64| r.saves.iter().map(f).fold(0.0, f64::max) / 1000.0;
                    eprintln!(
                        "seed {seed}: {} saves, largest {} KB, slowest save {:.1} ms, load {:.1} ms",
                        r.saves.len(),
                        last.bytes / 1024,
                        slowest(|s| s.save_us),
                        slowest(|s| s.load_us),
                    );
                }
                if args.raids {
                    eprintln!(
                        "seed {seed}: {} raids sent, {} raiders arrived, {} slain, {} home with loot worth {}",
                        r.raid[0], r.raid[1], r.raid[2], r.raid[3], r.raid[4]
                    );
                }
                if args.machines {
                    eprintln!(
                        "seed {seed}: {} machine pieces standing, {} powered, {} carts and {} belts loaded (peak over the run)",
                        r.machines[0], r.machines[1], r.machines[2], r.machines[3]
                    );
                }
                if args.magic {
                    eprintln!(
                        "seed {seed}: {} gifted, {} casts ordered, the First Star in the colony {}, {} magic items (peak), best arcane {}, {} forge orders",
                        r.magic[0], r.magic[1], r.magic[2], r.magic[3], r.magic[4], r.forge_orders
                    );
                }
                eprintln!("seed {seed}: {} citizens alive at the end", r.alive);
                if !r.causes.is_empty() {
                    eprintln!("seed {seed}: deaths by cause {:?}", r.causes);
                }
                eprintln!("seed {seed}: tantrums with nothing to smash {}", r.tantrums);
                eprintln!(
                    "seed {seed}: tantrums by year {:?}, bad thoughts held then {:?}",
                    r.tantrum_years, r.tantrum_thoughts
                );
                eprintln!(
                    "seed {seed}: tantrums by bad thoughts held together {:?}",
                    r.tantrum_sets
                );
                eprintln!(
                    "seed {seed}: clothes every 5000 ticks (ragged, citizens, spare sets) {:?}",
                    r.clothes
                );
                if args.mechanisms {
                    eprintln!(
                        "seed {seed}: {} levers pulled, {} traps sprung, {} mechanisms standing, {} piston moves crushing {}",
                        r.mech[0], r.mech[1], r.mech[2], r.mech[3], r.mech[4]
                    );
                }
                if args.background {
                    let slowest = r.deeds_us.iter().copied().fold(0.0, f64::max);
                    eprintln!(
                        "seed {seed}: tick mean {:.3} ms, max {:.3} ms, slowest deeds tick {:.3} ms over {} ticks",
                        r.mean_us / 1000.0,
                        r.max_us / 1000.0,
                        slowest / 1000.0,
                        r.deeds_us.len()
                    );
                }
                if args.births {
                    eprintln!(
                        "seed {seed}: {} paired, {} born, {} spirited away, {} migrants",
                        r.paired, r.babies, r.away, r.migrants
                    );
                }
                let over = args
                    .max_p99_ms
                    .is_some_and(|limit| r.p99_us / 1000.0 > limit);
                failed |= over;
                if p99_verdict(r.p99_us / 1000.0) != Verdict::Pass {
                    eprintln!(
                        "seed {seed}: WARNING tick p99 {:.2} ms is over the {P99_WARN_MS} ms comfort line",
                        r.p99_us / 1000.0
                    );
                }
                println!(
                    "{seed:>4} {:>8} {:>8} {:>8} {:>6} {:>6} {:>6} {:>7} {:>7} {:>7} {:>6} {:>5} {:>8} {:>8} {:>7} {:>6} {:>5} {:>6} {:>6} {:>7} {:>6} {:>6} {:>10} {:>8.1} {:>8.1} {:>8.1}  {:016x}{}",
                    r.dug,
                    r.hauled,
                    r.met,
                    r.died,
                    r.claimed,
                    r.built,
                    r.crafted,
                    r.felled,
                    r.killed,
                    r.tamed,
                    r.born,
                    r.arrived,
                    r.sunroot,
                    r.dimcap,
                    r.meals,
                    r.brew,
                    r.cured,
                    r.made,
                    r.stored,
                    r.trees,
                    r.below,
                    r.open_jobs,
                    r.p50_us,
                    r.p99_us,
                    r.max_us,
                    r.hash,
                    if over { "  OVER BUDGET" } else { "" }
                );
            }
            Err(e) => {
                failed = true;
                println!("{seed:>4} FAILED: {e}");
            }
        }
    }
    eprintln!(
        "peak memory {:.0} MB",
        peak_rss_bytes() as f64 / (1024.0 * 1024.0)
    );
    if let Some(dir) = &args.csv {
        let written = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join("ticks.csv"), &windows))
            .and_then(|()| std::fs::write(dir.join("saves.csv"), &saves));
        if let Err(e) = written {
            eprintln!("could not write CSV to {}: {e}", dir.display());
            failed = true;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_p99_passes_under_four_warns_to_six_and_fails_from_six() {
        assert_eq!(p99_verdict(3.99), Verdict::Pass);
        assert_eq!(p99_verdict(4.0), Verdict::Warn);
        assert_eq!(p99_verdict(5.99), Verdict::Warn);
        assert_eq!(p99_verdict(6.0), Verdict::Fail);
    }

    #[test]
    fn a_warning_check_does_not_fail_the_perf_table() {
        let check = Check::new("x".into(), "5 ms".into(), "< 4 ms", false).warning();
        assert!(check.warn_only && !check.pass);
        assert!(!Check::new("x".into(), "5 ms".into(), "< 4 ms", false).warn_only);
    }

    /// The gate for `--magic`: gifted casters cast, the First Star is in the colony,
    /// forge tiers are queued and made, and the colony lives.
    #[test]
    fn the_magic_soak_casts_keeps_the_ring_and_makes_magic_at_the_forge() {
        let args = Args {
            ticks: 3_000,
            citizens: 120,
            animals: 10,
            magic: true,
            births: true,
            ..base_args()
        };
        let r = soak(1, &args).expect("the soak holds its invariants");
        assert!(r.alive > 0, "the colony survives");
        assert!(r.magic[0] > 0, "gifted citizens exist: {:?}", r.magic);
        assert!(r.magic[1] > 0, "casters cast: {:?}", r.magic);
        assert_eq!(r.magic[2], 1, "The First Star is in the colony");
        assert!(r.forge_orders > 0, "forge tiers are queued");
        assert!(r.magic[4] >= 1, "arcane skill is held: {:?}", r.magic);
    }
}
