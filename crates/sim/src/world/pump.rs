//! Pumps and cisterns. A pump draws water from a tile beside it or under
//! it (a lake, loose water, an aquifer seep or a wet pipe) and lifts it
//! one level up: into a pipe run, a cistern or the tile above. A pipe run
//! a pump feeds fills up to the pump's level, as if a lake stood there. A
//! pump on a seep also drains it. A pump takes 5 units of power and
//! lifts 6 units a pass at full speed; a screw pump takes 2 and lifts 3,
//! and with no power a citizen may turn it by hand at half speed.
//!
//! A cistern holds [`CISTERN_CAPACITY`] units a pump poured in. While it
//! holds any it is a well to drink from and a source for pipes. Nothing
//! here is saved but the cisterns' water: what each pump does follows
//! from the furniture, the water and the power.
//!
//! A pump pass looks at pumps only. With none built it costs nothing.

use std::collections::BTreeMap;

use super::engines::{Crew, CrewRole};
use super::{CitizenId, Furniture, World};
use crate::{Labors, LifeStage, Pos, Shape, material};

/// Ticks between pump passes.
pub const PUMP_PERIOD: u64 = 10;
/// Power a pump and a screw pump take.
pub const PUMP_UNITS: u32 = 5;
pub const SCREW_PUMP_UNITS: u32 = 2;
/// Water units a pass lifts at full speed.
pub const PUMP_LIFT: u32 = 6;
pub const SCREW_LIFT: u32 = 3;
/// Speed of a screw pump turned by hand, in percent.
pub const CRANK_PERCENT: u32 = 50;
/// Ticks a citizen turns a screw pump before resting.
const CRANK_TICKS: u16 = 600;
/// Tiles from a screw pump a citizen is sent to turn it from.
const CRANK_REACH: i32 = 40;
pub const CISTERN_CAPACITY: u16 = 100;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// What the inspect page reads of one pump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PumpInfo {
    /// Water units lifted a pass, 0 when stopped.
    pub rate: u8,
    pub why: &'static str,
    pub cranked: bool,
}

/// The pumps, kept apart from the saved world.
#[derive(Default)]
pub(super) struct Pumps {
    ready: bool,
    list: Vec<Pos>,
    info: BTreeMap<Pos, PumpInfo>,
}

/// Where a pump's water goes.
#[derive(Clone, Copy)]
enum Outlet {
    Pipe(Pos),
    Cistern(Pos),
    Tile(Pos),
}

impl Furniture {
    fn lift(self) -> u32 {
        match self {
            Furniture::Pump => PUMP_LIFT,
            _ => SCREW_LIFT,
        }
    }
}

impl World {
    pub(super) fn pump_placed(&mut self, piece: Furniture) {
        if matches!(piece, Furniture::Pump | Furniture::ScrewPump) {
            self.pumps.ready = false;
        }
    }

    /// Takes one unit out of the cistern at `at`. An empty one stops being
    /// a well and a pipe source.
    pub(super) fn draw_cistern(&mut self, at: Pos) {
        let Some(held) = self.fluid.cisterns.get_mut(&at).filter(|n| **n > 0) else {
            return;
        };
        *held -= 1;
        if *held == 0 {
            self.fluid.plumb_stale = true;
            self.rooms_version += 1;
        }
    }

    /// A piece is taken off `at`: a pump stops, a cistern spills.
    pub(super) fn pump_removed(&mut self, at: Pos) {
        match self.furniture.get(&at) {
            Some(Furniture::Pump | Furniture::ScrewPump) => {
                self.pumps.ready = false;
                self.pumps.info.remove(&at);
                self.fluid.pumped.clear();
                self.fluid.plumb_stale = true;
            }
            Some(Furniture::Cistern) => {
                self.fluid.cisterns.remove(&at);
                self.fluid.plumb_stale = true;
                self.rooms_version += 1;
            }
            _ => {}
        }
    }

