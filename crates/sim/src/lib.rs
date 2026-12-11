//! Headless, deterministic Ring Legends simulation. No engine dependency:
//! clients send [`Command`]s and read state and [`Event`]s.

mod command;
mod map;
mod path;
mod pos;
mod replay;
mod rng;
mod store;
mod tile;
mod world;

pub use command::{Area, Command, DigKind, DigOrder, Event, Priority, Select};
pub use map::{CHUNK, Map};
pub use pos::Pos;
pub use replay::Replay;
pub use rng::Rng;
pub use store::{Id, Store};
pub use tile::{MaterialId, Shape, Tile, material};
pub use world::{
    ASSIGN_PERIOD, Citizen, CitizenId, DIG_TICKS, Job, JobId, MOVE_TICKS, Violation, World,
};
