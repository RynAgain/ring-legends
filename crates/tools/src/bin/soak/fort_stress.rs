//! `--fort-stress true`: the Full auto preset on a real embark (founders,
//! then the migrants a friendly town sends) for `--years` run years of
//! 20,000 ticks (not game years), with nothing fed in by the soak. One CSV
//! row per run month; the run fails if the fort dies, stalls for a run year,
//! or goes over the 07 limits.

use super::{Args, Clock, Instant, P99_FAIL_MS, P99_WARN_MS, peak_rss_bytes};
use sim::{Atlas, Command, Death, Event, Furniture, Pos, Rng, World, WorldMap, material};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Chunks deep when `--depth` is not given: the embark's four.
pub fn depth(args: &Args) -> i32 {
    if args.depth > 0 { args.depth } else { 4 }
}

/// A tick over this many ms breaks the 07 worst-tick limit.
pub const MAX_TICK_MS: f64 = 16.0;
/// Ticks in one run year, the unit of `--years`. Not a game year, which is
/// longer.
pub const RUN_YEAR: u64 = 20_000;
/// Ticks in one run month (a run year is twelve).
pub const MONTH_TICKS: u64 = RUN_YEAR / 12;
/// What the game's embark brings: food and drink each, and each seed.
const START_SUPPLIES: u16 = 150;
const START_SEEDS: u16 = 20;

pub const CSV_HEADER: &str = "seed,month,tick,citizens,rooms,built,levels_dug,workshops,items,beds,food,drink,deaths,causes,tantrums,phase,p50_us,p99_us,max_us,rss_mb,wealth,rank,places\n";

/// One run month of one run.
pub struct Row {
    pub seed: u64,
    pub month: u64,
    pub tick: u64,
    pub citizens: usize,
    pub rooms: usize,
    pub built: u64,
    pub levels_dug: usize,
    pub workshops: usize,
    pub items: usize,
    pub beds: usize,
    pub food: u32,
    pub drink: u32,
    pub deaths: u64,
    pub causes: String,
    pub tantrums: u64,
    pub phase: &'static str,
    pub p50_us: f64,
    pub p99_us: f64,
    pub max_us: f64,
    pub rss_mb: f64,
    pub wealth: u64,
    pub rank: &'static str,
    /// The places working now, split by `;`.
    pub places: String,
}

impl Row {
    pub fn csv(&self) -> String {
        format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.1},{:.1},{:.1},{:.0},{},{},{}\n",
            self.seed,
            self.month,
            self.tick,
            self.citizens,
            self.rooms,
            self.built,
            self.levels_dug,
            self.workshops,
            self.items,
            self.beds,
            self.food,
            self.drink,
            self.deaths,
            self.causes,
            self.tantrums,
            self.phase,
            self.p50_us,
            self.p99_us,
            self.max_us,
            self.rss_mb,
            self.wealth,
            self.rank,
            self.places,
        )
    }
}

/// How one run ended, for the summary table.
pub struct Outcome {
    pub seed: u64,
    pub rows: Vec<Row>,
    /// The first thing that went wrong: (tick, what).
    pub first_trouble: Option<(u64, String)>,
    /// Why the run failed, if it did.
    pub failure: Option<String>,
    /// Every tick over [`MAX_TICK_MS`]: (tick, ms).
    pub slow: Vec<(u64, f64)>,
    pub p99_us: f64,
    pub max_us: f64,
    /// Meals cooked, basic to extravagant.
    pub meals: [u64; 4],
}

/// Fails a run whose fort stops growing: no new peak of any measure and no
/// phase change for a run year.
#[derive(Default)]
pub struct StallWatch {
    peaks: [u64; 6],
    phase: Option<&'static str>,
    moved_at: u64,
}

impl StallWatch {
    /// Takes one month's row; true when a run year has gone with no growth.
    pub fn stalled(&mut self, row: &Row) -> bool {
        let now = [
            row.citizens as u64,
            row.rooms as u64,
            row.built,
            row.levels_dug as u64,
            row.workshops as u64,
            row.beds as u64,
        ];
        let mut moved = self.phase != Some(row.phase);
        for (peak, v) in self.peaks.iter_mut().zip(now) {
            if v > *peak {
                *peak = v;
                moved = true;
            }
        }
        self.phase = Some(row.phase);
        if moved {
            self.moved_at = row.tick;
        }
        row.tick - self.moved_at >= RUN_YEAR
    }
}

