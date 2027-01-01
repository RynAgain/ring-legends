//! The auto fort: a level per part of the colony's upkeep (see AUTOFORT.md).
//! Level 0 does nothing, 1 only advises, 2 makes a pending list the player
//! accepts or rejects, 3 issues the same commands straight away and logs
//! them. A governor runs one part a day, each at its own tick of the day,
//! so one tick never runs them all. Whatever the player did by hand stays
//! theirs: every part and the governor itself skip it. The director
//! (autodirector.rs) reads the colony once a day and steers the parts.

use std::collections::{BTreeSet, VecDeque};

use super::autoplan::{RoomFor, RoomScan, plan_rooms};
use super::autoplan_life::{plan_clothing, plan_food_for};
use super::autoplan_ops::plan_inputs;
use super::{Fnv, Need, World};
use crate::{Area, CitizenId, Command, DAY_TICKS, Event, Pos, ZoneId};

/// Items the pending list holds; the rest wait for the next day.
pub const PENDING_MAX: usize = 40;
/// Auto actions the log keeps.
pub const LOG_CAP: usize = 30;
/// Boxes of hand-edited tiles remembered; the oldest are forgotten.
const MANUAL_AREAS: usize = 200;
/// Ticks between the passes of two parts in a day.
const STAGGER: u64 = DAY_TICKS / AutoPart::ALL.len() as u64;
/// Tick of the day the first part runs at.
const FIRST_PASS: u64 = 20;
/// Tiles of search box one tick of Layout's pass scans. A box is scanned
/// whole, so a tick runs boxes until this many tiles are spent.
const SCAN_TILES: i64 = 4000;

/// What the auto fort looks after.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum AutoPart {
    Layout,
    Dig,
    Mining,
    Zones,
    Jobs,
    Production,
    Food,
    Clothing,
    BedroomQuality,
    Housing,
    Machines,
    Defence,
}

impl AutoPart {
    pub const ALL: [AutoPart; 12] = [
        AutoPart::Layout,
        AutoPart::Dig,
        AutoPart::Mining,
        AutoPart::Zones,
        AutoPart::Jobs,
        AutoPart::Production,
        AutoPart::Food,
        AutoPart::Clothing,
        AutoPart::BedroomQuality,
        AutoPart::Housing,
        AutoPart::Machines,
        AutoPart::Defence,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            AutoPart::Layout => "Layout",
            AutoPart::Dig => "Dig",
            AutoPart::Mining => "Mining",
            AutoPart::Zones => "Zones",
            AutoPart::Jobs => "Jobs",
            AutoPart::Production => "Production",
            AutoPart::Food => "Food",
            AutoPart::Clothing => "Clothing",
            AutoPart::BedroomQuality => "Bedroom quality",
            AutoPart::Housing => "Housing",
            AutoPart::Machines => "Machines",
            AutoPart::Defence => "Defence",
        }
    }

    /// Machines only advise.
    pub fn max_level(self) -> u8 {
        if self == AutoPart::Machines { 1 } else { 3 }
    }
}

/// One setting that sets every part's level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Preset {
    Manual,
    Advisor,
    Architect,
    Overseer,
    FullAuto,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Preset::Manual,
        Preset::Advisor,
        Preset::Architect,
        Preset::Overseer,
        Preset::FullAuto,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Manual => "Manual",
            Preset::Advisor => "Advisor",
            Preset::Architect => "Architect",
            Preset::Overseer => "Overseer",
            Preset::FullAuto => "Full auto",
        }
    }

    pub fn level_for(self, part: AutoPart) -> u8 {
        let level = match self {
            Preset::Manual => 0,
            Preset::Advisor => 1,
            Preset::Architect => 2,
            Preset::Overseer => match part {
                AutoPart::Layout | AutoPart::Dig | AutoPart::Mining | AutoPart::Zones => 2,
                _ => 3,
            },
            Preset::FullAuto => 3,
        };
        level.min(part.max_level())
    }
}

/// What a part may do in one pass at level 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Caps {
    /// Proposals applied, or added to the pending list, in one pass.
    pub per_day: u8,
}

/// One part's settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PartCfg {
    pub level: u8,
    /// Where the part may act. Only ever a limit.
    pub area: Option<Area>,
    pub caps: Caps,
}

impl PartCfg {
    pub(super) fn new(part: AutoPart) -> PartCfg {
        let per_day = match part {
            AutoPart::Layout | AutoPart::Dig | AutoPart::BedroomQuality => 1,
            _ => 3,
        };
        PartCfg {
            level: 0,
            area: None,
            caps: Caps { per_day },
        }
    }
}

