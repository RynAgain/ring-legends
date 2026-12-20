//! Power. Axles and gears carry it, a network is every axle, gear and
//! machine touching in a chain. Water wheels, windmills and treadmills
//! put units in; a motor takes them out. A network whose demand is above
//! its supply slows every consumer on it by the same share, never below a
//! quarter, but one with no supply at all stands still. An axle or gear
//! tile costs a network 1 unit per 10 tiles of it. Wheels, mills and
//! treadmills burn nothing.
//!
//! The networks are only worked out again when a piece is built or taken
//! away; supply is looked at every [`POWER_PERIOD`] ticks. None of it is
//! saved: it all follows from the furniture, the water, the weather and
//! the animals.

use std::collections::BTreeMap;

use super::weather::Wind;
use super::{Furniture, World};
use crate::Pos;

/// Ticks between looks at what each network supplies and is asked for.
pub const POWER_PERIOD: u64 = 10;
pub const WATER_WHEEL_UNITS: u32 = 10;
pub const TREADMILL_UNITS: u32 = 3;
/// What a test motor takes.
pub const MOTOR_UNITS: u32 = 5;
/// What a powered workshop or a bellows takes.
pub const MACHINE_UNITS: u32 = 5;
/// What a belt tile takes.
pub const BELT_UNITS: u32 = 1;
/// Water this deep beside a wheel turns it.
pub const WHEEL_DEPTH: u8 = 2;
/// Tiles from a treadmill a fed tame animal may stand and still walk it.
pub const TREADMILL_REACH: i32 = 2;
/// Tiles of axle and gear that lose a network 1 unit.
pub const TILES_PER_LOSS: u32 = 10;
/// A slowed network never runs below this share, in percent.
pub const SLOWEST_PERCENT: u8 = 25;

/// What a piece does in a network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerRole {
    Conductor,
    Source,
    Load,
}

impl Furniture {
    pub fn power_role(self) -> Option<PowerRole> {
        match self {
            Furniture::Axle | Furniture::Gear => Some(PowerRole::Conductor),
            Furniture::WaterWheel | Furniture::Windmill | Furniture::Treadmill => {
                Some(PowerRole::Source)
            }
            Furniture::Motor
            | Furniture::Pump
            | Furniture::ScrewPump
            | Furniture::Bellows
            | Furniture::Belt(_)
            | Furniture::Lift
            | Furniture::MotorTrack => Some(PowerRole::Load),
            Furniture::Workshop(kind) if kind.powered() => Some(PowerRole::Load),
            _ => None,
        }
    }

    /// Units a machine on a network takes, 0 for any other piece.
    pub fn load_units(self) -> u32 {
        match self {
            Furniture::Motor => MOTOR_UNITS,
            Furniture::Pump => super::pump::PUMP_UNITS,
            Furniture::ScrewPump => super::pump::SCREW_PUMP_UNITS,
            Furniture::Bellows => MACHINE_UNITS,
            Furniture::Belt(_) => BELT_UNITS,
            Furniture::Lift => super::carts::LIFT_UNITS,
            Furniture::MotorTrack => super::carts::MOTOR_TRACK_UNITS,
            Furniture::Workshop(kind) if kind.powered() => MACHINE_UNITS,
            _ => 0,
        }
    }
}

/// What the inspect page and the overlay read of one piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerInfo {
    pub supply: u32,
    pub demand: u32,
    pub lost: u32,
    /// Share of full speed machines on the network get, 0 to 100.
    pub percent: u8,
    /// What this piece itself puts in or takes out.
    pub own: u32,
    pub why: &'static str,
}

#[derive(Default)]
struct Net {
    members: Vec<Pos>,
    conductors: u32,
    supply: u32,
    demand: u32,
    lost: u32,
}

impl Net {
    fn percent(&self) -> u8 {
        if self.demand == 0 || self.supply >= self.demand {
            100
        } else if self.supply == 0 {
            0
        } else {
            let share = self.supply * 100 / self.demand;
            (share as u8).max(SLOWEST_PERCENT)
        }
    }
}

/// The networks, kept apart from the saved world.
#[derive(Default)]
pub(super) struct Grid {
    /// Whether `nets` and `of` match the furniture.
    ready: bool,
    nets: Vec<Net>,
    of: BTreeMap<Pos, usize>,
    /// What each source gives, by tile.
    gives: BTreeMap<Pos, (u32, &'static str)>,
}

impl Grid {
    pub(super) fn dirty(&mut self) {
        self.ready = false;
    }
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

impl World {
    /// A piece of furniture that may join a network was put down or
    /// taken away.
    pub(super) fn power_changed(&mut self, piece: Furniture) {
        if piece.power_role().is_some() {
            self.power.dirty();
        }
        self.pump_placed(piece);
    }

    pub(super) fn drop_power(&mut self, at: Pos) {
        self.pump_removed(at);
        if self
            .furniture
            .get(&at)
            .is_some_and(|f| f.power_role().is_some())
        {
            self.power.dirty();
        }
    }

