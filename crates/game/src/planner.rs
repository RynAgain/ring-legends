//! The Needs panel: what the colony has against what it needs, read from
//! `World::needs_report` and refreshed at most once per [`REFRESH_TICKS`].

use bevy::prelude::Color;
use sim::{
    DistrictBeds, Furniture, NeedsReport, Pos, StoreTier, Trend, WorkshopKind, World, ZoneKind,
};

use crate::alerts::FixKind;
use crate::{Action, PanelRow};

/// Ticks between two reads of the world while the panel is open.
pub const REFRESH_TICKS: u64 = 50;
/// Spare beds are this share of the people, at least [`SPARE_MIN`].
const SPARE_PERCENT: usize = 10;
const SPARE_MIN: usize = 2;
pub const FOOD_BAD_DAYS: u32 = 2;
pub const FOOD_WARN_DAYS: u32 = 5;
pub const FILL_BAD: u8 = 90;
const FILL_WARN: u8 = 75;
pub const POWER_BAD: u8 = 50;
pub const POWER_WARN: u8 = 90;

const GOOD: Color = Color::srgb(0.55, 0.9, 0.55);
const WARN: Color = Color::srgb(1.0, 0.75, 0.35);
const BAD: Color = Color::srgb(0.95, 0.45, 0.4);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Plain,
    Good,
    Warn,
    Bad,
}

impl Status {
    fn color(self) -> Option<Color> {
        match self {
            Status::Plain => None,
            Status::Good => Some(GOOD),
            Status::Warn => Some(WARN),
            Status::Bad => Some(BAD),
        }
    }
}

/// Where each Go button takes the camera.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Spots {
    pub free_bed: Option<Pos>,
    pub stockpile: Option<Pos>,
    pub warehouse: Option<Pos>,
    pub vault: Option<Pos>,
    pub benches: Vec<(WorkshopKind, Pos)>,
    pub pump: Option<Pos>,
    /// Benches with orders waiting and none of their input in the colony.
    pub starved: Vec<(WorkshopKind, Pos)>,
}

/// One read of the world, and the tick it was taken at.
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub tick: u64,
    pub report: NeedsReport,
    pub spots: Spots,
    pub districts: Vec<DistrictBeds>,
}

impl Snapshot {
    pub fn take(world: &World) -> Snapshot {
        Snapshot {
            tick: world.tick(),
            report: world.needs_report(),
            spots: spots(world),
            districts: world.district_beds(),
        }
    }

    /// Whether the panel should read the world again. A tick that went
    /// backwards means a load.
    pub fn stale(&self, tick: u64) -> bool {
        tick < self.tick || tick - self.tick >= REFRESH_TICKS
    }
}

fn spots(world: &World) -> Spots {
    let bed_in = |area: sim::Area| {
        area.positions()
            .find(|p| world.furniture().get(p) == Some(&Furniture::Bed))
    };
    let first_zone = |kind: ZoneKind| {
        world
            .zones()
            .iter()
            .find(|(_, z)| z.kind == kind)
            .and_then(|(_, z)| z.area.positions().next())
    };
    let free_bed = world
        .zones()
        .iter()
        .filter(|(_, z)| {
            z.kind == ZoneKind::Dormitory || (z.kind == ZoneKind::Bedroom && z.owner.is_none())
        })
        .find_map(|(_, z)| bed_in(z.area));
    let mut benches: Vec<(WorkshopKind, Pos)> = Vec::new();
    for (&at, shop) in world.workshops() {
        if !benches.iter().any(|b| b.0 == shop.kind) {
            benches.push((shop.kind, at));
        }
    }
    Spots {
        free_bed,
        stockpile: world.stockpile().iter().next().copied(),
        warehouse: first_zone(ZoneKind::Warehouse),
        vault: first_zone(ZoneKind::Vault),
        benches,
        pump: world
            .furniture()
            .keys()
            .copied()
            .find(|&p| world.pump_info(p).is_some()),
        starved: world
            .workshops()
            .iter()
            .filter(|(_, w)| w.orders > 0 && w.held == 0 && world.stock(w.recipe().input) == 0)
            .map(|(&at, w)| (w.kind, at))
            .collect(),
    }
}

/// Beds the colony wants beyond its people and the migrants on the way.
fn spare(people: usize) -> usize {
    (people * SPARE_PERCENT / 100).max(SPARE_MIN)
}

/// A line, its colour, and the place its Go button leads to.
type Line = (PanelRow, Status);

fn go(at: Option<Pos>) -> Vec<(Option<Action>, String)> {
    vec![(at.map(Action::Goto), "Go".to_string())]
}

fn row(text: String, status: Status, at: Option<Pos>) -> Line {
    let mut cells = vec![(None, text)];
    cells.extend(go(at));
    (cells, status)
}