/// What a part would do: the commands, how to take them back, and where.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Proposal {
    pub label: String,
    pub at: Option<Pos>,
    /// Empty when the part can only advise.
    pub commands: Vec<Command>,
    /// Empty when there is no inverse.
    pub undo: Vec<Command>,
}

/// What the player's Fix button asks the planners to put right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixGoal {
    Beds,
    Seats,
    Bay,
    Store,
    Food,
    Drink,
    /// A workshop with orders and no input.
    Starved,
    Clothes,
}

/// A proposal waiting for the player.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pending {
    pub id: u32,
    pub part: AutoPart,
    pub label: String,
    pub at: Option<Pos>,
    commands: Vec<Command>,
}

/// An action the governor took.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Done {
    pub id: u32,
    pub tick: u64,
    pub part: AutoPart,
    pub label: String,
    pub at: Option<Pos>,
    undo: Vec<Command>,
}

impl Done {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
}

/// A line of advice from a part at level 1 and up.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Advice {
    pub part: AutoPart,
    pub label: String,
    pub at: Option<Pos>,
}

/// What the player placed or assigned by hand.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Manual {
    areas: VecDeque<Area>,
    citizens: BTreeSet<CitizenId>,
    zones: BTreeSet<ZoneId>,
}

/// What the Defence part has built, so it is not counted or built twice.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct DefenceWork {
    /// Ways down it walled off, by the stair at the bottom.
    pub closed: BTreeSet<Pos>,
    /// Wall tiles that take metal before anything else.
    pub metal: BTreeSet<Pos>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AutoFort {
    parts: Vec<PartCfg>,
    pending: Vec<Pending>,
    log: VecDeque<Done>,
    advice: Vec<Advice>,
    manual: Manual,
    next_id: u32,
    pub(super) director: super::autodirector::Director,
    pub(super) defence: DefenceWork,
    /// The Layout pass in progress, worked a few boxes a tick.
    #[serde(default)]
    pub(super) layout_scan: Option<RoomScan>,
}

impl Default for AutoFort {
    fn default() -> Self {
        AutoFort {
            parts: AutoPart::ALL.iter().map(|&p| PartCfg::new(p)).collect(),
            pending: Vec::new(),
            log: VecDeque::new(),
            advice: Vec::new(),
            manual: Manual::default(),
            next_id: 1,
            director: Default::default(),
            defence: DefenceWork::default(),
            layout_scan: None,
        }
    }
}

impl AutoFort {
    pub(super) fn hash_into(&self, h: &mut Fnv) {
        for c in &self.parts {
            h.write(u64::from(c.level));
            h.write(u64::from(c.caps.per_day));
            if let Some(a) = c.area {
                h.pos(a.min());
                h.pos(a.max());
            }
        }
        for p in &self.pending {
            h.write(u64::from(p.id));
            h.write(p.part as u64);
            hash_text(h, &p.label);
            hash_text(h, &format!("{:?}", p.commands));
        }
        for d in &self.log {
            h.write(u64::from(d.id));
            h.write(d.tick);
            h.write(d.part as u64);
            hash_text(h, &d.label);
            hash_text(h, &format!("{:?}", d.undo));
        }
        for a in &self.advice {
            h.write(a.part as u64);
            hash_text(h, &a.label);
        }
        for a in &self.manual.areas {
            h.pos(a.min());
            h.pos(a.max());
        }
        for &c in &self.manual.citizens {
            h.write(u64::from(c.index()));
        }
        for &z in &self.manual.zones {
            h.write(u64::from(z.index()));
        }
        h.write(u64::from(self.next_id));
        self.director.hash_into(h);
        for &p in &self.defence.closed {
            h.pos(p);
        }
        h.write(u64::MAX);
        for &p in &self.defence.metal {
            h.pos(p);
        }
    }

    fn note_manual(&mut self, command: &Command) {
        match command {
            Command::SetLabors { citizen, .. }
            | Command::SetLaborPriority { citizen, .. }
            | Command::SetDoctor { citizen, .. }
            | Command::AssignBurrow { citizen, .. } => {
                self.manual.citizens.insert(*citizen);
            }
            Command::AssignBedroom { zone, citizen } => {
                self.manual.zones.insert(*zone);
                self.manual.citizens.extend(citizen);
            }
            _ => {
                if let Some(area) = hand_area(command) {
                    if self.manual.areas.len() >= MANUAL_AREAS {
                        self.manual.areas.pop_front();
                    }
                    self.manual.areas.push_back(area);
                }
            }
        }
    }
}