    /// What a pump reads. `None` for any other tile.
    pub fn pump_info(&self, at: Pos) -> Option<PumpInfo> {
        match self.furniture.get(&at)? {
            Furniture::Pump | Furniture::ScrewPump => {
                Some(self.pumps.info.get(&at).copied().unwrap_or(PumpInfo {
                    rate: 0,
                    why: "Not yet looked at",
                    cranked: false,
                }))
            }
            _ => None,
        }
    }

    /// Units of water a cistern holds. `None` for any other tile.
    pub fn cistern_stored(&self, at: Pos) -> Option<u16> {
        (self.furniture.get(&at) == Some(&Furniture::Cistern))
            .then(|| self.fluid.cisterns.get(&at).copied().unwrap_or(0))
    }

    /// Whether a farm plot at `p` touches a wet pipe end or a cistern
    /// with water in it.
    pub fn irrigated(&self, p: Pos) -> bool {
        SIDES.iter().any(|&(dx, dy)| {
            let q = p.offset(dx, dy, 0);
            self.fluid.feeds.contains_key(&q)
                || (self.furniture.get(&q) == Some(&Furniture::Cistern)
                    && self.fluid.cisterns.get(&q).is_some_and(|&n| n > 0))
        })
    }

    fn find_pumps(&mut self) {
        self.pumps.list = self
            .furniture
            .iter()
            .filter(|(_, f)| matches!(f, Furniture::Pump | Furniture::ScrewPump))
            .map(|(&p, _)| p)
            .collect();
        self.pumps.ready = true;
    }

    /// The tile a pump draws from.
    fn pump_intake(&self, at: Pos) -> Option<Pos> {
        let beside = SIDES
            .iter()
            .flat_map(|&(dx, dy)| [at.offset(dx, dy, 0), at.offset(dx, dy, -1)]);
        std::iter::once(at).chain(beside).find(|&q| {
            let lake = self
                .map
                .get(q)
                .is_some_and(|t| t.shape() == Shape::Liquid && t.material() == material::WATER);
            lake || self.water_depth(q) > 0 || self.fluid.seeps.contains_key(&q) || self.pipe_wet(q)
        })
    }

    /// Where a pump's water goes: a pipe, a cistern or the tile above,
    /// looking one level up, over the pump or beside that.
    fn pump_outlet(&self, at: Pos) -> Option<Outlet> {
        let up = at.up();
        let spots: Vec<Pos> = std::iter::once(up)
            .chain(SIDES.iter().map(|&(dx, dy)| up.offset(dx, dy, 0)))
            .collect();
        if let Some(&q) = spots.iter().find(|&&q| self.carries_water(q)) {
            return Some(Outlet::Pipe(q));
        }
        if let Some(&q) = spots
            .iter()
            .find(|&&q| self.furniture.get(&q) == Some(&Furniture::Cistern))
        {
            return Some(Outlet::Cistern(q));
        }
        self.map
            .get(up)
            .is_some_and(|t| t.shape() != Shape::Wall)
            .then_some(Outlet::Tile(up))
    }

    /// Whether a citizen stands at the screw pump turning it.
    fn cranking(&self, at: Pos) -> bool {
        self.citizens.iter().any(|(_, c)| {
            c.pos == at && c.path.is_empty() && c.crew.is_some_and(|k| k.engine == at)
        })
    }

    pub(super) fn run_pumps(&mut self) {
        if self.furniture.is_empty() {
            return;
        }
        if !self.pumps.ready {
            self.find_pumps();
        }
        if self.pumps.list.is_empty() {
            return;
        }
        let pass = self.tick / PUMP_PERIOD;
        let mut pumped = BTreeMap::new();
        let mut info = BTreeMap::new();
        let mut wanting = Vec::new();
        for at in self.pumps.list.clone() {
            let piece = self.furniture.get(&at).copied().expect("listed");
            let ratio = u32::from(self.power_ratio(at));
            let cranked = ratio == 0 && piece == Furniture::ScrewPump && self.cranking(at);
            let speed = if ratio > 0 {
                ratio
            } else if cranked {
                CRANK_PERCENT
            } else {
                0
            };
            let (intake, outlet) = (self.pump_intake(at), self.pump_outlet(at));
            let (rate, why) = match (intake, outlet) {
                (None, _) => (0, "No water to draw"),
                (_, None) => (0, "No outlet above"),
                _ if speed == 0 => {
                    if piece == Furniture::ScrewPump {
                        wanting.push(at);
                    }
                    (0, self.pump_unpowered(at, piece))
                }
                (Some(from), Some(out)) => {
                    let full = piece.lift() * speed;
                    let moved = (full * (pass as u32 + 1) / 100 - full * pass as u32 / 100) as u8;
                    self.pump_work(from, out, moved, (full / 100) as u8, &mut pumped)
                }
            };
            info.insert(at, PumpInfo { rate, why, cranked });
        }
        if pumped != self.fluid.pumped {
            self.fluid.pumped = pumped;
            self.fluid.plumb_stale = true;
        }
        self.pumps.info = info;
        for at in wanting {
            self.send_cranker(at);
        }
    }

