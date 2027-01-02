//! Levers, bridges and spike traps. A lever is linked to any number of
//! bridges and traps. A citizen walks to it and throws it. Thrown, it
//! raises its bridges and fires its traps; thrown back, it lowers the
//! bridges again.
//!
//! A raised bridge is a wall; a lowered one is floor. A bridge over a
//! plain floor tile is a drawbridge, and one over water or a gap leaves
//! the water or gap again when raised. A bridge does not rise while a
//! citizen stands on it: they are told to step off and it tries again.
//! Raiders and goods on it are moved to the nearest walkable tile.
//!
//! A trap linked to a signal source fires when the source turns on (a
//! lever fires it on every pull). One that is not fires when a raider
//! steps on it, never for a citizen.
//!
//! Signals: a lever, a pressure plate and three sensors are sources, each
//! either on or off. A bridge, trap or piston is a sink. A source drives
//! any number of sinks, and a sink with several sources is on when any
//! one is (OR). A plate is on while a raider or beast stands on it, never
//! for a citizen. Sensors are polled every [`BRIDGE_RETRY`] ticks.

use std::collections::{BTreeMap, BTreeSet};

use super::ItemKind;
use super::plumb::Gate;
use super::{BodyPart, CitizenId, World, Wound};
use crate::{
    Area, Death, Event, MaterialId, PersonId, Piece, Pos, Quality, Shape, Species, Tile, material,
};

/// Damage a fired trap does, out of the [`super::HEALTH`] of whoever is on
/// it. A raider hit this hard is hurt enough to run.
pub const TRAP_DAMAGE: u8 = 6;
/// Points a closing piston wall does to each part of a monster.
const CRUSH_PER_PART: u8 = 4;
/// Ticks a fired trap takes to reset.
pub const TRAP_RESET: u64 = 300;
/// Ticks between tries to move a bridge that is waiting to rise.
pub const BRIDGE_RETRY: u64 = 20;
/// Most tiles a piston wall slides out.
pub const PISTON_REACH: u8 = 3;
/// A stockpile sensor is on at this share of its stockpile's room, in
/// percent.
pub const SENSOR_FULL: u32 = 90;
/// Tiles each way an enemy sensor looks when its tile is in no zone.
pub const SENSOR_RANGE: i32 = 5;
/// Water depth a new water sensor trips at.
pub const SENSOR_LEVEL: u8 = 3;
/// A trap set to rearm by hand waits at this tick for a citizen.
pub const TRAP_SPENT: u64 = u64::MAX;
/// Spots of gore kept; the oldest is washed away for a new one.
const GORE_CAP: usize = 200;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum MechKind {
    Lever,
    Bridge,
    Trap,
    Piston,
    PlumbPipe,
    Floodgate,
    Grate,
    Door,
    Hatch,
    PressurePlate,
    StockpileSensor,
    EnemySensor,
    WaterSensor,
    CageTrap,
    StoneFallTrap,
    WeaponTrap,
}

impl MechKind {
    /// What a trap is called, lower case.
    pub fn trap_name(self) -> &'static str {
        match self {
            MechKind::CageTrap => "cage trap",
            MechKind::StoneFallTrap => "stone-fall trap",
            MechKind::WeaponTrap => "weapon trap",
            _ => "spike trap",
        }
    }

    /// Whether it is one of the four traps.
    pub fn is_trap(self) -> bool {
        matches!(
            self,
            MechKind::Trap | MechKind::CageTrap | MechKind::StoneFallTrap | MechKind::WeaponTrap
        )
    }

    /// Whether it is one of the three sensors.
    pub fn is_sensor(self) -> bool {
        matches!(
            self,
            MechKind::StockpileSensor | MechKind::EnemySensor | MechKind::WaterSensor
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Lever {
    /// The bridges and traps it drives.
    pub links: BTreeSet<Pos>,
    /// Whether it is thrown. Linked bridges follow it.
    pub thrown: bool,
    /// A pull is wanted and not yet done.
    pub queued: bool,
    /// The citizen on their way to pull it.
    pub puller: Option<CitizenId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bridge {
    /// The tile before the bridge was built.
    pub under: Tile,
    pub raised: bool,
    pub want_raised: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Trap {
    /// Which of the four traps it is.
    pub kind: MechKind,
    /// The tick it is ready to fire again; [`TRAP_SPENT`] while it waits
    /// for a citizen to rearm it.
    pub ready_at: u64,
    /// Rearmed by a citizen instead of on its own after [`TRAP_RESET`].
    pub by_hand: bool,
    /// The citizen on their way to rearm it.
    pub puller: Option<CitizenId>,
    /// A stone-fall trap has its stone loaded.
    pub stone: bool,
    /// The weapon a weapon trap swings.
    pub arm: Option<Arm>,
    /// Who a cage trap holds.
    pub held: Option<Held>,
}

/// A weapon loaded into a weapon trap, wearing out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Arm {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub quality: Quality,
    /// Triggers left before it breaks.
    pub uses: u8,
}

/// What a cage trap has caught.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Held {
    Raider(PersonId),
    Beast(Species),
}

impl Trap {
    pub fn new(kind: MechKind) -> Trap {
        Trap {
            kind,
            ready_at: 0,
            by_hand: false,
            puller: None,
            stone: false,
            arm: None,
            held: None,
        }
    }

    /// Whether it would fire now if triggered.
    pub fn ready(&self, tick: u64) -> bool {
        tick >= self.ready_at
            && match self.kind {
                MechKind::CageTrap => self.held.is_none(),
                MechKind::StoneFallTrap => self.stone,
                MechKind::WeaponTrap => self.arm.is_some(),
                _ => true,
            }
    }

    /// Whether it waits for a citizen to bring its stone or weapon.
    pub fn wants_load(&self) -> bool {
        match self.kind {
            MechKind::StoneFallTrap => !self.stone,
            MechKind::WeaponTrap => self.arm.is_none(),
            _ => false,
        }
    }
}

/// Steps on this fires its links, but only for a raider or beast.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Plate {
    pub links: BTreeSet<Pos>,
    pub down: bool,
}

/// Watches a stockpile, a zone or a tile of water and drives its links.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sensor {
    /// One of the three sensor kinds.
    pub kind: MechKind,
    /// The tile whose stockpile or zone it watches; for water, the tile.
    /// None watches nothing and stays off (a water sensor then looks at
    /// its own tile).
    pub watch: Option<Pos>,
    /// The water depth it trips at, 1 to 7.
    pub level: u8,
    pub links: BTreeSet<Pos>,
    pub on: bool,
}

/// A wall that slides out over the floor in front of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Piston {
    /// Index into the four sides: east, west, south, north.
    pub facing: u8,
    /// Tiles it slides out, 1 to [`PISTON_REACH`].
    pub reach: u8,
    /// While on, it will not slide out over a citizen.
    pub safety: bool,
    pub extended: bool,
    pub want_extended: bool,
    /// The tile each reach step was before the wall slid over it.
    pub under: [Option<Tile>; PISTON_REACH as usize],
}