#[cfg(test)]
impl World {
    /// Makes what a test placed by hand pass for the auto fort's own.
    pub(super) fn forget_hand_areas(&mut self) {
        self.autofort.manual.areas.clear();
    }
}

/// The tiles a hand-placed order covers, for the orders that place or
/// assign something.
fn hand_area(command: &Command) -> Option<Area> {
    match command {
        Command::Designate { area, .. }
        | Command::SetStockpile { area, .. }
        | Command::SetZone { area, .. }
        | Command::SetFarm { area, .. }
        | Command::SetGather { area, .. }
        | Command::MarkTrees { area, .. }
        | Command::PlaceFurniture { area, .. }
        | Command::PlanFurniture { area, .. }
        | Command::PlanWall { area, .. }
        | Command::PlanFloor { area, .. }
        | Command::PlanReplace { area, .. }
        | Command::PlanStairwell { area }
        | Command::Flatten { area }
        | Command::PlaceMechanism { area, .. }
        | Command::PlanMechanism { area, .. }
        | Command::PlanMechanismOf { area, .. }
        | Command::PlanPiece { area, .. } => Some(*area),
        Command::KeepSet { at, .. }
        | Command::QueueAdd { at, .. }
        | Command::QueueAddOf { at, .. }
        | Command::KeepSetOf { at, .. }
        | Command::QueueRemove { at, .. }
        | Command::QueueMove { at, .. }
        | Command::QueueSetCount { at, .. }
        | Command::QueueClear { at }
        | Command::SetStoreBins { at, .. }
        | Command::SetWarehouse { at, .. } => Some(Area::single(*at)),
        Command::PlaceStamp { stamp, at, .. } => {
            let (w, h, d) = stamp.size();
            Some(Area::new(
                at.offset(0, 0, 1 - d),
                at.offset(w - 1, h - 1, 0),
            ))
        }
        _ => None,
    }
}

fn hash_text(h: &mut Fnv, text: &str) {
    for b in text.bytes() {
        h.write(u64::from(b));
    }
}

/// What a part would do now. Parts plug in here; each reads the world and
/// its own settings and changes nothing.
type Plan = fn(&World, &PartCfg) -> Vec<Proposal>;

fn plan_for(part: AutoPart) -> Plan {
    match part {
        AutoPart::Layout => super::autoplan::plan_layout,
        AutoPart::Dig => super::autoplan::plan_dig,
        AutoPart::Mining => super::autoplan::plan_mining,
        AutoPart::Housing => super::autoplan_housing::plan_housing,
        AutoPart::Zones => super::autoplan_ops::plan_zones,
        AutoPart::Jobs => super::autoplan_ops::plan_jobs,
        AutoPart::Production => super::autoplan_ops::plan_production,
        AutoPart::Food => super::autoplan_life::plan_food,
        AutoPart::Clothing => super::autoplan_life::plan_clothing,
        AutoPart::BedroomQuality => super::autoplan_life::plan_bedroom,
        AutoPart::Machines => plan_machines,
        AutoPart::Defence => super::autodefence::plan_defence,
    }
}

/// Power and water alerts from the needs report. Advice only.
fn plan_machines(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let row = world.needs_report().machines;
    let mut out = Vec::new();
    let mut advise = |label: String| {
        out.push(Proposal {
            label,
            at: None,
            commands: Vec::new(),
            undo: Vec::new(),
        });
    };
    if let Some(percent) = row.worst_power_percent.filter(|&p| p < 100) {
        advise(format!("Power short: a network runs at {percent}%"));
    }
    if row.water.pumps > row.water.pumps_running {
        let stopped = row.water.pumps - row.water.pumps_running;
        advise(format!("{stopped} pumps are not running"));
    }
    for &(id, need) in &world.needs_report().cut_off {
        let name = world.name_of(id);
        let what = if need == Need::Hunger {
            "food"
        } else {
            "drink"
        };
        advise(format!(
            "{name} is cut off from {what}; a way out is queued"
        ));
    }
    out
}