fn beds_line(report: &NeedsReport, at: Option<Pos>) -> Line {
    let b = &report.beds;
    let have = b.have();
    let need = b.need() + spare(b.people);
    let status = if have < b.need() {
        Status::Bad
    } else if have < need {
        Status::Warn
    } else {
        Status::Good
    };
    row(format!("Beds {have}/{need}"), status, at)
}

fn district_lines(snap: &Snapshot) -> Vec<Line> {
    snap.districts
        .iter()
        .map(|d| {
            let status = if d.have < d.need {
                Status::Warn
            } else {
                Status::Good
            };
            row(
                format!("{} beds {}/{}", d.name, d.have, d.need),
                status,
                None,
            )
        })
        .collect()
}

fn stock_line(name: &str, row_: &sim::StockRow, at: Option<Pos>) -> Line {
    let arrow = match row_.trend {
        Trend::Up => "^",
        Trend::Flat => "=",
        Trend::Down => "v",
    };
    let (text, status) = match row_.days_left {
        None => (format!("{name} {} (-)", row_.stock), Status::Plain),
        Some(d) => {
            let status = if d < FOOD_BAD_DAYS {
                Status::Bad
            } else if d < FOOD_WARN_DAYS {
                Status::Warn
            } else {
                Status::Good
            };
            (format!("{name} {} ({d}d) {arrow}", row_.stock), status)
        }
    };
    row(text, status, at)
}

fn seats_line(report: &NeedsReport) -> Line {
    let s = &report.seats;
    match s.have {
        None => row(format!("Seats -/{}", s.peak_eaters), Status::Plain, None),
        Some(have) => {
            let status = if have < s.peak_eaters {
                Status::Warn
            } else {
                Status::Good
            };
            row(format!("Seats {have}/{}", s.peak_eaters), status, None)
        }
    }
}

fn workshop_lines(snap: &Snapshot) -> Vec<Line> {
    snap.report
        .workshops
        .iter()
        .map(|w| {
            let at = snap
                .spots
                .benches
                .iter()
                .find(|b| b.0 == w.kind)
                .map(|b| b.1);
            let bay = if w.needs_bay { "needs bay" } else { "" };
            let mut cells = vec![
                (None, format!("{:?} x{} q{}", w.kind, w.benches, w.queue)),
                (None, format!("idle {}%", w.idle_percent)),
                (None, bay.to_string()),
            ];
            cells.extend(go(at));
            let status = if w.needs_bay {
                Status::Warn
            } else {
                Status::Good
            };
            (cells, status)
        })
        .collect()
}

fn store_lines(snap: &Snapshot) -> Vec<Line> {
    snap.report
        .stores
        .iter()
        .map(|s| {
            let (name, at) = match s.tier {
                StoreTier::Stockpile => ("Stockpile", snap.spots.stockpile),
                StoreTier::Warehouse => ("Warehouse", snap.spots.warehouse),
                StoreTier::Vault => ("Vault", snap.spots.vault),
            };
            let status = if s.tiles == 0 {
                Status::Plain
            } else if s.fill_percent >= FILL_BAD {
                Status::Bad
            } else if s.fill_percent >= FILL_WARN {
                Status::Warn
            } else {
                Status::Good
            };
            row(format!("{name} {}%", s.fill_percent), status, at)
        })
        .collect()
}

fn jobs_line(report: &NeedsReport) -> Line {
    let counts: Vec<String> = report
        .open_jobs
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{}:{n}", i + 1))
        .collect();
    (
        vec![(None, format!("Open jobs {}", counts.join(" ")))],
        Status::Plain,
    )
}

fn machine_lines(snap: &Snapshot) -> Vec<Line> {
    let m = &snap.report.machines;
    let (power, status) = match m.worst_power_percent {
        None => ("Power -".to_string(), Status::Plain),
        Some(p) => {
            let status = if p < POWER_BAD {
                Status::Bad
            } else if p < POWER_WARN {
                Status::Warn
            } else {
                Status::Good
            };
            (format!("Power {p}%"), status)
        }
    };
    let w = &m.water;
    let water_status = if !w.in_reach {
        Status::Bad
    } else if w.pumps_running < w.pumps {
        Status::Warn
    } else {
        Status::Good
    };
    vec![
        (vec![(None, power)], status),
        row(
            format!("Water {}/{} pumps", w.pumps_running, w.pumps),
            water_status,
            snap.spots.pump,
        ),
    ]
}

fn lines(snap: &Snapshot) -> Vec<Line> {
    let r = &snap.report;
    let mut out = vec![beds_line(r, snap.spots.free_bed)];
    out.extend(district_lines(snap));
    out.extend([
        stock_line("Food", &r.food, snap.spots.stockpile),
        stock_line("Drink", &r.drink, snap.spots.stockpile),
        seats_line(r),
    ]);
    out.extend(workshop_lines(snap));
    out.extend(store_lines(snap));
    out.push(jobs_line(r));
    out.extend(machine_lines(snap));
    out
}