impl Default for Piston {
    fn default() -> Self {
        Piston {
            facing: 0,
            reach: 1,
            safety: true,
            extended: false,
            want_extended: false,
            under: [None; PISTON_REACH as usize],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mech {
    Lever(Lever),
    Bridge(Bridge),
    Trap(Trap),
    Piston(Piston),
    /// A pipe tile; see plumb.rs.
    PlumbPipe,
    Floodgate(Gate),
    Grate(Gate),
    Door(Gate),
    Hatch(Gate),
    Plate(Plate),
    Sensor(Sensor),
}

impl Mech {
    pub fn kind(&self) -> MechKind {
        match self {
            Mech::Lever(_) => MechKind::Lever,
            Mech::Bridge(_) => MechKind::Bridge,
            Mech::Trap(t) => t.kind,
            Mech::Piston(_) => MechKind::Piston,
            Mech::PlumbPipe => MechKind::PlumbPipe,
            Mech::Floodgate(_) => MechKind::Floodgate,
            Mech::Grate(_) => MechKind::Grate,
            Mech::Door(_) => MechKind::Door,
            Mech::Hatch(_) => MechKind::Hatch,
            Mech::Plate(_) => MechKind::PressurePlate,
            Mech::Sensor(s) => s.kind,
        }
    }

    /// What a source sends and to whom. None for a sink.
    pub fn source(&self) -> Option<(bool, &BTreeSet<Pos>)> {
        match self {
            Mech::Lever(l) => Some((l.thrown, &l.links)),
            Mech::Plate(p) => Some((p.down, &p.links)),
            Mech::Sensor(s) => Some((s.on, &s.links)),
            _ => None,
        }
    }

    fn links_mut(&mut self) -> Option<&mut BTreeSet<Pos>> {
        match self {
            Mech::Lever(l) => Some(&mut l.links),
            Mech::Plate(p) => Some(&mut p.links),
            Mech::Sensor(s) => Some(&mut s.links),
            _ => None,
        }
    }

    /// Whether a citizen is wanted to walk here and work it.
    fn needs_hand(&self) -> bool {
        match self {
            Mech::Lever(l) => l.queued,
            Mech::Trap(t) => {
                (t.by_hand && t.ready_at == TRAP_SPENT) || matches!(t.held, Some(Held::Raider(_)))
            }
            _ => false,
        }
    }

    fn caged_raider(&self) -> bool {
        matches!(self, Mech::Trap(t) if matches!(t.held, Some(Held::Raider(_))))
    }

    fn wants_hand(&self) -> bool {
        self.needs_hand() && self.puller().is_none()
    }

    pub(super) fn puller(&self) -> Option<CitizenId> {
        match self {
            Mech::Lever(l) => l.puller,
            Mech::Trap(t) => t.puller,
            _ => None,
        }
    }

    fn set_puller(&mut self, cid: Option<CitizenId>) {
        match self {
            Mech::Lever(l) => l.puller = cid,
            Mech::Trap(t) => t.puller = cid,
            _ => {}
        }
    }
}

/// What a bridge over `under` is while raised.
fn raised_tile(under: Tile) -> Tile {
    if under.shape() == Shape::Floor {
        Tile::new(material::BLOCK, Shape::Wall).with_revealed(true)
    } else {
        under
    }
}

/// What a bridge over `under` is while lowered.
fn lowered_tile(under: Tile) -> Tile {
    if under.shape() == Shape::Floor {
        under
    } else {
        Tile::new(material::BLOCK, Shape::Floor).with_revealed(true)
    }
}

impl World {
    pub fn mechanisms(&self) -> &BTreeMap<Pos, Mech> {
        &self.mechs
    }

    /// Whether a signal source drives the sink at `p`.
    pub fn linked(&self, p: Pos) -> bool {
        self.mechs
            .values()
            .any(|m| m.source().is_some_and(|(_, links)| links.contains(&p)))
    }

    /// The sources that drive the sink at `p`, each with whether it is on.
    pub fn sources_of(&self, p: Pos) -> Vec<(Pos, bool)> {
        self.mechs
            .iter()
            .filter_map(|(&at, m)| {
                let (on, links) = m.source()?;
                links.contains(&p).then_some((at, on))
            })
            .collect()
    }

    /// Whether any source that drives `p` is on.
    fn signalled(&self, p: Pos) -> bool {
        self.sources_of(p).iter().any(|&(_, on)| on)
    }

    /// Why the sink at `p` is off, in plain words.
    pub fn why_off(&self, p: Pos) -> &'static str {
        let sources = self.sources_of(p);
        if sources.is_empty() {
            "no source is linked"
        } else if sources.iter().any(|&(_, on)| on) {
            "a source is on"
        } else {
            "every linked source is off"
        }
    }

    /// Why a sensor reads off, in plain words.
    pub fn sensor_reason(&self, at: Pos) -> &'static str {
        let Some(Mech::Sensor(s)) = self.mechs.get(&at) else {
            return "";
        };
        if s.on {
            return "tripped";
        }
        match (s.kind, s.watch) {
            (MechKind::WaterSensor, _) => "water is below the level",
            (_, None) if s.kind == MechKind::StockpileSensor => "no stockpile is linked",
            (_, None) => "no zone is linked",
            (MechKind::StockpileSensor, Some(w)) if self.stockpile_patch(w).is_empty() => {
                "the linked tile is no stockpile"
            }
            (MechKind::StockpileSensor, _) => "the stockpile has room",
            _ => "no enemy in the zone",
        }
    }

    /// Whether the tile can take the piece: floor, or for a bridge also
    /// water or a gap with something under it. A floor piece also goes over
    /// bare soil, which is ground and not a built floor.
    pub(super) fn site_ground(&self, p: Pos, piece: Piece) -> bool {
        let Some(tile) = self.map.get(p).filter(|t| t.revealed()) else {
            return false;
        };
        let bridge = piece == Piece::Mechanism(MechKind::Bridge);
        if piece == Piece::Stair && tile.shape() == Shape::Open {
            // Open air takes a stair from the one under it, or hangs it
            // from the one over it, so a shaft can go on down into a cavern.
            let stair = |q: Pos| self.map.get(q).is_some_and(|t| t.shape() == Shape::Stair);
            return stair(p.down()) || stair(p.up());
        }
        match tile.shape() {
            Shape::Floor if self.replacing.contains(&p) => piece == Piece::Floor,
            Shape::Floor if piece == Piece::Floor => {
                material::kind(tile.material()) == material::Kind::Soil
            }
            Shape::Floor => piece != Piece::Mechanism(MechKind::Hatch),
            Shape::Stair => piece == Piece::Mechanism(MechKind::Hatch),
            Shape::Wall => piece == Piece::Wall && self.replacing.contains(&p),
            Shape::Liquid => bridge || piece == Piece::Floor && tile.material() == material::WATER,
            Shape::Open => {
                let over_something = self
                    .map
                    .get(p.down())
                    .is_some_and(|t| t.shape() != Shape::Open);
                piece == Piece::Floor || bridge && over_something
            }
            _ => false,
        }
    }

    /// Where builders can stand to work a site: the tile, or for a bridge
    /// over water or a gap the walkable tiles beside it.
    pub(super) fn site_stands(&self, p: Pos) -> Vec<Pos> {
        let stair_site = self.sites.get(&p).is_some_and(|s| s.piece == Piece::Stair);
        let below = stair_site
            .then(|| p.down())
            .filter(|&q| self.map.walkable(q));
        // A stair hung from the stair over it is made from that one.
        let above = stair_site
            .then(|| p.up())
            .filter(|&q| self.map.get(q).is_some_and(|t| t.shape() == Shape::Stair));
        if self.map.walkable(p) {
            return std::iter::once(p).chain(above).collect();
        }
        SIDES
            .into_iter()
            .map(|(dx, dy)| p.offset(dx, dy, 0))
            .filter(|&q| self.map.walkable(q))
            .chain(below)
            .chain(above)
            .collect()
    }

    /// The stand of a site in the same region as `from`.
    pub(super) fn site_stand_near(&self, p: Pos, from: Pos) -> Option<Pos> {
        let region = self.reach.region(&self.map, from)?;
        self.site_stands(p)
            .into_iter()
            .find(|&q| self.reach.region(&self.map, q) == Some(region))
    }

    pub(super) fn place_mechanism(&mut self, area: Area, kind: MechKind) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            if self.fits_site(p, Piece::Mechanism(kind)) {
                self.install_mechanism(p, kind);
            }
        }
    }

    /// Sets a finished piece on its tile. A bridge over water or a gap
    /// starts lowered, so the span is floor.
    pub(super) fn install_mechanism(&mut self, p: Pos, kind: MechKind) {
        if self.job_at.contains_key(&p) {
            self.cancel(Area::single(p));
        }
        let tile = self.map.get(p).expect("sites are on the map");
        let mech = match kind {
            MechKind::Piston => {
                let Some(landing) = self.landing_beside(p) else {
                    return;
                };
                self.close_tile(p, Tile::new(material::BLOCK, Shape::Wall), landing);
                Mech::Piston(Piston::default())
            }
            MechKind::Lever => Mech::Lever(Lever::default()),
            MechKind::PlumbPipe => Mech::PlumbPipe,
            MechKind::Floodgate => Mech::Floodgate(Gate::default()),
            MechKind::Grate => Mech::Grate(Gate { shut: true }),
            MechKind::Door => Mech::Door(Gate::default()),
            MechKind::Hatch => Mech::Hatch(Gate::default()),
            MechKind::Trap
            | MechKind::CageTrap
            | MechKind::StoneFallTrap
            | MechKind::WeaponTrap => Mech::Trap(Trap::new(kind)),
            MechKind::PressurePlate => Mech::Plate(Plate::default()),
            MechKind::StockpileSensor | MechKind::EnemySensor | MechKind::WaterSensor => {
                Mech::Sensor(Sensor {
                    kind,
                    watch: None,
                    level: SENSOR_LEVEL,
                    links: BTreeSet::new(),
                    on: false,
                })
            }
            MechKind::Bridge => {
                let under = tile.with_designated(false);
                if under.shape() != Shape::Floor {
                    self.map.set(p, lowered_tile(under));
                    self.map.reveal_from([p]);
                    self.reach.link(&self.map, p);
                    self.reach_version += 1;
                }
                Mech::Bridge(Bridge {
                    under,
                    raised: false,
                    want_raised: false,
                })
            }
        };
        let grate = matches!(mech, Mech::Grate(_));
        self.mechs.insert(p, mech);
        if grate {
            self.bar_tile(p, true);
        }
        self.fluid.plumb_stale = true;
        self.rooms_version += 1;
    }

    /// Removes what stood on a tile that stopped being floor, and links
    /// to it.
    pub(super) fn drop_mechanism(&mut self, p: Pos) {
        if let Some(cid) = self.mechs.get(&p).and_then(Mech::puller) {
            self.drop_pull(cid);
        }
        let Some(gone) = self.mechs.remove(&p) else {
            return;
        };
        if let Mech::Trap(Trap {
            held: Some(Held::Beast(species)),
            ..
        }) = gone
        {
            self.spawn_animal(p, species, false);
        }
        self.fluid.plumb_stale = true;
        if gone.gate().is_some_and(|g| g.shut)
            && let Some(tile) = self.map.get(p)
        {
            self.map.set(p, tile.with_blocked(false));
            self.reach.link(&self.map, p);
            self.reach_version += 1;
        }
        for m in self.mechs.values_mut() {
            if let Some(links) = m.links_mut() {
                links.remove(&p);
            }
            if let Mech::Sensor(s) = m
                && s.watch == Some(p)
            {
                s.watch = None;
            }
        }
    }

    /// Links a lever, plate or sensor to a bridge, trap or piston, or
    /// cuts the link. A sink that loses its last source keeps its state.
    pub(super) fn link_signal(&mut self, source: Pos, target: Pos, on: bool) {
        let drives = matches!(
            self.mechs.get(&target),
            Some(Mech::Bridge(_) | Mech::Trap(_) | Mech::Piston(_))
                | Some(Mech::Floodgate(_) | Mech::Door(_) | Mech::Hatch(_))
        );
        if let Some(links) = self.mechs.get_mut(&source).and_then(Mech::links_mut)
            && (drives || !on)
        {
            if on {
                links.insert(target);
            } else {
                links.remove(&target);
            }
        }
    }

    /// Points the sensor at `at` at the stockpile or zone holding `watch`
    /// and sets the depth a water sensor trips at.
    pub(super) fn set_sensor(&mut self, at: Pos, watch: Option<Pos>, level: u8) {
        if let Some(Mech::Sensor(s)) = self.mechs.get_mut(&at) {
            s.watch = watch;
            s.level = level.clamp(1, 7);
        }
    }

    /// Sets whether a spent trap waits for a citizen or resets alone.
    pub(super) fn set_trap_reset(&mut self, at: Pos, by_hand: bool) {
        let tick = self.tick;
        let Some(Mech::Trap(t)) = self.mechs.get_mut(&at) else {
            return;
        };
        t.by_hand = by_hand;
        if !by_hand && t.ready_at == TRAP_SPENT {
            t.ready_at = tick + TRAP_RESET;
        }
        if !by_hand && let Some(cid) = t.puller {
            self.drop_pull(cid);
        }
    }

    pub(super) fn queue_pull(&mut self, lever: Pos) {
        if let Some(Mech::Lever(l)) = self.mechs.get_mut(&lever) {
            l.queued = true;
        }
    }

    /// Sends the nearest free adult to each lever waiting for a pull.
    pub(super) fn assign_pulls(&mut self) {
        let open: Vec<Pos> = self
            .mechs
            .iter()
            .filter(|(p, m)| {
                m.wants_hand() && (!m.caged_raider() || !self.free_cells(**p).is_empty())
            })
            .map(|(&p, _)| p)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut waiting =
            self.waiting_where(|cid, _| self.stage_of(cid) == crate::LifeStage::Adult);
        for p in open {
            let spot = self.pull_spot(p);
            let Some((cid, path)) = self.nearest_waiting_for(spot, p, &mut waiting) else {
                continue;
            };
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.pull = Some(p);
            if let Some(m) = self.mechs.get_mut(&p) {
                m.set_puller(Some(cid));
            }
        }
    }

    /// Whether throwing the lever at `p` would open a shut door or hatch,
    /// that is, one it holds shut and no other source does.
    pub(super) fn lever_opens_barrier(&self, p: Pos) -> bool {
        self.barriers_opened_by(p).next().is_some()
    }

    /// The shut doors and hatches throwing the lever at `p` would open.
    fn barriers_opened_by(&self, p: Pos) -> impl Iterator<Item = Pos> {
        let lever = match self.mechs.get(&p) {
            Some(Mech::Lever(l)) if l.thrown => Some(l),
            _ => None,
        };
        lever
            .into_iter()
            .flat_map(|l| &l.links)
            .copied()
            .filter(move |&t| {
                matches!(self.mechs.get(&t), Some(Mech::Door(g) | Mech::Hatch(g)) if g.shut)
                    && self.sources_of(t).iter().all(|&(at, on)| at == p || !on)
            })
    }

    /// Whether the lever at `p` would open a way from `region` into another
    /// region that `marked` holds.
    pub(super) fn lever_leads_to(&self, p: Pos, region: u32, marked: &[bool]) -> bool {
        let stair = |q: Pos| self.map.get(q).is_some_and(|t| t.shape() == Shape::Stair);
        self.barriers_opened_by(p).any(|t| {
            SIDES
                .iter()
                .map(|&(dx, dy)| t.offset(dx, dy, 0))
                .chain(
                    [t.up(), t.down()]
                        .into_iter()
                        .filter(|&q| stair(t) && stair(q)),
                )
                .filter_map(|q| self.reach.region(&self.map, q))
                .any(|r| r != region && marked[r as usize])
        })
    }

    /// A siege raider with nothing it can walk to: pulls the lever it stands
    /// on if that opens a shut door or hatch, else heads for the nearest
    /// such lever it can reach. Only sieging raiders do this; monsters and
    /// animals never touch a lever.
    pub(super) fn siege_raider_pulls(&mut self, id: crate::RaiderId) {
        let r = self.raiders.get(id).expect("live");
        let (pos, band) = (r.pos, r.band);
        if !self
            .bands
            .iter()
            .any(|b| b.party == band && b.siege.is_some())
        {
            return;
        }
        if self.lever_opens_barrier(pos) {
            self.pull_lever(pos);
            return;
        }
        let levers: BTreeSet<Pos> = self
            .mechs
            .keys()
            .copied()
            .filter(|&p| self.lever_opens_barrier(p))
            .collect();
        if levers.is_empty() {
            return;
        }
        let mut path = Vec::new();
        let dread = self.dreaded_by(band);
        if super::fight::route_search(&mut self.search, &self.map, pos, &mut path, &dread, |p| {
            levers.contains(&p)
        }) {
            self.raiders.get_mut(id).expect("live").path = path;
        }
    }

    pub(super) fn work_pull(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let (at, lever) = (c.pos, c.pull.expect("called for pullers"));
        self.drop_pull(cid);
        if at != lever {
            return;
        }
        if self.mechs.get(&lever).is_some_and(Mech::caged_raider) {
            self.jail_prisoner(lever);
        } else if let Some(Mech::Trap(t)) = self.mechs.get_mut(&lever) {
            t.ready_at = 0;
        } else {
            self.pull_lever(lever);
        }
    }

    /// Ends a citizen's walk to a lever or spent trap. The job stays
    /// wanted.
    pub(super) fn drop_pull(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(lever) = citizen.pull.take() else {
            return;
        };
        citizen.path.clear();
        if let Some(m) = self.mechs.get_mut(&lever) {
            m.set_puller(None);
        }
    }

    pub(super) fn pull_lever(&mut self, p: Pos) {
        let Some(Mech::Lever(l)) = self.mechs.get_mut(&p) else {
            return;
        };
        l.thrown = !l.thrown;
        l.queued = false;
        let links = l.links.clone();
        self.events.push(Event::LeverPulled { at: p });
        self.drive(&links, true);
    }

    /// Moves every sink in `links` to what its sources now say. With
    /// `fire`, a linked trap fires too.
    fn drive(&mut self, links: &BTreeSet<Pos>, fire: bool) {
        for &target in links {
            let on = self.signalled(target);
            match self.mechs.get_mut(&target) {
                Some(Mech::Bridge(b)) => {
                    b.want_raised = on;
                    self.settle_bridge(target);
                }
                Some(Mech::Trap(_)) if fire => self.fire_trap(target),
                Some(Mech::Piston(pi)) => {
                    pi.want_extended = on;
                    self.settle_piston(target);
                }
                Some(_) => self.set_gate(target, on),
                None => {}
            }
        }
    }

    /// Turns a source on or off and drives its sinks when that changes
    /// it. Traps fire only as it turns on.
    fn set_signal(&mut self, p: Pos, on: bool) {
        let Some(m) = self.mechs.get_mut(&p) else {
            return;
        };
        let (was, links) = match m {
            Mech::Plate(pl) => (std::mem::replace(&mut pl.down, on), pl.links.clone()),
            Mech::Sensor(s) => (std::mem::replace(&mut s.on, on), s.links.clone()),
            _ => return,
        };
        if was != on {
            self.drive(&links, on);
        }
    }

    /// Reads every sensor and drives the ones that changed.
    fn poll_sensors(&mut self) {
        let sensors: Vec<(Pos, bool)> = self
            .mechs
            .iter()
            .filter_map(|(&p, m)| match m {
                Mech::Sensor(s) => Some((p, self.sensor_reads(p, s))),
                _ => None,
            })
            .collect();
        for (p, on) in sensors {
            self.set_signal(p, on);
        }
    }

    fn sensor_reads(&self, at: Pos, s: &Sensor) -> bool {
        match s.kind {
            MechKind::WaterSensor => self.water_depth(s.watch.unwrap_or(at)) >= s.level,
            MechKind::StockpileSensor => s.watch.is_some_and(|w| self.stockpile_full(w)),
            _ => s.watch.is_some_and(|w| self.enemy_near(w)),
        }
    }

    /// Whether the stockpile joined to `p` holds [`SENSOR_FULL`] percent
    /// of what it can.
    fn stockpile_full(&self, p: Pos) -> bool {
        let patch = self.stockpile_patch(p);
        if patch.is_empty() {
            return false;
        }
        let (held, whole) = self.store_fill(&patch);
        whole > 0 && held * 100 >= whole * SENSOR_FULL
    }

    /// Whether a raider or beast is on a tile of the zone holding `p`, or
    /// within [`SENSOR_RANGE`] of it when it is in no zone.
    fn enemy_near(&self, p: Pos) -> bool {
        let inside = |q: Pos| match self.zone_at(p) {
            Some((_, z)) => z.area.contains(q),
            None => {
                q.z == p.z && (q.x - p.x).abs() <= SENSOR_RANGE && (q.y - p.y).abs() <= SENSOR_RANGE
            }
        };
        let seen = |q: Pos| self.map.get(q).is_some_and(|t| t.revealed()) && inside(q);
        self.raiders.iter().any(|(_, r)| seen(r.pos))
            || self.monsters.list.iter().any(|m| seen(m.pos))
    }

    /// Moves bridges that are waiting to rise.
    pub(super) fn tick_mechanisms(&mut self) {
        if self.mechs.is_empty() || !self.tick.is_multiple_of(BRIDGE_RETRY) {
            return;
        }
        self.poll_sensors();
        let waiting: Vec<Pos> = self
            .mechs
            .iter()
            .filter(|(_, m)| match m {
                Mech::Bridge(b) => b.raised != b.want_raised,
                Mech::Piston(pi) => pi.extended != pi.want_extended,
                _ => false,
            })
            .map(|(&p, _)| p)
            .collect();
        for p in waiting {
            self.settle_bridge(p);
            self.settle_piston(p);
        }
    }

    fn settle_bridge(&mut self, p: Pos) {
        let Some(&Mech::Bridge(b)) = self.mechs.get(&p) else {
            return;
        };
        if b.raised == b.want_raised {
            return;
        }
        if !b.want_raised {
            self.map.set(p, lowered_tile(b.under));
            self.map.reveal_from([p]);
            self.reach.link(&self.map, p);
            self.reach_version += 1;
            self.set_raised(p, false);
        } else if !self.tell_off(p)
            && let Some(landing) = self.landing_beside(p)
        {
            self.close_tile(p, raised_tile(b.under), landing);
            self.set_raised(p, true);
        }
    }

    /// The tiles a piston at `p` would slide over: floor in a row in front
    /// of it with nothing built or growing on it, as far as it reaches.
    fn piston_zone(&self, p: Pos, pi: &Piston) -> Vec<Pos> {
        let (dx, dy) = SIDES[usize::from(pi.facing % 4)];
        (1..=i32::from(pi.reach.clamp(1, PISTON_REACH)))
            .map(|k| p.offset(dx * k, dy * k, 0))
            .take_while(|q| {
                self.map.get(*q).is_some_and(|t| t.shape() == Shape::Floor)
                    && self.map.walkable(*q)
                    && !self.mechs.contains_key(q)
                    && !self.furniture.contains_key(q)
                    && !self.sites.contains_key(q)
                    && !self.trees.contains_key(q)
                    && !self.farms.contains_key(q)
            })
            .collect()
    }

    /// Whether a citizen stands where the piston at `p` is to slide, so
    /// its safety holds it back.
    pub fn piston_blocked(&self, p: Pos) -> bool {
        let Some(Mech::Piston(pi)) = self.mechs.get(&p) else {
            return false;
        };
        if !pi.safety || pi.extended || !pi.want_extended {
            return false;
        }
        let zone = self.piston_zone(p, pi);
        self.citizens.iter().any(|(_, c)| zone.contains(&c.pos))
    }

    /// Whether an extended piston's wall stands on `p`.
    pub(super) fn in_piston_zone(&self, p: Pos) -> bool {
        self.mechs.iter().any(|(&at, m)| match m {
            Mech::Piston(pi) if pi.extended => {
                let (dx, dy) = SIDES[usize::from(pi.facing % 4)];
                (1..=PISTON_REACH).any(|k| {
                    at.offset(dx * i32::from(k), dy * i32::from(k), 0) == p
                        && pi.under[usize::from(k) - 1].is_some()
                })
            }
            _ => false,
        })
    }

    pub(super) fn config_piston(&mut self, at: Pos, reach: u8, facing: u8, safety: bool) {
        if let Some(Mech::Piston(pi)) = self.mechs.get_mut(&at)
            && !pi.extended
            && !pi.want_extended
        {
            pi.reach = reach.clamp(1, PISTON_REACH);
            pi.facing = facing % 4;
            pi.safety = safety;
        }
    }

    /// Slides a piston out or back to what the lever wants. Out, it waits
    /// while its safety is on and a citizen is in the way; with the safety
    /// off it crushes everyone there.
    fn settle_piston(&mut self, p: Pos) {
        let Some(&Mech::Piston(pi)) = self.mechs.get(&p) else {
            return;
        };
        if pi.extended == pi.want_extended {
            return;
        }
        if !pi.want_extended {
            self.retract_piston(p, pi);
            return;
        }
        let zone = self.piston_zone(p, &pi);
        if zone.is_empty() {
            self.set_piston(p, |pi| pi.extended = true);
            return;
        }
        if self.piston_blocked(p) {
            return;
        }
        let Some(landing) = self.landing_outside(zone[0], &zone) else {
            return;
        };
        let crushed = self.crush(&zone);
        let mut under = [None; PISTON_REACH as usize];
        for (k, &q) in zone.iter().enumerate().rev() {
            under[k] = self.map.get(q);
            self.close_tile(q, Tile::new(material::BLOCK, Shape::Wall), landing);
        }
        self.set_piston(p, |pi| {
            pi.extended = true;
            pi.under = under;
        });
        self.events.push(Event::PistonMoved { at: p, crushed });
    }

    fn retract_piston(&mut self, p: Pos, pi: Piston) {
        let (dx, dy) = SIDES[usize::from(pi.facing % 4)];
        for (k, under) in pi.under.iter().enumerate() {
            if let Some(tile) = *under {
                let q = p.offset(dx * (k as i32 + 1), dy * (k as i32 + 1), 0);
                self.map.set(q, tile);
                self.map.reveal_from([q]);
                self.reach.link(&self.map, q);
            }
        }
        self.reach_version += 1;
        self.set_piston(p, |pi| {
            pi.extended = false;
            pi.under = [None; PISTON_REACH as usize];
        });
        self.events.push(Event::PistonMoved { at: p, crushed: 0 });
    }

    fn set_piston(&mut self, p: Pos, edit: impl FnOnce(&mut Piston)) {
        if let Some(Mech::Piston(pi)) = self.mechs.get_mut(&p) {
            edit(pi);
        }
    }

    /// The nearest walkable tile that is not in `zone`.
    fn landing_outside(&mut self, from: Pos, zone: &[Pos]) -> Option<Pos> {
        let mut path = std::mem::take(&mut self.scratch_path);
        let map = &self.map;
        let landing = self
            .search
            .best(map, from, &mut path, 0, |q| {
                (map.walkable(q) && !zone.contains(&q) && !self.mechs.contains_key(&q))
                    .then_some((0, ()))
            })
            .map(|(q, _)| q);
        self.scratch_path = path;
        landing
    }

    /// Kills everyone on the tiles, leaving gore. Returns how many died.
    fn crush(&mut self, zone: &[Pos]) -> u16 {
        let mut dead = 0;
        for &q in zone {
            let folk: Vec<CitizenId> = self
                .citizens
                .iter()
                .filter(|(_, c)| c.pos == q)
                .map(|(id, _)| id)
                .collect();
            let raiders: Vec<_> = self
                .raiders
                .iter()
                .filter(|(_, r)| r.pos == q)
                .map(|(id, _)| id)
                .collect();
            for cid in &folk {
                self.kill(*cid, Death::Crushed);
            }
            for id in &raiders {
                let band = self.raiders.get(*id).expect("live").band;
                self.band_hurt_at(band, zone);
                self.slay_raider(*id);
            }
            let beasts = self.crush_monsters(q);
            if !folk.is_empty() || !raiders.is_empty() || beasts > 0 {
                dead += (folk.len() + raiders.len()) as u16 + beasts;
                self.add_gore(q);
            }
        }
        dead
    }

    /// Crushes the monsters on a tile; they are buried on their next turn.
    /// The wall takes the whole body, so no one part's limit stops it.
    fn crush_monsters(&mut self, q: Pos) -> u16 {
        let mut hit = Vec::new();
        for m in self.monsters.list.iter_mut().filter(|m| m.pos == q) {
            for part in [
                BodyPart::Head,
                BodyPart::Torso,
                BodyPart::Arm,
                BodyPart::Leg,
            ] {
                m.body.hurt_beast(part, Wound::Break, CRUSH_PER_PART);
            }
            hit.push(m.name.clone());
        }
        for name in &hit {
            self.log_combat(format!("A moving wall crushes {name}"));
        }
        hit.len() as u16
    }

    /// A trap breaks and cuts a leg of every monster on the tile.
    fn trap_monsters(&mut self, p: Pos) {
        let half = TRAP_DAMAGE / 2;
        for m in self.monsters.list.iter_mut().filter(|m| m.pos == p) {
            m.body.hurt_beast(BodyPart::Leg, Wound::Break, half);
            m.body.hurt_beast(BodyPart::Leg, Wound::Cut, half);
        }
    }

    fn add_gore(&mut self, p: Pos) {
        self.gore.insert(p, self.tick);
        if self.gore.len() > GORE_CAP
            && let Some((&oldest, _)) = self.gore.iter().min_by_key(|&(&q, &t)| (t, q))
        {
            self.wipe_gore(oldest);
        }
    }

    /// Where something died under a piston wall, the oldest washed away.
    pub fn gore(&self) -> &BTreeMap<Pos, u64> {
        &self.gore
    }

    fn set_raised(&mut self, p: Pos, raised: bool) {
        if let Some(Mech::Bridge(b)) = self.mechs.get_mut(&p) {
            b.raised = raised;
        }
    }

    /// Sends the citizens on `p` to the nearest walkable tile that is not
    /// part of a bridge. True if there were any, so the bridge waits.
    fn tell_off(&mut self, p: Pos) -> bool {
        let on: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.pos == p)
            .map(|(id, _)| id)
            .collect();
        if on.is_empty() {
            return false;
        }
        let mut path = std::mem::take(&mut self.scratch_path);
        let (map, mechs) = (&self.map, &self.mechs);
        let found = self.search.best(map, p, &mut path, 0, |q| {
            (map.walkable(q) && !matches!(mechs.get(&q), Some(Mech::Bridge(_)))).then_some((0, ()))
        });
        for cid in on {
            self.abandon(cid);
            if found.is_some() {
                self.citizens.get_mut(cid).expect("live").path = path.clone();
            }
        }
        self.scratch_path = path;
        true
    }

    /// Fires the trap at `p` if it has reset and is loaded, hurting or
    /// catching everyone on it.
    pub(super) fn fire_trap(&mut self, p: Pos) {
        let tick = self.tick;
        let Some(Mech::Trap(t)) = self.mechs.get_mut(&p) else {
            return;
        };
        if !t.ready(tick) {
            return;
        }
        let kind = t.kind;
        t.ready_at = if kind == MechKind::CageTrap {
            0
        } else if t.by_hand {
            TRAP_SPENT
        } else {
            tick + TRAP_RESET
        };
        self.events.push(Event::TrapSprung { at: p });
        match kind {
            MechKind::CageTrap => self.cage_catch(p),
            MechKind::StoneFallTrap => self.stone_fall(p),
            MechKind::WeaponTrap => self.weapon_swing(p),
            _ => self.spike_hit(p),
        }
    }

    fn spike_hit(&mut self, p: Pos) {
        let folk: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.pos == p)
            .map(|(id, _)| id)
            .collect();
        for cid in folk {
            let half = TRAP_DAMAGE / 2;
            if !self.injure(cid, BodyPart::Leg, Wound::Break, half, Death::Trapped) {
                self.injure(cid, BodyPart::Leg, Wound::Cut, half, Death::Trapped);
            }
        }
        let raiders: Vec<_> = self
            .raiders
            .iter()
            .filter(|(_, r)| r.pos == p)
            .map(|(id, _)| id)
            .collect();
        for id in raiders {
            let band = self.raiders.get(id).expect("live").band;
            self.band_hurt_at(band, &[p]);
            let half = TRAP_DAMAGE / 2;
            self.wound_raider(id, BodyPart::Leg, Wound::Break, half);
            self.wound_raider(id, BodyPart::Leg, Wound::Cut, half);
        }
        self.trap_monsters(p);
        self.trap_giants(p, 2);
    }

    /// Fires every trap no source drives that a raider stands on, and
    /// presses the plates they stand on.
    pub(super) fn spring_traps(&mut self) {
        if self.mechs.is_empty() {
            return;
        }
        let steps: BTreeSet<Pos> = self
            .raiders
            .iter()
            .map(|(_, r)| r.pos)
            .chain(self.monsters.list.iter().map(|m| m.pos))
            .chain(
                self.animals
                    .iter()
                    .filter(|(_, a)| a.species.is_giant() && !a.tame())
                    .map(|(_, a)| a.pos),
            )
            .filter(|p| self.mechs.contains_key(p))
            .collect();
        for &p in &steps {
            if matches!(self.mechs.get(&p), Some(Mech::Trap(_))) && !self.linked(p) {
                self.fire_trap(p);
            }
        }
        self.cages_catch_beasts();
        let plates: Vec<Pos> = self
            .mechs
            .iter()
            .filter(|(_, m)| matches!(m, Mech::Plate(_)))
            .map(|(&p, _)| p)
            .collect();
        for p in plates {
            self.set_signal(p, steps.contains(&p));
        }
    }

    pub(super) fn hash_mechs(&self, h: &mut super::Fnv) {
        for (&p, m) in &self.mechs {
            h.pos(p);
            h.write(m.kind() as u64);
            match m {
                Mech::Lever(l) => {
                    h.write(u64::from(l.thrown) << 1 | u64::from(l.queued));
                    h.write(l.puller.map_or(u64::MAX, |c| u64::from(c.index())));
                    for &t in &l.links {
                        h.pos(t);
                    }
                }
                Mech::Bridge(b) => {
                    h.write(u64::from(b.raised) << 1 | u64::from(b.want_raised));
                    h.write(u64::from(b.under.material()) << 8 | b.under.shape() as u64);
                }
                Mech::Trap(t) => {
                    h.write(t.ready_at);
                    h.write(u64::from(t.by_hand));
                    h.write(t.puller.map_or(u64::MAX, |c| u64::from(c.index())));
                    h.write(u64::from(t.stone));
                    if let Some(a) = t.arm {
                        h.write(a.kind as u64 + 1);
                        h.write(
                            u64::from(a.material) << 16
                                | (a.quality as u64) << 8
                                | u64::from(a.uses),
                        );
                    }
                    match t.held {
                        Some(Held::Raider(who)) => h.write(1 + u64::from(who)),
                        Some(Held::Beast(sp)) => h.write(u64::MAX - sp as u64),
                        None => {}
                    }
                }
                Mech::Plate(pl) => {
                    h.write(u64::from(pl.down));
                    for &t in &pl.links {
                        h.pos(t);
                    }
                }
                Mech::Sensor(s) => {
                    h.write(u64::from(s.on) << 8 | u64::from(s.level));
                    if let Some(w) = s.watch {
                        h.pos(w);
                    }
                    for &t in &s.links {
                        h.pos(t);
                    }
                }
                Mech::PlumbPipe => {}
                Mech::Floodgate(g) | Mech::Grate(g) | Mech::Door(g) | Mech::Hatch(g) => {
                    h.write(self.hash_gate(*g));
                }
                Mech::Piston(pi) => {
                    h.write(u64::from(pi.facing) << 8 | u64::from(pi.reach));
                    h.write(
                        u64::from(pi.safety) << 2
                            | u64::from(pi.extended) << 1
                            | u64::from(pi.want_extended),
                    );
                    for t in pi.under.iter().flatten() {
                        h.write(u64::from(t.material()) << 8 | t.shape() as u64);
                    }
                }
            }
        }
        self.hash_gore(h);
        self.hash_engravings(h);
        self.hash_smooth(h);
        self.hash_clothes(h);
        for (_, c) in self.citizens.iter() {
            if let Some(p) = c.pull {
                h.pos(p);
            }
        }
    }

    /// Each piece on the tile it belongs on, links to live bridges and
    /// traps, and pullers and levers pointing at each other.
    pub(super) fn mechs_consistent(&self) -> Result<(), Pos> {
        for (&p, m) in &self.mechs {
            let shape = self.map.get(p).map(|t| t.shape());
            let tile_ok = match m {
                Mech::Lever(_) | Mech::Trap(_) | Mech::Plate(_) | Mech::Sensor(_) => {
                    shape == Some(Shape::Floor)
                }
                Mech::PlumbPipe | Mech::Floodgate(_) | Mech::Grate(_) | Mech::Door(_) => {
                    shape == Some(Shape::Floor)
                }
                Mech::Hatch(_) => shape == Some(Shape::Stair),
                Mech::Piston(pi) => {
                    let (dx, dy) = SIDES[usize::from(pi.facing % 4)];
                    shape == Some(Shape::Wall)
                        && pi.under.iter().enumerate().all(|(i, under)| {
                            let q = p.offset(dx * (i as i32 + 1), dy * (i as i32 + 1), 0);
                            match under {
                                Some(_) => {
                                    pi.extended
                                        && self.map.get(q).map(|t| t.shape()) == Some(Shape::Wall)
                                }
                                None => true,
                            }
                        })
                        && (1..=PISTON_REACH).contains(&pi.reach)
                }
                Mech::Bridge(b) => {
                    let want = if b.raised {
                        raised_tile(b.under)
                    } else {
                        lowered_tile(b.under)
                    };
                    shape == Some(want.shape())
                }
            };
            let free = !self.furniture.contains_key(&p) && !self.sites.contains_key(&p);
            let links_ok = m.source().is_none_or(|(_, links)| {
                links.iter().all(|t| {
                    matches!(
                        self.mechs.get(t),
                        Some(
                            Mech::Bridge(_)
                                | Mech::Trap(_)
                                | Mech::Piston(_)
                                | Mech::Floodgate(_)
                                | Mech::Grate(_)
                                | Mech::Door(_)
                                | Mech::Hatch(_)
                        )
                    )
                })
            }) && m.puller().is_none_or(|cid| {
                m.needs_hand() && self.citizens.get(cid).is_some_and(|c| c.pull == Some(p))
            });
            if !tile_ok || !free || !links_ok {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(p) = c.pull
                && self.mechs.get(&p).and_then(Mech::puller) != Some(cid)
            {
                return Err(p);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::{M, Z, scene};
    use crate::{BeastKind, Command, HEALTH, Stuff};

    fn raider_pos(w: &World) -> Pos {
        w.raiders.iter().next().expect("a raider").1.pos
    }

    fn raider_health(w: &World) -> u8 {
        w.raiders.iter().next().expect("a raider").1.health()
    }

    /// A raider on a trap.
    fn trapped() -> (World, Pos) {
        let mut w = scene(2, 1);
        let at = raider_pos(&w);
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Trap,
        });
        w.apply_pending();
        assert!(w.mechs.contains_key(&at), "the trap fits");
        (w, at)
    }

    #[test]
    fn a_trap_hurts_a_raider_who_steps_on_it_and_resets() {
        let (mut w, at) = trapped();
        w.spring_traps();
        assert_eq!(raider_health(&w), HEALTH - TRAP_DAMAGE);
        w.spring_traps();
        assert_eq!(raider_health(&w), HEALTH - TRAP_DAMAGE, "still resetting");
        w.tick += TRAP_RESET;
        w.spring_traps();
        assert!(w.raiders.is_empty(), "a second hit kills it");
        assert!(w.events.contains(&Event::TrapSprung { at }));
    }

    #[test]
    fn a_citizen_on_another_trap_while_a_raider_springs_one_is_unhurt_and_it_stays_armed() {
        let (mut w, at) = trapped();
        let other = at.offset(1, 0, 0);
        w.submit(Command::PlaceMechanism {
            area: Area::single(other),
            kind: MechKind::Trap,
        });
        w.submit(Command::SpawnCitizen { at: other });
        w.apply_pending();
        assert!(w.mechs.contains_key(&other), "the second trap fits");
        w.spring_traps();
        assert_eq!(raider_health(&w), HEALTH - TRAP_DAMAGE, "the raider's trap");
        assert!(w.citizens.iter().all(|(_, c)| c.body.harm() == 0));
        let Some(Mech::Trap(t)) = w.mechs.get(&other) else {
            panic!("a trap");
        };
        assert_eq!(t.ready_at, 0, "the citizen's trap never fired");
    }

    #[test]
    fn a_linked_trap_kills_a_citizen_already_hurt() {
        let (mut w, at) = trapped();
        w.submit(Command::SpawnCitizen { at });
        w.apply_pending();
        let id = w.citizens.iter().find(|(_, c)| c.pos == at).unwrap().0;
        w.citizens.get_mut(id).unwrap().body = crate::Body::of_harm(HEALTH - 1);
        w.fire_trap(at);
        assert!(w.citizens.get(id).is_none(), "a second wound is fatal");
    }

    /// The citizen standing on `at`, hurt to `harm`.
    fn hurt_citizen(w: &mut World, at: Pos, harm: u8) -> CitizenId {
        w.submit(Command::SpawnCitizen { at });
        w.apply_pending();
        let id = w.citizens.iter().find(|(_, c)| c.pos == at).unwrap().0;
        w.citizens.get_mut(id).unwrap().body = crate::Body::of_harm(harm);
        id
    }

    fn died_of(w: &World) -> Vec<Death> {
        w.events
            .iter()
            .filter_map(|e| match e {
                Event::CitizenDied { cause, .. } => Some(*cause),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_citizen_a_spike_trap_kills_is_trapped_and_nothing_recovers() {
        // Fatal at the break, and only at the cut after it.
        for harm in [HEALTH - 1, HEALTH - TRAP_DAMAGE] {
            let (mut w, at) = trapped();
            let id = hurt_citizen(&mut w, at, harm);
            w.spring_traps();
            assert!(w.citizens.get(id).is_none());
            assert_eq!(died_of(&w), [Death::Trapped], "harm {harm}");
            assert_eq!(w.recovery_days_left(), 0);
        }
    }

    #[test]
    fn a_citizen_a_falling_stone_or_a_weapon_kills_is_trapped() {
        for stone in [true, false] {
            let (mut w, at) = trapped();
            let beside = at.offset(1, 0, 0);
            let spot = if stone { beside } else { at };
            let id = hurt_citizen(&mut w, spot, HEALTH - 1);
            if stone {
                w.stone_fall(at);
            } else {
                let arm = Arm {
                    kind: ItemKind::Sword,
                    material: material::METAL,
                    quality: Quality::Plain,
                    uses: 1,
                };
                let Some(Mech::Trap(t)) = w.mechs.get_mut(&at) else {
                    panic!("a trap");
                };
                t.arm = Some(arm);
                w.weapon_swing(at);
            }
            assert!(w.citizens.get(id).is_none(), "stone {stone}");
            assert_eq!(died_of(&w), [Death::Trapped], "stone {stone}");
            assert_eq!(w.recovery_days_left(), 0);
        }
    }

    #[test]
    fn a_citizen_who_bleeds_out_after_a_trap_is_not_slain() {
        let (mut w, at) = trapped();
        let id = hurt_citizen(&mut w, at, 0);
        w.fire_trap(at);
        assert!(died_of(&w).is_empty(), "the trap alone does not kill");
        assert!(w.citizens.get(id).unwrap().body.is_bleeding());
        for _ in 0..10_000 {
            w.tick += 1;
            w.bleed();
            // Keep it open until it kills; a wound may clot by chance.
            let Some(c) = w.citizens.get_mut(id) else {
                break;
            };
            c.body.hurt_part(BodyPart::Leg, Wound::Cut, 1);
        }
        assert_eq!(died_of(&w), [Death::Bled]);
        assert_eq!(w.recovery_days_left(), 0);
    }

    #[test]
    fn a_citizen_a_raider_kills_is_still_slain_and_the_colony_recovers() {
        let mut w = scene(1, 1);
        let id = w.citizens.iter().next().unwrap().0;
        w.citizens.get_mut(id).unwrap().body = crate::Body::of_harm(HEALTH - 1);
        let mut causes = Vec::new();
        for _ in 0..2_000 {
            w.step();
            causes.extend(died_of(&w));
            if !causes.is_empty() {
                break;
            }
        }
        assert_eq!(causes, [Death::Slain]);
        assert!(w.recovery_days_left() > 0);
    }

    #[test]
    fn a_trap_can_kill_a_hurt_raider() {
        let (mut w, _) = trapped();
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.get_mut(id).unwrap().set_health(TRAP_DAMAGE);
        w.spring_traps();
        assert!(w.raiders.is_empty());
        assert!(
            w.events
                .iter()
                .any(|e| matches!(e, Event::RaiderSlain { .. }))
        );
    }

    #[test]
    fn a_trap_in_a_running_fight_fires_by_itself() {
        let (mut w, _) = trapped();
        let id = w.raiders.iter().next().unwrap().0;
        w.raiders.get_mut(id).unwrap().move_cooldown = 100;
        w.step();
        assert!(
            w.events
                .iter()
                .any(|e| matches!(e, Event::TrapSprung { .. }))
        );
    }

    /// A one-wide lane running east from the raider with a shut door at
    /// `M + 2`, a pile behind it, and a thrown lever at `lever_x` linked to
    /// the door.
    fn shut_lane(lever_x: i32, siege: bool) -> (World, Pos, Pos) {
        let mut w = scene(0, 1);
        let wall = Tile::new(material::STONE, Shape::Wall);
        for x in M - 1..=M + 6 {
            for dy in [-1, 1] {
                w.map.set(Pos::new(x, M + dy, Z), wall);
            }
        }
        w.map.set(Pos::new(M - 1, M, Z), wall);
        w.map.set(Pos::new(M + 6, M, Z), wall);
        w.reach.rebuild(&w.map);
        let (door, lever) = (Pos::new(M + 2, M, Z), Pos::new(lever_x, M, Z));
        for (at, kind) in [(door, MechKind::Door), (lever, MechKind::Lever)] {
            w.submit(Command::PlaceMechanism {
                area: Area::single(at),
                kind,
            });
        }
        w.submit(Command::AddGoods {
            at: Pos::new(M + 5, M, Z),
            material: material::FOOD,
            amount: 100,
        });
        w.apply_pending();
        w.submit(Command::LinkLever {
            lever,
            target: door,
            on: true,
        });
        w.apply_pending();
        w.pull_lever(lever);
        assert!(matches!(w.mechs.get(&door), Some(Mech::Door(g)) if g.shut));
        if siege {
            let at = raider_pos(&w);
            w.bands[0].siege = Some(w.begin_siege(at));
        }
        (w, door, lever)
    }

    fn door_shut(w: &World, door: Pos) -> bool {
        matches!(w.mechs.get(&door), Some(Mech::Door(g)) if g.shut)
    }

    #[test]
    fn a_siege_raider_shut_out_pulls_a_lever_it_can_reach() {
        let (mut w, door, _) = shut_lane(M + 1, true);
        for _ in 0..200 {
            w.step();
        }
        assert!(!door_shut(&w, door), "the raider threw the lever");
    }

    #[test]
    fn a_siege_raider_does_not_pull_a_lever_it_cannot_reach() {
        let (mut w, door, _) = shut_lane(M + 4, true);
        for _ in 0..200 {
            w.step();
        }
        assert!(door_shut(&w, door), "the lever is behind the door");
    }

    #[test]
    fn a_raider_not_besieging_leaves_the_lever_alone() {
        let (mut w, door, _) = shut_lane(M + 1, false);
        for _ in 0..200 {
            w.step();
        }
        assert!(door_shut(&w, door));
    }

    #[test]
    fn a_monster_never_pulls_a_lever_it_can_reach() {
        let (mut w, door, _) = shut_lane(M + 1, false);
        w.raiders.remove(w.raiders.id_at(0).unwrap());
        w.bands.clear();
        w.place_beast(Pos::new(M, M, Z));
        for _ in 0..300 {
            w.step();
        }
        assert!(door_shut(&w, door));
    }

    fn second_lever(w: &mut World, door: Pos, thrown: bool) {
        let at = Pos::new(M + 3, M, Z);
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Lever,
        });
        w.apply_pending();
        w.submit(Command::LinkLever {
            lever: at,
            target: door,
            on: true,
        });
        w.apply_pending();
        if thrown {
            w.pull_lever(at);
        }
    }

    #[test]
    fn a_lever_opens_the_door_when_its_other_sources_are_off() {
        let (mut w, door, lever) = shut_lane(M + 1, false);
        second_lever(&mut w, door, false);
        assert!(w.lever_opens_barrier(lever));
    }

    #[test]
    fn a_lever_does_not_open_a_door_another_source_holds_shut() {
        let (mut w, door, lever) = shut_lane(M + 1, false);
        second_lever(&mut w, door, true);
        assert!(!w.lever_opens_barrier(lever));
    }

    #[test]
    fn a_lever_does_not_open_a_door_that_is_already_open() {
        let (mut w, door, lever) = shut_lane(M + 1, false);
        if let Some(Mech::Door(g)) = w.mechs.get_mut(&door) {
            g.shut = false;
        }
        assert!(!w.lever_opens_barrier(lever));
    }

    #[test]
    fn a_lever_not_thrown_does_not_open_a_shut_door() {
        let (mut w, door, lever) = shut_lane(M + 1, false);
        if let Some(Mech::Lever(l)) = w.mechs.get_mut(&lever) {
            l.thrown = false;
        }
        assert!(door_shut(&w, door));
        assert!(!w.lever_opens_barrier(lever));
    }

    #[test]
    fn a_trap_a_lever_drives_ignores_raiders() {
        let (mut w, at) = trapped();
        let lever = Pos::new(M - 4, M + 3, Z);
        w.submit(Command::PlaceMechanism {
            area: Area::single(lever),
            kind: MechKind::Lever,
        });
        w.submit(Command::LinkLever {
            lever,
            target: at,
            on: true,
        });
        w.apply_pending();
        assert!(w.linked(at));
        w.spring_traps();
        assert_eq!(raider_health(&w), HEALTH);
        w.pull_lever(lever);
        assert_eq!(raider_health(&w), HEALTH - TRAP_DAMAGE, "the pull fires it");
    }

    #[test]
    fn a_raider_on_a_rising_bridge_is_moved_to_walkable_ground() {
        let mut w = scene(2, 1);
        let at = raider_pos(&w);
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Bridge,
        });
        w.apply_pending();
        let Some(Mech::Bridge(b)) = w.mechs.get_mut(&at) else {
            panic!("a bridge");
        };
        b.want_raised = true;
        w.settle_bridge(at);
        assert_eq!(w.map.get(at).map(|t| t.shape()), Some(Shape::Wall));
        let now = raider_pos(&w);
        assert_ne!(now, at);
        assert!(w.map.walkable(now));
        assert_eq!(w.check_invariants(), Ok(()));
    }

    /// A yard with a piston at (M, M) facing east and room around it.
    fn yard() -> (World, Pos) {
        let mut w = scene(1, 1);
        let at = Pos::new(M - 6, M + 3, Z);
        for k in 0..=4 {
            w.map
                .set(at.offset(k, 0, 0), Tile::new(material::STONE, Shape::Floor));
            w.map.reveal_from([at.offset(k, 0, 0)]);
            w.reach.link(&w.map, at.offset(k, 0, 0));
        }
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Piston,
        });
        w.apply_pending();
        assert!(w.mechs.contains_key(&at), "the piston fits");
        (w, at)
    }

    fn put_citizen_in_zone(w: &mut World, at: Pos) -> CitizenId {
        let spot = at.offset(2, 0, 0);
        let id = w.citizens.iter().next().expect("a citizen").0;
        w.citizens.get_mut(id).unwrap().pos = spot;
        id
    }

    #[test]
    fn a_dropped_mechanism_is_unlinked_from_every_lever() {
        let (mut w, at) = trapped();
        let lever = at.offset(-1, 0, 0);
        w.submit(Command::PlaceMechanism {
            area: Area::single(lever),
            kind: MechKind::Lever,
        });
        w.submit(Command::LinkLever {
            lever,
            target: at,
            on: true,
        });
        w.apply_pending();
        assert!(w.linked(at));
        w.drop_mechanism(at);
        let Some(Mech::Lever(l)) = w.mechs.get(&lever) else {
            panic!("a lever");
        };
        assert!(l.links.is_empty());
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_bridge_does_not_rise_under_a_citizen_who_cannot_be_moved() {
        let mut w = scene(1, 0);
        let at = w.citizens.iter().next().unwrap().1.pos;
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Bridge,
        });
        w.apply_pending();
        let Some(Mech::Bridge(b)) = w.mechs.get_mut(&at) else {
            panic!("a bridge");
        };
        b.want_raised = true;
        w.settle_bridge(at);
        assert_eq!(
            w.map.get(at).map(|t| t.shape()),
            Some(Shape::Floor),
            "the citizen is told off first and the bridge waits"
        );
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_piston_with_its_safety_on_waits_for_a_citizen_and_one_without_crushes() {
        let (mut w, at) = yard();
        let id = put_citizen_in_zone(&mut w, at);
        w.mechs.insert(
            at,
            Mech::Piston(Piston {
                want_extended: true,
                reach: PISTON_REACH,
                ..Piston::default()
            }),
        );
        assert!(w.piston_blocked(at));
        w.settle_piston(at);
        assert!(w.citizens.get(id).is_some());
        assert!(matches!(w.mechs.get(&at), Some(Mech::Piston(p)) if !p.extended));
        w.citizens.get_mut(id).unwrap().pos = at.offset(-1, 0, 0);
        assert!(!w.piston_blocked(at), "they stepped out");
        w.settle_piston(at);
        assert!(matches!(w.mechs.get(&at), Some(Mech::Piston(p)) if p.extended));
        let (mut w, at) = yard();
        let id = put_citizen_in_zone(&mut w, at);
        w.mechs.insert(
            at,
            Mech::Piston(Piston {
                want_extended: true,
                reach: PISTON_REACH,
                safety: false,
                ..Piston::default()
            }),
        );
        w.settle_piston(at);
        assert!(w.citizens.get(id).is_none(), "crushed");
        assert_eq!(w.gore.len(), 1);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_piston_crushes_a_raider_and_leaves_gore() {
        let (mut w, at) = yard();
        let r = w.raiders.iter().next().unwrap().0;
        let spot = at.offset(1, 0, 0);
        w.raiders.get_mut(r).unwrap().pos = spot;
        w.mechs.insert(
            at,
            Mech::Piston(Piston {
                want_extended: true,
                reach: PISTON_REACH,
                ..Piston::default()
            }),
        );
        w.settle_piston(at);
        assert!(w.raiders.is_empty());
        assert!(w.gore.contains_key(&spot));
        assert!(w.bands[0].hazards.contains(&spot), "the band saw the wall");
        assert!(
            w.events
                .iter()
                .any(|e| matches!(e, Event::RaiderSlain { .. }))
        );
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_piston_kills_a_small_beast_and_a_great_demon_on_the_third_crush() {
        for (demon, crushes) in [(false, 1), (true, 3)] {
            let (mut w, at) = yard();
            let spot = at.offset(2, 0, 0);
            if demon {
                w.place_true_demon(Stuff::Iron, spot);
            } else {
                w.place_megabeast(BeastKind::Roc, spot);
            }
            let mut done = 0;
            while !w.monsters.list[0].dead() {
                let piston = Piston {
                    want_extended: true,
                    reach: PISTON_REACH,
                    ..Piston::default()
                };
                let Some(&Mech::Piston(pi)) = w.mechs.get(&at) else {
                    panic!("a piston");
                };
                if pi.extended {
                    w.retract_piston(at, pi);
                }
                w.mechs.insert(at, Mech::Piston(piston));
                w.monsters.list[0].pos = spot;
                w.settle_piston(at);
                let m = &w.monsters.list[0];
                assert!(w.map.walkable(m.pos), "not left inside the wall");
                done += 1;
                assert!(done <= 3, "harm {}", m.body.harm());
            }
            assert_eq!(done, crushes, "demon {demon}");
            assert!(w.combat_log().iter().any(|l| l.contains("moving wall")));
        }
    }

    #[test]
    fn a_rising_bridge_pushes_a_monster_clear() {
        let mut w = scene(1, 1);
        let p = Pos::new(M - 6, M + 3, Z);
        w.map.set(p, Tile::new(material::STONE, Shape::Floor));
        w.map.reveal_from([p]);
        w.reach.link(&w.map, p);
        w.submit(Command::PlaceMechanism {
            area: Area::single(p),
            kind: MechKind::Bridge,
        });
        w.apply_pending();
        w.place_megabeast(BeastKind::Roc, p);
        let Some(Mech::Bridge(b)) = w.mechs.get_mut(&p) else {
            panic!("a bridge");
        };
        b.want_raised = true;
        w.settle_bridge(p);
        assert!(!w.map.walkable(p), "raised");
        let at = w.monsters.list[0].pos;
        assert!(at != p && w.map.walkable(at), "left at {at:?}");
    }

    #[test]
    fn retracting_gives_the_tiles_back_as_they_were() {
        let (mut w, at) = yard();
        let before: Vec<_> = (1..=3).map(|k| w.map.get(at.offset(k, 0, 0))).collect();
        w.mechs.insert(
            at,
            Mech::Piston(Piston {
                want_extended: true,
                reach: PISTON_REACH,
                ..Piston::default()
            }),
        );
        w.settle_piston(at);
        assert_eq!(
            w.map.get(at.offset(3, 0, 0)).map(|t| t.shape()),
            Some(Shape::Wall)
        );
        let Some(Mech::Piston(p)) = w.mechs.get_mut(&at) else {
            panic!()
        };
        p.want_extended = false;
        w.settle_piston(at);
        let after: Vec<_> = (1..=3).map(|k| w.map.get(at.offset(k, 0, 0))).collect();
        assert_eq!(before, after);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn only_the_newest_gore_is_kept() {
        let (mut w, at) = yard();
        for k in 0..=GORE_CAP as i32 {
            w.tick += 1;
            w.add_gore(at.offset(0, k + 1, 0));
        }
        assert_eq!(w.gore.len(), GORE_CAP);
        assert!(!w.gore.contains_key(&at.offset(0, 1, 0)), "the oldest went");
    }

    #[test]
    fn a_spike_trap_wounds_a_dire_wolf_and_a_second_spring_kills_it() {
        let mut w = crate::world::fight::tests::scene(1, 0);
        let at = Pos::new(
            crate::world::fight::tests::M + 6,
            crate::world::fight::tests::M,
            crate::world::fight::tests::Z,
        );
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Trap,
        });
        w.apply_pending();
        assert!(w.mechs.contains_key(&at), "the trap fits");
        w.spawn_animal(at, crate::Species::DireWolf, false);
        let id = w
            .animals
            .iter()
            .find(|(_, a)| a.pos == at)
            .expect("spawned")
            .0;
        w.giants_tick();
        assert_eq!(w.animals.get(id).expect("still up").wounds, 2);
        w.tick += TRAP_RESET;
        w.giants_tick();
        assert!(w.animals.get(id).is_none(), "the second spring kills it");
        assert!(
            w.piles
                .get(&at)
                .is_some_and(|p| p.material == crate::material::CARCASS),
            "its carcass drops on the trap"
        );
    }

    #[test]
    fn a_save_from_when_a_grate_could_be_open_loads_shut() {
        let mut w = scene(0, 0);
        let at = Pos::new(M + 3, M, Z);
        w.submit(Command::PlaceMechanism {
            area: Area::single(at),
            kind: MechKind::Grate,
        });
        w.apply_pending();
        assert!(w.barred(at));
        let tile = w.map.get(at).unwrap();
        w.map.set(at, tile.with_blocked(false));
        assert!(!w.barred(at), "as an old save held it");
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert!(loaded.barred(at), "loads shut");
    }

    #[test]
    fn a_hatch_leads_up_its_stair_but_not_to_a_floor_over_it() {
        use crate::world::testkit::{Z, cellar};
        let lever = Pos::new(1, 3, Z);
        for (shape, leads) in [(Shape::Stair, true), (Shape::Floor, false)] {
            let (mut w, hatch) = cellar(lever);
            for &(dx, dy) in &SIDES {
                w.map.set(
                    hatch.offset(dx, dy, 0),
                    Tile::new(material::STONE, Shape::Wall),
                );
            }
            let above = hatch.up();
            w.map.set(above, Tile::new(material::STONE, shape));
            w.map.reveal_from([above]);
            w.reach.rebuild(&w.map);
            w.pull_lever(lever);
            let region = |w: &World, p| w.reach.region(&w.map, p).expect("open");
            let mut marked = vec![false; w.reach.labels()];
            marked[region(&w, above) as usize] = true;
            let inside = region(&w, lever);
            assert_eq!(w.lever_leads_to(lever, inside, &marked), leads, "{shape:?}");
        }
    }
}