impl World {
    /// What the part for `goal` would do now, as the auto fort would pick
    /// it, without doing it: the first proposal with commands, else the
    /// first line of advice. Changes nothing, whatever the part's level.
    pub fn preview_fix(&self, goal: FixGoal) -> Option<Proposal> {
        let cfg = PartCfg::new(AutoPart::Layout);
        let found = match goal {
            FixGoal::Beds => plan_rooms(self, &cfg, Some(RoomFor::Beds)),
            FixGoal::Seats => plan_rooms(self, &cfg, Some(RoomFor::Seats)),
            FixGoal::Bay => plan_rooms(self, &cfg, Some(RoomFor::Bay)),
            FixGoal::Store => plan_rooms(self, &cfg, Some(RoomFor::Store)),
            FixGoal::Food => plan_food_for(self, &cfg, true, false),
            FixGoal::Drink => plan_food_for(self, &cfg, false, true),
            FixGoal::Starved => {
                let mut out = Vec::new();
                plan_inputs(self, &mut out);
                out
            }
            FixGoal::Clothes => plan_clothing(self, &cfg),
        };
        let at = found.iter().position(|p| !p.commands.is_empty());
        found.into_iter().nth(at.unwrap_or(0))
    }

    pub fn auto_level(&self, part: AutoPart) -> u8 {
        self.autofort.parts[part.index()].level
    }

    pub fn auto_area(&self, part: AutoPart) -> Option<Area> {
        self.autofort.parts[part.index()].area
    }

    pub fn auto_caps(&self, part: AutoPart) -> Caps {
        self.autofort.parts[part.index()].caps
    }

    pub fn auto_pending(&self) -> &[Pending] {
        &self.autofort.pending
    }

    pub fn auto_log(&self) -> impl Iterator<Item = &Done> {
        self.autofort.log.iter().rev()
    }

    pub fn auto_advice(&self) -> &[Advice] {
        &self.autofort.advice
    }

    /// Posts a line of advice from `part`, for the tests.
    #[cfg(test)]
    pub(super) fn post_advice_for_tests(&mut self, part: AutoPart) {
        self.autofort.advice.push(Advice {
            part,
            label: "stale".to_string(),
            at: None,
        });
    }

    /// Whether the player placed or assigned something on this tile by
    /// hand. Auto parts leave such tiles alone.
    pub(super) fn manual_areas(&self) -> impl Iterator<Item = &Area> {
        self.autofort.manual.areas.iter()
    }

    pub fn is_manual(&self, at: Pos) -> bool {
        self.autofort.manual.areas.iter().any(|a| a.contains(at))
    }

    pub fn is_manual_citizen(&self, citizen: CitizenId) -> bool {
        self.autofort.manual.citizens.contains(&citizen)
    }

    pub fn is_manual_zone(&self, zone: ZoneId) -> bool {
        self.autofort.manual.zones.contains(&zone)
    }

    /// Notes what a command from the player touches.
    pub(super) fn note_manual(&mut self, command: &Command) {
        self.autofort.note_manual(command);
    }

    pub(super) fn set_auto_level(&mut self, part: AutoPart, level: u8) {
        self.autofort.parts[part.index()].level = level.min(part.max_level());
        if level == 0 {
            self.autofort.pending.retain(|p| p.part != part);
            self.autofort.advice.retain(|a| a.part != part);
        }
    }

    pub(super) fn set_auto_area(&mut self, part: AutoPart, area: Option<Area>) {
        self.autofort.parts[part.index()].area = area;
    }

    pub(super) fn set_auto_preset(&mut self, preset: super::Preset) {
        for part in AutoPart::ALL {
            self.set_auto_level(part, preset.level_for(part));
        }
    }

    pub(super) fn accept_pending(&mut self, id: u32) {
        let Some(at) = self.autofort.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let item = self.autofort.pending.remove(at);
        for command in item.commands {
            self.apply(command);
        }
    }

    pub(super) fn reject_pending(&mut self, id: u32) {
        self.autofort.pending.retain(|p| p.id != id);
    }

    pub(super) fn accept_all_pending(&mut self) {
        for item in std::mem::take(&mut self.autofort.pending) {
            for command in item.commands {
                self.apply(command);
            }
        }
    }

    pub(super) fn undo_auto(&mut self, id: u32) {
        let Some(done) = self.autofort.log.iter_mut().find(|d| d.id == id) else {
            return;
        };
        for command in std::mem::take(&mut done.undo) {
            self.apply(command);
        }
    }

    /// The part due at this tick of the day, if any.
    fn due_part(&self) -> Option<AutoPart> {
        let at = self.tick % DAY_TICKS;
        AutoPart::ALL
            .into_iter()
            .find(|p| at == FIRST_PASS + p.index() as u64 * STAGGER)
    }