    fn rebuild_power(&mut self) {
        let pieces: Vec<(Pos, Furniture)> = self
            .furniture
            .iter()
            .filter(|(_, f)| f.power_role().is_some())
            .map(|(&p, &f)| (p, f))
            .collect();
        let index: BTreeMap<Pos, usize> = pieces
            .iter()
            .enumerate()
            .map(|(i, &(p, _))| (p, i))
            .collect();
        let mut parent: Vec<usize> = (0..pieces.len()).collect();
        for (i, &(p, f)) in pieces.iter().enumerate() {
            let conducts = f.power_role() == Some(PowerRole::Conductor);
            for (dx, dy) in SIDES {
                let Some(&j) = index.get(&Pos::new(p.x + dx, p.y + dy, p.z)) else {
                    continue;
                };
                if conducts || pieces[j].1.power_role() == Some(PowerRole::Conductor) {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        let mut slot: BTreeMap<usize, usize> = BTreeMap::new();
        let mut nets: Vec<Net> = Vec::new();
        let mut of = BTreeMap::new();
        for (i, &(p, f)) in pieces.iter().enumerate() {
            let root = find(&mut parent, i);
            let n = *slot.entry(root).or_insert_with(|| {
                nets.push(Net::default());
                nets.len() - 1
            });
            nets[n].members.push(p);
            if f.power_role() == Some(PowerRole::Conductor) {
                nets[n].conductors += 1;
            }
            of.insert(p, n);
        }
        self.power.nets = nets;
        self.power.of = of;
        self.power.ready = true;
    }

    /// Re-reads supply and demand of every network.
    pub(super) fn run_power(&mut self) {
        self.read_power(false);
    }

    /// Reads the networks. `loaded` takes the sources' output from the
    /// saved read rather than from the world as it is now.
    pub(super) fn read_power(&mut self, loaded: bool) {
        if self.furniture.is_empty() {
            return;
        }
        if !self.power.ready {
            self.rebuild_power();
        }
        let fed: Vec<Pos> = if self.furniture.values().any(|&f| f == Furniture::Treadmill) {
            self.animals
                .iter()
                .filter(|(_, a)| a.tame() && a.hunger < super::husbandry::HUNGRY_AT)
                .map(|(_, a)| a.pos)
                .collect()
        } else {
            Vec::new()
        };
        let mut gives = BTreeMap::new();
        let mut nets = std::mem::take(&mut self.power.nets);
        for net in &mut nets {
            net.supply = 0;
            net.demand = 0;
            for &p in &net.members {
                match self.furniture.get(&p).copied() {
                    Some(f) if f.power_role() == Some(PowerRole::Load) => {
                        net.demand += f.load_units();
                    }
                    Some(f) if f.power_role() == Some(PowerRole::Source) => {
                        let (mut units, why) = self.source_output(f, p, &fed);
                        if loaded && let Some(&saved) = self.power_units.get(&p) {
                            units = saved;
                        }
                        net.supply += units;
                        gives.insert(p, (units, why));
                    }
                    _ => {}
                }
            }
            net.lost = (net.conductors / TILES_PER_LOSS).min(net.supply);
            net.supply -= net.lost;
        }
        self.power.nets = nets;
        self.power_units = gives.iter().map(|(&p, &(u, _))| (p, u)).collect();
        self.power.gives = gives;
    }

    fn source_output(&self, piece: Furniture, at: Pos, fed: &[Pos]) -> (u32, &'static str) {
        match piece {
            Furniture::WaterWheel => {
                let wet = SIDES.iter().any(|&(dx, dy)| {
                    self.water_depth(Pos::new(at.x + dx, at.y + dy, at.z)) >= WHEEL_DEPTH
                });
                if wet {
                    (WATER_WHEEL_UNITS, "Turning")
                } else {
                    (0, "No flowing water")
                }
            }
            Furniture::Windmill => {
                if !self.open_sky(at) {
                    return (0, "Roofed over");
                }
                match self.wind() {
                    Wind::Calm => (0, "Calm"),
                    wind => (wind.units(), "Turning"),
                }
            }
            _ => {
                let walked = fed.iter().any(|a| {
                    a.z == at.z && (a.x - at.x).abs().max((a.y - at.y).abs()) <= TREADMILL_REACH
                });
                if walked {
                    (TREADMILL_UNITS, "Turning")
                } else {
                    (0, "No fed animal near")
                }
            }
        }
    }

    /// What a piece of a network reads. `None` for any other tile.
    pub fn power_info(&self, at: Pos) -> Option<PowerInfo> {
        let piece = self.furniture.get(&at).copied()?;
        let role = piece.power_role()?;
        let net = self
            .power
            .of
            .get(&at)
            .and_then(|&n| self.power.nets.get(n))?;
        let percent = net.percent();
        let (own, why) = match role {
            PowerRole::Conductor => (0, "Carrying"),
            PowerRole::Source => self
                .power
                .gives
                .get(&at)
                .copied()
                .unwrap_or((0, "Not yet looked at")),
            PowerRole::Load if net.supply == 0 => (
                piece.load_units(),
                if net.members.len() == 1 {
                    "No axle"
                } else {
                    "No power"
                },
            ),
            PowerRole::Load if percent < 100 => (
                piece.load_units(),
                self.load_why(piece, at, "Short of power"),
            ),
            PowerRole::Load => (piece.load_units(), self.load_why(piece, at, "Running")),
        };
        Some(PowerInfo {
            supply: net.supply,
            demand: net.demand,
            lost: net.lost,
            percent,
            own,
            why,
        })
    }

    /// The lowest share of full speed among networks that have a load.
    pub(super) fn worst_power_percent(&self) -> Option<u8> {
        self.power
            .nets
            .iter()
            .filter(|n| n.demand > 0)
            .map(Net::percent)
            .min()
    }

    /// Share of full speed, 0 to 100, a machine at `at` gets from its
    /// network. 0 where there is no network.
    pub fn power_ratio(&self, at: Pos) -> u8 {
        self.power_info(at).map_or(0, |i| i.percent)
    }

    /// The tiles of the network `at` belongs to.
    pub fn power_net_tiles(&self, at: Pos) -> &[Pos] {
        self.power
            .of
            .get(&at)
            .and_then(|&n| self.power.nets.get(n))
            .map_or(&[], |n| n.members.as_slice())
    }
}