/// The value at fraction `p` of a sorted slice.
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

/// What a player who keeps the points for tools buys on top of the default
/// embark: picks and axes, and wood, stone and metal to start building.
const KIT_PICKS: usize = 4;
const KIT_AXES: usize = 4;
const KIT_GOODS: [(sim::MaterialId, u16); 3] = [
    (material::WOOD, 60),
    (material::STONE, 60),
    (material::IRON_BAR, 20),
];

fn add_kit(world: &mut World, row: &[Pos]) {
    for (i, &at) in row.iter().enumerate() {
        let kind = if i < KIT_PICKS {
            sim::ItemKind::Pick
        } else {
            sim::ItemKind::Axe
        };
        world.submit(Command::AddItem {
            at,
            kind,
            material: material::IRON_BAR,
        });
    }
    for (i, (material, amount)) in KIT_GOODS.into_iter().enumerate() {
        let at = row[i];
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    }
}

/// The ground of a site on the square the game's picker starts on.
pub fn founding_ground(atlas: &Atlas, (x, y): (u32, u32), chunks: i32, depth: i32) -> sim::Ground {
    let corner = atlas.start_corner(x, y, chunks);
    atlas
        .ground_at(x, y, corner, chunks, depth)
        .expect("a site has room to camp")
}

/// The first site a town can reach. With `dry`, the first such with no
/// water near, south of the frozen north.
fn founding_site(atlas: &Atlas, dry: bool) -> (u32, u32) {
    (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .find(|&(x, y)| {
            atlas.can_settle(x, y)
                && (!dry || y >= atlas.size / 3 && atlas.site(x, y).water == sim::Water::Dry)
                && WorldMap::new(atlas, (x, y))
                    .days_away
                    .iter()
                    .any(Option::is_some)
        })
        .expect("a site a town can reach")
}

/// The ground, the founders and what they carry, as the game's embark lays
/// them, with the world map so friendly towns send migrants.
pub fn embark(seed: u64, args: &Args) -> (World, i32) {
    let atlas = Atlas::generate(seed, args.world_size);
    let site = founding_site(&atlas, args.dry);
    let ground = founding_ground(&atlas, site, args.chunks, depth(args));
    let levels = ground.map.size().2;
    let party = atlas.people.party(
        args.founders as usize,
        &mut Rng::new(seed ^ 0x3c6e_f372_fe94_f82b),
        &[],
    );
    let sim::Ground {
        map,
        start,
        trees,
        plants,
        animals,
        magma,
    } = ground;
    let spot = |x: i32, y: i32| map.top(x, y).unwrap_or(Pos::new(x, y, start.z));
    let n = party.len();
    let founders: Vec<Pos> = (0..n)
        .map(|i| spot(start.x - n as i32 / 2 + i as i32, start.y))
        .collect();
    let spot_row: Vec<Pos> = (0..KIT_PICKS + KIT_AXES)
        .map(|i| {
            spot(
                start.x - (KIT_PICKS + KIT_AXES) as i32 / 2 + i as i32,
                start.y + 5,
            )
        })
        .collect();
    let piles: Vec<Pos> = (0..4)
        .map(|i| {
            let dx = if i % 2 == 0 { -1 } else { 1 };
            spot(start.x + dx, start.y + 2 + i / 2)
        })
        .collect();
    let mut world_map = WorldMap::new(&atlas, site);
    world_map.welcome(party.iter().map(|&p| atlas.people.get(p).home));
    let mut world = World::new(map);
    world.set_people(atlas.people.clone());
    world.fill_magma(&magma);
    for at in trees {
        world.submit(Command::PlantTree { at, grown: true });
    }
    for (at, kind) in plants {
        world.submit(Command::PlantWild {
            at,
            kind,
            grown: true,
        });
    }
    for (at, species) in animals {
        world.submit(Command::SpawnAnimal { at, species });
    }
    for (&at, &person) in founders.iter().zip(&party) {
        world.submit(Command::SpawnPerson { at, person });
    }
    let goods = [
        (material::FOOD, START_SUPPLIES),
        (material::DRINK, START_SUPPLIES),
        (material::SUNROOT_SEED, START_SEEDS),
        (material::DIMCAP_SEED, START_SEEDS),
    ];
    if !args.bare {
        add_kit(&mut world, &spot_row);
    }
    for (at, (material, amount)) in piles.into_iter().zip(goods) {
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    }
    world.set_world_map(world_map);
    world.submit(Command::SetAutoPreset {
        preset: sim::Preset::FullAuto,
    });
    world.apply_pending();
    (world, levels)
}

/// Says yes to everyone who asked to join this tick; the auto fort leaves
/// that to the player, and with no answer nobody ever joins.
pub fn admit(world: &mut World) {
    let asked: Vec<_> = world
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::PetitionRaised { party, .. } => Some(*party),
            _ => None,
        })
        .collect();
    for party in asked {
        world.submit(Command::AnswerPetition {
            party,
            accept: true,
        });
    }
}

