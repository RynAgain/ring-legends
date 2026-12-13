//! Headless, deterministic Ring Legends simulation. No engine dependency:
//! clients send [`Command`]s and read state and [`Event`]s.

mod command;
mod map;
mod path;
mod pos;
mod reach;
mod replay;
mod rng;
mod stamp;
mod store;
mod tile;
mod world;

pub use command::{Area, Command, DigKind, DigOrder, Event, Labors, Priority, Select};
pub use map::{CHUNK, Map};
pub use pos::Pos;
pub use replay::Replay;
pub use rng::Rng;
pub use stamp::{Cell, Stamp};
pub use store::{Id, Store};
pub use tile::{MaterialId, Shape, Tile, material};
pub use world::{
    ASSIGN_PERIOD, BED_REST_PER_TICK, CARRY, Citizen, CitizenId, DIG_TICKS, Errand, Furniture,
    HAUL_TRIPS_PER_PASS, Haul, Job, JobId, MOVE_TICKS, NEEDS, Need, NeedDef, Needs, Pile,
    REST_PER_TICK, STOCKPILE_CAPACITY, Stage, Violation, World, Zone, ZoneId, ZoneKind,
};
