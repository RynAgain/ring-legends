//! What the colony has against what it needs: beds, food and drink,
//! seats, workshops, stores, jobs and machines. [`World::needs_report`]
//! reads the world as it stands, plus a short daily log kept here. The
//! log is only counter bumps where eating, drinking and bench idling
//! already happen.

use std::collections::BTreeMap;

use super::craft::WorkshopKind;
use super::haul::STOCKPILE_CAPACITY;
use super::needs::Need;
use super::{Furniture, World, ZoneKind};
use crate::{LifeStage, Pos};

/// Days the log keeps.
pub const HISTORY_DAYS: usize = 5;
/// Ticks that make one sitting. Meals eaten within one window count as
/// eaters at the same time.
const MEAL_WINDOW: u64 = 300;
/// People in the family a town sends with each migrant wave.
const FAMILY: usize = 3;
/// A bench queue this long, with the bench hardly ever idle, wants
/// another bay.
const BAY_QUEUE: u32 = 3;
const BAY_IDLE_PERCENT: u32 = 10;
/// Change in daily use, in percent, that counts as a trend.
const TREND_PERCENT: u32 = 10;

/// One day of counters.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DayCount {
    pub food: u32,
    pub drink: u32,
    /// Most meals eaten in one [`MEAL_WINDOW`].
    pub peak_eaters: u16,
    /// Per workshop: ticks idle and ticks watched.
    pub benches: BTreeMap<Pos, (u32, u32)>,
}

/// The counters for today and the last few days.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NeedsLog {
    today: DayCount,
    /// Oldest first.
    days: Vec<DayCount>,
    /// The meal window now running and the meals eaten in it.
    window: (u64, u16),
}