/// What the events of the run add up to so far.
#[derive(Default)]
struct Tally {
    deaths: u64,
    tantrums: u64,
    built: u64,
    dug_levels: BTreeSet<i32>,
    causes: BTreeMap<String, u64>,
}

impl Tally {
    /// A row for the world as it stands, from the tick times since the last.
    fn row(&self, world: &World, seed: u64, tick: u64, times: &mut [f64]) -> Row {
        times.sort_by(f64::total_cmp);
        let stores = world.needs_report();
        Row {
            seed,
            month: tick / MONTH_TICKS,
            tick,
            citizens: world.citizens().len(),
            rooms: world.zones().len(),
            built: self.built,
            levels_dug: self.dug_levels.len(),
            workshops: world.workshops().len(),
            items: world.items().len(),
            beds: world
                .furniture()
                .values()
                .filter(|f| matches!(f, Furniture::Bed))
                .count(),
            food: stores.food.stock,
            drink: stores.drink.stock,
            deaths: self.deaths,
            causes: self
                .causes
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join(";"),
            tantrums: self.tantrums,
            phase: world.auto_phase().name(),
            p50_us: percentile(times, 0.5),
            p99_us: percentile(times, 0.99),
            max_us: times.last().copied().unwrap_or(0.0),
            rss_mb: peak_rss_bytes() as f64 / (1024.0 * 1024.0),
            wealth: world.wealth(),
            rank: world.rank().name(),
            places: (sim::Place::ALL.into_iter())
                .filter(|&p| world.place_works(p))
                .map(sim::Place::name)
                .collect::<Vec<_>>()
                .join(";"),
        }
    }

    fn count(&mut self, e: &Event, tick: u64, out: &mut Outcome) {
        match e {
            Event::TileDug { at, .. } => {
                self.dug_levels.insert(at.z);
            }
            Event::Built { .. } => self.built += 1,
            Event::Tantrum { .. } => {
                self.tantrums += 1;
                note(out, tick, "first tantrum");
            }
            Event::CitizenDied { cause, .. } => {
                self.deaths += 1;
                *self.causes.entry(format!("{cause:?}")).or_insert(0) += 1;
                note(out, tick, &format!("first death: {}", cause_name(cause)));
            }
            Event::Crafted {
                material, amount, ..
            } => {
                if let Some(tier) = usize::from(sim::material::meal_tier(*material)).checked_sub(1)
                {
                    out.meals[tier] += u64::from(*amount);
                }
            }
            _ => {}
        }
    }
}