    fn pump_unpowered(&self, at: Pos, piece: Furniture) -> &'static str {
        match self.power_info(at) {
            None => "No axle",
            Some(_) if piece == Furniture::ScrewPump => "No power, needs a hand",
            Some(info) if info.why == "No axle" => "No axle",
            Some(_) => "No power",
        }
    }

    /// Lifts one pass of water, and says what it did.
    fn pump_work(
        &mut self,
        from: Pos,
        out: Outlet,
        moved: u8,
        per_pass: u8,
        pumped: &mut BTreeMap<Pos, u8>,
    ) -> (u8, &'static str) {
        match out {
            Outlet::Pipe(q) => {
                pumped.insert(q, per_pass.div_ceil(2).max(1));
                self.draw_pumped(from, moved);
            }
            Outlet::Cistern(q) => {
                let held = self.fluid.cisterns.get(&q).copied().unwrap_or(0);
                let room = CISTERN_CAPACITY - held;
                if room == 0 {
                    return (0, "Cistern full");
                }
                let put = u16::from(moved).min(room);
                self.fluid.cisterns.insert(q, held + put);
                if held == 0 && put > 0 {
                    self.fluid.plumb_stale = true;
                    self.rooms_version += 1;
                }
                self.draw_pumped(from, put as u8);
            }
            Outlet::Tile(q) => {
                if self.water_room(q) == 0 {
                    return (0, "Outlet full");
                }
                let put = self.pour_pumped(q, moved);
                self.draw_pumped(from, put);
            }
        }
        (per_pass, "Pumping")
    }

    /// Sends the nearest idle hauler to turn a screw pump.
    pub(super) fn send_cranker(&mut self, at: Pos) {
        if self
            .citizens
            .iter()
            .any(|(_, c)| c.crew.is_some_and(|k| k.engine == at))
        {
            return;
        }
        let mut best: Option<(i32, CitizenId)> = None;
        for (cid, c) in self.citizens.iter() {
            let near = (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs());
            let eligible = c.idle()
                && c.crew.is_none()
                && near <= CRANK_REACH
                && c.labors.contains(Labors::HAULING)
                && self.stage_of(cid) >= LifeStage::Adult
                && self.allowed_labors(cid).contains(Labors::HAULING);
            if eligible && best.is_none_or(|(d, _)| near < d) {
                best = Some((near, cid));
            }
        }
        let Some((_, cid)) = best else {
            return;
        };
        let job = Crew {
            role: CrewRole::Operator,
            engine: at,
            from: at,
            carrying: true,
            item: None,
            idle: 0,
        };
        self.citizens.get_mut(cid).expect("live").crew = Some(job);
        self.walk_to_engine(cid, job);
    }

    /// One tick of a citizen on their way to or at a screw pump.
    pub(super) fn work_crank(&mut self, cid: CitizenId, job: Crew) {
        let pos = self.citizens.get(cid).expect("live").pos;
        if self.power_ratio(job.engine) > 0 || job.idle >= CRANK_TICKS {
            self.drop_crew(cid);
            return;
        }
        if pos != job.engine {
            self.walk_to_engine(cid, job);
            return;
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.crew = Some(Crew {
            idle: job.idle + 1,
            ..job
        });
    }
}