    /// One part's daily pass. Layout's is worked through over the ticks
    /// after it starts.
    pub(super) fn run_auto_fort(&mut self) {
        self.run_director();
        if self.fort_has_plan() {
            // The fort plan lays the rooms out: Layout invents none.
            self.autofort.layout_scan = None;
        }
        if let Some(mut scan) = self.autofort.layout_scan.take() {
            let level = self.autofort.parts[AutoPart::Layout.index()].level;
            if level > 0 {
                match scan.step(self, SCAN_TILES) {
                    Some(found) => self.settle(AutoPart::Layout, &scan.cfg.clone(), found),
                    None => self.autofort.layout_scan = Some(scan),
                }
            }
        }
        let Some(part) = self.due_part() else {
            return;
        };
        let mut cfg = self.autofort.parts[part.index()].clone();
        cfg.caps.per_day = self.director_cap(part, cfg.caps.per_day);
        if part != AutoPart::Layout || cfg.level == 0 {
            self.autofort.advice.retain(|a| a.part != part);
        }
        if cfg.level == 0 {
            return;
        }
        if part == AutoPart::Layout && self.fort_has_plan() {
            self.autofort.advice.retain(|a| a.part != part);
            return;
        }
        if part == AutoPart::Housing && cfg.level >= 2 {
            self.surface_housing_moves();
        }
        let found = if part == AutoPart::Layout {
            // A pass still running at the next one's start is dropped.
            let Some(mut scan) = RoomScan::begin(self, &cfg, None) else {
                self.autofort.advice.retain(|a| a.part != part);
                return;
            };
            match scan.step(self, SCAN_TILES) {
                Some(found) => found,
                None => {
                    self.autofort.layout_scan = Some(scan);
                    return;
                }
            }
        } else {
            plan_for(part)(self, &cfg)
        };
        self.settle(part, &cfg, found);
    }

    /// What a part found: advice listed, and the first few doable
    /// proposals offered or done, by the part's level.
    fn settle(&mut self, part: AutoPart, cfg: &PartCfg, mut found: Vec<Proposal>) {
        self.autofort.advice.retain(|a| a.part != part);
        found.retain(|p| self.may_do(cfg, p));
        let (advice, doable): (Vec<_>, Vec<_>) =
            found.into_iter().partition(|p| p.commands.is_empty());
        let show = if cfg.level == 1 { &doable } else { &Vec::new() };
        for p in advice.iter().chain(show) {
            self.autofort.advice.push(Advice {
                part,
                label: p.label.clone(),
                at: p.at,
            });
        }
        let batch = doable.into_iter().take(usize::from(cfg.caps.per_day));
        match cfg.level {
            2 if part == AutoPart::Defence => batch.for_each(|p| {
                if super::autodefence::applies_at_plan(&p) {
                    self.do_now(part, p);
                } else {
                    self.add_pending(part, p);
                }
            }),
            2 => batch.for_each(|p| self.add_pending(part, p)),
            3 => batch.for_each(|p| self.do_now(part, p)),
            _ => {}
        }
    }

    /// A proposal inside the part's area, off hand-edited tiles.
    fn may_do(&self, cfg: &PartCfg, p: &Proposal) -> bool {
        let inside = match (cfg.area, p.at) {
            (Some(area), Some(at)) => area.contains(at),
            (Some(_), None) => false,
            (None, _) => true,
        };
        inside && !p.at.is_some_and(|at| self.is_manual(at))
    }

    fn next_auto_id(&mut self) -> u32 {
        let id = self.autofort.next_id;
        self.autofort.next_id += 1;
        id
    }

    pub(super) fn add_pending(&mut self, part: AutoPart, p: Proposal) {
        let same = |q: &Pending| q.part == part && q.label == p.label;
        if self.autofort.pending.len() >= PENDING_MAX || self.autofort.pending.iter().any(same) {
            return;
        }
        let id = self.next_auto_id();
        self.autofort.pending.push(Pending {
            id,
            part,
            label: p.label,
            at: p.at,
            commands: p.commands,
        });
    }

    fn do_now(&mut self, part: AutoPart, p: Proposal) {
        for command in p.commands {
            self.apply(command);
        }
        let id = self.next_auto_id();
        if self.autofort.log.len() >= LOG_CAP {
            self.autofort.log.pop_front();
        }
        let text = format!("auto: {}: {}", part.name().to_lowercase(), p.label);
        self.events.push(Event::AutoDid { at: p.at, text });
        self.autofort.log.push_back(Done {
            id,
            tick: self.tick,
            part,
            label: p.label,
            at: p.at,
            undo: p.undo,
        });
    }
}