impl NeedsLog {
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        for d in self.days.iter().chain(std::iter::once(&self.today)) {
            h.write(u64::from(d.food));
            h.write(u64::from(d.drink));
            h.write(u64::from(d.peak_eaters));
            for (p, &(idle, seen)) in &d.benches {
                h.pos(*p);
                h.write(u64::from(idle));
                h.write(u64::from(seen));
            }
        }
        h.write(self.window.0);
        h.write(u64::from(self.window.1));
    }

    /// Notes a unit of food or drink used. A meal also counts toward
    /// the eaters in its window.
    pub(super) fn used(&mut self, need: Need, tick: u64) {
        if need == Need::Thirst {
            self.today.drink += 1;
            return;
        }
        self.today.food += 1;
        let window = tick / MEAL_WINDOW;
        if self.window.0 != window {
            self.window = (window, 0);
        }
        self.window.1 += 1;
        self.today.peak_eaters = self.today.peak_eaters.max(self.window.1);
    }

    /// Closes today and starts another.
    pub(super) fn roll(&mut self) {
        let done = std::mem::take(&mut self.today);
        self.days.push(done);
        if self.days.len() > HISTORY_DAYS {
            self.days.remove(0);
        }
    }

    fn last_day(&self) -> &DayCount {
        self.days.last().unwrap_or(&self.today)
    }

    fn peak_eaters(&self) -> u16 {
        let past = self.days.iter().map(|d| d.peak_eaters).max().unwrap_or(0);
        past.max(self.today.peak_eaters)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Up,
    Flat,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BedsRow {
    pub bedrooms_owned: usize,
    pub bedrooms_free: usize,
    pub dorm_beds: usize,
    /// Everyone past babyhood.
    pub people: usize,
    pub expected_migrants: usize,
}

impl BedsRow {
    pub fn have(&self) -> usize {
        self.bedrooms_owned + self.bedrooms_free + self.dorm_beds
    }

    pub fn need(&self) -> usize {
        self.people + self.expected_migrants
    }
}

/// Food or drink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRow {
    pub stock: u32,
    /// Units used on the last full day.
    pub used_last_day: u32,
    /// Days the stock lasts at the average use of the logged days.
    /// `None` when nothing has been used yet.
    pub days_left: Option<u32>,
    pub trend: Trend,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatsRow {
    pub peak_eaters: u16,
    /// Seats there are. `None` until seats exist.
    pub have: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopRow {
    pub kind: WorkshopKind,
    pub benches: usize,
    /// Orders waiting, summed over the benches.
    pub queue: u32,
    /// Share of the last day the benches stood without a worker.
    pub idle_percent: u8,
    pub needs_bay: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreTier {
    Stockpile,
    Warehouse,
    Vault,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreRow {
    pub tier: StoreTier,
    pub tiles: usize,
    pub units: u32,
    pub fill_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterRow {
    pub in_reach: bool,
    pub pumps: usize,
    pub pumps_running: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachinesRow {
    /// The lowest share of full speed among networks with a load.
    /// `None` when no network has one.
    pub worst_power_percent: Option<u8>,
    pub water: WaterRow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsReport {
    pub beds: BedsRow,
    pub food: StockRow,
    pub drink: StockRow,
    pub seats: SeatsRow,
    /// Only kinds with a bench.
    pub workshops: Vec<WorkshopRow>,
    pub stores: Vec<StoreRow>,
    /// Open jobs by priority, index 0 first.
    pub open_jobs: Vec<usize>,
    pub machines: MachinesRow,
}

impl World {
    /// Counts one unit of food or drink used.
    pub(super) fn log_use(&mut self, need: Need) {
        self.needs_log.used(need, self.tick);
    }

    /// Counts a tick for every bench, idle when nobody works it.
    pub(super) fn log_bench_ticks(&mut self) {
        for (&at, shop) in &self.workshops {
            let (idle, seen) = self.needs_log.today.benches.entry(at).or_default();
            *seen += 1;
            *idle += u32::from(shop.worker.is_none());
        }
    }

    /// Starts a new day of counters and forgets benches that are gone.
    pub(super) fn roll_needs_log(&mut self) {
        self.needs_log.roll();
        let shops = &self.workshops;
        for d in &mut self.needs_log.days {
            d.benches.retain(|p, _| shops.contains_key(p));
        }
    }

    /// Open jobs at each priority, blueprints excluded.
    pub fn open_by_priority(&self) -> &[usize] {
        &self.open
    }

    pub fn needs_report(&self) -> NeedsReport {
        NeedsReport {
            beds: self.beds_row(),
            food: self.stock_row(Need::Hunger),
            drink: self.stock_row(Need::Thirst),
            seats: SeatsRow {
                peak_eaters: self.needs_log.peak_eaters(),
                have: Some(self.seat_count()),
            },
            workshops: self.workshop_rows(),
            stores: self.store_rows(),
            open_jobs: self.open.to_vec(),
            machines: MachinesRow {
                worst_power_percent: self.worst_power_percent(),
                water: self.water_row(),
            },
        }
    }

    fn beds_row(&self) -> BedsRow {
        let has_bed = |z: &super::Zone| {
            self.furniture
                .iter()
                .any(|(&p, &f)| f == Furniture::Bed && z.area.contains(p))
        };
        let mut row = BedsRow {
            bedrooms_owned: 0,
            bedrooms_free: 0,
            dorm_beds: 0,
            people: self
                .citizens
                .iter()
                .filter(|&(id, _)| self.stage_of(id) != LifeStage::Baby)
                .count(),
            expected_migrants: self.wave_size() * FAMILY,
        };
        for (_, z) in self.zones.iter() {
            match z.kind {
                ZoneKind::Bedroom if has_bed(z) => {
                    if z.owner.is_some() {
                        row.bedrooms_owned += 1;
                    } else {
                        row.bedrooms_free += 1;
                    }
                }
                ZoneKind::Dormitory => {
                    row.dorm_beds += self
                        .furniture
                        .iter()
                        .filter(|&(&p, &f)| f == Furniture::Bed && z.area.contains(p))
                        .count();
                }
                _ => {}
            }
        }
        row
    }

    fn stock_row(&self, need: Need) -> StockRow {
        let stock = need.relief().iter().map(|&m| self.stock(m)).sum();
        let used = |d: &DayCount| {
            if need == Need::Hunger {
                d.food
            } else {
                d.drink
            }
        };
        let log = &self.needs_log;
        let past: Vec<u32> = if log.days.is_empty() {
            vec![used(&log.today)]
        } else {
            log.days.iter().map(used).collect()
        };
        let total: u32 = past.iter().sum();
        let days_left = (total > 0).then(|| stock * past.len() as u32 / total);
        let last = *past.last().expect("never empty");
        let earlier = &past[..past.len() - 1];
        let trend = if earlier.is_empty() {
            Trend::Flat
        } else {
            let base = earlier.iter().sum::<u32>() * 100 / earlier.len() as u32;
            if last * 100 > base * (100 + TREND_PERCENT) / 100 {
                Trend::Up
            } else if last * 100 < base * (100 - TREND_PERCENT) / 100 {
                Trend::Down
            } else {
                Trend::Flat
            }
        };
        StockRow {
            stock,
            used_last_day: last,
            days_left,
            trend,
        }
    }

    fn workshop_rows(&self) -> Vec<WorkshopRow> {
        let day = self.needs_log.last_day();
        WorkshopKind::ALL
            .iter()
            .filter_map(|&kind| {
                let (mut benches, mut queue, mut idle, mut seen) = (0, 0u32, 0u32, 0u32);
                for (at, shop) in self.workshops.iter().filter(|(_, w)| w.kind == kind) {
                    benches += 1;
                    queue += u32::from(shop.orders);
                    let (i, s) = day.benches.get(at).copied().unwrap_or((0, 0));
                    idle += i;
                    seen += s;
                }
                if benches == 0 {
                    return None;
                }
                let idle_percent = if seen == 0 { 100 } else { idle * 100 / seen };
                Some(WorkshopRow {
                    kind,
                    benches,
                    queue,
                    idle_percent: idle_percent as u8,
                    needs_bay: queue >= BAY_QUEUE && idle_percent < BAY_IDLE_PERCENT,
                })
            })
            .collect()
    }

    fn store_rows(&self) -> Vec<StoreRow> {
        let mut tiers: BTreeMap<u8, (StoreTier, Vec<Pos>)> = BTreeMap::new();
        for (_, z) in self.zones.iter() {
            let tier = match z.kind {
                ZoneKind::Warehouse => (1, StoreTier::Warehouse),
                ZoneKind::Vault => (2, StoreTier::Vault),
                _ => continue,
            };
            tiers
                .entry(tier.0)
                .or_insert((tier.1, Vec::new()))
                .1
                .extend(z.area.positions());
        }
        let walled: std::collections::BTreeSet<Pos> = tiers
            .values()
            .flat_map(|(_, t)| t.iter().copied())
            .collect();
        let plain: Vec<Pos> = self
            .stockpile
            .iter()
            .copied()
            .filter(|p| !walled.contains(p))
            .collect();
        tiers.insert(0, (StoreTier::Stockpile, plain));
        tiers
            .into_values()
            .map(|(tier, tiles)| {
                let units: u32 = tiles
                    .iter()
                    .filter_map(|p| self.piles.get(p))
                    .map(|pile| u32::from(pile.amount))
                    .sum();
                let room = tiles.len() as u32 * u32::from(STOCKPILE_CAPACITY);
                let fill = if room == 0 {
                    0
                } else {
                    (units * 100 / room).min(100)
                };
                StoreRow {
                    tier,
                    tiles: tiles.len(),
                    units,
                    fill_percent: fill as u8,
                }
            })
            .collect()
    }

    fn water_row(&self) -> WaterRow {
        let pumps: Vec<_> = self
            .furniture
            .keys()
            .filter_map(|&p| self.pump_info(p))
            .collect();
        WaterRow {
            in_reach: self.water_in_reach(),
            pumps: pumps.len(),
            pumps_running: pumps.iter().filter(|i| i.rate > 0).count(),
        }
    }
}
