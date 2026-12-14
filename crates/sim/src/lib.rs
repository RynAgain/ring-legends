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
    ASSIGN_PERIOD, BED_REST_PER_TICK, BUILD_MATERIALS, BUILD_TICKS, BUILD_TRIPS_PER_PASS, Build,
    CARRY, CRAFT_TRIPS_PER_PASS, Citizen, CitizenId, Craft, DIG_TICKS, Errand, Fetch, Furniture,
    HAUL_TRIPS_PER_PASS, Haul, Housing, HousingRule, Job, JobId, Link, MOVE_TICKS, NEEDS, Need,
    NeedDef, Needs, Part, Piece, Pile, REST_PER_TICK, Recipe, STOCKPILE_CAPACITY, Site, Stage,
    Violation, Workshop, WorkshopKind, World, Zone, ZoneId, ZoneKind,
};