/// Runs one seed. Always returns the rows it got, with the failure if any.
/// A run that ends early (the fort died, or stalled) gets a last row for
/// the month it ended in.
pub fn run(seed: u64, args: &Args) -> Outcome {
    let (mut world, _levels) = embark(seed, args);
    let ticks = args.years * RUN_YEAR;
    let mut out = Outcome {
        seed,
        rows: Vec::new(),
        first_trouble: None,
        failure: None,
        slow: Vec::new(),
        p99_us: 0.0,
        max_us: 0.0,
        meals: [0; 4],
    };
    let mut month_times: Vec<f64> = Vec::with_capacity(MONTH_TICKS as usize);
    let mut all_times: Vec<f64> = Vec::with_capacity(ticks as usize);
    let mut tally = Tally::default();
    let mut watch = StallWatch::default();
    let started = Instant::now();
    for tick in 0..ticks {
        let clock = Clock::now(true);
        world.step();
        let us = clock.elapsed_us();
        admit(&mut world);
        month_times.push(us);
        all_times.push(us);
        for e in world.events() {
            tally.count(e, tick, &mut out);
        }
        // The first tick builds the regions, which the game pays at load.
        if tick > 0 && us / 1000.0 > MAX_TICK_MS {
            out.slow.push((tick, us / 1000.0));
            out.failure.get_or_insert(format!(
                "tick {tick} took {:.1} ms (limit {MAX_TICK_MS})",
                us / 1000.0
            ));
        }
        if world.citizens().is_empty() {
            out.failure = Some(format!("the fort died at tick {tick}"));
            let row = tally.row(&world, seed, tick + 1, &mut month_times);
            out.rows.push(row);
            break;
        }
        if (tick + 1) % MONTH_TICKS != 0 {
            continue;
        }
        if let Err(v) = world.check_invariants() {
            out.failure = Some(format!("tick {tick}: {v}"));
            let row = tally.row(&world, seed, tick + 1, &mut month_times);
            out.rows.push(row);
            break;
        }
        let row = tally.row(&world, seed, tick + 1, &mut month_times);
        month_times.clear();
        spot_shortage(&mut out, &row);
        if args.measure {
            eprint!("{}", row.csv());
        }
        if row.p99_us / 1000.0 >= P99_FAIL_MS {
            out.failure.get_or_insert(format!(
                "month {} tick p99 {:.2} ms is over {P99_FAIL_MS} ms",
                row.month,
                row.p99_us / 1000.0
            ));
        }
        let stalled = watch.stalled(&row);
        out.rows.push(row);
        if stalled {
            out.failure = Some(format!(
                "no growth and no phase change for {RUN_YEAR} ticks by tick {}",
                tick + 1
            ));
            if !args.measure {
                break;
            }
        }
    }
    all_times.sort_by(f64::total_cmp);
    if !out.slow.is_empty() {
        let worst = out.slow.iter().take(8).collect::<Vec<_>>();
        eprintln!(
            "seed {seed}: {} ticks over {MAX_TICK_MS} ms, first (tick, ms): {worst:.1?}",
            out.slow.len()
        );
    }
    out.p99_us = percentile(&all_times, 0.99);
    out.max_us = all_times.last().copied().unwrap_or(0.0);
    eprintln!(
        "seed {seed}: {} ticks in {:.1} s wall",
        all_times.len(),
        started.elapsed().as_secs_f64()
    );
    out
}

fn cause_name(cause: &Death) -> String {
    format!("{cause:?}")
}

/// Keeps the earliest trouble only.
fn note(out: &mut Outcome, tick: u64, what: &str) {
    if out.first_trouble.is_none() {
        out.first_trouble = Some((tick, what.to_string()));
    }
}

/// Notes the first month the stores run low or the beds fall short, the
/// two ways a fort goes wrong before anyone dies.
fn spot_shortage(out: &mut Outcome, row: &Row) {
    let people = row.citizens as u32;
    if row.month > 1 && row.food < people {
        note(out, row.tick, "food under one a citizen");
    }
    if row.month > 1 && row.drink < people {
        note(out, row.tick, "drink under one a citizen");
    }
    if row.month > 2 && row.beds < row.citizens {
        note(out, row.tick, "fewer beds than citizens");
    }
}