/// The panel's rows: the title, then a line a need. Read-only for now;
/// fix buttons go after each Go.
pub fn rows(snap: Option<&Snapshot>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Needs (0)".to_string())]];
    if let Some(s) = snap {
        rows.extend(lines(s).into_iter().map(|l| l.0));
    }
    rows
}

/// The colour of each cell of [`rows`]. A line's status colours its text.
pub fn tints(snap: Option<&Snapshot>) -> Vec<Vec<Option<Color>>> {
    let mut out = vec![vec![None]];
    if let Some(s) = snap {
        out.extend(lines(s).into_iter().map(|(cells, status)| {
            let mut t = vec![None; cells.len()];
            t[0] = status.color();
            t
        }));
    }
    out
}

/// A need the colony is failing, for the alert stack.
pub struct Gap {
    pub what: FixKind,
    pub text: String,
    /// Red rather than amber.
    pub bad: bool,
    pub at: Option<Pos>,
}

fn gap(what: FixKind, text: String, bad: bool, at: Option<Pos>) -> Gap {
    Gap {
        what,
        text,
        bad,
        at,
    }
}

fn bed_gap(snap: &Snapshot) -> Option<Gap> {
    let b = &snap.report.beds;
    let (have, need) = (b.have(), b.need());
    let at = snap.spots.free_bed;
    if have < need {
        return Some(gap(
            FixKind::Beds,
            format!("Beds short: {have} for {need}"),
            true,
            at,
        ));
    }
    let wanted = need + spare(b.people);
    if have < wanted {
        return Some(gap(
            FixKind::Beds,
            format!("Beds {have}/{wanted}, no spare"),
            false,
            at,
        ));
    }
    let d = snap.districts.iter().find(|d| d.have < d.need)?;
    Some(gap(
        FixKind::Beds,
        format!("{} beds {}/{}", d.name, d.have, d.need),
        false,
        at,
    ))
}

fn days_gap(what: FixKind, name: &str, row_: &sim::StockRow, at: Option<Pos>) -> Option<Gap> {
    let d = row_.days_left?;
    (d < FOOD_WARN_DAYS).then(|| {
        gap(
            what,
            format!("{name} lasts {d} days"),
            d < FOOD_BAD_DAYS,
            at,
        )
    })
}

fn seat_gap(report: &NeedsReport) -> Option<Gap> {
    let s = &report.seats;
    let have = s.have?;
    (have < s.peak_eaters).then(|| {
        gap(
            FixKind::Seats,
            format!("Seats {have}/{}", s.peak_eaters),
            false,
            None,
        )
    })
}

fn starved_gap(snap: &Snapshot) -> Option<Gap> {
    let &(kind, at) = snap.spots.starved.first()?;
    Some(gap(
        FixKind::Workshop,
        format!("{kind:?} has orders but no input"),
        false,
        Some(at),
    ))
}

fn store_gap(snap: &Snapshot) -> Option<Gap> {
    let s = snap
        .report
        .stores
        .iter()
        .find(|s| s.tiles > 0 && s.fill_percent >= FILL_BAD)?;
    let (name, at) = match s.tier {
        StoreTier::Stockpile => ("Stockpile", snap.spots.stockpile),
        StoreTier::Warehouse => ("Warehouse", snap.spots.warehouse),
        StoreTier::Vault => ("Vault", snap.spots.vault),
    };
    Some(gap(
        FixKind::Store,
        format!("{name} {}% full", s.fill_percent),
        true,
        at,
    ))
}

fn power_gap(report: &NeedsReport) -> Option<Gap> {
    let p = report.machines.worst_power_percent?;
    (p < POWER_WARN).then(|| gap(FixKind::Power, format!("Power {p}%"), p < POWER_BAD, None))
}

fn water_gap(snap: &Snapshot) -> Option<Gap> {
    let w = &snap.report.machines.water;
    let at = snap.spots.pump;
    if !w.in_reach {
        return Some(gap(
            FixKind::Water,
            "No water in reach".to_string(),
            true,
            at,
        ));
    }
    (w.pumps_running < w.pumps).then(|| {
        gap(
            FixKind::Water,
            format!("Water {}/{} pumps", w.pumps_running, w.pumps),
            false,
            at,
        )
    })
}

/// Every need not met, one gap a kind, from the snapshot. Clothes come
/// from the world, which counts them without a report.
pub fn gaps(snap: &Snapshot) -> Vec<Gap> {
    let r = &snap.report;
    [
        bed_gap(snap),
        days_gap(FixKind::Food, "Food", &r.food, snap.spots.stockpile),
        days_gap(FixKind::Drink, "Drink", &r.drink, snap.spots.stockpile),
        seat_gap(r),
        starved_gap(snap),
        store_gap(snap),
        power_gap(r),
        water_gap(snap),
    ]
    .into_iter()
    .flatten()
    .collect()
}