/// The table for the doc: one line a seed.
pub fn summary(outcomes: &[Outcome], args: &Args) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "fort stress: {0}x{0} chunks, {1} deep, {2} founders, {3} years of {RUN_YEAR} ticks",
        args.chunks,
        depth(args),
        args.founders,
        args.years
    );
    let _ = writeln!(
        s,
        "seed  months  citizens  rooms  built  levels  shops   items  deaths  tantrums  phase    p99_ms  max_ms  rss_mb  first trouble / result"
    );
    for o in outcomes {
        let Some(last) = o.rows.last() else {
            let _ = writeln!(s, "{:>4}  no rows: {:?}", o.seed, o.failure);
            continue;
        };
        let verdict = match (&o.failure, o.p99_us / 1000.0 >= P99_WARN_MS) {
            (Some(f), _) => format!("FAILED: {f}"),
            (None, true) => "ok, WARNING p99 over 4 ms".to_string(),
            (None, false) => "ok".to_string(),
        };
        let trouble = o
            .first_trouble
            .as_ref()
            .map_or("none".to_string(), |(t, w)| format!("{w} at tick {t}"));
        let trouble = format!(
            "{trouble}; meals {}/{}/{}/{}",
            o.meals[0], o.meals[1], o.meals[2], o.meals[3]
        );
        let causes = if last.causes.is_empty() {
            "no deaths"
        } else {
            &last.causes
        };
        let _ = writeln!(
            s,
            "{:>4}  {:>6}  {:>8}  {:>5}  {:>5}  {:>6}  {:>5}  {:>6}  {:>6}  {:>8}  {:<7}  {:>6.2}  {:>6.2}  {:>6.0}  {trouble}; deaths {causes}; {verdict}",
            o.seed,
            last.month,
            last.citizens,
            last.rooms,
            last.built,
            last.levels_dug,
            last.workshops,
            last.items,
            last.deaths,
            last.tantrums,
            last.phase,
            o.p99_us / 1000.0,
            o.max_us / 1000.0,
            last.rss_mb,
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(tick: u64, citizens: usize, phase: &'static str) -> Row {
        Row {
            seed: 0,
            month: tick / MONTH_TICKS,
            tick,
            citizens,
            rooms: 1,
            built: 1,
            levels_dug: 1,
            workshops: 0,
            items: 0,
            beds: 1,
            food: 0,
            drink: 0,
            deaths: 0,
            causes: String::new(),
            tantrums: 0,
            phase,
            p50_us: 0.0,
            p99_us: 0.0,
            max_us: 0.0,
            rss_mb: 0.0,
            wealth: 0,
            rank: "",
            places: String::new(),
        }
    }

    #[test]
    fn a_row_counts_every_food_and_drink_not_only_what_the_founders_brought() {
        let mut world = World::new(sim::Map::layered(1, 1, 1, 5, &mut Rng::new(3)));
        for (material, amount) in [
            (material::FOOD, 3),
            (material::MEAL, 4),
            (material::DRINK, 5),
            (material::BREW, 6),
        ] {
            world.submit(Command::AddGoods {
                at: Pos::new(i32::from(amount), 4, 5),
                material,
                amount,
            });
        }
        world.apply_pending();
        let row = Tally::default().row(&world, 0, 1, &mut []);
        assert_eq!((row.food, row.drink), (7, 11));
    }

    #[test]
    fn a_coast_fort_is_founded_beside_its_water() {
        let atlas = Atlas::generate(3, 65);
        let site = (0..atlas.size * atlas.size)
            .map(|i| (i % atlas.size, i / atlas.size))
            .find(|&(x, y)| atlas.can_settle(x, y) && atlas.site(x, y).water == sim::Water::Coast)
            .expect("a coast site");
        let wet = |map: &sim::Map| map.tiles().iter().any(|t| t.shape() == sim::Shape::Liquid);
        assert!(!wet(&atlas.ground(site.0, site.1, 4, 1).map));
        assert!(wet(&founding_ground(&atlas, site, 4, 1).map));
    }

    #[test]
    fn a_dry_fort_is_founded_with_no_water_on_its_map() {
        let args = Args {
            years: 0,
            founders: 7,
            depth: 4,
            world_size: sim::ATLAS_SIZES[0],
            dry: true,
            ..super::super::base_args()
        };
        for seed in 0..3 {
            let atlas = Atlas::generate(seed, args.world_size);
            let (x, y) = founding_site(&atlas, true);
            assert_eq!(atlas.site(x, y).water, sim::Water::Dry);
            assert_ne!(founding_site(&atlas, false), (x, y), "seed {seed}");
            let (world, _) = embark(seed, &args);
            let wet =
                |t: &sim::Tile| t.shape() == sim::Shape::Liquid && t.material() == material::WATER;
            assert!(!world.map().tiles().iter().any(wet), "seed {seed}");
        }
        for seed in 0..12 {
            let atlas = Atlas::generate(seed, args.world_size);
            let y = founding_site(&atlas, true).1;
            assert!(y >= atlas.size / 3, "seed {seed} is in the frozen north");
        }
    }

    #[test]
    fn a_run_year_is_20000_ticks_whatever_a_game_year_is() {
        assert_eq!((RUN_YEAR, MONTH_TICKS), (20_000, 1_666));
    }

    #[test]
    fn a_year_with_no_new_peak_and_no_phase_change_is_a_stall() {
        let mut watch = StallWatch::default();
        assert!(!watch.stalled(&row(MONTH_TICKS, 5, "Found")));
        assert!(!watch.stalled(&row(RUN_YEAR, 5, "Found")));
        assert!(watch.stalled(&row(MONTH_TICKS + RUN_YEAR, 5, "Found")));
    }

    #[test]
    fn growth_or_a_phase_change_restarts_the_year() {
        let mut watch = StallWatch::default();
        watch.stalled(&row(MONTH_TICKS, 5, "Found"));
        assert!(!watch.stalled(&row(RUN_YEAR, 6, "Found")));
        assert!(!watch.stalled(&row(RUN_YEAR + MONTH_TICKS, 6, "Settle")));
        assert!(!watch.stalled(&row(2 * RUN_YEAR, 6, "Settle")));
        assert!(watch.stalled(&row(2 * RUN_YEAR + MONTH_TICKS, 6, "Settle")));
    }

    #[test]
    fn a_fall_in_citizens_is_not_growth() {
        let mut watch = StallWatch::default();
        watch.stalled(&row(MONTH_TICKS, 9, "Deep"));
        assert!(watch.stalled(&row(MONTH_TICKS + RUN_YEAR, 3, "Deep")));
    }

    #[test]
    fn percentile_picks_by_rank_and_is_zero_when_empty() {
        let v = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&v, 0.0), 1.0);
        assert_eq!(percentile(&v, 0.5), 3.0);
        assert_eq!(percentile(&v, 1.0), 5.0);
        assert_eq!(percentile(&[], 0.99), 0.0);
    }

    #[test]
    fn a_row_writes_one_csv_field_per_header_column() {
        let line = row(MONTH_TICKS, 5, "Found").csv();
        assert_eq!(
            line.trim_end().split(',').count(),
            CSV_HEADER.trim_end().split(',').count()
        );
    }

    #[test]
    fn only_the_first_trouble_is_kept() {
        let mut out = Outcome {
            seed: 0,
            rows: Vec::new(),
            first_trouble: None,
            failure: None,
            slow: Vec::new(),
            p99_us: 0.0,
            max_us: 0.0,
            meals: [0; 4],
        };
        note(&mut out, 10, "a");
        note(&mut out, 5, "b");
        assert_eq!(out.first_trouble, Some((10, "a".to_string())));
    }

    #[test]
    fn shortages_are_noticed_after_the_first_months() {
        let mut out = Outcome {
            seed: 0,
            rows: Vec::new(),
            first_trouble: None,
            failure: None,
            slow: Vec::new(),
            p99_us: 0.0,
            max_us: 0.0,
            meals: [0; 4],
        };
        spot_shortage(&mut out, &row(MONTH_TICKS, 5, "Found"));
        assert!(out.first_trouble.is_none(), "month one is the embark");
        let late = Row {
            month: 4,
            beds: 1,
            food: 100,
            drink: 100,
            ..row(4 * MONTH_TICKS, 5, "Found")
        };
        spot_shortage(&mut out, &late);
        assert_eq!(
            out.first_trouble.map(|t| t.1),
            Some("fewer beds than citizens".to_string())
        );
    }

    #[test]
    fn the_embark_lays_the_founders_on_the_real_ground() {
        let args = Args {
            years: 0,
            founders: 7,
            depth: 2,
            world_size: sim::ATLAS_SIZES[0],
            ..super::super::base_args()
        };
        let (world, levels) = embark(1, &args);
        assert_eq!(world.citizens().len(), 7);
        assert!(levels >= 2 * sim::CHUNK);
    }

    /// Two forts of about a year and a half each, so run it on purpose:
    /// `cargo test -p tools --bin soak -- --ignored second_winter --nocapture`.
    #[test]
    #[ignore = "takes minutes"]
    fn a_cold_fort_has_both_sets_for_everyone_before_its_second_winter() {
        let mut founders = [7, 12].into_iter();
        for seed in 1.. {
            let Some(count) = founders.as_slice().first() else {
                break;
            };
            let args = Args {
                years: 2,
                founders: *count,
                depth: 2,
                world_size: sim::ATLAS_SIZES[0],
                ..super::super::base_args()
            };
            let (mut world, _) = embark(seed, &args);
            let bitter = world.world_map().climate.is_none_or(|c| c.temperature < 4);
            if bitter || !world.gets_cold() {
                continue;
            }
            founders.next();
            clothed_by_its_second_winter(seed, &mut world);
        }
    }

    /// Cloth comes in every ten days, as from traders.
    fn clothed_by_its_second_winter(seed: u64, world: &mut World) {
        let at = world.citizens().iter().next().expect("founders").1.pos;
        let (mut winters, mut was) = (0, true);
        while winters < 2 {
            let (day, hour) = (world.tick() / sim::DAY_TICKS, world.tick() % sim::DAY_TICKS);
            assert!(
                day < 2 * sim::DAYS_PER_YEAR,
                "seed {seed}: no second winter"
            );
            if hour == 0 {
                let on = world.winter_wear();
                winters += usize::from(on && !was);
                was = on;
                if day % 10 == 0 {
                    world.submit(Command::AddGoods {
                        at,
                        material: material::CLOTH,
                        amount: 30,
                    });
                }
                if day % 10 == 0 || winters == 2 {
                    eprintln!(
                        "seed {seed} day {day}: {} citizens, due {} and {} winter, spare {} and {} winter, tattered {}, cloth {}, looms {}",
                        world.citizens().len(),
                        world.due_clothes_count(),
                        world.due_winter_clothes_count(),
                        world.spare_clothes(),
                        world.spare_winter_clothes(),
                        world.tattered_count(),
                        world.stock(material::CLOTH),
                        world
                            .workshops()
                            .values()
                            .filter(|w| w.kind == sim::WorkshopKind::Loom)
                            .count(),
                    );
                }
            }
            world.step();
            admit(world);
        }
        for (id, _) in world.citizens().iter() {
            assert!(world.normal_left(id) > 0, "seed {seed}: a normal set");
            assert!(world.winter_left(id) > 0, "seed {seed}: a winter set");
        }
    }

    #[test]
    fn a_family_that_asks_is_let_in() {
        let args = Args {
            years: 0,
            founders: 7,
            depth: 2,
            world_size: sim::ATLAS_SIZES[0],
            ..super::super::base_args()
        };
        for answered in [false, true] {
            let (mut world, _) = embark(1, &args);
            let map = world.world_map();
            let (town, adult, route) = (0..map.settlements.len() as sim::SettlementId)
                .find_map(|t| {
                    let s = &map.settlements[usize::from(t)];
                    let route = map.route((s.x, s.y), map.site)?;
                    let adult = *world.people().adults_at(sim::Home::Town(t)).first()?;
                    Some((t, adult, route))
                })
                .expect("a town with a way here");
            let party = sim::Party::new(500, sim::Purpose::Migrants, vec![adult], town, route, map);
            let at = world.citizens().iter().next().expect("founders").1.pos;
            world.ask_for_tests(party, at);
            if answered {
                admit(&mut world);
            }
            world.step();
            assert_eq!(world.citizens().len(), 7 + usize::from(answered));
        }
    }
}
