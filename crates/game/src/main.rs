mod alerts;
mod arena;
mod feel;
mod founding;
mod homes;
mod hud;
mod keys;
mod legends;
mod missions;
mod motion;
mod newworld;
mod overlay;
mod pages;
mod planner;
mod render;
mod roles;
mod saves;
mod scroll;
mod site;
mod sitemap;
mod spells;
mod squads;
mod stamps;
mod title;
mod undo;
mod watch;
mod worlds;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use motion::{Crowd, Depth, Glide, Who};
use render::{CitizenLook, Goods, ItemLook, Mark, Outfit, PlantLook, PlotLook, TILE, TreeLook};
use sim::{
    AnimalId, AnimalOrder, Area, BUILD_TICKS, CHUNK, CitizenId, Command, CropKind, DigKind,
    DigOrder, Event, Furniture, Housing, HousingRule, ItemKind, Labors, LifeStage, Link,
    MOVE_TICKS, Map, Mech, MechKind, Need, Piece, Pos, Post, Priority, Product, Quality, Recipe,
    Season, Select, Shape, Species, Stage, Stamp, TreatyKind, WorkshopKind, World, ZoneKind,
    material,
};
use std::collections::{BTreeMap, HashMap};

/// Levels of chunks under a new colony.
const DEPTH: i32 = 2;
/// Play area chunks a side the tests build on.
#[cfg(test)]
const AREA: i32 = 4;
/// Ground level of the flat test map.
const SURFACE: i32 = 20;
/// Share of surface tiles that start with a grown tree on the test map.
#[cfg(test)]
const START_TREES: f32 = 0.05;
const START_CITIZENS: i32 = 7;
/// Wild animals roaming the test map on a 4 by 4 chunk play area;
/// larger areas get more in step.
#[cfg(test)]
const START_ANIMALS: usize = 12;
/// Food and drink brought along at embark, in units of one meal or drink.
const START_SUPPLIES: u16 = 150;
/// Seeds of each crop brought along at embark.
const START_SEEDS: u16 = 20;
/// Ticks per real second at each speed.
const SPEEDS: [f32; 3] = [10.0, 30.0, 90.0];
/// A season of play between autosaves. A save takes well under a
/// millisecond, so it runs between steps without a pause.
const AUTOSAVE_TICKS: u64 = sim::SEASON_TICKS;
/// Longest frame the simulation catches up on, so a stall does not turn
/// into a burst of fast-forwarded play.
const MAX_CATCH_UP: f32 = 0.1;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;
/// Most notches one frame can zoom, so a flick cannot jump the whole range.
const MAX_NOTCHES_PER_FRAME: f32 = 3.0;
const PAN_SPEED: f32 = 700.0;
/// Most levels the stairwell tool reaches up or down from the dragged one.
const MAX_WELL: u8 = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Dig(DigKind),
    Cancel,
    /// Paints the current priority onto existing designations.
    Prioritize,
    /// Turns blueprints into live designations.
    Activate,
    /// Marks tiles as stockpile, or clears them when false.
    Stockpile(bool),
    /// Drag a box to limit where the picked auto fort part may act.
    AutoArea,
    /// Saves the plan in a box as a new stamp.
    Capture,
    /// Places the current stamp, repeated across a drag.
    Stamp,
    /// Packs copies of the current stamp into a dragged box.
    FillArea,
    /// Plans a piece on every floor tile dragged over. The stair piece is
    /// the stairwell tool: it spans the levels set beside it.
    Build(Piece),
    /// Turns stairs into ramps and ramps into stairs.
    Convert,
    /// Swaps the walls and floors dragged over for new ones.
    Replace,
    /// Draws a bedroom or dormitory, or clears zones when `None`.
    Zone(Option<ZoneKind>),
    /// Marks trees for felling, or unmarks them when false.
    Fell(bool),
    /// Paints the Gather zone, or clears it when false.
    Gather(bool),
    /// Order citizens to scrub the gore from marked tiles, or take it back.
    Clean(bool),
    Engrave(bool),
    /// Order stone grinded smooth, or take the order back.
    Smooth(bool),
    Farm(bool),
    /// Marks farm plots to be fertilized, or stops it when false.
    Fertilize(bool),
    /// Orders soil spread on bare rock floors, or cancels when false.
    Soil(bool),
    Animals(Option<AnimalOrder>),
    /// The selected citizen adopts a tame animal that does not graze, or
    /// frees pets when false.
    Adopt(bool),
    /// Adds tiles to the current burrow, or takes them out when false.
    Burrow(bool),
    /// Pours water that flows, or takes water off when false.
    Water(bool),
    /// Lights fires, or puts them out when false.
    Fire(bool),
    /// Sets a minecart on a track tile, or takes it off when false.
    Cart(bool),
    /// A click on the map gives the picked squad an order or a station.
    Squad(squads::Aim),
}

impl Tool {
    fn category(self) -> Option<Category> {
        CATEGORIES
            .iter()
            .find(|(_, _, tools)| tools.iter().any(|&(t, _)| t == self))
            .map(|&(c, ..)| c)
    }

    /// Whether the priority applies to what this tool orders.
    fn uses_priority(self) -> bool {
        matches!(
            self,
            Tool::Dig(_) | Tool::Prioritize | Tool::Stamp | Tool::FillArea
        )
    }

    fn name(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Dig(kind) => dig_name(kind),
            Tool::Cancel => "Cancel designation",
            Tool::Prioritize => "Set priority",
            Tool::Activate => "Activate plans",
            Tool::AutoArea => "Set auto area",
            Tool::Stockpile(true) => "Stockpile",
            Tool::Stockpile(false) => "Clear stockpile",
            Tool::Capture => "Capture stamp",
            Tool::Stamp => "Stamp",
            Tool::FillArea => "Fill area",
            Tool::Build(BED) => "Set up: bed",
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Stonecutter))) => {
                "Build: stonecutter"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter))) => {
                "Build: smelter"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter))) => {
                "Build: carpenter"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge))) => {
                "Build: forge"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Butcher))) => {
                "Build: butcher"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Smokehouse))) => {
                "Build: smokehouse"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Kitchen))) => {
                "Build: kitchen"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Brewery))) => {
                "Build: brewery"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Mechanic))) => {
                "Build: mechanic"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom))) => "Build: loom",
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Tannery))) => {
                "Build: tannery"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Scriptorium))) => {
                "Build: scriptorium"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern))) => {
                "Build: quern"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone))) => {
                "Build: millstone"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw))) => "Build: saw",
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer))) => {
                "Build: trip-hammer"
            }
            Tool::Build(Piece::Furniture(Furniture::Bellows)) => "Build: bellows",
            Tool::Build(Piece::Furniture(Furniture::Belt(0))) => "Build: belt (east)",
            Tool::Build(Piece::Furniture(Furniture::Belt(1))) => "Build: belt (west)",
            Tool::Build(Piece::Furniture(Furniture::Belt(2))) => "Build: belt (south)",
            Tool::Build(Piece::Furniture(Furniture::Belt(_))) => "Build: belt (north)",
            Tool::Build(Piece::Furniture(Furniture::Chute)) => "Build: chute",
            Tool::Build(Piece::Furniture(Furniture::Lift)) => "Build: lift",
            Tool::Build(Piece::Furniture(Furniture::Track)) => "Build: track",
            Tool::Build(Piece::Furniture(Furniture::MotorTrack)) => "Build: motor track",
            Tool::Build(Piece::Furniture(Furniture::TrackStop)) => "Build: track stop",
            Tool::Build(Piece::Furniture(Furniture::Bookcase)) => "Build: bookcase",
            Tool::Build(Piece::Furniture(Furniture::WeaponRack)) => "Build: weapon rack",
            Tool::Build(Piece::Furniture(Furniture::ArmorStand)) => "Build: armor stand",
            Tool::Build(Piece::Furniture(Furniture::ArcheryTarget)) => "Build: archery target",
            Tool::Build(Piece::Furniture(Furniture::Ballista)) => "Build: ballista",
            Tool::Build(Piece::Furniture(Furniture::Catapult)) => "Build: catapult",
            Tool::Build(Piece::Furniture(Furniture::Axle)) => "Build: axle",
            Tool::Build(Piece::Furniture(Furniture::Gear)) => "Build: gear",
            Tool::Build(Piece::Furniture(Furniture::WaterWheel)) => "Build: water wheel",
            Tool::Build(Piece::Furniture(Furniture::Windmill)) => "Build: windmill",
            Tool::Build(Piece::Furniture(Furniture::Treadmill)) => "Build: treadmill",
            Tool::Build(Piece::Furniture(Furniture::Motor)) => "Build: motor",
            Tool::Build(Piece::Furniture(Furniture::Pump)) => "Build: pump",
            Tool::Build(Piece::Furniture(Furniture::ScrewPump)) => "Build: screw pump",
            Tool::Build(Piece::Furniture(Furniture::Cistern)) => "Build: cistern",
            Tool::Build(Piece::Furniture(Furniture::Annex)) => "Build: bench",
            Tool::Build(Piece::Furniture(Furniture::Chair)) => "Set up: chair",
            Tool::Build(Piece::Furniture(Furniture::Table)) => "Set up: table",
            Tool::Build(Piece::Furniture(Furniture::Well)) => "Build: well",
            Tool::Build(Piece::Furniture(Furniture::CompostBin)) => "Build: compost bin",
            Tool::Build(Piece::Furniture(Furniture::Depot)) => "Build: trade depot",
            Tool::Build(Piece::Furniture(Furniture::OfferingPlace)) => "Build: offering place",
            Tool::Build(Piece::Wall) => "Build: wall",
            Tool::Build(Piece::Floor) => "Build: floor or roof",
            Tool::Build(Piece::Stair) => "Build: stairwell",
            Tool::Convert => "Swap stair and ramp",
            Tool::Replace => "Replace wall or floor",
            Tool::Build(Piece::Ramp) => "Build: ramp",
            Tool::Build(Piece::Mechanism(MechKind::Lever)) => "Build: lever",
            Tool::Build(Piece::Mechanism(MechKind::Bridge)) => "Build: bridge",
            Tool::Build(Piece::Mechanism(MechKind::Trap)) => "Build: spike trap",
            Tool::Build(Piece::Mechanism(MechKind::CageTrap)) => "Build: cage trap",
            Tool::Build(Piece::Mechanism(MechKind::StoneFallTrap)) => "Build: stone-fall trap",
            Tool::Build(Piece::Mechanism(MechKind::WeaponTrap)) => "Build: weapon trap",
            Tool::Build(Piece::Mechanism(MechKind::Piston)) => "Build: piston wall",
            Tool::Build(Piece::Mechanism(MechKind::PlumbPipe)) => "Build: pipe",
            Tool::Build(Piece::Mechanism(MechKind::Floodgate)) => "Build: floodgate",
            Tool::Build(Piece::Mechanism(MechKind::Grate)) => "Build: grate",
            Tool::Build(Piece::Mechanism(MechKind::Door)) => "Build: door",
            Tool::Build(Piece::Mechanism(MechKind::Hatch)) => "Build: hatch",
            Tool::Build(Piece::Mechanism(MechKind::PressurePlate)) => "Build: pressure plate",
            Tool::Build(Piece::Mechanism(MechKind::StockpileSensor)) => "Build: stockpile sensor",
            Tool::Build(Piece::Mechanism(MechKind::EnemySensor)) => "Build: enemy sensor",
            Tool::Build(Piece::Mechanism(MechKind::WaterSensor)) => "Build: water sensor",
            Tool::Zone(Some(ZoneKind::Bedroom)) => "Zone: bedroom",
            Tool::Zone(Some(ZoneKind::Dormitory)) => "Zone: dormitory",
            Tool::Zone(Some(ZoneKind::Hospital)) => "Zone: hospital",
            Tool::Zone(Some(ZoneKind::Pasture)) => "Zone: pasture",
            Tool::Zone(Some(ZoneKind::Temple)) => "Zone: temple",
            Tool::Zone(Some(ZoneKind::Tavern)) => "Zone: tavern",
            Tool::Zone(Some(ZoneKind::Jail)) => "Zone: jail",
            Tool::Zone(Some(ZoneKind::Guildhall)) => "Zone: guildhall",
            Tool::Zone(Some(ZoneKind::Vault)) => "Zone: vault",
            Tool::Zone(Some(ZoneKind::Tomb)) => "Zone: tomb",
            Tool::Zone(Some(ZoneKind::Library)) => "Zone: library",
            Tool::Zone(Some(ZoneKind::Office)) => "Zone: office",
            Tool::Zone(Some(ZoneKind::Armory)) => "Zone: armory",
            Tool::Zone(Some(ZoneKind::Barracks)) => "Zone: barracks",
            Tool::Zone(Some(ZoneKind::ArcheryRange)) => "Zone: archery range",
            Tool::Zone(Some(ZoneKind::Warehouse)) => "Zone: warehouse",
            Tool::Zone(None) => "Clear zone",
            Tool::Fell(true) => "Fell trees",
            Tool::Fell(false) => "Unmark trees",
            Tool::Gather(true) => "Gather zone",
            Tool::Gather(false) => "Clear gather zone",
            Tool::Clean(true) => "Clean",
            Tool::Clean(false) => "Unmark cleaning",
            Tool::Engrave(true) => "Engrave",
            Tool::Engrave(false) => "Unmark engraving",
            Tool::Smooth(true) => "Smooth",
            Tool::Smooth(false) => "Unmark smoothing",
            Tool::Farm(true) => "Farm plot",
            Tool::Farm(false) => "Clear farm plot",
            Tool::Fertilize(true) => "Fertilize plot",
            Tool::Fertilize(false) => "Stop fertilizing",
            Tool::Soil(true) => "Spread soil",
            Tool::Soil(false) => "Cancel soil",
            Tool::Animals(Some(AnimalOrder::Tame)) => "Tame animals",
            Tool::Animals(Some(AnimalOrder::Slaughter)) => "Slaughter tame animals",
            Tool::Animals(None) => "Clear animal orders",
            Tool::Adopt(true) => "Adopt pet",
            Tool::Adopt(false) => "Release pet",
            Tool::Squad(squads::Aim::Order) => "Order squad",
            Tool::Squad(squads::Aim::Station) => "Squad station",
            Tool::Burrow(true) => "Paint burrow",
            Tool::Burrow(false) => "Clear burrow",
            Tool::Water(true) => "Pour water",
            Tool::Water(false) => "Drain water",
            Tool::Fire(true) => "Light fire",
            Tool::Fire(false) => "Put out fire",
            Tool::Cart(true) => "Set cart",
            Tool::Cart(false) => "Remove cart",
        }
    }

    /// Pressing the furniture tool again moves to the next piece.
    fn next_piece(piece: Piece) -> Piece {
        let at = PIECES.iter().position(|&p| p == piece).unwrap_or(0);
        PIECES[(at + 1) % PIECES.len()]
    }

    /// Pressing the zone tool again moves to the next zone kind.
    fn next_zone(kind: Option<ZoneKind>) -> Option<ZoneKind> {
        match kind {
            Some(ZoneKind::Bedroom) => Some(ZoneKind::Dormitory),
            Some(ZoneKind::Dormitory) => Some(ZoneKind::Hospital),
            Some(ZoneKind::Hospital) => Some(ZoneKind::Pasture),
            Some(ZoneKind::Pasture) => Some(ZoneKind::Temple),
            Some(ZoneKind::Temple) => Some(ZoneKind::Tavern),
            Some(ZoneKind::Tavern) => Some(ZoneKind::Jail),
            Some(ZoneKind::Jail) => Some(ZoneKind::Guildhall),
            Some(ZoneKind::Guildhall) => Some(ZoneKind::Vault),
            Some(ZoneKind::Vault) => Some(ZoneKind::Tomb),
            Some(ZoneKind::Tomb) => Some(ZoneKind::Office),
            Some(ZoneKind::Office) => Some(ZoneKind::Library),
            Some(ZoneKind::Library) => Some(ZoneKind::Armory),
            Some(ZoneKind::Armory) => Some(ZoneKind::Barracks),
            Some(ZoneKind::Barracks) => Some(ZoneKind::ArcheryRange),
            Some(ZoneKind::ArcheryRange) => Some(ZoneKind::Warehouse),
            Some(ZoneKind::Warehouse) => None,
            None => Some(ZoneKind::Bedroom),
        }
    }

    /// Whether the tool lays belts, which turn on a rotate.
    fn is_belt(self) -> bool {
        matches!(self, Tool::Build(Piece::Furniture(Furniture::Belt(_))))
    }

    fn drags(self) -> bool {
        self != Tool::Select
    }

    /// Whether the paint shape applies. Stamps and zones always use a
    /// box, since each painted tile would replace the zone before it.
    fn paints(self) -> bool {
        !matches!(
            self,
            Tool::Select
                | Tool::Capture
                | Tool::Stamp
                | Tool::FillArea
                | Tool::Zone(_)
                | Tool::AutoArea
        )
    }
}

const BELT_TOOL: Tool = Tool::Build(Piece::Furniture(Furniture::Belt(0)));
const BED: Piece = Piece::Furniture(Furniture::Bed);

/// A toolbar button that opens a row of related tools.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Category {
    Dig,
    Zones,
    Build,
    Orders,
    Animals,
    Stamps,
}

const fn shop(kind: WorkshopKind) -> Tool {
    Tool::Build(Piece::Furniture(Furniture::Workshop(kind)))
}

type ToolButtons = &'static [(Tool, &'static str)];

/// Every tool by category, as the toolbar lists them.
const CATEGORIES: [(Category, &str, ToolButtons); 6] = [
    (
        Category::Dig,
        "Dig",
        &[
            (Tool::Dig(DigKind::Floor), "Mine"),
            (Tool::Dig(DigKind::Channel), "Channel"),
            (Tool::Dig(DigKind::Ramp), "Ramp"),
            (Tool::Dig(DigKind::Remove), "Remove stairs"),
        ],
    ),
    (
        Category::Zones,
        "Zones",
        &[
            (Tool::Stockpile(true), "Stockpile"),
            (Tool::Stockpile(false), "Clear stockpile"),
            (Tool::Zone(Some(ZoneKind::Bedroom)), "Bedroom"),
            (Tool::Zone(Some(ZoneKind::Dormitory)), "Dormitory"),
            (Tool::Zone(Some(ZoneKind::Hospital)), "Hospital"),
            (Tool::Zone(Some(ZoneKind::Pasture)), "Pasture"),
            (Tool::Zone(Some(ZoneKind::Temple)), "Temple"),
            (Tool::Zone(Some(ZoneKind::Tavern)), "Tavern"),
            (Tool::Zone(Some(ZoneKind::Jail)), "Jail"),
            (Tool::Zone(Some(ZoneKind::Guildhall)), "Guildhall"),
            (Tool::Zone(Some(ZoneKind::Vault)), "Vault"),
            (Tool::Zone(Some(ZoneKind::Tomb)), "Tomb"),
            (Tool::Zone(Some(ZoneKind::Office)), "Office"),
            (Tool::Zone(Some(ZoneKind::Library)), "Library"),
            (Tool::Zone(Some(ZoneKind::Armory)), "Armory"),
            (Tool::Zone(Some(ZoneKind::Barracks)), "Barracks"),
            (Tool::Zone(Some(ZoneKind::ArcheryRange)), "Archery range"),
            (Tool::Zone(Some(ZoneKind::Warehouse)), "Warehouse"),
            (Tool::Zone(None), "Clear zone"),
            (Tool::Farm(true), "Farm plot"),
            (Tool::Farm(false), "Clear farm plot"),
            (Tool::Fertilize(true), "Fertilize plot"),
            (Tool::Fertilize(false), "Stop fertilizing"),
            (Tool::Soil(true), "Spread soil"),
            (Tool::Soil(false), "Cancel soil"),
            (Tool::Gather(true), "Gather zone"),
            (Tool::Gather(false), "Clear gather zone"),
            (Tool::Burrow(true), "Paint burrow"),
            (Tool::Burrow(false), "Clear burrow"),
            (Tool::Water(true), "Pour water"),
            (Tool::Water(false), "Drain water"),
            (Tool::Fire(true), "Light fire"),
            (Tool::Fire(false), "Put out fire"),
        ],
    ),
    (
        Category::Build,
        "Build",
        &[
            (Tool::Build(BED), "Bed"),
            (Tool::Build(Piece::Furniture(Furniture::Chair)), "Chair"),
            (Tool::Build(Piece::Furniture(Furniture::Table)), "Table"),
            (Tool::Build(Piece::Furniture(Furniture::Well)), "Well"),
            (
                Tool::Build(Piece::Furniture(Furniture::CompostBin)),
                "Compost bin",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::Depot)),
                "Trade depot",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::OfferingPlace)),
                "Offering place",
            ),
            (Tool::Build(Piece::Wall), "Wall"),
            (Tool::Build(Piece::Floor), "Floor or roof"),
            (Tool::Build(Piece::Stair), "Stair"),
            (Tool::Build(Piece::Ramp), "Ramp"),
            (Tool::Convert, "Swap"),
            (Tool::Replace, "Replace"),
            (shop(WorkshopKind::Stonecutter), "Stonecutter"),
            (shop(WorkshopKind::Smelter), "Smelter"),
            (shop(WorkshopKind::Carpenter), "Carpenter"),
            (shop(WorkshopKind::Forge), "Forge"),
            (shop(WorkshopKind::Butcher), "Butcher"),
            (shop(WorkshopKind::Smokehouse), "Smokehouse"),
            (shop(WorkshopKind::Kitchen), "Kitchen"),
            (shop(WorkshopKind::Brewery), "Brewery"),
            (shop(WorkshopKind::Mechanic), "Mechanic"),
            (shop(WorkshopKind::Loom), "Loom"),
            (shop(WorkshopKind::Tannery), "Tannery"),
            (shop(WorkshopKind::Scriptorium), "Scriptorium"),
            (shop(WorkshopKind::Quern), "Quern"),
            (shop(WorkshopKind::Millstone), "Millstone"),
            (shop(WorkshopKind::Saw), "Saw"),
            (shop(WorkshopKind::TripHammer), "Trip-hammer"),
            (
                Tool::Build(Piece::Furniture(Furniture::Bookcase)),
                "Bookcase",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::WeaponRack)),
                "Weapon rack",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::ArmorStand)),
                "Armor stand",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::ArcheryTarget)),
                "Archery target",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::Ballista)),
                "Ballista",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::Catapult)),
                "Catapult",
            ),
            (Tool::Build(Piece::Furniture(Furniture::Axle)), "Axle"),
            (Tool::Build(Piece::Furniture(Furniture::Gear)), "Gear"),
            (
                Tool::Build(Piece::Furniture(Furniture::WaterWheel)),
                "Water wheel",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::Windmill)),
                "Windmill",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::Treadmill)),
                "Treadmill",
            ),
            (Tool::Build(Piece::Furniture(Furniture::Motor)), "Motor"),
            (Tool::Build(Piece::Furniture(Furniture::Pump)), "Pump"),
            (
                Tool::Build(Piece::Furniture(Furniture::ScrewPump)),
                "Screw pump",
            ),
            (Tool::Build(Piece::Furniture(Furniture::Cistern)), "Cistern"),
            (Tool::Build(Piece::Furniture(Furniture::Bellows)), "Bellows"),
            (Tool::Build(Piece::Furniture(Furniture::Belt(0))), "Belt"),
            (Tool::Build(Piece::Furniture(Furniture::Chute)), "Chute"),
            (Tool::Build(Piece::Furniture(Furniture::Lift)), "Lift"),
            (Tool::Build(Piece::Furniture(Furniture::Track)), "Track"),
            (
                Tool::Build(Piece::Furniture(Furniture::MotorTrack)),
                "Motor track",
            ),
            (
                Tool::Build(Piece::Furniture(Furniture::TrackStop)),
                "Track stop",
            ),
            (Tool::Cart(true), "Set cart"),
            (Tool::Cart(false), "Remove cart"),
            (Tool::Build(Piece::Mechanism(MechKind::Lever)), "Lever"),
            (Tool::Build(Piece::Mechanism(MechKind::Bridge)), "Bridge"),
            (Tool::Build(Piece::Mechanism(MechKind::Trap)), "Spike trap"),
            (
                Tool::Build(Piece::Mechanism(MechKind::CageTrap)),
                "Cage trap",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::StoneFallTrap)),
                "Stone-fall trap",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::WeaponTrap)),
                "Weapon trap",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::Piston)),
                "Piston wall",
            ),
            (Tool::Build(Piece::Mechanism(MechKind::PlumbPipe)), "Pipe"),
            (
                Tool::Build(Piece::Mechanism(MechKind::Floodgate)),
                "Floodgate",
            ),
            (Tool::Build(Piece::Mechanism(MechKind::Grate)), "Grate"),
            (Tool::Build(Piece::Mechanism(MechKind::Door)), "Door"),
            (Tool::Build(Piece::Mechanism(MechKind::Hatch)), "Hatch"),
            (
                Tool::Build(Piece::Mechanism(MechKind::PressurePlate)),
                "Pressure plate",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::StockpileSensor)),
                "Stockpile sensor",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::EnemySensor)),
                "Enemy sensor",
            ),
            (
                Tool::Build(Piece::Mechanism(MechKind::WaterSensor)),
                "Water sensor",
            ),
        ],
    ),
    (
        Category::Orders,
        "Orders",
        &[
            (Tool::Fell(true), "Fell trees"),
            (Tool::Fell(false), "Unmark trees"),
            (Tool::Clean(true), "Clean"),
            (Tool::Clean(false), "Unmark cleaning"),
            (Tool::Engrave(true), "Engrave"),
            (Tool::Engrave(false), "Unmark engraving"),
            (Tool::Smooth(true), "Smooth"),
            (Tool::Smooth(false), "Unmark smoothing"),
            (Tool::Prioritize, "Set priority"),
            (Tool::Activate, "Activate plans"),
            (Tool::Cancel, "Cancel"),
        ],
    ),
    (
        Category::Animals,
        "Animals",
        &[
            (Tool::Animals(Some(AnimalOrder::Tame)), "Tame"),
            (Tool::Animals(Some(AnimalOrder::Slaughter)), "Slaughter"),
            (Tool::Animals(None), "Clear animal orders"),
            (Tool::Adopt(true), "Adopt pet"),
            (Tool::Adopt(false), "Release pet"),
        ],
    ),
    (
        Category::Stamps,
        "Stamps",
        &[
            (Tool::Stamp, "Stamp"),
            (Tool::FillArea, "Fill area"),
            (Tool::Capture, "Capture stamp"),
        ],
    ),
];

/// The heading a tool sits under in its category's tray.
fn tool_group(tool: Tool) -> &'static str {
    match tool {
        Tool::Select
        | Tool::Dig(_)
        | Tool::Animals(_)
        | Tool::Adopt(_)
        | Tool::Stamp
        | Tool::FillArea
        | Tool::Capture
        | Tool::AutoArea => "",
        Tool::Stockpile(_) => "Storage",
        Tool::Zone(_) => "Rooms",
        Tool::Farm(_) | Tool::Gather(_) | Tool::Fertilize(_) | Tool::Soil(_) => "Land",
        Tool::Burrow(_) => "Burrows",
        Tool::Squad(_) => "Squads",
        Tool::Water(_) | Tool::Fire(_) => "Elements",
        Tool::Cart(_) => "Furniture",
        Tool::Build(Piece::Furniture(Furniture::Workshop(_))) => "Workshops",
        Tool::Build(Piece::Furniture(_)) => "Furniture",
        Tool::Build(Piece::Mechanism(_)) => "Mechanisms",
        Tool::Build(_) | Tool::Convert | Tool::Replace => "Structure",
        Tool::Fell(_) | Tool::Clean(_) | Tool::Engrave(_) | Tool::Smooth(_) => "Work",
        Tool::Prioritize | Tool::Activate | Tool::Cancel => "Plans",
    }
}

/// The workshops past the first few, which hide behind "+N more".
fn extra_shop(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Build(Piece::Furniture(Furniture::Workshop(kind)))
            if !matches!(
                kind,
                WorkshopKind::Stonecutter | WorkshopKind::Smelter | WorkshopKind::Carpenter
            )
    )
}

/// How many workshops hide behind "+N more".
fn extra_shops() -> usize {
    PIECES
        .iter()
        .filter(|&&p| extra_shop(Tool::Build(p)))
        .count()
}

/// A category's tools in runs under one heading.
fn tool_groups(tools: ToolButtons) -> Vec<(&'static str, Vec<(Tool, &'static str)>)> {
    let mut groups: Vec<(&'static str, Vec<(Tool, &'static str)>)> = Vec::new();
    for &(tool, label) in tools {
        match groups.last_mut() {
            Some((heading, list)) if *heading == tool_group(tool) => list.push((tool, label)),
            _ => groups.push((tool_group(tool), vec![(tool, label)])),
        }
    }
    groups
}

/// Side panels the player opens and closes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Panel {
    Citizens,
    Stock,
    World,
    /// Citizens by labors, each cell a priority.
    Work,
    /// Burrows, and which citizen is held to which.
    Burrows,
    /// Squads: members, loadout, schedule and orders.
    Squads,
    /// Roles: named work priorities, and bulk actions on a set of citizens.
    Roles,
    /// Missions: send a squad to a town, and the squads away.
    Missions,
    /// The colony's posts, their holders, and who to appoint.
    Posts,
    /// Crimes, who did them, and what to do with the culprit.
    Justice,
    /// The caravan at the depot: its goods, yours, and the offer.
    Trade,
    /// The world's history, by year, with names that open pages.
    History,
    /// The news log, its filters and which news pauses the game.
    News,
    /// How the camera feels: the zoom step and the trackpad speed.
    Settings,
    /// The storyteller: difficulty, pausing threats and the pacing log.
    Storyteller,
    /// The auto fort: a level a part, the pending list and what it did.
    AutoFort,
    /// What the colony has against what it needs.
    Needs,
    /// Housing rules, the moves they would make, and who is held out.
    Housing,
    /// Casters, their spells, and a Cast button for each.
    Spells,
}

const PIECES: [Piece; 65] = [
    BED,
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Stonecutter)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Butcher)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Smokehouse)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Kitchen)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Brewery)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Mechanic)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Tannery)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Scriptorium)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)),
    Piece::Furniture(Furniture::Bookcase),
    Piece::Furniture(Furniture::WeaponRack),
    Piece::Furniture(Furniture::ArmorStand),
    Piece::Furniture(Furniture::ArcheryTarget),
    Piece::Furniture(Furniture::Ballista),
    Piece::Furniture(Furniture::Catapult),
    Piece::Furniture(Furniture::Axle),
    Piece::Furniture(Furniture::Gear),
    Piece::Furniture(Furniture::WaterWheel),
    Piece::Furniture(Furniture::Windmill),
    Piece::Furniture(Furniture::Treadmill),
    Piece::Furniture(Furniture::Motor),
    Piece::Furniture(Furniture::Pump),
    Piece::Furniture(Furniture::ScrewPump),
    Piece::Furniture(Furniture::Cistern),
    Piece::Furniture(Furniture::Bellows),
    Piece::Furniture(Furniture::Belt(0)),
    Piece::Furniture(Furniture::Chute),
    Piece::Furniture(Furniture::Lift),
    Piece::Furniture(Furniture::Track),
    Piece::Furniture(Furniture::MotorTrack),
    Piece::Furniture(Furniture::TrackStop),
    Piece::Furniture(Furniture::Chair),
    Piece::Furniture(Furniture::Table),
    Piece::Furniture(Furniture::Well),
    Piece::Furniture(Furniture::CompostBin),
    Piece::Furniture(Furniture::Depot),
    Piece::Furniture(Furniture::OfferingPlace),
    Piece::Wall,
    Piece::Mechanism(MechKind::Lever),
    Piece::Mechanism(MechKind::Bridge),
    Piece::Mechanism(MechKind::Trap),
    Piece::Mechanism(MechKind::CageTrap),
    Piece::Mechanism(MechKind::StoneFallTrap),
    Piece::Mechanism(MechKind::WeaponTrap),
    Piece::Mechanism(MechKind::Piston),
    Piece::Mechanism(MechKind::PlumbPipe),
    Piece::Mechanism(MechKind::Floodgate),
    Piece::Mechanism(MechKind::Grate),
    Piece::Mechanism(MechKind::Door),
    Piece::Mechanism(MechKind::Hatch),
    Piece::Mechanism(MechKind::PressurePlate),
    Piece::Mechanism(MechKind::StockpileSensor),
    Piece::Mechanism(MechKind::EnemySensor),
    Piece::Mechanism(MechKind::WaterSensor),
    Piece::Floor,
    Piece::Stair,
    Piece::Ramp,
];

/// Units one press changes a standing order by.
const KEEP_STEP: u16 = 5;

fn linked_text(tiles: usize) -> String {
    match tiles {
        0 => "anywhere".to_string(),
        1 => "1 linked tile".to_string(),
        n => format!("{n} linked tiles"),
    }
}

fn season_name(season: Season) -> &'static str {
    match season {
        Season::Spring => "Spring",
        Season::Summer => "Summer",
        Season::Autumn => "Autumn",
        Season::Winter => "Winter",
    }
}

fn crop_name(kind: CropKind) -> &'static str {
    match kind {
        CropKind::Sunroot => "sunroot",
        CropKind::Dimcap => "dimcap",
    }
}

fn piece_name(piece: Piece) -> &'static str {
    match piece {
        Piece::Furniture(Furniture::Bed) => "bed",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Stonecutter)) => "stonecutter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter)) => "smelter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter)) => "carpenter",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)) => "forge",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Butcher)) => "butcher",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Smokehouse)) => "smokehouse",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Kitchen)) => "kitchen",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Brewery)) => "brewery",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Mechanic)) => "mechanic",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)) => "loom",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Tannery)) => "tannery",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Scriptorium)) => "scriptorium",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)) => "quern",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)) => "millstone",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)) => "saw",
        Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)) => "trip-hammer",
        Piece::Furniture(Furniture::Bellows) => "bellows",
        Piece::Furniture(Furniture::Belt(_)) => "belt",
        Piece::Furniture(Furniture::Chute) => "chute",
        Piece::Furniture(Furniture::Lift) => "lift",
        Piece::Furniture(Furniture::Track) => "track",
        Piece::Furniture(Furniture::MotorTrack) => "motor track",
        Piece::Furniture(Furniture::TrackStop) => "track stop",
        Piece::Furniture(Furniture::Bookcase) => "bookcase",
        Piece::Furniture(Furniture::WeaponRack) => "weapon rack",
        Piece::Furniture(Furniture::ArmorStand) => "armor stand",
        Piece::Furniture(Furniture::ArcheryTarget) => "archery target",
        Piece::Furniture(Furniture::Ballista) => "ballista",
        Piece::Furniture(Furniture::Catapult) => "catapult",
        Piece::Furniture(Furniture::Axle) => "axle",
        Piece::Furniture(Furniture::Gear) => "gear",
        Piece::Furniture(Furniture::WaterWheel) => "water wheel",
        Piece::Furniture(Furniture::Windmill) => "windmill",
        Piece::Furniture(Furniture::Treadmill) => "treadmill",
        Piece::Furniture(Furniture::Motor) => "motor",
        Piece::Furniture(Furniture::Pump) => "pump",
        Piece::Furniture(Furniture::ScrewPump) => "screw pump",
        Piece::Furniture(Furniture::Cistern) => "cistern",
        Piece::Furniture(Furniture::Annex) => "bench",
        Piece::Furniture(Furniture::Chair) => "chair",
        Piece::Furniture(Furniture::Table) => "table",
        Piece::Furniture(Furniture::Well) => "well",
        Piece::Furniture(Furniture::CompostBin) => "compost bin",
        Piece::Furniture(Furniture::Depot) => "trade depot",
        Piece::Furniture(Furniture::OfferingPlace) => "offering place",
        Piece::Wall => "wall",
        Piece::Floor => "floor",
        Piece::Stair => "stair",
        Piece::Ramp => "ramp",
        Piece::Mechanism(MechKind::Lever) => "lever",
        Piece::Mechanism(MechKind::Bridge) => "bridge",
        Piece::Mechanism(MechKind::Trap) => "spike trap",
        Piece::Mechanism(MechKind::CageTrap) => "cage trap",
        Piece::Mechanism(MechKind::StoneFallTrap) => "stone-fall trap",
        Piece::Mechanism(MechKind::WeaponTrap) => "weapon trap",
        Piece::Mechanism(MechKind::Piston) => "piston wall",
        Piece::Mechanism(MechKind::PlumbPipe) => "pipe",
        Piece::Mechanism(MechKind::Floodgate) => "floodgate",
        Piece::Mechanism(MechKind::Grate) => "grate",
        Piece::Mechanism(MechKind::Door) => "door",
        Piece::Mechanism(MechKind::Hatch) => "hatch",
        Piece::Mechanism(MechKind::PressurePlate) => "pressure plate",
        Piece::Mechanism(MechKind::StockpileSensor) => "stockpile sensor",
        Piece::Mechanism(MechKind::EnemySensor) => "enemy sensor",
        Piece::Mechanism(MechKind::WaterSensor) => "water sensor",
    }
}

fn lever_command(world: &World, lever: Pos, edit: LeverEdit) -> Option<Command> {
    let mech = world.mechanisms().get(&lever)?;
    let (_, links) = mech.source()?;
    match (edit, mech) {
        (LeverEdit::Pull, Mech::Lever(_)) => Some(Command::PullLever { lever }),
        (LeverEdit::Level(up), Mech::Sensor(s)) => Some(Command::SetSensor {
            at: lever,
            watch: s.watch,
            level: if up {
                s.level.saturating_add(1).min(7)
            } else {
                s.level.saturating_sub(1).max(1)
            },
        }),
        (LeverEdit::Unlink(target), _) => links.contains(&target).then_some(Command::LinkSignal {
            source: lever,
            target,
            on: false,
        }),
        _ => None,
    }
}

/// A piston page button: more or less reach, the next side, or the safety.
fn piston_command(world: &World, at: Pos, edit: PistonEdit) -> Option<Command> {
    let Some(Mech::Piston(p)) = world.mechanisms().get(&at) else {
        return None;
    };
    let (mut reach, mut facing, mut safety) = (p.reach, p.facing, p.safety);
    match edit {
        PistonEdit::LessReach => reach = reach.saturating_sub(1).max(1),
        PistonEdit::MoreReach => reach = (reach + 1).min(sim::PISTON_REACH),
        PistonEdit::Facing => facing = (facing + 1) % 4,
        PistonEdit::Safety => safety = !safety,
    }
    Some(Command::SetPiston {
        at,
        reach,
        facing,
        safety,
    })
}

/// The gate page button: shuts or opens the gate, locks or unlocks the
/// door.
fn gate_command(world: &World, at: Pos) -> Option<Command> {
    let shut = world.mechanisms().get(&at)?.gate()?.shut;
    Some(Command::SetGate { at, shut: !shut })
}

/// An engine page button: the ballista's next side, or the fire hold.
fn engine_command(world: &World, at: Pos, edit: EngineEdit) -> Option<Command> {
    let e = world.engines().get(&at)?;
    Some(Command::SetEngine {
        at,
        turn: edit == EngineEdit::Turn,
        hold_fire: (edit == EngineEdit::Hold) != e.hold_fire,
    })
}

/// A warehouse page row: the next filter (any goods after the last) or
/// the next priority (the lowest after the top).
fn warehouse_command(world: &World, id: sim::ZoneId, edit: WarehouseEdit) -> Option<Command> {
    let zone = world
        .zones()
        .get(id)
        .filter(|z| z.kind == ZoneKind::Warehouse)?;
    let at = zone.area.min();
    let (mut filter, mut priority) = (zone.filter, zone.priority);
    match edit {
        WarehouseEdit::Filter => {
            let next = filter.map_or(0, |f| {
                sim::WAREHOUSE_FILTERS
                    .iter()
                    .position(|&m| m == f)
                    .map_or(0, |i| i + 1)
            });
            filter = sim::WAREHOUSE_FILTERS.get(next).copied();
        }
        WarehouseEdit::Priority => priority = (priority + 1) % (sim::WAREHOUSE_TOP + 1),
    }
    Some(Command::SetWarehouse {
        at,
        filter,
        priority,
    })
}

fn mech_look(mech: &Mech, tick: u64, wet: bool) -> render::MechLook {
    let on = match mech {
        Mech::PlumbPipe => wet,
        Mech::Floodgate(g) | Mech::Grate(g) | Mech::Door(g) | Mech::Hatch(g) => g.shut,
        Mech::Lever(l) => l.thrown,
        Mech::Bridge(b) => b.raised,
        Mech::Trap(t) => t.ready(tick),
        Mech::Piston(p) => p.extended,
        Mech::Plate(p) => p.down,
        Mech::Sensor(s) => s.on,
    };
    let facing = match mech {
        Mech::Piston(p) => p.facing,
        Mech::Trap(t) => u8::from(t.held.is_some()),
        _ => 0,
    };
    render::MechLook {
        kind: mech.kind(),
        on,
        facing,
    }
}

fn item_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Chair => "chair",
        ItemKind::Table => "table",
        ItemKind::Bed => "bed",
        ItemKind::Barrel => "barrel",
        ItemKind::Pick => "pick",
        ItemKind::Axe => "axe",
        ItemKind::Mechanism => "mechanism",
        ItemKind::Stool => "stool",
        ItemKind::Ladder => "ladder",
        ItemKind::Drum => "drum",
        ItemKind::Pipe => "pipe",
        ItemKind::Book => "book",
        ItemKind::Sword => "sword",
        ItemKind::Spear => "spear",
        ItemKind::Bow => "bow",
        ItemKind::Shield => "shield",
        ItemKind::Helm => "helm",
        ItemKind::Mail => "mail",
        ItemKind::Greaves => "greaves",
        ItemKind::Clothes => "clothes",
        ItemKind::Ring => "ring",
        ItemKind::MagicRing => "magic ring",
        ItemKind::Amulet => "amulet",
        ItemKind::Arrow => "arrow",
        ItemKind::Bolt => "bolt",
        ItemKind::BallistaBolt => "ballista bolt",
    }
}

fn quality_name(q: Quality) -> &'static str {
    match q {
        Quality::Plain => "plain",
        Quality::Good => "good",
        Quality::Fine => "fine",
        Quality::Superior => "superior",
        Quality::Masterwork => "masterwork",
    }
}

/// What one order makes, for example "2 block" or "1 wood chair".
fn product_text(recipe: Recipe) -> String {
    match recipe.product {
        Product::Bulk { material, makes } => {
            format!("{makes} {}", render::material_name(material))
        }
        Product::Brew { makes } => format!("{makes} brew"),
        Product::Item(kind) => format!(
            "1 {} {}",
            render::material_name(recipe.input),
            item_name(kind)
        ),
    }
}

/// The recipe line of a workshop page, for example "Makes 2 block from 1 stone".
/// Casting takes magma and water beside the forge, so it has no count.
fn recipe_text(product: &str, recipe: Recipe) -> String {
    if recipe.input == sim::material::WATER {
        return format!("Casts {product} from magma and water");
    }
    format!(
        "Makes {product} from {} {}",
        recipe.cost,
        render::material_name(recipe.input)
    )
}

/// What a piece costs, for example "2 stone or ore + 1 metal".
fn cost_text(piece: Piece) -> String {
    let mechanism = matches!(piece, Piece::Mechanism(_)) && piece.item().is_some();
    if let Some(kind) = piece.item()
        && !mechanism
    {
        return format!("1 {} of any material", item_name(kind));
    }
    let made = mechanism.then(|| "1 mechanism".to_string());
    let parts = piece.cost().iter().map(|part| {
        if part.materials == sim::BUILD_MATERIALS {
            return format!("{} of any material", part.amount);
        }
        let names: Vec<_> = part
            .materials
            .iter()
            .map(|&m| render::material_name(m))
            .collect();
        format!("{} {}", part.amount, names.join(" or "))
    });
    made.into_iter()
        .chain(parts)
        .collect::<Vec<_>>()
        .join(" + ")
}

/// A click on a district row, for the burrow with this id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum District {
    /// Next housing rule set of [`HOUSING`] for its citizens, then the
    /// colony's again.
    Housing(u32),
    SpareUp(u32),
    SpareDown(u32),
}

/// A HUD number the player can click and type into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Level,
    Zoom,
    /// The picked squad's name, typed.
    SquadName,
    /// The picked role's name, typed.
    RoleName,
    /// The picked burrow's (district's) name, typed.
    BurrowName,
}

/// A direction a held key moves the camera, or a step a key makes in levels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// One row of [`KEYS`]: when it is live, its key, what it does and its help.
type Bind = (When, KeyCode, Action, &'static str);

/// When a key in [`KEYS`] is live.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum When {
    Stamping,
    Shift,
    /// Control, or Command on a Mac.
    Ctrl,
    Always,
}

/// Every key bound to an action. The first live match wins, so stamp keys
/// come first, then Shift keys, then plain ones.
const KEYS: [Bind; 80] = [
    (
        When::Stamping,
        KeyCode::KeyR,
        Action::RotateStamp,
        "Rotate the stamp",
    ),
    (
        When::Stamping,
        KeyCode::KeyF,
        Action::MirrorStamp,
        "Mirror the stamp",
    ),
    (
        When::Shift,
        KeyCode::Equal,
        Action::MoreOrders,
        "One more order at the workshop under the pointer",
    ),
    (
        When::Shift,
        KeyCode::Minus,
        Action::FewerOrders,
        "One fewer order at the workshop",
    ),
    (
        When::Shift,
        KeyCode::BracketRight,
        Action::MoreKept,
        "Keep 5 more of the workshop's product",
    ),
    (
        When::Shift,
        KeyCode::BracketLeft,
        Action::FewerKept,
        "Keep 5 fewer",
    ),
    (
        When::Shift,
        KeyCode::KeyR,
        Action::NextRecipe,
        "Next recipe at the workshop",
    ),
    (
        When::Shift,
        KeyCode::KeyJ,
        Action::ToggleAllowed,
        "Let the selected citizen work at the workshop, or not",
    ),
    (
        When::Shift,
        KeyCode::KeyK,
        Action::Link(Link::TakeFrom),
        "Pick a workshop, then a stockpile it takes input from",
    ),
    (
        When::Shift,
        KeyCode::KeyL,
        Action::Link(Link::GiveTo),
        "Pick a workshop, then a stockpile its products go to",
    ),
    (
        When::Shift,
        KeyCode::KeyX,
        Action::Tool(Tool::Fell(true)),
        "Fell trees (again to unmark)",
    ),
    (
        When::Shift,
        KeyCode::KeyF,
        Action::Tool(Tool::Farm(true)),
        "Farm plots (again to clear)",
    ),
    (
        When::Shift,
        KeyCode::KeyT,
        Action::Tool(Tool::Animals(Some(AnimalOrder::Tame))),
        "Animals: tame, slaughter tame ones, clear orders",
    ),
    (
        When::Ctrl,
        KeyCode::KeyZ,
        Action::Undo,
        "Undo the last marks or plans, until work starts",
    ),
    (
        When::Always,
        KeyCode::F1,
        Action::ToggleHelp,
        "Show or hide this help",
    ),
    (
        When::Always,
        KeyCode::F2,
        Action::Panel(Panel::Citizens),
        "Show or hide the citizen list",
    ),
    (
        When::Always,
        KeyCode::F3,
        Action::Panel(Panel::Stock),
        "Show or hide the stock",
    ),
    (
        When::Always,
        KeyCode::F4,
        Action::Panel(Panel::World),
        "Show or hide the world: towns and how far they are",
    ),
    (
        When::Always,
        KeyCode::F6,
        Action::Panel(Panel::Work),
        "Show or hide the work grid: each citizen's labor priorities",
    ),
    (
        When::Always,
        KeyCode::F7,
        Action::Panel(Panel::Burrows),
        "Show or hide the burrows: areas citizens are held to",
    ),
    (
        When::Always,
        KeyCode::Digit7,
        Action::Panel(Panel::Squads),
        "Show or hide the squads: members, loadout, schedule and orders",
    ),
    (
        When::Always,
        KeyCode::Digit9,
        Action::Panel(Panel::Roles),
        "Show or hide the roles: work priorities, and actions on a set of citizens",
    ),
    (
        When::Always,
        KeyCode::Digit8,
        Action::Panel(Panel::Missions),
        "Show or hide the missions: send a squad to a town",
    ),
    (
        When::Always,
        KeyCode::Digit4,
        Action::Panel(Panel::Posts),
        "Show or hide the posts: leader, manager and the rest",
    ),
    (
        When::Always,
        KeyCode::Digit6,
        Action::Panel(Panel::Justice),
        "Show or hide justice: crimes, culprits and what to do with them",
    ),
    (
        When::Always,
        KeyCode::Digit5,
        Action::Panel(Panel::Trade),
        "Show or hide the trade: the caravan at the depot and your offer",
    ),
    (
        When::Always,
        KeyCode::F8,
        Action::Panel(Panel::History),
        "Show or hide the history of the world: who ruled, who moved",
    ),
    (
        When::Always,
        KeyCode::F10,
        Action::Panel(Panel::News),
        "Show or hide the news: every alert with its date, filters, and which news pauses the game",
    ),
    (
        When::Always,
        KeyCode::F11,
        Action::Panel(Panel::Settings),
        "Show or hide the settings: zoom step and trackpad speed",
    ),
    (
        When::Always,
        KeyCode::Digit0,
        Action::Panel(Panel::Needs),
        "Show or hide the needs: beds, food, workshops, stores and machines against what is wanted",
    ),
    (
        When::Always,
        KeyCode::Semicolon,
        Action::Panel(Panel::Housing),
        "Show or hide the housing: rules in order, moves they would make, who is held out",
    ),
    (
        When::Always,
        KeyCode::Quote,
        Action::Panel(Panel::AutoFort),
        "Show or hide the auto fort: presets, part levels, pending changes and the log",
    ),
    (
        When::Always,
        KeyCode::F12,
        Action::ToggleDebug,
        "Show or hide debug details: tile, ticks and ids",
    ),
    (When::Always, KeyCode::F5, Action::QuickSave, "Quicksave"),
    (
        When::Always,
        KeyCode::F9,
        Action::QuickLoad,
        "Load the quicksave",
    ),
    (
        When::Always,
        KeyCode::Escape,
        Action::Back,
        "Back: drop a drag, close the menu, help, the panel or tools, then Select; at Select it opens the menu",
    ),
    (
        When::Always,
        KeyCode::KeyM,
        Action::Tool(Tool::Dig(DigKind::Floor)),
        "Mine",
    ),
    (
        When::Always,
        KeyCode::KeyU,
        Action::Pick(Tool::Build(Piece::Stair)),
        "Stairwell: dig or build stairs up and down",
    ),
    (
        When::Always,
        KeyCode::KeyH,
        Action::Tool(Tool::Dig(DigKind::Channel)),
        "Dig a channel",
    ),
    (
        When::Always,
        KeyCode::KeyR,
        Action::Tool(Tool::Dig(DigKind::Ramp)),
        "Dig a ramp",
    ),
    (
        When::Always,
        KeyCode::KeyE,
        Action::Tool(Tool::Dig(DigKind::Remove)),
        "Remove stairs and ramps",
    ),
    (
        When::Always,
        KeyCode::KeyX,
        Action::Tool(Tool::Cancel),
        "Cancel designations and plans",
    ),
    (
        When::Always,
        KeyCode::KeyP,
        Action::Tool(Tool::Prioritize),
        "Set the priority of existing designations",
    ),
    (
        When::Always,
        KeyCode::KeyV,
        Action::Tool(Tool::Activate),
        "Activate plans",
    ),
    (
        When::Always,
        KeyCode::KeyK,
        Action::Tool(Tool::Stockpile(true)),
        "Mark stockpile tiles",
    ),
    (
        When::Always,
        KeyCode::KeyL,
        Action::Tool(Tool::Stockpile(false)),
        "Clear stockpile tiles",
    ),
    (
        When::Always,
        KeyCode::KeyY,
        Action::Tool(Tool::Stamp),
        "Stamp tool: click to place, drag to repeat",
    ),
    (
        When::Always,
        KeyCode::BracketRight,
        Action::NextStamp,
        "Next stamp",
    ),
    (
        When::Always,
        KeyCode::KeyC,
        Action::Tool(Tool::Capture),
        "Capture a box as a new stamp",
    ),
    (
        When::Always,
        KeyCode::KeyQ,
        Action::Tool(Tool::Build(BED)),
        "Build: again for the next piece",
    ),
    (
        When::Always,
        KeyCode::KeyI,
        Action::Tool(Tool::Zone(Some(ZoneKind::Bedroom))),
        "Zones: bedroom, dormitory, hospital, pasture, temple, tavern, clear",
    ),
    (
        When::Always,
        KeyCode::KeyJ,
        Action::AssignRoom,
        "Give the bedroom to the selected citizen, or free it",
    ),
    (
        When::Always,
        KeyCode::Minus,
        Action::PriorityDown,
        "Priority for new designations: sooner",
    ),
    (
        When::Always,
        KeyCode::Equal,
        Action::PriorityUp,
        "Priority for new designations: later",
    ),
    (
        When::Always,
        KeyCode::KeyO,
        Action::CycleSelect,
        "Select all tiles, ore only, or follow a vein",
    ),
    (
        When::Always,
        KeyCode::KeyB,
        Action::ToggleBlueprint,
        "Plan only: new designations wait to be activated",
    ),
    (
        When::Always,
        KeyCode::KeyT,
        Action::ToggleBrush,
        "Shape: box or paint",
    ),
    (
        When::Always,
        KeyCode::KeyG,
        Action::Edit(Field::Level),
        "Type a level",
    ),
    (
        When::Always,
        KeyCode::KeyZ,
        Action::Edit(Field::Zoom),
        "Type a zoom percent",
    ),
    (
        When::Always,
        KeyCode::Backquote,
        Action::Toggle25d,
        "Show or hide the two levels below",
    ),
    (
        When::Always,
        KeyCode::Backslash,
        Action::CycleOverlay,
        "Show the next map overlay",
    ),
    (When::Always, KeyCode::Space, Action::TogglePause, "Pause"),
    (When::Always, KeyCode::Digit1, Action::Speed(0), "Speed 1"),
    (When::Always, KeyCode::Digit2, Action::Speed(1), "Speed 2"),
    (When::Always, KeyCode::Digit3, Action::Speed(2), "Speed 3"),
    (When::Always, KeyCode::KeyW, Action::Pan(Way::Up), "Pan up"),
    (
        When::Always,
        KeyCode::KeyS,
        Action::Pan(Way::Down),
        "Pan down",
    ),
    (
        When::Always,
        KeyCode::KeyA,
        Action::Pan(Way::Left),
        "Pan left",
    ),
    (
        When::Always,
        KeyCode::KeyD,
        Action::Pan(Way::Right),
        "Pan right",
    ),
    (
        When::Always,
        KeyCode::ArrowUp,
        Action::PanAlt(Way::Up),
        "Pan up",
    ),
    (
        When::Always,
        KeyCode::ArrowDown,
        Action::PanAlt(Way::Down),
        "Pan down",
    ),
    (
        When::Always,
        KeyCode::ArrowLeft,
        Action::PanAlt(Way::Left),
        "Pan left",
    ),
    (
        When::Always,
        KeyCode::ArrowRight,
        Action::PanAlt(Way::Right),
        "Pan right",
    ),
    (
        When::Always,
        KeyCode::NumpadAdd,
        Action::ZoomKeyIn,
        "Zoom in toward the pointer",
    ),
    (
        When::Always,
        KeyCode::NumpadSubtract,
        Action::ZoomKeyOut,
        "Zoom out from the pointer",
    ),
    (
        When::Always,
        KeyCode::PageUp,
        Action::LevelKey(Way::Up),
        "Level up",
    ),
    (
        When::Always,
        KeyCode::PageDown,
        Action::LevelKey(Way::Down),
        "Level down",
    ),
    (
        When::Always,
        KeyCode::Period,
        Action::LevelKeyAlt(Way::Up),
        "Level up, second key",
    ),
    (
        When::Always,
        KeyCode::Comma,
        Action::LevelKeyAlt(Way::Down),
        "Level down, second key",
    ),
    (
        When::Always,
        KeyCode::KeyN,
        Action::SpawnCitizen,
        "Spawn a citizen under the pointer (debug)",
    ),
];

/// Mouse controls, which the key list cannot rebind.
const OTHER_KEYS: [(&str, &str); 5] = [
    ("Middle drag", "Pan"),
    ("Wheel", "Zoom toward the pointer"),
    ("Shift wheel", "Level up or down"),
    ("Left drag", "Use the current tool"),
    ("Right click", "Cancel the drag, or back to Select"),
];

fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let name = name.strip_prefix("Key").unwrap_or(&name);
    match name {
        "Equal" => "=".into(),
        "Quote" => "'".into(),
        "Minus" => "-".into(),
        "BracketRight" => "]".into(),
        "BracketLeft" => "[".into(),
        "Escape" => "Esc".into(),
        "Period" => ".".into(),
        "Comma" => ",".into(),
        _ => name.strip_prefix("Digit").unwrap_or(name).into(),
    }
}

/// The help overlay's text, built from the bindings themselves.
fn help_text(binds: &[Bind]) -> String {
    let mut out = String::from("Keys (F1)\n");
    for (when, title) in [
        (When::Always, "\nTools and options"),
        (When::Shift, "\nWith Shift held"),
        (When::Ctrl, "\nWith Ctrl held"),
        (When::Stamping, "\nWith the stamp tool"),
    ] {
        out.push_str(title);
        out.push('\n');
        for &(_, key, _, what) in binds.iter().filter(|k| k.0 == when) {
            out.push_str(&format!("  {:<6} {what}\n", key_name(key)));
        }
    }
    out.push_str("\nMouse\n");
    for (key, what) in OTHER_KEYS {
        out.push_str(&format!("  {key:<28} {what}\n"));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    /// Steps back one level: a drag, help, the side panel, a category's
    /// tools, the tool, then the selection (see 16).
    Back,
    /// A click in the history panel.
    History(legends::Act),
    /// A row that opens a person, place or realm in the history panel.
    OpenSubject(sim::Subject),
    /// Takes the book a visiting scholar offers.
    TakeBook(u8),
    ToggleCombatLog,
    /// Shows or hides the key list.
    ToggleHelp,
    /// Shows or hides the two levels below through open air.
    Toggle25d,
    /// Shows the next map overlay, then none.
    CycleOverlay,
    /// Sends a new group of settlers to a lost colony.
    Reclaim,
    /// Centres the camera on a tile and shows its level.
    Goto(Pos),
    /// Accepts (true) or turns away (false) the migrants of a petition.
    Answer(sim::PartyId, bool),
    /// Give The One to the envoy, or refuse.
    RingAnswer(bool),
    /// The wealth meter in the top bar; a click opens the stock panel.
    WealthMeter,
    /// Turns pausing the game on one kind of news on or off.
    AlertPause(alerts::Kind),
    /// Shows or hides one kind of news in the log.
    AlertShown(alerts::Kind),
    QuickSave,
    QuickLoad,
    /// Autosaves and goes back to the title screen.
    ToTitle,
    /// Opens or closes the menu: Save, Load, Settings, Help.
    Menu,
    /// Closes the citizen card.
    CloseCard,
    /// Shows or hides the workshops past the first few in the Build tray.
    MoreShops,
    /// Shows or hides the debug details in the hover box and citizen card.
    ToggleDebug,
    /// A tool key: pressing it again moves to the tool's next kind.
    Tool(Tool),
    /// A tool button: always that exact tool.
    Pick(Tool),
    /// Opens a category's tools, or closes them.
    Category(Category),
    Panel(Panel),
    /// Selects a citizen and centres on them.
    SelectCitizen(CitizenId),
    PriorityDown,
    PriorityUp,
    /// Next priority number, wrapping from 7 back to 1.
    PriorityCycle,
    CycleSelect,
    ToggleBlueprint,
    /// Next count of levels up, or down, the stairwell tool reaches.
    WellUp,
    WellDown,
    ToggleBrush,
    Edit(Field),
    /// Pauses or resumes the game.
    TogglePause,
    /// Runs the game at speed 1, 2 or 3 (0, 1 or 2 here).
    Speed(usize),
    /// One wheel notch of zoom, from the buttons.
    ZoomIn,
    ZoomOut,
    /// One level up or down, from the buttons beside the level field.
    LevelUp,
    LevelDown,
    /// Held keys that pan the camera; the second set is a second key for each.
    Pan(Way),
    PanAlt(Way),
    /// A level step from a key; the second is a second key.
    LevelKey(Way),
    LevelKeyAlt(Way),
    /// One notch of zoom toward the pointer, from a key.
    ZoomKeyIn,
    ZoomKeyOut,
    /// Spawns a citizen under the pointer (debug).
    SpawnCitizen,
    /// Takes back the last marks or plans no work has started on.
    Undo,
    /// Opens the key list in the settings panel, or closes it.
    KeysPage,
    /// Waits for a key to put on the nth row of [`KEYS`].
    Rebind(usize),
    /// Puts every key back as it came.
    KeysReset,
    /// The Dwarf Fortress style preset.
    KeysDfish,
    /// Next zoom step in the settings panel.
    NextZoomStep,
    /// Next trackpad speed in the settings panel.
    NextTrackpad,
    /// Turns a labor on or off for the selected citizen.
    ToggleLabor(Labors),
    /// Makes the selected citizen a doctor, or not.
    ToggleDoctor,
    /// The selected citizen puts on The One, or takes it off.
    WearRing,
    /// Next priority of one labor for one citizen: off, then 1 to 7.
    WorkCell(CitizenId, Labors),
    /// Makes a new burrow and picks it.
    NewBurrow,
    /// One click in the squads panel.
    Squad(squads::Edit),
    Roles(roles::Edit),
    /// One click in the missions panel.
    Mission(missions::Pick),
    /// Opens the Needs panel from an alert's Fix button.
    Fix(alerts::FixKind),
    /// Sorts citizen lists by arrival, or by who needs attention first.
    ToggleSort,
    /// Raises the alert, or lifts it.
    ToggleAlert,
    /// Next alert level: Off, Ready, Fight.
    CycleAlertLevel,
    /// Turns raising the alert on a seen raid on or off.
    ToggleAlertAuto,
    /// Picks the burrow civilians shelter in.
    PickShelter(u32),
    /// Picks the burrow the burrow tools paint.
    PickBurrow(u32),
    RemoveBurrow(u32),
    /// Next burrow for a citizen: none, then each in turn.
    CycleBurrow(CitizenId),
    /// One click on a district's housing or spare-bed row.
    District(District),
    /// Picks the post the panel appoints to.
    PickPost(Post),
    /// Names a citizen to a post.
    Appoint(Post, CitizenId),
    /// Empties a post.
    Dismiss(Post),
    /// Picks the crime the justice panel shows.
    PickCrime(u32),
    /// Passes judgement on a crime's culprit.
    Sentence(u32, sim::Verdict),
    /// Adds or takes back a lot of goods in the trade offer.
    TradeLot(sim::TradeSide, sim::MaterialId, bool),
    /// Takes everything off the trade table.
    TradeClear,
    /// Swaps the goods in the offer.
    TradeAccept,
    /// Refuses the noble's demand, taking what failing costs.
    RefuseDemand,
    /// Lets nobles ban exports, or stops them.
    ToggleBans,
    /// Sets an auto fort part to a level.
    AutoLevel(sim::AutoPart, u8),
    AutoPreset(sim::Preset),
    /// Lets the next box dragged on the map limit where a part may act.
    AutoSetArea(sim::AutoPart),
    AutoClearArea(sim::AutoPart),
    AutoAccept(u32),
    AutoReject(u32),
    AutoAcceptAll,
    AutoUndo(u32),
    /// One click in the Housing panel.
    Housing(homes::Click),
    /// One click in the Spells panel.
    Spells(spells::Click),
    /// Next storyteller difficulty.
    CycleDifficulty,
    /// Holds raids, sneaks and arrivals back, or lets them come.
    TogglePauseThreats,
    NextStamp,
    RotateStamp,
    MirrorStamp,
    /// One more or one fewer copy in the fill, or as many as fit.
    FillMore,
    FillFewer,
    FillMost,
    /// Places the filled copies, or drops them.
    FillAccept,
    FillCancel,
    /// Sends the fix being previewed, or drops it.
    FixAccept,
    FixCancel,
    /// Next of [`HOUSING`].
    CycleHousing,
    /// Locks the bedroom under the pointer to the selected citizen, or
    /// frees it when nobody is selected.
    AssignRoom,
    /// One more or one fewer order at the workshop under the pointer.
    MoreOrders,
    FewerOrders,
    /// Adds the selected citizen to the profile of the workshop under the
    /// pointer, or takes them off.
    ToggleAllowed,
    /// Raises or lowers the standing order of the workshop under the
    /// pointer by [`KEEP_STEP`] units.
    MoreKept,
    FewerKept,
    /// Switches the workshop under the pointer to its next recipe.
    NextRecipe,
    /// Over a workshop, picks it for linking. Over a stockpile, links
    /// that stockpile to the picked workshop, or unlinks it.
    Link(Link),
    /// A button on a workshop's page: changes that workshop.
    Shop(Pos, ShopEdit),
    /// The button that arms linking: the next stockpile clicked on the
    /// map is linked to the workshop, or unlinked from it.
    PickLink(Pos, Link),
    /// A button on a lever's, plate's or sensor's page: pulls the lever, arms
    /// linking it to the next bridge, trap or piston clicked (a sensor also
    /// takes a tile to watch), changes a water sensor's level, or cuts one
    /// link.
    Lever(Pos, LeverEdit),
    /// A button on a piston wall's page: changes that piston.
    Piston(Pos, PistonEdit),
    /// The button on a floodgate, grate, door or hatch page: shuts or
    /// opens it, locks or unlocks it.
    Gate(Pos),
    /// The reset button on a spike trap's page: a citizen rearms it, or it
    /// resets on its own.
    TrapReset(Pos),
    /// A button on a cage trap's page: lets out its catch, a beast tame
    /// when the flag is set.
    OpenCage(Pos, bool),
    /// A button on a siege engine's page: turns a ballista or holds fire.
    Engine(Pos, EngineEdit),
    /// A row on a warehouse's page: the next filter or the next priority.
    Warehouse(sim::ZoneId, WarehouseEdit),
    /// A row on a bedroom's page: gives that room to the citizen, or
    /// frees it.
    GiveRoom(sim::ZoneId, Option<CitizenId>),
    /// A row on a library page, or the book lying on a clicked tile: opens
    /// the book to read.
    OpenBook(sim::BookId),
    /// Opens a faction's or a town's page in the world panel.
    Page(hud::WorldPage),
    /// Next treaty to offer on a town's page.
    CycleOffer,
    /// Next adult citizen to send as envoy.
    CycleEnvoy,
    /// Sends the picked citizen to the town on the open page.
    SendEnvoy,
    /// Declares a realm Hostile.
    Declare(sim::FactionId),
    /// Makes peace with a hostile realm.
    MakePeace(sim::FactionId),
    /// Answers the terms a realm at war offers.
    Terms(sim::FactionId, sim::TermsReply),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PistonEdit {
    LessReach,
    MoreReach,
    Facing,
    Safety,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WarehouseEdit {
    Filter,
    Priority,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EngineEdit {
    Turn,
    Hold,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LeverEdit {
    Pull,
    Arm,
    Unlink(Pos),
    /// A water sensor's level, up or down.
    Level(bool),
}

/// One change to a workshop, from a key or from its page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShopEdit {
    MoreOrders,
    FewerOrders,
    MoreKept,
    FewerKept,
    NextRecipe,
    /// Works the recipe at this index of the bench's recipes.
    SetRecipe(u8),
    /// Shows or hides the crafter list; the page keeps it.
    ChooseWorkers,
    /// Lets the citizen work there, or takes them off.
    Allow(CitizenId),
    /// Lets the workshop take an ingredient, or stops it.
    Ingredient(sim::MaterialId),
    /// Raises (true) or lowers the lowest crafting skill that works there.
    LeastSkill(bool),
    /// Raises (true) or lowers the highest crafting skill that works there.
    MostSkill(bool),
    /// Holds input to the burrow the bench stands in, or lifts that.
    BurrowInput,
    /// Queues a book of the kind in the medium.
    Write(sim::WriteKind, sim::Medium),
    /// Ends the queued books.
    ClearWrites,
    /// Picks the next medium for new books; the page keeps it.
    NextMedium,
}

/// A skill level one up or down, kept from 0 to the top.
fn step_level(level: u8, up: bool) -> u8 {
    if up {
        (level + 1).min(sim::MAX_LEVEL)
    } else {
        level.saturating_sub(1)
    }
}

/// The order that makes `edit` to the workshop at `at`, if it can.
fn shop_command(world: &World, at: Pos, edit: ShopEdit) -> Option<Command> {
    let at = world.workshop_at(at)?;
    let shop = world.workshops().get(&at)?;
    Some(match edit {
        ShopEdit::MoreOrders => Command::SetOrders {
            at,
            orders: shop.orders.saturating_add(1),
        },
        ShopEdit::FewerOrders => Command::SetOrders {
            at,
            orders: shop.orders.saturating_sub(1),
        },
        ShopEdit::MoreKept => Command::SetKeep {
            at,
            keep: shop.keep.saturating_add(KEEP_STEP),
        },
        ShopEdit::FewerKept => Command::SetKeep {
            at,
            keep: shop.keep.saturating_sub(KEEP_STEP),
        },
        ShopEdit::NextRecipe => {
            let count = shop.kind.recipes().len();
            if count < 2 {
                return None;
            }
            Command::SetRecipe {
                at,
                recipe: ((usize::from(shop.recipe) + 1) % count) as u8,
            }
        }
        ShopEdit::SetRecipe(recipe) => {
            if usize::from(recipe) >= shop.kind.recipes().len() {
                return None;
            }
            Command::SetRecipe { at, recipe }
        }
        ShopEdit::Ingredient(material) => Command::SetIngredient {
            at,
            material,
            allowed: shop.refused.contains(&material),
        },
        ShopEdit::Allow(citizen) => Command::SetAllowed {
            at,
            citizen,
            allowed: !shop.allowed.contains(&citizen),
        },
        ShopEdit::LeastSkill(up) => Command::SetSkillRange {
            at,
            min: step_level(shop.min_skill, up),
            max: shop.max_skill,
        },
        ShopEdit::MostSkill(up) => Command::SetSkillRange {
            at,
            min: shop.min_skill,
            max: step_level(shop.max_skill, up),
        },
        ShopEdit::BurrowInput => Command::SetBurrowInput {
            at,
            on: !shop.burrow_input,
        },
        ShopEdit::Write(kind, medium) => Command::WriteBook { at, kind, medium },
        ShopEdit::ClearWrites => Command::ClearWrites { at },
        ShopEdit::NextMedium | ShopEdit::ChooseWorkers => return None,
    })
}

/// Links the stockpile tile to the workshop at `at`, or unlinks it.
fn link_command(world: &World, at: Pos, tile: Pos, link: Link) -> Option<Command> {
    if world.workshop_at(tile).is_some() || !world.stockpile().contains(&tile) {
        return None;
    }
    let at = world.workshop_at(at)?;
    let shop = world.workshops().get(&at)?;
    Some(Command::LinkStockpile {
        at,
        tile,
        link,
        on: !shop.links(link).contains(&tile),
    })
}

/// Housing policies the client offers, each a labor first and then
/// seniority, or seniority alone.
const HOUSING: [(Option<Labors>, &str); 4] = [
    (None, "Earliest arrivals"),
    (Some(Labors::MINING), "Miners first"),
    (Some(Labors::HAULING), "Haulers first"),
    (Some(Labors::BUILDING), "Builders first"),
];

fn housing(labor: Option<Labors>) -> Housing {
    Housing {
        rules: labor
            .map(HousingRule::Labor)
            .into_iter()
            .chain([HousingRule::Seniority])
            .collect(),
    }
}

/// The preset the rules are, or one past the last for rules of the
/// player's own.
fn housing_index(h: &Housing) -> usize {
    HOUSING
        .iter()
        .position(|&(labor, _)| housing(labor) == *h)
        .unwrap_or(HOUSING.len())
}

fn housing_name(h: &Housing) -> &'static str {
    HOUSING.get(housing_index(h)).map_or("Custom", |p| p.1)
}

const LABORS: [(Labors, &str); 11] = [
    (Labors::MINING, "Mining"),
    (Labors::HAULING, "Hauling"),
    (Labors::BUILDING, "Building"),
    (Labors::CRAFTING, "Crafting"),
    (Labors::WOODCUTTING, "Woodcutting"),
    (Labors::HUNTING, "Hunting"),
    (Labors::FARMING, "Farming"),
    (Labors::TAMING, "Taming"),
    (Labors::WRITING, "Writing"),
    (Labors::SMITHING, "Smithing"),
    (Labors::MEDICINE, "Medicine"),
];

fn select_name(select: Select) -> &'static str {
    match select {
        Select::All => "All tiles",
        Select::Ore => "Ore only",
        Select::Vein => "Follow vein",
    }
}

fn next_select(select: Select) -> Select {
    match select {
        Select::All => Select::Ore,
        Select::Ore => Select::Vein,
        Select::Vein => Select::All,
    }
}

fn dig_name(kind: DigKind) -> &'static str {
    match kind {
        DigKind::Floor => "Mine",
        DigKind::Stair => "Stairs",
        DigKind::Channel => "Channel",
        DigKind::Ramp => "Ramp",
        DigKind::Remove => "Remove stairs/ramp",
    }
}

#[derive(Resource)]
struct Sim {
    world: World,
    paused: bool,
    speed: usize,
    accumulator: f32,
    deaths: u32,
    watch: alerts::Watch,
    /// Counts colonies loaded or started, so caches keyed by world
    /// versions are not fooled by another world with the same numbers.
    era: u64,
    /// The world folder the colony saves into.
    dir: Option<std::path::PathBuf>,
    /// Names this colony's saves, so colonies in one world keep apart.
    colony: String,
    /// The most common ground level, which the top line counts depth from.
    surface: i32,
}

#[derive(Resource)]
struct View {
    /// The key list is open.
    help: bool,
    /// A tile for the camera to centre on next frame.
    look_at: Option<Pos>,
    z: i32,
    /// The two levels below show through open air (2.5D view).
    deep: bool,
    /// The tint over the viewed level.
    overlay: overlay::Overlay,
    tool: Tool,
    hover: Option<Pos>,
    drag_start: Option<Pos>,
    /// Levels above and below the dragged one the stairwell tool joins.
    well_up: u8,
    well_down: u8,
    selected: Option<CitizenId>,
    pointer_on_ui: bool,
    priority: Priority,
    select: Select,
    blueprint: bool,
    /// Drags paint tile by tile instead of marking a box.
    brush: bool,
    /// Last tile the brush touched while the button is held.
    painted: Option<Pos>,
    /// The burrow the burrow tools paint and the panel shows.
    burrow: Option<u32>,
    /// The auto fort part whose area the next drag sets.
    auto_part: Option<sim::AutoPart>,
    /// The squad the squads panel shows.
    squad: Option<usize>,
    /// The roles panel: the role shown, and the bulk set.
    roles: roles::State,
    /// What is picked in the missions panel.
    mission: missions::Draft,
    /// The post the posts panel appoints to.
    post: Option<Post>,
    /// The crime the justice panel shows.
    crime: Option<u32>,
    editing: Option<Field>,
    typed: String,
    /// Text entry used this frame's keys, so hotkeys ignore them.
    keys_taken: bool,
    /// Camera scale: world units per screen pixel.
    zoom: f32,
    zoom_request: Option<f32>,
    /// Wheel notches of zoom waiting for the camera, from the buttons.
    zoom_notches: f32,
    /// How a notch of zoom feels, kept for the player.
    feel: feel::Feel,
    /// The live key for each row of [`KEYS`].
    binds: Vec<Bind>,
    /// The row of `binds` waiting for its new key.
    rebinding: Option<usize>,
    /// The settings panel shows the key list.
    keys_page: bool,
    /// Where `feel` is kept; none in tests.
    feel_dir: Option<std::path::PathBuf>,
    stamps: Vec<Stamp>,
    /// Index of the current stamp in `stamps`.
    stamp: usize,
    /// The box and copies of the fill-area tool.
    fill: stamps::Fill,
    /// The fix the player is looking at, until Accept or Cancel.
    fix: Option<planner::FixPreview>,
    /// The Needs row to mark, from the Fix a click came from.
    fix_row: Option<alerts::FixKind>,
    /// Result of the last capture, shown until the tool changes.
    status: Option<String>,
    /// The marks and plans Undo takes back.
    undo: undo::Undo,
    /// The workshop or bedroom whose page the side panel shows.
    site_page: Option<hud::SitePage>,
    /// Stockpiles clicked on the map are linked to the open workshop.
    linking: Option<Link>,
    /// What new books at a scriptorium are written on.
    write_medium: sim::Medium,
    /// The workshop page lists every crafter to allow.
    choose_workers: bool,
    /// The next bridge or trap clicked is linked to the lever on the page.
    lever_link: bool,
    /// Category whose tools the toolbar shows.
    category: Option<Category>,
    /// The menu (Save, Load, Settings, Help) is open.
    menu: bool,
    /// The workshops past the first few show in the Build tray.
    more_shops: bool,
    /// Debug details show in the hover box and citizen card.
    debug: bool,
    panel: Option<Panel>,
    /// Where the reader of the history panel is.
    legends: legends::State,
    /// The Needs panel's last read of the world.
    needs: Option<planner::Snapshot>,
    /// Citizen lists put those needing attention first.
    attention_sort: bool,
    /// The page open in the world panel; none shows the list.
    world_page: Option<hud::WorldPage>,
    /// The treaty an envoy is sent to ask for.
    offer: TreatyKind,
    /// The citizen picked to go as envoy.
    envoy: Option<CitizenId>,
    /// Whether the combat log in the alert stack is open.
    combat_log_open: bool,
}

impl View {
    fn order(&self, kind: DigKind) -> DigOrder {
        DigOrder::new(kind)
            .priority(self.priority)
            .blueprint(self.blueprint)
            .select(self.select)
    }

    /// The dragged area stretched by the levels set for the stairwell.
    fn well_area(&self, area: Area) -> Area {
        let (lo, hi) = (area.min(), area.max());
        Area::new(
            lo.offset(0, 0, -i32::from(self.well_down)),
            hi.offset(0, 0, i32::from(self.well_up)),
        )
    }

    /// What the current tool does to `area`, if anything.
    #[cfg(test)]
    fn command(&self, area: Area) -> Option<Command> {
        self.command_in(None, area)
    }

    /// As `command`, with the world for tools that need it.
    fn command_in(&self, world: Option<&World>, area: Area) -> Option<Command> {
        Some(match self.tool {
            Tool::Dig(kind) => Command::Designate {
                area,
                order: self.order(kind),
            },
            Tool::Cancel => Command::CancelDesignation { area },
            Tool::Prioritize => Command::SetPriority {
                area,
                priority: self.priority,
            },
            Tool::Activate => Command::SetBlueprint {
                area,
                blueprint: false,
            },
            Tool::Stockpile(on) => Command::SetStockpile { area, on },
            Tool::Build(Piece::Furniture(furniture)) => Command::PlanFurniture { area, furniture },
            Tool::Build(Piece::Wall) => Command::PlanWall { area },
            Tool::Build(Piece::Floor) => Command::PlanFloor { area },
            Tool::Build(Piece::Stair) => Command::PlanStairwell {
                area: self.well_area(area),
            },
            Tool::Convert => Command::SwapSlopes { area },
            Tool::Replace => Command::PlanReplace { area },
            Tool::Build(Piece::Ramp) => Command::PlanRamp { area },
            Tool::Build(Piece::Mechanism(kind)) => Command::PlanMechanism { area, kind },
            Tool::Zone(zone) => Command::SetZone { area, zone },
            Tool::Fell(on) => Command::MarkTrees { area, on },
            Tool::Gather(on) => Command::SetGather { area, on },
            Tool::Clean(on) => Command::MarkGore { area, on },
            Tool::Engrave(on) => Command::MarkEngrave { area, on },
            Tool::Smooth(on) => Command::MarkSmooth { area, on },
            Tool::Farm(on) => Command::SetFarm { area, on },
            Tool::Fertilize(on) => Command::SetFertilize { area, on },
            Tool::Soil(on) => Command::SpreadSoil { area, on },
            Tool::Animals(order) => Command::MarkAnimals { area, order },
            Tool::Adopt(on) => Command::AdoptPets {
                area,
                citizen: if on { Some(self.selected?) } else { None },
            },
            Tool::Squad(aim) => {
                let (squad, at) = (squads::current(world?, self.squad)? as u32, area.min());
                match aim {
                    squads::Aim::Order => Command::OrderAt { squad, at },
                    squads::Aim::Station => Command::SetSchedule {
                        squad,
                        schedule: sim::Schedule::Station(at),
                    },
                }
            }
            Tool::Burrow(on) => Command::PaintBurrow {
                burrow: self.burrow?,
                area,
                on,
            },
            Tool::Water(on) => Command::PourWater { area, on },
            Tool::Fire(on) => Command::LightFire { area, on },
            Tool::Cart(on) => Command::PlaceCart { at: area.min(), on },
            Tool::AutoArea => Command::SetAutoArea {
                part: self.auto_part?,
                area: Some(area),
            },
            Tool::Select | Tool::Capture | Tool::Stamp | Tool::FillArea => return None,
        })
    }

    /// Adult citizens who could go as envoy, in the order they arrived.
    fn adults(world: &World) -> Vec<CitizenId> {
        world
            .citizens()
            .iter()
            .filter(|&(id, _)| world.stage_of(id) == sim::LifeStage::Adult)
            .map(|(id, _)| id)
            .collect()
    }

    /// The citizen who would go: the one picked, else the one selected,
    /// else the first adult.
    fn picked_envoy(&self, world: &World) -> Option<CitizenId> {
        let adults = Self::adults(world);
        [self.envoy, self.selected]
            .into_iter()
            .flatten()
            .find(|c| adults.contains(c))
            .or_else(|| adults.first().copied())
    }

    /// Steps back one level. False when there was nothing left to step
    /// back from, so the key can open the menu instead.
    fn back(&mut self) -> bool {
        if self.drag_start.is_some() || self.painted.is_some() || self.roles.box_start.is_some() {
            self.drag_start = None;
            self.painted = None;
            self.roles.box_start = None;
        } else if self.fill.area.is_some() {
            self.fill.clear();
        } else if self.fix.is_some() {
            self.fix = None;
        } else if self.menu {
            self.menu = false;
        } else if self.help {
            self.help = false;
        } else if self.linking.is_some() || self.lever_link {
            self.linking = None;
            self.lever_link = false;
        } else if self.keys_page && self.panel == Some(Panel::Settings) {
            self.keys_page = false;
        } else if self.site_page.is_some() {
            self.site_page = None;
        } else if self.world_page.is_some() {
            self.world_page = None;
        } else if self.panel == Some(Panel::History) && self.legends.searching() {
            self.legends.clear_search();
        } else if self.panel == Some(Panel::History) && self.legends.can_back() {
            self.legends.step_back();
        } else if self.panel.is_some() {
            self.panel = None;
        } else if !self.roles.bulk.is_empty() {
            self.roles.bulk.clear();
        } else if self.category.is_some() {
            self.category = None;
        } else if self.tool != Tool::Select {
            self.tool = Tool::Select;
            self.status = None;
        } else if self.selected.is_some() {
            self.selected = None;
        } else {
            return false;
        }
        true
    }

    /// Writes the zoom settings where the player keeps them.
    fn keep_feel(&self) {
        if let Some(dir) = &self.feel_dir {
            let _ = self.feel.save(dir);
        }
    }

    /// Writes the key changes where the player keeps them.
    fn keep_keys(&self) {
        if let Some(dir) = &self.feel_dir {
            let _ = keys::save(dir, &self.binds);
        }
    }

    fn step_level(&mut self, step: i32, levels: i32) {
        self.z = (self.z + step).clamp(0, levels - 1);
    }

    fn act(&mut self, action: Action) {
        let before = self.tool;
        self.apply(action);
        if self.tool != before && !matches!(action, Action::Category(_)) {
            self.category = self.tool.category();
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Tool(tool) => {
                self.tool = match (self.tool, tool) {
                    (Tool::Zone(kind), Tool::Zone(_)) => Tool::Zone(Tool::next_zone(kind)),
                    (Tool::Build(Piece::Furniture(Furniture::Belt(d))), Tool::Build(_))
                        if tool == BELT_TOOL =>
                    {
                        Tool::Build(Piece::Furniture(Furniture::Belt((d + 1) % 4)))
                    }
                    (Tool::Build(piece), Tool::Build(_)) => Tool::Build(Tool::next_piece(piece)),
                    (Tool::Cart(on), Tool::Cart(_)) => Tool::Cart(!on),
                    (Tool::Fell(on), Tool::Fell(_)) => Tool::Fell(!on),
                    (Tool::Gather(on), Tool::Gather(_)) => Tool::Gather(!on),
                    (Tool::Clean(on), Tool::Clean(_)) => Tool::Clean(!on),
                    (Tool::Engrave(on), Tool::Engrave(_)) => Tool::Engrave(!on),
                    (Tool::Smooth(on), Tool::Smooth(_)) => Tool::Smooth(!on),
                    (Tool::Farm(on), Tool::Farm(_)) => Tool::Farm(!on),
                    (Tool::Fertilize(on), Tool::Fertilize(_)) => Tool::Fertilize(!on),
                    (Tool::Soil(on), Tool::Soil(_)) => Tool::Soil(!on),
                    (Tool::Adopt(on), Tool::Adopt(_)) => Tool::Adopt(!on),
                    (Tool::Animals(order), Tool::Animals(_)) => Tool::Animals(match order {
                        Some(AnimalOrder::Tame) => Some(AnimalOrder::Slaughter),
                        Some(AnimalOrder::Slaughter) => None,
                        None => Some(AnimalOrder::Tame),
                    }),
                    _ => tool,
                };
                self.drag_start = None;
                self.status = None;
            }
            Action::Pick(tool) => {
                self.tool = tool;
                self.category = tool.category().or(self.category);
                self.drag_start = None;
                self.status = None;
            }
            Action::Category(c) => {
                self.category = (self.category != Some(c)).then_some(c);
                // A tool left over from another category would keep its
                // name on screen under this category's tray.
                if self.category.is_some() && self.tool.category() != self.category {
                    self.tool = Tool::Select;
                    self.drag_start = None;
                    self.status = None;
                }
            }
            Action::Panel(p) => {
                self.panel = (self.panel != Some(p)).then_some(p);
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::AutoSetArea(part) => {
                self.auto_part = Some(part);
                self.tool = Tool::AutoArea;
            }
            Action::Fix(kind) => {
                self.fix_row = Some(kind);
                self.panel = Some(Panel::Needs);
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::ToggleSort => self.attention_sort = !self.attention_sort,
            Action::Page(page) => self.world_page = Some(page),
            Action::CycleOffer => {
                let i = TreatyKind::ALL.iter().position(|&k| k == self.offer);
                self.offer = TreatyKind::ALL[(i.unwrap_or(0) + 1) % TreatyKind::ALL.len()];
            }
            Action::CycleEnvoy
            | Action::SendEnvoy
            | Action::Declare(_)
            | Action::MakePeace(_)
            | Action::Terms(..)
            | Action::Answer(..)
            | Action::RingAnswer(_) => {}
            Action::ToggleCombatLog => self.combat_log_open = !self.combat_log_open,
            Action::WealthMeter => {
                self.panel = Some(Panel::Stock);
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::SelectCitizen(id) => self.selected = Some(id),
            Action::NextStamp => {
                self.stamp = (self.stamp + 1) % self.stamps.len().max(1);
                self.fill.restamp();
                self.stamp_tool();
            }
            Action::RotateStamp
                if matches!(self.tool, Tool::Build(Piece::Furniture(Furniture::Belt(_)))) =>
            {
                if let Tool::Build(Piece::Furniture(Furniture::Belt(d))) = self.tool {
                    self.tool = Tool::Build(Piece::Furniture(Furniture::Belt((d + 1) % 4)));
                }
            }
            Action::RotateStamp | Action::MirrorStamp => {
                if let Some(stamp) = self.stamps.get_mut(self.stamp) {
                    *stamp = if action == Action::RotateStamp {
                        stamp.rotated()
                    } else {
                        stamp.mirrored()
                    };
                }
                self.fill.restamp();
                self.stamp_tool();
            }
            Action::FillMore => self.fill.more(),
            Action::FillFewer => self.fill.fewer(),
            Action::FillMost => self.fill.most(),
            Action::FillCancel | Action::FillAccept => self.fill.clear(),
            Action::FixCancel | Action::FixAccept => self.fix = None,
            Action::PriorityDown => {
                self.priority = Priority::new(self.priority.level().saturating_sub(1));
            }
            Action::PriorityUp => self.priority = Priority::new(self.priority.level() + 1),
            Action::PriorityCycle => {
                self.priority = if self.priority == Priority::LOWEST {
                    Priority::HIGHEST
                } else {
                    Priority::new(self.priority.level() + 1)
                };
            }
            Action::CycleSelect => self.select = next_select(self.select),
            Action::ToggleBlueprint => self.blueprint = !self.blueprint,
            Action::WellUp => self.well_up = (self.well_up + 1) % (MAX_WELL + 1),
            Action::WellDown => self.well_down = (self.well_down + 1) % (MAX_WELL + 1),
            Action::ToggleBrush => {
                self.brush = !self.brush;
                self.drag_start = None;
                self.painted = None;
            }
            Action::Edit(field) => {
                self.editing = Some(field);
                self.typed.clear();
            }
            Action::PickBurrow(id) => self.burrow = Some(id),
            Action::Squad(squads::Edit::Pick(i)) => self.squad = Some(i),
            Action::Mission(pick) => self.mission.pick(pick),
            Action::PickPost(post) => self.post = Some(post),
            Action::PickCrime(id) => self.crime = Some(id),
            Action::ZoomIn => self.zoom_notches += 1.0,
            Action::ZoomOut => self.zoom_notches -= 1.0,
            Action::LevelUp | Action::LevelDown => {}
            Action::NextZoomStep => {
                self.feel.next_zoom_step();
                self.keep_feel();
            }
            Action::NextTrackpad => {
                self.feel.next_trackpad();
                self.keep_feel();
            }
            Action::TogglePause | Action::Speed(_) => {}
            Action::Pan(_)
            | Action::PanAlt(_)
            | Action::LevelKey(_)
            | Action::LevelKeyAlt(_)
            | Action::ZoomKeyIn
            | Action::ZoomKeyOut
            | Action::Undo
            | Action::SpawnCitizen => {}
            Action::KeysPage => {
                self.keys_page = !self.keys_page;
                self.rebinding = None;
            }
            Action::Rebind(i) => {
                self.rebinding = if self.rebinding == Some(i) {
                    None
                } else {
                    Some(i)
                };
            }
            Action::KeysReset => {
                self.binds = KEYS.to_vec();
                self.rebinding = None;
                self.keep_keys();
            }
            Action::KeysDfish => {
                keys::dfish(&mut self.binds);
                self.rebinding = None;
                self.keep_keys();
            }
            Action::ToggleLabor(_)
            | Action::ToggleDoctor
            | Action::WearRing
            | Action::WorkCell(..)
            | Action::NewBurrow
            | Action::Squad(_)
            | Action::Roles(_)
            | Action::Housing(_)
            | Action::Spells(_)
            | Action::ToggleAlert
            | Action::CycleAlertLevel
            | Action::ToggleAlertAuto
            | Action::PickShelter(_)
            | Action::RemoveBurrow(_)
            | Action::CycleBurrow(_)
            | Action::District(_)
            | Action::Appoint(..)
            | Action::Dismiss(_)
            | Action::Sentence(..)
            | Action::TradeLot(..)
            | Action::TradeClear
            | Action::TradeAccept
            | Action::RefuseDemand
            | Action::ToggleBans
            | Action::AutoLevel(..)
            | Action::AutoPreset(_)
            | Action::AutoClearArea(_)
            | Action::AutoAccept(_)
            | Action::AutoReject(_)
            | Action::AutoAcceptAll
            | Action::AutoUndo(_)
            | Action::CycleDifficulty
            | Action::TogglePauseThreats
            | Action::CycleHousing
            | Action::AssignRoom
            | Action::MoreOrders
            | Action::FewerOrders
            | Action::ToggleAllowed
            | Action::MoreKept
            | Action::FewerKept
            | Action::NextRecipe
            | Action::GiveRoom(..)
            | Action::History(_)
            | Action::OpenSubject(_)
            | Action::TakeBook(_)
            | Action::AlertPause(_)
            | Action::AlertShown(_)
            | Action::Link(_) => {}
            Action::Shop(at, edit) => {
                self.site_page = Some(hud::SitePage::Workshop(at));
                if edit == ShopEdit::ChooseWorkers {
                    self.choose_workers = !self.choose_workers;
                }
                if edit == ShopEdit::NextMedium {
                    self.write_medium = match self.write_medium {
                        sim::Medium::Scroll => sim::Medium::Codex,
                        sim::Medium::Codex => sim::Medium::Slab,
                        sim::Medium::Slab => sim::Medium::Scroll,
                    };
                }
            }
            Action::PickLink(at, link) => {
                self.site_page = Some(hud::SitePage::Workshop(at));
                self.linking = (self.linking != Some(link)).then_some(link);
            }
            Action::Lever(at, edit) => {
                self.site_page = Some(hud::SitePage::Lever(at));
                if edit == LeverEdit::Arm {
                    self.lever_link = !self.lever_link;
                }
            }
            Action::Piston(at, _) => self.site_page = Some(hud::SitePage::Piston(at)),
            Action::Gate(at) => self.site_page = Some(hud::SitePage::Gate(at)),
            Action::TrapReset(at) | Action::OpenCage(at, _) => {
                self.site_page = Some(hud::SitePage::Sink(at))
            }
            Action::Engine(at, _) => self.site_page = Some(hud::SitePage::Engine(at)),
            Action::Warehouse(zone, _) => self.site_page = Some(hud::SitePage::Warehouse(zone)),
            Action::OpenBook(id) => self.site_page = Some(hud::SitePage::Book(id)),
            Action::Back => {
                self.back();
            }
            Action::ToggleHelp => self.help = !self.help,
            Action::Toggle25d => self.deep = !self.deep,
            Action::CycleOverlay => self.overlay = self.overlay.next(),
            Action::Menu => self.menu = !self.menu,
            Action::CloseCard => self.selected = None,
            Action::MoreShops => self.more_shops = !self.more_shops,
            Action::ToggleDebug => self.debug = !self.debug,
            Action::Reclaim | Action::QuickSave | Action::QuickLoad | Action::ToTitle => {}
            Action::Goto(p) => {
                self.z = p.z;
                self.look_at = Some(p);
            }
        }
    }

    /// The order an action sends to the world, if it changes the world
    /// rather than the view.
    fn world_command(&self, action: Action, world: &World) -> Option<Command> {
        match action {
            Action::Reclaim => world.lost().then(reclaim),
            Action::Answer(party, accept) => Some(Command::AnswerPetition { party, accept }),
            Action::RingAnswer(give) => Some(Command::AnswerRingDemand { give }),
            Action::TakeBook(index) => Some(Command::TakeBook { index }),
            Action::Declare(faction) => Some(Command::DeclareHostile { faction }),
            Action::MakePeace(faction) => Some(Command::MakePeace { faction }),
            Action::Terms(faction, reply) => Some(Command::AnswerTerms { faction, reply }),
            Action::SendEnvoy => {
                let Some(hud::WorldPage::Town(town)) = self.world_page else {
                    return None;
                };
                let citizen = self.picked_envoy(world)?;
                world
                    .envoy_blocked(citizen, town)
                    .is_none()
                    .then_some(Command::SendEnvoy {
                        citizen,
                        town,
                        treaty: self.offer,
                    })
            }
            Action::ToggleLabor(labor) => {
                let citizen = self.selected?;
                let labors = world.citizens().get(citizen)?.labors.toggle(labor);
                Some(Command::SetLabors { citizen, labors })
            }
            Action::ToggleDoctor => {
                let citizen = self.selected?;
                let on = !world.citizens().get(citizen)?.doctor;
                Some(Command::SetDoctor { citizen, on })
            }
            Action::WearRing => {
                let citizen = self.selected?;
                if world.ring_grips(citizen) {
                    Some(Command::ForceOffRing { citizen })
                } else if world.the_one().wearer == Some(citizen) {
                    Some(Command::TakeOffRing { citizen })
                } else {
                    Some(Command::PutOnRing { citizen })
                }
            }
            Action::WorkCell(citizen, labor) => work_cell_command(world, citizen, labor),
            Action::Appoint(post, citizen) => Some(Command::Appoint { post, citizen }),
            Action::Dismiss(post) => Some(Command::Dismiss { post }),
            Action::Sentence(crime, verdict) => Some(Command::Sentence { crime, verdict }),
            Action::TradeLot(side, material, add) => Some(Command::TradeLot {
                side,
                material,
                add,
            }),
            Action::TradeClear => Some(Command::TradeClear),
            Action::TradeAccept => Some(Command::TradeAccept),
            Action::RefuseDemand => Some(Command::RefuseDemand),
            Action::ToggleBans => Some(Command::AllowBans {
                on: !world.allows_bans(),
            }),
            Action::AutoLevel(part, level) => Some(Command::SetAutoLevel { part, level }),
            Action::AutoPreset(preset) => Some(Command::SetAutoPreset { preset }),
            Action::AutoClearArea(part) => Some(Command::SetAutoArea { part, area: None }),
            Action::AutoAccept(id) => Some(Command::AcceptPending { id }),
            Action::AutoReject(id) => Some(Command::RejectPending { id }),
            Action::AutoAcceptAll => Some(Command::AcceptAllPending),
            Action::AutoUndo(id) => Some(Command::UndoAuto { id }),
            Action::CycleDifficulty => Some(Command::SetDifficulty {
                difficulty: world.difficulty().next(),
            }),
            Action::TogglePauseThreats => Some(Command::PauseThreats {
                on: !world.threats_paused(),
            }),
            Action::NewBurrow => Some(Command::AddBurrow),
            Action::Squad(edit) => squads::command(world, self.squad, self.burrow, edit),
            Action::Roles(edit) => roles::command(world, &self.roles, edit),
            Action::Housing(click) => homes::command(world, click),
            Action::Spells(click) => spells::command(click),
            Action::Mission(pick) => missions::command(world, &self.mission, pick),
            Action::ToggleAlert => alert_command(world, self.burrow),
            Action::CycleAlertLevel => Some(Command::SetAlertLevel {
                level: world.alert().level.next(),
            }),
            Action::ToggleAlertAuto => Some(Command::SetAlertAuto {
                on: !world.alert().auto,
            }),
            Action::PickShelter(shelter) => Some(Command::SetShelter {
                shelter: Some(shelter),
            }),
            Action::RemoveBurrow(burrow) => Some(Command::RemoveBurrow { burrow }),
            Action::CycleBurrow(citizen) => {
                let now = world.citizens().get(citizen)?.burrow;
                let ids: Vec<u32> = world.burrows().keys().copied().collect();
                let burrow = match now.and_then(|b| ids.iter().position(|&i| i == b)) {
                    None if now.is_none() => ids.first().copied(),
                    Some(at) => ids.get(at + 1).copied(),
                    None => ids.first().copied(),
                };
                Some(Command::AssignBurrow { citizen, burrow })
            }
            Action::District(edit) => district_command(world, edit),
            Action::CycleHousing => {
                let next = match housing_index(world.housing()) + 1 {
                    n if n < HOUSING.len() => n,
                    _ => 0,
                };
                Some(Command::SetHousing {
                    housing: housing(HOUSING[next].0),
                })
            }
            Action::AssignRoom => {
                let (zone, z) = world.zone_at(self.hover?)?;
                matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office).then_some(
                    Command::AssignBedroom {
                        zone,
                        citizen: self.selected,
                    },
                )
            }
            Action::Link(link) => {
                let Some(hud::SitePage::Workshop(at)) = self.site_page else {
                    return None;
                };
                link_command(world, at, self.hover?, link)
            }
            Action::MoreKept => shop_command(world, self.hover?, ShopEdit::MoreKept),
            Action::FewerKept => shop_command(world, self.hover?, ShopEdit::FewerKept),
            Action::NextRecipe => shop_command(world, self.hover?, ShopEdit::NextRecipe),
            Action::MoreOrders => shop_command(world, self.hover?, ShopEdit::MoreOrders),
            Action::FewerOrders => shop_command(world, self.hover?, ShopEdit::FewerOrders),
            Action::ToggleAllowed => {
                shop_command(world, self.hover?, ShopEdit::Allow(self.selected?))
            }
            Action::Shop(at, edit) => shop_command(world, at, edit),
            Action::Lever(lever, edit) => lever_command(world, lever, edit),
            Action::Piston(at, edit) => piston_command(world, at, edit),
            Action::Gate(at) => gate_command(world, at),
            Action::OpenCage(at, tame) => Some(Command::OpenCage { at, tame }),
            Action::TrapReset(at) => match world.mechanisms().get(&at) {
                Some(Mech::Trap(t)) => Some(Command::SetTrapReset {
                    at,
                    by_hand: !t.by_hand,
                }),
                _ => None,
            },
            Action::Engine(at, edit) => engine_command(world, at, edit),
            Action::Warehouse(zone, edit) => warehouse_command(world, zone, edit),
            Action::GiveRoom(zone, citizen) => world
                .zones()
                .get(zone)
                .is_some_and(|z| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office))
                .then_some(Command::AssignBedroom { zone, citizen }),
            _ => None,
        }
    }

    /// A left click on the map with the select tool and no citizen near:
    /// links a stockpile while linking, else opens the page of the
    /// workshop or bedroom clicked, or closes the page on bare ground.
    fn click_site(&mut self, world: &World) -> Option<Command> {
        let at = self.hover?;
        if self.lever_link {
            return self.click_lever_target(world, at);
        }
        if let Some(link) = self.linking {
            let Some(hud::SitePage::Workshop(shop)) = self.site_page else {
                self.linking = None;
                return None;
            };
            let command = link_command(world, shop, at, link);
            if command.is_some() {
                self.linking = None;
            }
            return command;
        }
        self.site_page = if let Some(bench) = world.workshop_at(at) {
            Some(hud::SitePage::Workshop(bench))
        } else if world
            .mechanisms()
            .get(&at)
            .is_some_and(|m| m.source().is_some())
        {
            Some(hud::SitePage::Lever(at))
        } else if matches!(
            world.mechanisms().get(&at),
            Some(Mech::Bridge(_) | Mech::Trap(_))
        ) {
            Some(hud::SitePage::Sink(at))
        } else if matches!(world.mechanisms().get(&at), Some(Mech::Piston(_))) {
            Some(hud::SitePage::Piston(at))
        } else if matches!(
            world.mechanisms().get(&at),
            Some(
                Mech::PlumbPipe
                    | Mech::Floodgate(_)
                    | Mech::Grate(_)
                    | Mech::Door(_)
                    | Mech::Hatch(_)
            )
        ) {
            Some(hud::SitePage::Gate(at))
        } else if world.engines().contains_key(&at) {
            Some(hud::SitePage::Engine(at))
        } else if world.power_info(at).is_some()
            || world.cistern_stored(at).is_some()
            || world.belt_info(at).is_some()
            || world.cart_info(at).is_some()
        {
            Some(hud::SitePage::Power(at))
        } else if let Some(book) = world
            .items_at(at)
            .iter()
            .find_map(|&id| world.items().get(id)?.book)
        {
            Some(hud::SitePage::Book(book))
        } else {
            world
                .zone_at(at)
                .filter(|(_, z)| {
                    matches!(
                        z.kind,
                        ZoneKind::Bedroom
                            | ZoneKind::Office
                            | ZoneKind::Library
                            | ZoneKind::Warehouse
                    )
                })
                .map(|(id, z)| match z.kind {
                    ZoneKind::Library => hud::SitePage::Library(id),
                    ZoneKind::Warehouse => hud::SitePage::Warehouse(id),
                    _ => hud::SitePage::Bedroom(id),
                })
        };
        None
    }

    /// Links the bridge, trap or piston clicked to the lever, plate or
    /// sensor on the page, or cuts the link if it is there. A sensor takes
    /// any other tile as the one it watches (clicked again, it stops
    /// watching). Linking stays armed until Esc.
    fn click_lever_target(&mut self, world: &World, at: Pos) -> Option<Command> {
        let Some(hud::SitePage::Lever(source)) = self.site_page else {
            self.lever_link = false;
            return None;
        };
        let mech = world.mechanisms().get(&source)?;
        let (_, links) = mech.source()?;
        match (world.mechanisms().get(&at), mech) {
            (Some(target), _) => target.source().is_none().then_some(Command::LinkSignal {
                source,
                target: at,
                on: !links.contains(&at),
            }),
            (None, Mech::Sensor(s)) => Some(Command::SetSensor {
                at: source,
                watch: (s.watch != Some(at)).then_some(at),
                level: s.level,
            }),
            _ => None,
        }
    }

    /// The link key over a workshop opens its page and arms linking.
    fn pick_workshop(&mut self, world: &World, link: Link) {
        if let Some(at) = self.hover.and_then(|at| world.workshop_at(at)) {
            self.site_page = Some(hud::SitePage::Workshop(at));
            self.linking = Some(link);
        }
    }

    /// Closes a page whose workshop or bedroom is gone.
    fn drop_stale_page(&mut self, world: &World) {
        let live = match self.site_page {
            Some(hud::SitePage::Workshop(at)) => world.workshops().contains_key(&at),
            Some(hud::SitePage::Lever(at)) => world
                .mechanisms()
                .get(&at)
                .is_some_and(|m| m.source().is_some()),
            Some(hud::SitePage::Sink(at)) => matches!(
                world.mechanisms().get(&at),
                Some(Mech::Bridge(_) | Mech::Trap(_))
            ),
            Some(hud::SitePage::Piston(at)) => {
                matches!(world.mechanisms().get(&at), Some(Mech::Piston(_)))
            }
            Some(hud::SitePage::Gate(at)) => matches!(
                world.mechanisms().get(&at),
                Some(
                    Mech::PlumbPipe
                        | Mech::Floodgate(_)
                        | Mech::Grate(_)
                        | Mech::Door(_)
                        | Mech::Hatch(_)
                )
            ),
            Some(hud::SitePage::Engine(at)) => world.engines().contains_key(&at),
            Some(hud::SitePage::Power(at)) => {
                world.power_info(at).is_some()
                    || world.cistern_stored(at).is_some()
                    || world.belt_info(at).is_some()
                    || world.cart_info(at).is_some()
            }
            Some(hud::SitePage::Warehouse(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| z.kind == ZoneKind::Warehouse),
            Some(hud::SitePage::Bedroom(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office)),
            Some(hud::SitePage::Library(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| z.kind == ZoneKind::Library),
            Some(hud::SitePage::Book(_)) | None => true,
        };
        if !live {
            self.site_page = None;
            self.linking = None;
            self.lever_link = false;
        }
    }

    /// Keeps the fill tool if it is the one in use, else the stamp tool.
    fn stamp_tool(&mut self) {
        if self.tool != Tool::FillArea {
            self.tool = Tool::Stamp;
        }
    }

    fn current_stamp(&self) -> Option<&Stamp> {
        self.stamps.get(self.stamp)
    }

    /// One placement of the current stamp per copy tiled across `area`.
    fn stamp_commands(&self, area: Area) -> Vec<Command> {
        let Some(stamp) = self.current_stamp() else {
            return Vec::new();
        };
        stamps::copies(stamp, area)
            .into_iter()
            .map(|at| Command::PlaceStamp {
                stamp: stamp.clone(),
                at,
                priority: self.priority,
                blueprint: self.blueprint,
            })
            .collect()
    }

    /// Captures `area` as a new current stamp and saves it to the player's
    /// stamp folder.
    fn capture(&mut self, world: &World, area: Area) {
        let name = stamps::fresh_name(&self.stamps);
        let Some(stamp) = world.capture(area, &name) else {
            self.status = Some("Nothing to capture: no digs, dug tiles or stockpiles".into());
            return;
        };
        let saved = stamps::user_dir().map(|dir| stamps::save(&dir, &stamp));
        self.status = Some(match saved {
            Some(Ok(path)) => format!("Captured {name}, saved to {}", path.display()),
            Some(Err(e)) => format!("Captured {name}, not saved: {e}"),
            None => format!("Captured {name}, not saved: no home folder"),
        });
        self.stamps.push(stamp);
        self.stamp = self.stamps.len() - 1;
        self.tool = Tool::Stamp;
    }

    /// Whether the toolbar shows a button for `action` now. Options show
    /// only while the current tool uses them.
    fn shown(&self, world: &World, action: Action) -> bool {
        let tool = self.tool;
        match action {
            Action::Pick(t) => {
                t.category().is_some_and(|c| self.category == Some(c))
                    && (self.more_shops || tool == t || !extra_shop(t))
            }
            Action::MoreShops => self.category == Some(Category::Build),
            Action::PriorityCycle => tool.uses_priority(),
            Action::CycleSelect => matches!(tool, Tool::Dig(_)),
            Action::ToggleBlueprint => matches!(tool, Tool::Dig(_) | Tool::Stamp | Tool::FillArea),
            Action::WellUp | Action::WellDown => tool == Tool::Build(Piece::Stair),
            Action::ToggleBrush => tool.paints(),
            Action::Undo => !self.undo.is_empty(),
            Action::RotateStamp => matches!(tool, Tool::Stamp | Tool::FillArea) || tool.is_belt(),
            Action::NextStamp | Action::MirrorStamp => matches!(tool, Tool::Stamp | Tool::FillArea),
            Action::FillMore
            | Action::FillFewer
            | Action::FillMost
            | Action::FillAccept
            | Action::FillCancel => tool == Tool::FillArea && self.fill.has_plan(),
            Action::FixAccept | Action::FixCancel => self.fix.is_some(),
            Action::CycleHousing => {
                matches!(tool, Tool::Zone(_)) || self.category == Some(Category::Zones)
            }
            Action::ToggleLabor(_) | Action::ToggleDoctor => self
                .selected
                .is_some_and(|id| world.citizens().contains(id)),
            Action::WearRing => self.selected.is_some_and(|id| {
                world.citizens().contains(id)
                    && (world.the_one().wearer == Some(id) || world.ring_free())
            }),
            _ => true,
        }
    }

    fn active(&self, action: Action) -> bool {
        match action {
            Action::Tool(Tool::Zone(_)) => matches!(self.tool, Tool::Zone(_)),
            Action::Tool(Tool::Build(_)) => matches!(self.tool, Tool::Build(_)),
            Action::Tool(tool) | Action::Pick(tool) => tool == self.tool,
            Action::Category(c) => self.category == Some(c),
            Action::Panel(p) => self.panel == Some(p),
            Action::ToggleSort => self.attention_sort,
            Action::Fix(_) | Action::FixAccept | Action::FixCancel => false,
            Action::SelectCitizen(id) => self.selected == Some(id),
            Action::PickBurrow(id) => self.burrow == Some(id),
            Action::Squad(squads::Edit::Pick(i)) => self.squad == Some(i),
            Action::Roles(roles::Edit::Pick(id)) => self.roles.role == Some(id),
            Action::Mission(pick) => self.mission.is_picked(pick),
            Action::PickPost(post) => self.post == Some(post),
            Action::PickCrime(id) => self.crime == Some(id),
            Action::ToggleBlueprint => self.blueprint,
            Action::ToggleBrush => self.brush,
            Action::Edit(field) => self.editing == Some(field),
            Action::History(legends::Act::Focus) => self.legends.typing(),
            Action::ToggleHelp => self.help,
            Action::Toggle25d => self.deep,
            Action::CycleOverlay => self.overlay != overlay::Overlay::Off,
            Action::Menu => self.menu,
            Action::MoreShops => self.more_shops,
            Action::ToggleDebug => self.debug,
            Action::Back
            | Action::Reclaim
            | Action::Goto(_)
            | Action::QuickSave
            | Action::QuickLoad
            | Action::TogglePause
            | Action::Speed(_)
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::LevelUp
            | Action::LevelDown
            | Action::Pan(_)
            | Action::PanAlt(_)
            | Action::LevelKey(_)
            | Action::LevelKeyAlt(_)
            | Action::ZoomKeyIn
            | Action::ZoomKeyOut
            | Action::SpawnCitizen
            | Action::Undo
            | Action::KeysPage
            | Action::Rebind(_)
            | Action::KeysReset
            | Action::KeysDfish
            | Action::NextZoomStep
            | Action::NextTrackpad
            | Action::CloseCard
            | Action::ToTitle => false,
            Action::PriorityDown
            | Action::PriorityUp
            | Action::PriorityCycle
            | Action::CycleSelect
            | Action::WellUp
            | Action::WellDown
            | Action::ToggleLabor(_)
            | Action::ToggleDoctor
            | Action::WearRing
            | Action::WorkCell(..)
            | Action::NewBurrow
            | Action::Squad(_)
            | Action::Roles(_)
            | Action::Housing(_)
            | Action::Spells(_)
            | Action::ToggleAlert
            | Action::CycleAlertLevel
            | Action::ToggleAlertAuto
            | Action::PickShelter(_)
            | Action::RemoveBurrow(_)
            | Action::CycleBurrow(_)
            | Action::District(_)
            | Action::Appoint(..)
            | Action::Dismiss(_)
            | Action::Sentence(..)
            | Action::TradeLot(..)
            | Action::TradeClear
            | Action::TradeAccept
            | Action::NextStamp
            | Action::RotateStamp
            | Action::MirrorStamp
            | Action::FillMore
            | Action::FillFewer
            | Action::FillMost
            | Action::FillAccept
            | Action::FillCancel
            | Action::CycleHousing
            | Action::AssignRoom
            | Action::MoreOrders
            | Action::FewerOrders
            | Action::ToggleAllowed
            | Action::MoreKept
            | Action::FewerKept
            | Action::NextRecipe
            | Action::Page(_)
            | Action::CycleOffer
            | Action::CycleEnvoy
            | Action::SendEnvoy
            | Action::Declare(_)
            | Action::MakePeace(_)
            | Action::Terms(..)
            | Action::Shop(..)
            | Action::GiveRoom(..)
            | Action::OpenBook(_)
            | Action::History(_)
            | Action::OpenSubject(_)
            | Action::TakeBook(_)
            | Action::ToggleCombatLog
            | Action::AlertPause(_)
            | Action::AlertShown(_)
            | Action::Answer(..)
            | Action::RingAnswer(_)
            | Action::WealthMeter
            | Action::Link(_) => false,
            Action::PickLink(_, link) => self.linking == Some(link),
            Action::Lever(_, edit) => edit == LeverEdit::Arm && self.lever_link,
            Action::Piston(..)
            | Action::Gate(_)
            | Action::TrapReset(_)
            | Action::OpenCage(..)
            | Action::Engine(..)
            | Action::Warehouse(..)
            | Action::RefuseDemand
            | Action::ToggleBans
            | Action::AutoLevel(..)
            | Action::AutoPreset(_)
            | Action::AutoSetArea(_)
            | Action::AutoClearArea(_)
            | Action::AutoAccept(_)
            | Action::AutoReject(_)
            | Action::AutoAcceptAll
            | Action::AutoUndo(_)
            | Action::CycleDifficulty
            | Action::TogglePauseThreats => false,
        }
    }
}

/// Wheel notches in one frame's scroll. A mouse wheel reports lines (one
/// per notch); a macOS trackpad reports pixels, many per frame.
fn scroll_notches(delta: f32, unit: MouseScrollUnit, pixels_per_notch: f32) -> f32 {
    let notches = match unit {
        MouseScrollUnit::Line => delta,
        MouseScrollUnit::Pixel => delta / pixels_per_notch,
    };
    notches.clamp(-MAX_NOTCHES_PER_FRAME, MAX_NOTCHES_PER_FRAME)
}

/// Notches of zoom the plus and minus keys ask for this frame. The pointer
/// is on the map, so these zoom toward it like the wheel; the buttons zoom
/// toward the middle because the pointer is on them.
fn zoom_key_notches(plus: bool, minus: bool) -> f32 {
    f32::from(u8::from(plus)) - f32::from(u8::from(minus))
}

/// Camera scale and position after zooming in by `notches` (out when
/// negative). `offset` is the pointer's distance from the screen centre in
/// pixels, y up; the world point under it stays under it.
fn zoom_step(scale: f32, centre: Vec2, offset: Vec2, notches: f32, step: f32) -> (f32, Vec2) {
    let new = (scale * step.powf(-notches)).clamp(MIN_ZOOM, MAX_ZOOM);
    (new, centre + offset * (scale - new))
}

/// Percent shown for a camera scale: 100% is one pixel per pixel.
fn zoom_percent(scale: f32) -> f32 {
    100.0 / scale
}

/// Tiles on the straight line from `a` to `b` on `b`'s level, both ends
/// included, so a fast brush stroke leaves no gaps.
fn line(a: Pos, b: Pos) -> Vec<Pos> {
    let steps = (b.x - a.x).abs().max((b.y - a.y).abs());
    (0..=steps)
        .map(|i| {
            let t = if steps == 0 {
                0.0
            } else {
                i as f32 / steps as f32
            };
            let lerp = |from: i32, to: i32| from + ((to - from) as f32 * t).round() as i32;
            Pos::new(lerp(a.x, b.x), lerp(a.y, b.y), b.z)
        })
        .collect()
}

/// A typed level, clamped onto the map.
fn parse_level(typed: &str, levels: i32) -> Option<i32> {
    typed
        .trim()
        .parse::<i32>()
        .ok()
        .map(|z| z.clamp(0, levels - 1))
}

/// A typed zoom percent as a camera scale, clamped to the zoom limits.
fn parse_zoom(typed: &str) -> Option<f32> {
    let pct = typed.trim().trim_end_matches('%').parse::<f32>().ok()?;
    (pct > 0.0).then(|| (100.0 / pct).clamp(MIN_ZOOM, MAX_ZOOM))
}

/// One image per chunk column, so a change redraws and uploads only the
/// chunks it touches.
#[derive(Resource)]
struct MapArt {
    art: Box<dyn render::Art>,
    /// Indexed by `cy * chunks_wide + cx`.
    chunks: Vec<Handle<Image>>,
    chunks_wide: i32,
    cache: render::LevelCache,
    /// Era, then map, orders, goods, reach, rooms, trees and farms versions,
    /// and level last checked.
    drawn: Option<([u64; 10], i32, bool)>,
}

/// Sprite images for creatures, made once at start.
#[derive(Resource)]
struct Looks {
    citizens: HashMap<CitizenLook, Handle<Image>>,
    /// Raiders wear mail, one look per folk and sex.
    raiders: HashMap<CitizenLook, Handle<Image>>,
    /// Indexed by species, then tame.
    animals: Vec<[Handle<Image>; 2]>,
}

impl Looks {
    fn animal(&self, species: Species, tame: bool) -> Handle<Image> {
        let i = Species::EVERY
            .iter()
            .position(|&s| s == species)
            .unwrap_or(0);
        self.animals[i][usize::from(tame)].clone()
    }
}

fn raider_look(folk: sim::Folk, sex: sim::Sex) -> CitizenLook {
    CitizenLook {
        folk,
        ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Mail)
    }
}

fn citizen_look(world: &World, id: CitizenId, citizen: &sim::Citizen) -> CitizenLook {
    let person = citizen.person.map(|id| world.people().get(id));
    let sex = person.map_or(sim::Sex::Male, |p| p.sex);
    let folk = person.map_or(sim::Folk::Men, |p| p.folk);
    let outfit = Outfit::CIVILIAN
        [citizen.person.unwrap_or(citizen.arrived) as usize % Outfit::CIVILIAN.len()];
    CitizenLook {
        folk,
        ..CitizenLook::colony(world.stage_of(id), sex, outfit)
    }
}

fn export_citizen_sprites(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height, rgba) = render::citizen_sheet(&render::Baked::new());
    let sheet = Image::new(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    );
    sheet.try_into_dynamic()?.save(path)?;
    Ok(())
}

fn sprite_image(images: &mut Assets<Image>, side: usize, rgba: Vec<u8>) -> Handle<Image> {
    let side = side as u32;
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// Giants are drawn larger by their size.
fn animal_scale(species: Species) -> f32 {
    species
        .giant()
        .map_or(1.0, |g| 1.0 + 0.15 * f32::from(g.size - 1))
}

fn creature(image: Handle<Image>, scale: f32) -> Sprite {
    Sprite {
        image,
        custom_size: Some(Vec2::splat(TILE as f32 * scale)),
        ..default()
    }
}

#[derive(Component)]
struct MainCamera;
#[derive(Component)]
struct CitizenSprite(CitizenId);
#[derive(Component)]
struct AnimalSprite(AnimalId);
#[derive(Component)]
struct RaiderSprite(sim::RaiderId);
#[derive(Component)]
struct MonsterSprite(u32);
#[derive(Component)]
struct HoverMarker;
#[derive(Component)]
struct DragMarker;
#[derive(Component)]
struct SelectMarker;
/// One cell of the stamp preview. Spawned as needed and reused.
#[derive(Component)]
struct StampGhost;
#[derive(Component)]
struct Hud;
/// The big date at the top left.
#[derive(Component)]
struct DateLabel;
#[derive(Component)]
struct HelpPanel;

/// The help overlay's text, rewritten from the live keys when it opens.
#[derive(Component)]
struct HelpText;
#[derive(Component)]
struct LossPanel;
#[derive(Component)]
struct AlertList;
/// The text of the box about the pointer and the selected citizen.
#[derive(Component)]
struct Info;
/// The open citizen list or stock panel.
#[derive(Component)]
struct SidePanel;
/// The scrolling list inside the side panel; its rows are rebuilt here.
#[derive(Component)]
struct SideList;
/// The actions of a row's buttons, so a row with none showing hides.
#[derive(Component)]
struct ButtonRow(Vec<Action>);

/// The menu under the Menu button.
#[derive(Component)]
struct MenuPanel;

/// The citizen card.
#[derive(Component)]
struct CardPanel;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardPart {
    Name,
    Who,
    State,
    Injuries,
    Kin,
    Bonds,
    Mood,
    Thoughts,
    Ring,
    Curse,
    Faith,
    Show,
    Bedroom,
    Skills,
    Fame,
    Nature,
    Debug,
}

#[derive(Component)]
struct CardText(CardPart);

/// The filled part of a need's bar on the card.
#[derive(Component)]
struct CardBar(Need);

/// The word beside a need's bar, such as "Hungry".
#[derive(Component)]
struct CardWord(Need);

/// The box of words that follows the pointer, and its text.
#[derive(Component)]
struct HoverBox;

#[derive(Component)]
struct HoverText;
#[derive(Component)]
struct UiButton(Action);
#[derive(Component)]
struct ButtonLabel(Action);

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args
        .next()
        .is_some_and(|arg| arg == "--export-citizen-sprites")
    {
        let Some(path) = args.next() else {
            eprintln!("Usage: ring-legends --export-citizen-sprites <output.png>");
            std::process::exit(2);
        };
        if let Err(error) = export_citizen_sprites(std::path::Path::new(&path)) {
            eprintln!("Could not export citizen sprites: {error}");
            std::process::exit(1);
        }
        return;
    }
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Ring Legends".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb_u8(10, 10, 14)))
        .init_state::<Screen>()
        .add_plugins((
            title::plugin,
            arena::plugin,
            newworld::plugin,
            watch::plugin,
            site::plugin,
            founding::plugin,
            legends::plugin,
            scroll::plugin,
        ))
        .add_systems(OnEnter(Screen::Playing), setup)
        .add_systems(OnExit(Screen::Playing), leave_play)
        .add_systems(
            Update,
            (
                ui_buttons.after(scroll::ScrollSet),
                text_entry,
                keyboard,
                camera_controls,
                pointer,
                step_sim,
                draw_map,
                sync_citizens,
                sync_animals,
                (sync_raiders, sync_monsters),
                (markers, power_overlay, draw_overlay),
                refresh_fill,
                stamp_ghosts,
                hud,
                toolbar,
                keep_burrow,
                open_trade,
                (history_scroll, refresh_needs),
                side_panel,
                (
                    help_panel,
                    loss_panel,
                    alert_list,
                    citizen_card,
                    hover_box,
                    menu_panel,
                ),
            )
                .chain()
                .run_if(in_state(Screen::Playing)),
        )
        .run();
}

#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Screen {
    #[default]
    Title,
    NewWorld,
    /// The history of a new world running, watched.
    Watch,
    Site,
    Founding,
    Playing,
    /// A saved world's history, read from the title screen.
    Legends,
}

type Drawn = Or<(With<Sprite>, With<Node>, With<Camera>)>;

/// Clears everything play drew, including sprites and panels spawned
/// after setup, so the next colony starts from an empty scene.
fn leave_play(mut commands: Commands, drawn: Query<Entity, (Drawn, Without<ChildOf>)>) {
    for entity in &drawn {
        commands.entity(entity).despawn();
    }
}

/// A colony on the flat test map.
#[cfg(test)]
fn new_sim(seed: u64, chunks: i32) -> Sim {
    use sim::Rng;
    let mut rng = Rng::new(seed);
    let map = Map::layered(chunks, chunks, DEPTH, SURFACE, &mut rng);
    let (sx, sy, _) = map.size();
    // Trees draw from their own stream, so the map stays the same.
    let mut trees = Rng::new(seed ^ 0x94d0_49bb_1331_11eb);
    let trees = (0..sy)
        .flat_map(|y| (0..sx).map(move |x| Pos::new(x, y, SURFACE)))
        .filter(|_| trees.chance(START_TREES))
        .collect();
    // Animals draw from their own stream too.
    let mut herd = Rng::new(seed ^ 0xd6e8_feb8_6659_fd93);
    let count = START_ANIMALS * (chunks * chunks) as usize / 16;
    let animals = Species::ALL
        .into_iter()
        .cycle()
        .take(count)
        .map(|species| {
            let at = Pos::new(herd.range_i32(0, sx), herd.range_i32(0, sy), SURFACE);
            (at, species)
        })
        .collect();
    let people = sim::Register::lineage(seed, 6);
    let plan = founding::Plan::standard(&people, seed);
    let ground = sim::Ground {
        map,
        start: Pos::new(sx / 2, sy / 2, SURFACE),
        trees,
        plants: Vec::new(),
        animals,
        magma: Vec::new(),
    };
    found(ground, people, &plan)
}

/// A colony on the ground of a world map site.
fn site_sim(atlas: &sim::Atlas, (x, y): (u32, u32), chunks: i32, plan: &founding::Plan) -> Sim {
    let ground = atlas.ground(x, y, chunks, DEPTH);
    let start = ground.start;
    let mut sim = found(ground, atlas.people.clone(), plan);
    let mut map = sim::WorldMap::new(atlas, (x, y));
    map.welcome(plan.founders.iter().map(|&p| atlas.people.get(p).home));
    sim.world.set_world_map(map);
    sim.world.lay_ruined_library(start);
    sim
}

/// The embark: the founders in a row at the start, supplies below them,
/// tame animals above.
fn found(ground: sim::Ground, people: sim::Register, plan: &founding::Plan) -> Sim {
    use founding::Supply;
    let sim::Ground {
        map,
        start,
        trees,
        plants,
        animals,
        magma,
    } = ground;
    let spot = |x: i32, y: i32| map.top(x, y).unwrap_or(Pos::new(x, y, start.z));
    let row = |n: usize, i: usize, dy: i32| spot(start.x - n as i32 / 2 + i as i32, start.y + dy);
    let n = plan.founders.len();
    let mut goods = Vec::new();
    let mut items = Vec::new();
    let mut tame = Vec::new();
    for (supply, amount) in plan.supplies().filter(|&(_, n)| n > 0) {
        match supply {
            Supply::Goods(m) => goods.push((m, amount)),
            Supply::Item(kind) => items.extend((0..amount).map(|_| kind)),
            Supply::Tame(species) => tame.extend((0..amount).map(|_| species)),
        }
    }
    // Two piles a row, as the embark always laid food and drink, then seed.
    let goods: Vec<(Pos, sim::MaterialId, u16)> = goods
        .into_iter()
        .enumerate()
        .map(|(i, (m, amount))| {
            let dx = if i % 2 == 0 { -1 } else { 1 };
            (spot(start.x + dx, start.y + 2 + i as i32 / 2), m, amount)
        })
        .collect();
    let item_row = 2 + goods.len().div_ceil(2) as i32;
    let founders: Vec<Pos> = (0..n).map(|i| row(n, i, 0)).collect();
    let tame: Vec<(Pos, Species)> = (tame.iter().enumerate())
        .map(|(i, &species)| (row(tame.len(), i, -2), species))
        .collect();
    let items: Vec<(Pos, sim::ItemKind)> = (items.iter().enumerate())
        .map(|(i, &kind)| (row(items.len(), i, item_row), kind))
        .collect();
    let mut world = World::new(map);
    world.set_people(people);
    world.set_difficulty(plan.difficulty);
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
    for (at, &person) in founders.into_iter().zip(&plan.founders) {
        world.submit(Command::SpawnPerson { at, person });
    }
    for (at, species) in tame {
        world.submit(Command::SpawnTame { at, species });
    }
    for (at, kind) in items {
        world.submit(Command::AddItem {
            at,
            kind,
            material: material::METAL,
        });
    }
    for (at, material, amount) in goods {
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    }
    world.apply_pending();
    Sim::running(world)
}

/// The ground level most columns have.
fn surface(map: &Map) -> i32 {
    let (sx, sy, sz) = map.size();
    let mut count = vec![0; sz as usize];
    for y in 0..sy {
        for x in 0..sx {
            if let Some(p) = map.top(x, y) {
                count[p.z as usize] += 1;
            }
        }
    }
    (0..sz)
        .max_by_key(|&z| (count[z as usize], -z))
        .unwrap_or(SURFACE)
}

impl Sim {
    fn running(world: World) -> Sim {
        Sim {
            surface: surface(world.map()),
            world,
            paused: false,
            speed: 0,
            accumulator: 0.0,
            deaths: 0,
            watch: alerts::Watch::default(),
            era: 0,
            dir: None,
            colony: String::new(),
        }
    }

    /// Changes the alert settings and keeps them in the world's folder.
    fn change_alert_settings(&mut self, change: impl FnOnce(&mut alerts::Settings)) {
        change(self.watch.settings_mut());
        if let Some(dir) = &self.dir {
            // A failed write only loses the choice on the next start.
            let _ = self.watch.settings().save(dir);
        }
    }

    fn in_dir(mut self, dir: std::path::PathBuf, colony: &str) -> Sim {
        self.watch = alerts::Watch::with_settings(alerts::Settings::load(&dir));
        Sim {
            dir: Some(dir),
            colony: colony.to_owned(),
            ..self
        }
    }

    fn autosave(&self) -> Result<(), String> {
        let dir = self.dir.as_ref().ok_or("no folder to save into")?;
        saves::write(dir, &saves::named(&self.colony, saves::AUTO), &self.world)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn save(&self, dir: &std::path::Path, name: &str) -> String {
        match saves::write(dir, name, &self.world) {
            Ok(path) => format!("Saved to {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
        }
    }

    /// Replaces the running colony with a saved one. On failure the
    /// running colony carries on untouched.
    fn load(&mut self, dir: &std::path::Path, name: &str, view: &mut View) -> String {
        match saves::read(dir, name) {
            Ok(world) => {
                self.surface = surface(world.map());
                self.world = world;
                self.accumulator = 0.0;
                self.deaths = 0;
                self.watch = alerts::Watch::with_settings(self.watch.settings().clone());
                self.era += 1;
                view.selected = None;
                view.drag_start = None;
                view.site_page = None;
                view.linking = None;
                view.lever_link = false;
                view.z = view.z.clamp(0, self.world.map().size().2 - 1);
                format!("Loaded the {name} save at tick {}", self.world.tick())
            }
            Err(e) => format!("Could not load: {e}"),
        }
    }
}

/// A group the size of the embark, carrying the embark's supplies.
fn reclaim() -> Command {
    Command::SendSettlers {
        count: START_CITIZENS as u16,
        provisions: vec![
            (material::FOOD, START_SUPPLIES),
            (material::DRINK, START_SUPPLIES),
            (material::SUNROOT_SEED, START_SEEDS),
            (material::DIMCAP_SEED, START_SEEDS),
        ],
    }
}

/// Pause and the three speeds, in the top bar.
const CLOCK_BUTTONS: [(Action, &str); 4] = [
    (Action::TogglePause, "Pause (Space)"),
    (Action::Speed(0), "1"),
    (Action::Speed(1), "2"),
    (Action::Speed(2), "3"),
];

/// Level with down and up, zoom with out and in, and Menu, at the right of the top bar.
const FIELD_BUTTONS: [(Action, &str); 8] = [
    (Action::LevelDown, "z - 1"),
    (Action::Edit(Field::Level), ""),
    (Action::LevelUp, "z + 1"),
    (Action::ZoomOut, "-"),
    (Action::Edit(Field::Zoom), ""),
    (Action::ZoomIn, "+"),
    (Action::Toggle25d, ""),
    (Action::Menu, "Menu"),
];

/// Select and the tool categories, at the left of the bottom bar.
fn tool_buttons() -> Vec<(Action, &'static str)> {
    let mut bar = vec![(Action::Tool(Tool::Select), "Select")];
    bar.extend(
        CATEGORIES
            .iter()
            .map(|&(c, label, _)| (Action::Category(c), label)),
    );
    bar.push((Action::CycleOverlay, ""));
    bar
}

/// The panels, at the right of the bottom bar.
fn panel_buttons() -> Vec<(Action, &'static str)> {
    vec![
        (Action::Panel(Panel::Citizens), "Citizens"),
        (Action::Panel(Panel::Stock), "Stock"),
        (Action::Panel(Panel::World), "World"),
        (Action::Panel(Panel::Work), "Work"),
        (Action::Panel(Panel::Burrows), "Burrows"),
        (Action::Panel(Panel::Squads), "Squads"),
        (Action::Panel(Panel::Roles), "Roles"),
        (Action::Panel(Panel::Missions), "Missions"),
        (Action::Panel(Panel::Posts), "Posts"),
        (Action::Panel(Panel::Justice), "Justice"),
        (Action::Panel(Panel::Trade), "Trade"),
        (Action::Panel(Panel::History), "History"),
        (Action::Panel(Panel::News), "News"),
        (Action::Panel(Panel::Needs), "Needs"),
        (Action::Panel(Panel::Housing), "Housing"),
        (Action::Panel(Panel::Spells), "Spells"),
    ]
}

/// The buttons of the bottom bar, in order.
#[cfg(test)]
fn bar_buttons() -> Vec<(Action, &'static str)> {
    let mut bar = tool_buttons();
    bar.extend(panel_buttons());
    bar
}

/// What the Menu button opens.
fn menu_buttons() -> Vec<(Action, &'static str)> {
    vec![
        (Action::QuickSave, "Save (F5)"),
        (Action::QuickLoad, "Load (F9)"),
        (Action::Panel(Panel::Settings), "Settings (F11)"),
        (Action::Panel(Panel::Storyteller), "Storyteller"),
        (Action::Panel(Panel::AutoFort), "Auto fort (')"),
        (Action::ToggleHelp, "Help (F1)"),
        (Action::ToggleDebug, ""),
        (Action::ToTitle, "Title screen"),
    ]
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, sim: Res<Sim>) {
    let (sx, sy, _) = sim.world.map().size();
    commands.spawn((Camera2d, MainCamera));

    let size = sim.world.map().size();
    let art: Box<dyn render::Art> = Box::new(render::Baked::new());
    let side = (CHUNK * art.px()) as u32;
    let mut chunks = Vec::new();
    for cy in 0..sy / CHUNK {
        for cx in 0..sx / CHUNK {
            let mut image = Image::new_fill(
                Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::nearest();
            let image = images.add(image);
            let (x, y) = render::chunk_center(size, cx, cy);
            commands.spawn((
                Sprite {
                    image: image.clone(),
                    custom_size: Some(Vec2::splat((CHUNK * TILE) as f32)),
                    ..default()
                },
                Transform::from_xyz(x, y, 0.0),
            ));
            chunks.push(image);
        }
    }
    let mut tint = Image::new_fill(
        Extent3d {
            width: sx as u32,
            height: sy as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    tint.sampler = ImageSampler::nearest();
    let tint = images.add(tint);
    commands.spawn((
        Sprite {
            image: tint.clone(),
            custom_size: Some(Vec2::new((sx * TILE) as f32, (sy * TILE) as f32)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.5),
        Visibility::Hidden,
        OverlaySprite,
    ));
    commands.insert_resource(OverlayArt { tint, drawn: None });
    let citizens = CitizenLook::colony_variants()
        .map(|look| {
            (
                look,
                sprite_image(&mut images, art.sprite_px(), art.citizen(look)),
            )
        })
        .collect();
    let raiders = sim::Folk::ALL
        .into_iter()
        .flat_map(|folk| {
            CitizenLook::SEXES
                .into_iter()
                .map(move |sex| raider_look(folk, sex))
        })
        .map(|look| {
            (
                look,
                sprite_image(&mut images, art.sprite_px(), art.citizen(look)),
            )
        })
        .collect();
    let animals = Species::EVERY
        .iter()
        .map(|&s| {
            [false, true]
                .map(|tame| sprite_image(&mut images, art.sprite_px(), art.animal(s, tame)))
        })
        .collect();
    commands.insert_resource(Looks {
        citizens,
        raiders,
        animals,
    });
    commands.insert_resource(MapArt {
        art,
        chunks,
        chunks_wide: sx / CHUNK,
        cache: render::LevelCache::default(),
        drawn: None,
    });
    let start = sim
        .world
        .citizens()
        .iter()
        .next()
        .map(|(_, c)| c.pos)
        .unwrap_or(Pos::new(sx / 2, sy / 2, sim.surface));
    commands.insert_resource(View {
        help: false,
        look_at: Some(start),
        z: start.z,
        tool: Tool::Select,
        hover: None,
        drag_start: None,
        well_up: 0,
        well_down: 0,
        selected: None,
        pointer_on_ui: false,
        priority: Priority::DEFAULT,
        select: Select::All,
        blueprint: false,
        brush: false,
        painted: None,
        burrow: None,
        auto_part: None,
        squad: None,
        roles: roles::State::default(),
        mission: missions::Draft::default(),
        post: None,
        crime: None,
        editing: None,
        typed: String::new(),
        keys_taken: false,
        zoom: 1.0,
        zoom_request: None,
        zoom_notches: 0.0,
        feel: feel::user_dir()
            .map(|d| feel::Feel::load(&d))
            .unwrap_or_default(),
        binds: feel::user_dir().map_or_else(|| KEYS.to_vec(), |d| keys::load(&d)),
        rebinding: None,
        keys_page: false,
        feel_dir: feel::user_dir(),
        stamps: {
            let mut library = stamps::starter();
            if let Some(dir) = stamps::user_dir() {
                library.extend(stamps::load_dir(&dir));
            }
            library
        },
        stamp: 0,
        fill: stamps::Fill::default(),
        fix: None,
        fix_row: None,
        status: None,
        undo: undo::Undo::default(),
        site_page: None,
        linking: None,
        write_medium: sim::Medium::Scroll,
        choose_workers: false,
        lever_link: false,
        category: None,
        menu: false,
        more_shops: false,
        debug: false,
        deep: false,
        overlay: overlay::Overlay::Off,
        panel: None,
        legends: legends::State::default(),
        needs: None,
        attention_sort: false,
        world_page: None,
        offer: TreatyKind::Trade,
        envoy: None,
        combat_log_open: false,
    });

    let t = TILE as f32;
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 1.0, 1.0, 0.18), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 5.0),
        Visibility::Hidden,
        HoverMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 0.85, 0.3, 0.25), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 6.0),
        Visibility::Hidden,
        DragMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(1.0, 1.0, 1.0), Vec2::splat(t * 0.85)),
        Transform::from_xyz(0.0, 0.0, 9.0),
        Visibility::Hidden,
        SelectMarker,
    ));

    let clock = button_row(
        &mut commands,
        &Node {
            column_gap: Val::Px(4.0),
            ..default()
        },
        &CLOCK_BUTTONS,
    );
    let fields = button_row(
        &mut commands,
        &Node {
            column_gap: Val::Px(6.0),
            ..default()
        },
        &FIELD_BUTTONS,
    );
    let meter = button_row(
        &mut commands,
        &Node {
            margin: UiRect::right(Val::Px(12.0)),
            ..default()
        },
        &[(Action::WealthMeter, "")],
    );
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|bar| {
            bar.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.9, 0.55)),
                Node {
                    margin: UiRect::right(Val::Px(18.0)),
                    ..default()
                },
                DateLabel,
            ));
            bar.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextLayout::no_wrap(),
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Hud,
            ));
        })
        .add_child(meter)
        .add_child(clock)
        .add_child(fields);

    spawn_panels(&mut commands);

    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(BELOW_TOP),
            right: Val::Px(10.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: Val::Px(4.0),
            ..default()
        },
        AlertList,
    ));

    let loss = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(30.0),
                left: Val::Percent(30.0),
                right: Val::Percent(30.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(18.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.10, 0.03, 0.03, 0.94)),
            GlobalZIndex(11),
            Visibility::Hidden,
            LossPanel,
        ))
        .with_child((
            Text::new(
                "The colony has fallen\n\nNo one is left alive. What was built and stored is still here.",
            ),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextLayout::justify(Justify::Center),
        ))
        .id();
    let row = button_row(
        &mut commands,
        &Node::default(),
        &[(Action::Reclaim, "Send settlers to reclaim it")],
    );
    commands.entity(loss).add_child(row);

    spawn_dock(&mut commands);
    spawn_menu(&mut commands);
    spawn_card(&mut commands);
    spawn_hover_box(&mut commands);
}

const AMBER: Color = Color::srgb(1.0, 0.75, 0.35);

/// A small heading in the trays and the citizen card.
fn heading(text: &str) -> impl Bundle {
    (
        Text::new(text.to_uppercase()),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(AMBER),
        TextLayout::no_wrap(),
    )
}

/// The bottom of the window: one bar of tool categories and panels, the
/// tool tray of the open category above it, and the status box above that.
fn spawn_dock(commands: &mut Commands) {
    let dock = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(0.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            flex_direction: FlexDirection::ColumnReverse,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .id();

    let tools = button_row(
        commands,
        &Node {
            column_gap: Val::Px(6.0),
            ..default()
        },
        &tool_buttons(),
    );
    let panels = button_row(
        commands,
        &Node {
            column_gap: Val::Px(6.0),
            ..default()
        },
        &panel_buttons(),
    );
    let bar = commands
        .spawn((
            Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .add_child(tools)
        .add_child(panels)
        .id();
    commands.entity(dock).add_child(bar);

    let tray = spawn_tray(commands);
    commands.entity(dock).add_child(tray);

    let info = commands
        .spawn((
            Node {
                align_self: AlignSelf::FlexStart,
                margin: UiRect::left(Val::Px(8.0)),
                max_width: Val::Px(560.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_child((
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            Info,
        ))
        .id();
    commands.entity(dock).add_child(info);
}

/// Every category's tools under their headings, then the one thin line
/// of options. Each group shows only while its category is open.
fn spawn_tray(commands: &mut Commands) -> Entity {
    let groups = commands
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(18.0),
            row_gap: Val::Px(8.0),
            align_items: AlignItems::FlexStart,
            ..default()
        })
        .id();
    let mut every: Vec<Action> = Vec::new();
    for (_, _, tools) in &CATEGORIES {
        let sets = tool_groups(tools);
        let lone = sets.len() == 1;
        for (name, list) in sets {
            let mut buttons: Vec<(Action, &str)> =
                list.iter().map(|&(t, l)| (Action::Pick(t), l)).collect();
            if name == "Workshops" {
                buttons.push((Action::MoreShops, ""));
            }
            every.extend(buttons.iter().map(|b| b.0));
            let row = button_row(commands, &wrapping_row(), &buttons);
            let group = commands
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        ..default()
                    },
                    ButtonRow(buttons.iter().map(|b| b.0).collect()),
                ))
                .id();
            if !lone {
                commands.entity(group).with_child(heading(name));
            }
            commands.entity(group).add_child(row);
            commands.entity(groups).add_child(group);
        }
    }
    let options = [
        (Action::Undo, ""),
        (Action::PriorityCycle, ""),
        (Action::CycleSelect, ""),
        (Action::ToggleBlueprint, ""),
        (Action::WellUp, ""),
        (Action::WellDown, ""),
        (Action::ToggleBrush, ""),
        (Action::NextStamp, ""),
        (Action::RotateStamp, "Rotate (R)"),
        (Action::MirrorStamp, "Mirror (F)"),
        (Action::FillMore, ""),
        (Action::FillFewer, "Fewer"),
        (Action::FillMost, "Max"),
        (Action::FillAccept, "Accept"),
        (Action::FillCancel, "Cancel"),
        (Action::FixAccept, "Accept"),
        (Action::FixCancel, "Cancel"),
        (Action::CycleHousing, ""),
    ];
    every.extend(options.iter().map(|o| o.0));
    let line = button_row(commands, &wrapping_row(), &options);
    commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_self: AlignSelf::FlexStart,
                margin: UiRect::left(Val::Px(8.0)),
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(6.0),
                max_width: Val::Percent(98.0),
                ..default()
            },
            BackgroundColor(PANEL),
            ButtonRow(every),
        ))
        .add_child(groups)
        .add_child(line)
        .id()
}

/// Save, Load, Settings and Help, under the Menu button.
fn spawn_menu(commands: &mut Commands) {
    let rows = button_row(
        commands,
        &Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        },
        &menu_buttons(),
    );
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(BELOW_TOP),
                right: Val::Px(8.0),
                padding: UiRect::all(Val::Px(8.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(5),
            MenuPanel,
        ))
        .add_child(rows);
}

/// Width of the citizen card, and of the alerts' shift to its left.
const CARD_WIDTH: f32 = 380.0;

fn card_text(part: CardPart, size: f32) -> impl Bundle {
    (
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextLayout::no_wrap(),
        CardText(part),
    )
}

/// The citizen card: name, state, family, needs, bedroom, skills and labors.
fn spawn_card(commands: &mut Commands) {
    let close = button_row(commands, &Node::default(), &[(Action::CloseCard, "x")]);
    let top = commands
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child((
            card_text(CardPart::Name, 20.0),
            TextColor(Color::srgb(1.0, 0.9, 0.55)),
        ))
        .add_child(close)
        .id();
    let card = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(BELOW_TOP + 8.0),
                right: Val::Px(8.0),
                width: Val::Px(CARD_WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(12.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            CardPanel,
        ))
        .add_child(top)
        .with_child(card_text(CardPart::Who, 15.0))
        .with_child(card_text(CardPart::State, 14.0))
        .with_child((
            card_text(CardPart::Injuries, 14.0),
            TextColor(Color::srgb(0.95, 0.55, 0.5)),
        ))
        .with_child(card_text(CardPart::Kin, 14.0))
        .with_child(card_text(CardPart::Bonds, 14.0))
        .with_child(card_text(CardPart::Mood, 14.0))
        .with_child(card_text(CardPart::Thoughts, 14.0))
        .with_child(card_text(CardPart::Ring, 14.0))
        .with_child(card_text(CardPart::Curse, 14.0))
        .with_child(card_text(CardPart::Faith, 14.0))
        .with_child(card_text(CardPart::Show, 14.0))
        .with_child(heading("Needs"))
        .id();
    for need in Need::ALL {
        let bar = commands
            .spawn((
                Node {
                    width: Val::Px(150.0),
                    height: Val::Px(12.0),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(50, 50, 62)),
            ))
            .with_child((
                Node {
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::WHITE),
                CardBar(need),
            ))
            .id();
        let row = commands
            .spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_child((
                Node {
                    width: Val::Px(60.0),
                    ..default()
                },
                Text::new(hud::need_title(need)),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .add_child(bar)
            .with_child((
                Node {
                    width: Val::Px(130.0),
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextLayout::no_wrap(),
                CardWord(need),
            ))
            .id();
        commands.entity(card).add_child(row);
    }
    let labors = LABORS.map(|(labor, _)| (Action::ToggleLabor(labor), ""));
    let labor_rows = button_row(commands, &wrapping_row(), &labors);
    let doctor_row = button_row(commands, &wrapping_row(), &[(Action::ToggleDoctor, "")]);
    let ring_row = button_row(commands, &wrapping_row(), &[(Action::WearRing, "")]);
    commands
        .entity(card)
        .with_child((
            card_text(CardPart::Bedroom, 14.0),
            TextColor(AMBER),
            Node {
                margin: UiRect::top(Val::Px(6.0)),
                ..default()
            },
        ))
        .with_child(heading("Skills"))
        .with_child(card_text(CardPart::Skills, 14.0))
        .with_child(card_text(CardPart::Fame, 14.0))
        .with_child(heading("Nature"))
        .with_child(card_text(CardPart::Nature, 14.0))
        .with_child(heading("Labors"))
        .add_child(labor_rows)
        .add_child(doctor_row)
        .add_child(ring_row)
        .with_child(card_text(CardPart::Debug, 12.0));
}

/// The words about the tile under the pointer, which follows it.
fn spawn_hover_box(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                max_width: Val::Px(460.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.05, 0.07, 0.95)),
            GlobalZIndex(6),
            HoverBox,
        ))
        .with_child((
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            HoverText,
        ));
}

/// The banner of an urgent alert: bright red with a pale edge, so it
/// stands out from the dark red and amber of ordinary ones.
const LOUD_ALERT: Color = Color::srgb(0.8, 0.08, 0.08);
const LOUD_EDGE: Color = Color::srgb(1.0, 0.85, 0.8);

/// Rebuilds the alert stack when what it says changes. An alert with a
/// place is a button that looks there.
fn alert_list(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut shown: Local<(Option<Entity>, Vec<alerts::Alert>, Vec<String>)>,
    list: Query<Entity, With<AlertList>>,
) {
    let Ok(list) = list.single() else {
        return;
    };
    let now = sim.watch.alerts(&sim.world);
    let asking: Vec<(sim::PartyId, String)> = sim
        .world
        .petitions()
        .iter()
        .map(|p| (p.party.id, hud::petition_text(&sim.world, p)))
        .collect();
    let mut asked: Vec<String> = asking.iter().map(|(_, t)| t.clone()).collect();
    let ring_ask = hud::ring_demand_text(&sim.world);
    asked.extend(ring_ask.clone());
    let guests = hud::stay_text(&sim.world);
    asked.extend(guests.clone());
    asked.extend(hud::offer_labels(&sim.world));
    let fights = hud::combat_log_lines(&sim.world, view.combat_log_open);
    asked.extend(fights.clone());
    // A new game brings a new, empty list, which needs filling.
    if shown.0 == Some(list) && shown.1 == now && shown.2 == asked {
        return;
    }
    commands.entity(list).despawn_related::<Children>();
    for (petition, (id, text)) in sim.world.petitions().iter().zip(&asking) {
        let card = petition_card(&mut commands, &sim.world, petition, *id, text);
        commands.entity(list).add_child(card);
    }
    if let Some(text) = ring_ask {
        let card = ring_card(&mut commands, &sim.world, &text);
        commands.entity(list).add_child(card);
    }
    if let Some(text) = guests {
        let mut card = commands.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ));
        if let Some(at) = sim.world.stay_spot() {
            card.insert((Hovered::default(), UiButton(Action::Goto(at))));
        }
        let card = card
            .with_child((
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        for (i, label) in hud::offer_labels(&sim.world).into_iter().enumerate() {
            let button = commands
                .spawn((
                    Hovered::default(),
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(Action::TakeBook(i as u8)),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                ))
                .id();
            commands.entity(card).add_child(button);
        }
        commands.entity(list).add_child(card);
    }
    for alert in &now {
        let color = if alert.auto {
            Color::srgb_u8(60, 60, 64)
        } else if alert.loud() {
            LOUD_ALERT
        } else if alert.urgent {
            Color::srgb_u8(120, 30, 30)
        } else {
            Color::srgb_u8(110, 80, 20)
        };
        let border = if alert.loud() { 3.0 } else { 0.0 };
        let mut entry = commands.spawn((
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(border)),
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(color),
            BorderColor::from(LOUD_EDGE),
        ));
        if let Some(at) = alert.at {
            entry.insert((Hovered::default(), UiButton(Action::Goto(at))));
        }
        let entry = entry
            .with_child((
                Text::new(alert.text.clone()),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        if let Some(fix) = alert.fix {
            let button = commands
                .spawn((
                    Hovered::default(),
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(Action::Fix(fix)),
                ))
                .with_child((
                    Text::new("Fix"),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                ))
                .id();
            commands.entity(entry).add_child(button);
        }
        commands.entity(list).add_child(entry);
    }
    if !fights.is_empty() {
        let card = combat_log_card(&mut commands, &view, fights);
        commands.entity(list).add_child(card);
    }
    *shown = (Some(list), now, asked);
}

/// The combat log: a button that opens it, and the latest blows below.
fn combat_log_card(commands: &mut Commands, view: &View, lines: Vec<String>) -> Entity {
    let text = |label: String| {
        (
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
        )
    };
    let card = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .id();
    let verb = if view.combat_log_open { "Hide" } else { "Show" };
    let button = commands
        .spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            UiButton(Action::ToggleCombatLog),
        ))
        .with_child(text(format!("{verb} combat log")))
        .id();
    commands.entity(card).add_child(button);
    if view.combat_log_open {
        for line in lines {
            let row = commands.spawn(text(line)).id();
            commands.entity(card).add_child(row);
        }
    }
    card
}

/// A petition: who waits, why, and Accept and Turn away with what each
/// costs.
fn petition_card(
    commands: &mut Commands,
    world: &World,
    petition: &sim::Petition,
    id: sim::PartyId,
    text: &str,
) -> Entity {
    let buttons = [
        (Action::Answer(id, true), "Accept".to_string()),
        (
            Action::Answer(id, false),
            hud::turn_away_label(world, petition),
        ),
    ];
    answer_card(commands, text, buttons)
}

/// The envoy asking for The One: give it, or refuse and bear the cost.
fn ring_card(commands: &mut Commands, world: &World, text: &str) -> Entity {
    let buttons = [
        (Action::RingAnswer(true), hud::ring_give_label()),
        (Action::RingAnswer(false), hud::ring_refuse_label(world)),
    ];
    answer_card(commands, text, buttons)
}

fn answer_card(commands: &mut Commands, text: &str, buttons: [(Action, String); 2]) -> Entity {
    let card = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_child((
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
        ))
        .id();
    let row = commands
        .spawn(Node {
            column_gap: Val::Px(6.0),
            ..default()
        })
        .id();
    for (action, label) in buttons {
        let button = commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                UiButton(action),
            ))
            .with_child((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        commands.entity(row).add_child(button);
    }
    commands.entity(card).add_child(row);
    card
}

fn loss_panel(sim: Res<Sim>, mut panel: Query<&mut Visibility, With<LossPanel>>) {
    let shown = if sim.world.lost() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut panel {
        if *v != shown {
            *v = shown;
        }
    }
}

fn help_panel(
    view: Res<View>,
    mut panel: Query<&mut Visibility, With<HelpPanel>>,
    mut text: Query<&mut Text, With<HelpText>>,
) {
    if !view.is_changed() {
        return;
    }
    if view.help {
        let now = help_text(&view.binds);
        for mut t in &mut text {
            if t.0 != now {
                t.0 = now.clone();
            }
        }
    }
    for mut v in &mut panel {
        *v = if view.help {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn wrapping_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(6.0),
        row_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A row of buttons laid out by `node`.
fn button_row(commands: &mut Commands, node: &Node, buttons: &[(Action, &str)]) -> Entity {
    commands
        .spawn((
            node.clone(),
            ButtonRow(buttons.iter().map(|&(a, _)| a).collect()),
        ))
        .with_children(|row| {
            for &(action, label) in buttons {
                row.spawn((
                    Hovered::default(),
                    Node {
                        width: Val::Px(button_width(action, label)),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(action),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextLayout::no_wrap(),
                        ButtonLabel(action),
                    ));
                });
            }
        })
        .id()
}

/// Buttons keep one width, so a changing label never moves its
/// neighbours or wraps. Labels set later are given room by action.
fn button_width(action: Action, label: &str) -> f32 {
    match action {
        Action::PriorityCycle | Action::ToggleBlueprint | Action::ToggleBrush => 170.0,
        Action::CycleSelect => 130.0,
        Action::Undo => 150.0,
        Action::WellUp | Action::WellDown => 140.0,
        Action::NextStamp => 220.0,
        Action::FillMore => 150.0,
        Action::FillFewer | Action::FillMost => 90.0,
        Action::FillAccept | Action::FillCancel | Action::FixCancel => 100.0,
        Action::FixAccept => 360.0,
        Action::CycleHousing => 200.0,
        Action::Edit(Field::Level) => 130.0,
        Action::Edit(Field::Zoom) => 150.0,
        Action::Toggle25d => 170.0,
        Action::CycleOverlay => 190.0,
        Action::TogglePause => 140.0,
        Action::WealthMeter => 330.0,
        Action::MoreShops => 90.0,
        Action::ToggleLabor(_) | Action::ToggleDoctor | Action::WearRing => 176.0,
        Action::QuickSave
        | Action::QuickLoad
        | Action::Panel(Panel::Settings)
        | Action::Panel(Panel::Storyteller)
        | Action::Panel(Panel::AutoFort)
        | Action::ToggleHelp
        | Action::ToggleDebug
        | Action::ToTitle => 200.0,
        _ => label.len() as f32 * 8.5 + 20.0,
    }
}

/// Backing of the top bar, the info box and the side panels.
const PANEL: Color = Color::srgba(0.05, 0.05, 0.07, 0.88);
/// Width of the side panels, so they never resize with their lines.
const PANEL_WIDTH: f32 = 520.0;
/// Top edge of things that sit under the top bar.
const BELOW_TOP: f32 = 44.0;

fn button_color(active: bool, hovered: bool) -> Color {
    match (active, hovered) {
        (true, _) => Color::srgb_u8(150, 110, 40),
        (false, true) => Color::srgb_u8(70, 70, 82),
        (false, false) => Color::srgb_u8(40, 40, 50),
    }
}

/// Carries out an action from a key or a button. Saving and loading touch
/// the disk, so they are handled here rather than in the view.
fn dispatch(view: &mut View, sim: &mut Sim, action: Action) {
    if action == Action::Back {
        if !view.back() {
            view.menu = true;
        }
        return;
    }
    if action != Action::Menu {
        view.menu = false;
    }
    if let Action::LevelUp | Action::LevelDown = action {
        let step = if action == Action::LevelUp { 1 } else { -1 };
        view.step_level(step, sim.world.map().size().2);
        return;
    }
    if let Action::OpenSubject(who) = action {
        view.site_page = None;
        view.world_page = None;
        view.panel = Some(Panel::History);
        let go = legends::Act::Go(legends::Page::Of(who));
        view.legends
            .apply(go, &legends::names_of_world(&sim.world), true);
        return;
    }
    if let Action::History(act) = action {
        match act {
            legends::Act::Close => {
                view.legends.clear_search();
                view.panel = None;
            }
            _ => view
                .legends
                .apply(act, &legends::names_of_world(&sim.world), true),
        }
        return;
    }
    if let Action::AlertPause(kind) | Action::AlertShown(kind) = action {
        sim.change_alert_settings(|s| match action {
            Action::AlertPause(_) => s.toggle_pause(kind),
            _ => s.toggle_shown(kind),
        });
        return;
    }
    if let Action::Roles(edit) = action
        && edit.is_view()
    {
        view.roles.apply(&sim.world, edit);
        return;
    }
    if action == Action::CycleEnvoy {
        let adults = View::adults(&sim.world);
        let at = view
            .picked_envoy(&sim.world)
            .and_then(|c| adults.iter().position(|&a| a == c));
        view.envoy = at.and_then(|i| adults.get((i + 1) % adults.len()).copied());
        return;
    }
    match action {
        Action::TogglePause => {
            sim.paused = !sim.paused;
            return;
        }
        Action::FillAccept => {
            for command in view.fill.commands(view.priority, view.blueprint) {
                sim.world.submit(command);
            }
            view.fill.clear();
            return;
        }
        Action::FixAccept => {
            if let Some(fix) = view.fix.take() {
                for command in fix.commands {
                    sim.world.submit(command);
                }
            }
            return;
        }
        Action::Fix(kind) => {
            view.act(action);
            planner::start_fix(&sim.world, view, kind);
            return;
        }
        Action::Speed(i) => {
            sim.speed = i.min(SPEEDS.len() - 1);
            sim.paused = false;
            return;
        }
        Action::Undo => {
            view.status = view.undo.undo(&mut sim.world, sim.era);
            return;
        }
        _ => {}
    }
    if let Action::SelectCitizen(id) = action
        && let Some(c) = sim.world.citizens().get(id)
    {
        view.act(Action::Goto(c.pos));
    }
    if !matches!(action, Action::QuickSave | Action::QuickLoad) {
        match view.world_command(action, &sim.world) {
            Some(command) => sim.world.submit(command),
            None => {
                view.act(action);
                if let Action::Link(link) = action {
                    view.pick_workshop(&sim.world, link);
                }
            }
        }
        return;
    }
    let Some(dir) = sim.dir.clone() else {
        view.status = Some("No folder to keep saves in".into());
        return;
    };
    let quick = saves::named(&sim.colony, saves::QUICK);
    view.status = Some(if action == Action::QuickSave {
        sim.save(&dir, &quick)
    } else {
        sim.load(&dir, &quick, view)
    });
}

/// The side panel and the help, both scrolling lists.
fn spawn_panels(commands: &mut Commands) {
    let side = scroll::spawn(
        commands,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(BELOW_TOP),
            left: Val::Px(8.0),
            max_width: Val::Percent(60.0),
            padding: UiRect::all(Val::Px(10.0)),
            display: Display::None,
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        },
        Val::Vh(70.0),
        SideList,
    );
    commands
        .entity(side.wrapper)
        .insert((BackgroundColor(PANEL), SidePanel));

    let help = scroll::spawn(
        commands,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(40.0),
            left: Val::Px(40.0),
            padding: UiRect::all(Val::Px(14.0)),
            ..default()
        },
        Node::default(),
        Val::Vh(85.0),
        (),
    );
    commands.entity(help.wrapper).insert((
        BackgroundColor(Color::srgba(0.04, 0.04, 0.06, 0.94)),
        GlobalZIndex(10),
        Visibility::Hidden,
        HelpPanel,
    ));
    commands.entity(help.viewport).with_child((
        Text::new(help_text(&KEYS)),
        HelpText,
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
    ));
}

fn ui_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    mut next: ResMut<NextState<Screen>>,
    mut buttons: Query<(&Hovered, &UiButton, &mut BackgroundColor)>,
    on_scroll: Res<scroll::OnScroll>,
) {
    view.pointer_on_ui = on_scroll.0;
    let mut clicked = None;
    for (hovered, button, _) in &buttons {
        if hovered.get() {
            view.pointer_on_ui = true;
            if mouse.just_pressed(MouseButton::Left) {
                clicked = Some(button.0);
            }
        }
    }
    if mouse.just_pressed(MouseButton::Left) || mouse.just_pressed(MouseButton::Right) {
        view.editing = None;
        view.legends.blur();
    }
    match clicked {
        Some(Action::ToTitle) => match sim.autosave() {
            Ok(_) => next.set(Screen::Title),
            Err(e) => view.status = Some(format!("Could not save, so staying: {e}")),
        },
        Some(action) => dispatch(&mut view, &mut sim, action),
        None => {}
    }
    // Alerts keep their own warning colours.
    for (hovered, button, mut color) in &mut buttons {
        if matches!(button.0, Action::Goto(_)) {
            continue;
        }
        let active = match button.0 {
            Action::TogglePause => sim.paused,
            Action::Speed(i) => sim.speed == i,
            action => view.active(action),
        };
        *color = BackgroundColor(button_color(active, hovered.get()));
    }
}

/// Typing into a focused HUD field. Enter applies, Escape cancels.
fn text_entry(
    mut input: MessageReader<KeyboardInput>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
) {
    view.keys_taken = false;
    if let Some(row) = view.rebinding {
        view.keys_taken = true;
        for key in input.read() {
            if key.state == ButtonState::Pressed && keys::rebind(&mut view.binds, row, key.key_code)
            {
                view.rebinding = None;
                view.keep_keys();
            }
        }
        return;
    }
    if view.panel == Some(Panel::History) && view.site_page.is_none() && view.legends.typing() {
        view.keys_taken = true;
        for key in input.read() {
            view.legends.type_key(key);
        }
        return;
    }
    let Some(field) = view.editing else {
        input.clear();
        return;
    };
    view.keys_taken = true;
    for key in input.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match &key.logical_key {
            Key::Enter => {
                let typed = std::mem::take(&mut view.typed);
                view.editing = None;
                match field {
                    Field::Level => {
                        if let Some(z) = parse_level(&typed, sim.world.map().size().2) {
                            view.z = z;
                        }
                    }
                    Field::Zoom => view.zoom_request = parse_zoom(&typed).or(view.zoom_request),
                    Field::RoleName => {
                        if let Some(role) = roles::current(&sim.world, view.roles.role)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameRole {
                                role,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                    Field::BurrowName => {
                        if let Some(burrow) = current_burrow(&sim.world, view.burrow)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameBurrow {
                                burrow,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                    Field::SquadName => {
                        if let Some(squad) = squads::current(&sim.world, view.squad)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameSquad {
                                squad: squad as u32,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                }
                return;
            }
            Key::Escape => {
                view.editing = None;
                view.typed.clear();
                return;
            }
            Key::Backspace => {
                view.typed.pop();
            }
            _ => {
                if let Some(text) = &key.text {
                    for c in text.chars() {
                        let name = matches!(
                            field,
                            Field::SquadName | Field::RoleName | Field::BurrowName
                        );
                        let fits = if name {
                            (c.is_ascii_alphanumeric() || c == ' ') && view.typed.len() < 20
                        } else {
                            (c.is_ascii_digit() || c == '.' || c == '-') && view.typed.len() < 6
                        };
                        if fits {
                            view.typed.push(c);
                        }
                    }
                }
            }
        }
    }
}

fn keyboard(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<View>, mut sim: ResMut<Sim>) {
    if view.keys_taken {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let ctrl = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let action = view
        .binds
        .iter()
        .filter(|&&(when, ..)| match when {
            When::Stamping => {
                matches!(view.tool, Tool::Stamp | Tool::FillArea) || view.tool.is_belt()
            }
            When::Shift => shift,
            When::Ctrl => ctrl,
            When::Always => true,
        })
        .find(|&&(_, key, ..)| keys.just_pressed(key))
        .map(|&(_, _, action, _)| action);
    let levels = sim.world.map().size().2;
    match action {
        Some(Action::LevelKey(way) | Action::LevelKeyAlt(way)) => {
            view.step_level(if way == Way::Up { 1 } else { -1 }, levels);
        }
        Some(Action::SpawnCitizen) => {
            if let Some(at) = view.hover {
                sim.world.submit(Command::SpawnCitizen { at });
            }
        }
        Some(action) => dispatch(&mut view, &mut sim, action),
        None => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn camera_controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window>,
    sim: Res<Sim>,
    mut view: ResMut<View>,
    mut camera: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };
    if let Some(scale) = view.zoom_request.take() {
        ortho.scale = scale;
    }
    if let Some(p) = view.look_at.take() {
        let (x, y) = render::tile_center(sim.world.map().size(), p.x, p.y);
        transform.translation.x = x;
        transform.translation.y = y;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if scroll.delta.y != 0.0 && !view.pointer_on_ui {
        if shift {
            let levels = sim.world.map().size().2;
            let step = scroll.delta.y.signum() as i32;
            view.step_level(step, levels);
        } else {
            let offset = windows
                .single()
                .ok()
                .and_then(|w| Some(pointer_offset(w.cursor_position()?, w.size())))
                .unwrap_or(Vec2::ZERO);
            let notches = scroll_notches(
                scroll.delta.y,
                scroll.unit,
                view.feel.trackpad_pixels as f32,
            );
            let (scale, centre) = zoom_step(
                ortho.scale,
                transform.translation.truncate(),
                offset,
                notches,
                view.feel.step_factor(),
            );
            ortho.scale = scale;
            transform.translation.x = centre.x;
            transform.translation.y = centre.y;
        }
    }
    let key_notches = zoom_key_notches(
        keys.just_pressed(keys::key_of(&view.binds, Action::ZoomKeyIn)),
        keys.just_pressed(keys::key_of(&view.binds, Action::ZoomKeyOut)),
    );
    if key_notches != 0.0 && !view.keys_taken {
        let offset = windows
            .single()
            .ok()
            .and_then(|w| Some(pointer_offset(w.cursor_position()?, w.size())))
            .unwrap_or(Vec2::ZERO);
        let (scale, centre) = zoom_step(
            ortho.scale,
            transform.translation.truncate(),
            offset,
            key_notches,
            view.feel.step_factor(),
        );
        ortho.scale = scale;
        transform.translation.x = centre.x;
        transform.translation.y = centre.y;
    }
    if view.zoom_notches != 0.0 {
        let notches = std::mem::take(&mut view.zoom_notches);
        let (scale, centre) = zoom_step(
            ortho.scale,
            transform.translation.truncate(),
            Vec2::ZERO,
            notches,
            view.feel.step_factor(),
        );
        ortho.scale = scale;
        transform.translation.x = centre.x;
        transform.translation.y = centre.y;
    }

    view.zoom = ortho.scale;

    let mut pan = Vec2::ZERO;
    for (way, dir) in [
        (Way::Up, Vec2::Y),
        (Way::Down, -Vec2::Y),
        (Way::Left, -Vec2::X),
        (Way::Right, Vec2::X),
    ] {
        let held = [Action::Pan(way), Action::PanAlt(way)]
            .into_iter()
            .any(|a| keys.pressed(keys::key_of(&view.binds, a)));
        if !view.keys_taken && held {
            pan += dir;
        }
    }
    let scale = ortho.scale;
    transform.translation += (pan * PAN_SPEED * scale * time.delta_secs()).extend(0.0);
    if mouse.pressed(MouseButton::Middle) {
        transform.translation.x -= motion.delta.x * scale;
        transform.translation.y += motion.delta.y * scale;
    }
}

/// Pointer distance from the screen centre in pixels, y up.
fn pointer_offset(cursor: Vec2, window: Vec2) -> Vec2 {
    let from_centre = cursor - window / 2.0;
    Vec2::new(from_centre.x, -from_centre.y)
}

fn pointer(
    windows: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    citizens: Query<(&CitizenSprite, &Transform, &Visibility)>,
) {
    let size = sim.world.map().size();
    let cursor = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (camera, transform) = camera.single().ok()?;
        camera.viewport_to_world_2d(transform, cursor).ok()
    })();
    view.hover = cursor.and_then(|at| {
        let (x, y) = render::tile_at(size, at.x, at.y)?;
        Some(Pos::new(x, y, view.z))
    });

    view.drop_stale_page(&sim.world);
    if !mouse.pressed(MouseButton::Left) {
        view.painted = None;
    }
    if mouse.just_pressed(MouseButton::Right) {
        view.act(Action::Back);
    }
    if view.pointer_on_ui {
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        match view.tool {
            Tool::Select if view.linking.is_some() || view.lever_link => {
                if let Some(command) = view.click_site(&sim.world) {
                    sim.world.submit(command);
                }
            }
            Tool::Select => {
                view.roles.box_start = None;
                let drawn = citizens
                    .iter()
                    .filter(|(.., v)| **v != Visibility::Hidden)
                    .map(|(id, t, _)| (id.0, t.translation.truncate()));
                view.selected = cursor.and_then(|at| nearest(at, drawn));
                if view.selected.is_none() {
                    view.click_site(&sim.world);
                    view.roles.box_start = view.hover;
                }
            }
            tool if tool.paints() && view.brush => {
                if let Some(at) = view.hover {
                    paint(&mut view, &mut sim, at, at, false);
                    view.painted = Some(at);
                }
            }
            tool if tool.drags() => view.drag_start = view.hover,
            _ => {}
        }
    }
    if let (Some(last), Some(at)) = (view.painted, view.hover)
        && last != at
    {
        paint(&mut view, &mut sim, last, at, true);
        view.painted = Some(at);
    }
    if mouse.just_released(MouseButton::Left)
        && let Some(start) = view.roles.box_start.take()
        && let Some(end) = view.hover
        && start != end
    {
        view.roles.select_box(&sim.world, Area::new(start, end));
        view.panel = Some(Panel::Roles);
    }
    if mouse.just_released(MouseButton::Left)
        && let (Some(start), Some(end)) = (view.drag_start.take(), view.hover)
    {
        let area = Area::new(start, end);
        match view.tool {
            Tool::Capture => view.capture(&sim.world, area),
            Tool::FillArea => view.fill.pick(area),
            Tool::Stamp => {
                for command in view.stamp_commands(area) {
                    sim.world.submit(command);
                }
            }
            _ => {
                if let Some(command) = view.command_in(Some(&sim.world), area) {
                    let era = sim.era;
                    view.undo.submit(&mut sim.world, era, command, false);
                }
            }
        }
    }
}

/// Applies the current tool to each tile on the brush stroke from `from`
/// to `to`.
/// The creature drawn nearest `at`, if one is within reach of a click.
fn nearest<I: Copy>(at: Vec2, drawn: impl Iterator<Item = (I, Vec2)>) -> Option<I> {
    let reach = TILE as f32 * 0.75;
    drawn
        .map(|(id, p)| (id, p.distance(at)))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

fn paint(view: &mut View, sim: &mut Sim, from: Pos, to: Pos, more: bool) {
    for p in line(from, to) {
        if let Some(command) = view.command_in(Some(&sim.world), Area::single(p)) {
            view.undo.submit(&mut sim.world, sim.era, command, more);
        }
    }
}

/// A labor toggle on the citizen card: "[x] Mining", "[ ] Mining", or
/// "Mining (too young)".
fn labor_label(world: &World, id: CitizenId, labor: Labors) -> Option<String> {
    let c = world.citizens().get(id)?;
    let name = LABORS.iter().find(|(l, _)| *l == labor).map_or("", |l| l.1);
    Some(if !world.allowed_labors(id).contains(labor) {
        format!("{name} (young)")
    } else if c.labors.contains(labor) {
        format!("[x] {name}")
    } else {
        format!("[ ] {name}")
    })
}

/// The status line for a death, a loss, a birth or a new couple.
fn life_news(world: &World, e: &Event) -> Option<String> {
    let name = |id| {
        world
            .citizens()
            .get(id)
            .map_or("A citizen".to_owned(), |c| hud::citizen_name(world, c))
    };
    let place = |at: Pos| format!("at ({}, {}, {})", at.x, at.y, at.z);
    Some(match *e {
        Event::CitizenDied { at, cause, .. } => {
            format!("A citizen died of {} {}", alerts::died_of(cause), place(at))
        }
        Event::CitizenSpiritedAway { at, .. } => {
            format!(
                "A child was {} {}",
                alerts::SPIRITED.to_lowercase(),
                place(at)
            )
        }
        Event::CitizenBorn {
            citizen,
            mother,
            at,
        } => format!(
            "{} was born to {} {}",
            name(citizen),
            name(mother),
            place(at)
        ),
        Event::Paired { a, b } => format!("{} and {} are now partners", name(a), name(b)),
        Event::MigrantsArrived { from, at, count } => format!(
            "{count} migrant{} from {} arrived {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::PetitionRaised { from, count, .. } => format!(
            "{count} migrant{} from {} wait at the edge for an answer",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::MigrantsTurnedAway { from, count, .. } => format!(
            "{count} migrant{} from {} were turned away",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::PetitionLapsed { from, count, .. } => format!(
            "{count} migrant{} from {} gave up waiting and went home",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::MigrantsPassedBy {
            from, to, count, ..
        } => format!(
            "{count} migrant{} from {} passed the colony by for {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            world.world_map().settlements[usize::from(to)].name
        ),
        Event::DefectorsArrived { from, at, count } => format!(
            "{count} independent settler{} from {} arrived {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::DefectorsSettled { from, town, count } => format!(
            "{count} independent settler{} from {} joined {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::VisitStarted { from, kind, count } => {
            let town = &world.world_map().settlements[usize::from(from)].name;
            let tale = if kind == sim::VisitorKind::Scholar {
                format!(", who tell of {town}")
            } else {
                String::new()
            };
            format!(
                "{count} {} from {town} came to stay at the tavern{tale}",
                if count == 1 {
                    kind.name()
                } else {
                    kind.plural()
                }
            )
        }
        Event::ArtifactArrived { at, how, .. } => {
            let how = match how {
                sim::Arrival::Gift => "was given to the colony",
                sim::Arrival::Trade => "was bought for the colony",
                sim::Arrival::Loot => "was taken from a fallen raider",
                sim::Arrival::Ruin => "was found in a ruin",
            };
            format!("An unidentified artifact {how} {}", place(at))
        }
        Event::InspirationStruck { material, .. } => format!(
            "A craftsman is struck by inspiration and asks for {}",
            render::material_name(material)
        ),
        Event::InspirationPassed { artifact, .. } => match artifact {
            Some(a) => format!(
                "A strange mood ended in a masterwork, {}",
                world.people().lore.artifacts[usize::from(a)].name
            ),
            None => "A strange mood passed with no masterwork made".to_string(),
        },
        Event::VisitTurnedAway { from, kind, count } => format!(
            "{count} {} from {} went home without a stay",
            if count == 1 {
                kind.name()
            } else {
                kind.plural()
            },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::VisitEnded { from, kind, count } => format!(
            "The {} from {} ({count}) leave the tavern",
            kind.plural(),
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::PartySetOut {
            party,
            purpose,
            from,
            count,
        } => {
            let town = &world.world_map().settlements[usize::from(from)].name;
            match purpose {
                sim::Purpose::Migrants => format!(
                    "{count} migrant{} set out from {town} for the colony",
                    if count == 1 { "" } else { "s" },
                ),
                sim::Purpose::Defectors(_) => format!(
                    "{count} {} left {town} to seek a new home",
                    if count == 1 { "person" } else { "people" }
                ),
                sim::Purpose::Envoy => {
                    let who = world
                        .parties()
                        .iter()
                        .find(|p| p.id == party)
                        .map_or("An envoy".to_owned(), |p| {
                            world.people().get(p.members[0]).name()
                        });
                    format!("{who} set out for {town} as envoy")
                }
                sim::Purpose::Mission(kind) => {
                    format!("{count} set out for {town}: {}", kind.name().to_lowercase())
                }
                sim::Purpose::Caravan => format!("A caravan set out from {town} for the colony"),
                sim::Purpose::Noble => format!("A noble set out from {town} for the colony"),
                sim::Purpose::Visitor(kind) => format!(
                    "{count} {} set out from {town} for the colony",
                    if count == 1 {
                        kind.name()
                    } else {
                        kind.plural()
                    }
                ),
                // The colony learns of a raid only when it is seen (RaidSeen).
                sim::Purpose::Raid | sim::Purpose::Sneak(_) => return None,
            }
        }
        Event::EnvoyReturned {
            from, kind, agreed, ..
        } => {
            let map = world.world_map();
            let town = &map.settlements[usize::from(from)];
            format!(
                "The envoy is back from {}: {} {} a {} treaty",
                town.name,
                map.factions[usize::from(town.faction)].name,
                if agreed { "agreed to" } else { "refused" },
                kind.name().to_lowercase()
            )
        }
        Event::MissionFought {
            town,
            kind,
            won,
            fallen,
            ..
        } => format!(
            "The squad {} at {} and {}, {fallen} lost",
            kind.name().to_lowercase(),
            world.world_map().settlements[usize::from(town)].name,
            if won { "won" } else { "was beaten" }
        ),
        Event::MissionReturned { town, kind, .. } => format!(
            "The squad is back from {}: {}",
            world.world_map().settlements[usize::from(town)].name,
            kind.name().to_lowercase()
        ),
        Event::EnvoyStopped { citizen, town } => format!(
            "{} gave up the way to {}",
            name(citizen),
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::CaravanTurnedAway { from, at } => format!(
            "A caravan from {} found no broker and left {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::CaravanAtDepot { from, .. } => format!(
            "A caravan from {} waits at the depot",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::CaravanLeft { from } => format!(
            "The caravan from {} left the depot",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::Traded { from } => format!(
            "Traded with the caravan from {}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::CaravanArrived { from, at } => format!(
            "A caravan from {} left goods {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::WarBegun { faction } => format!(
            "The {} went to war with the colony",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::TermsOffered { faction, tribute } => format!(
            "The {} offers tribute worth {tribute} to end the war",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::WarEnded { faction } => format!(
            "The war with the {} is over",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::ReliefCame { faction } => format!(
            "The army of the {} came to our aid",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::ExportAsked { town } => format!(
            "{} asks the colony for goods",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::ExportMet { town } => format!(
            "{} has the goods it asked for",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::ExportMissed { town } => format!(
            "{} did not get the goods it asked for",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::TreatyEnded { faction, kind } => format!(
            "The {} treaty with {} ended",
            kind.name().to_lowercase(),
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::RaidSeen {
            from, count, days, ..
        } => format!(
            "Raiders! {count} from {} are {days} day{} away",
            world.world_map().settlements[usize::from(from)].name,
            if days == 1 { "" } else { "s" }
        ),
        Event::RaidArrived { from, at, count } => format!(
            "{count} raiders from {} reached the edge {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::RaidFled { from } => format!(
            "The raiders from {} are running",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::RaidLeft {
            from,
            survivors,
            loot,
        } => format!(
            "The raiders from {} left: {survivors} survived, carrying goods worth {loot}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::RaidHome {
            from,
            survivors,
            loot,
            ..
        } => format!(
            "{survivors} raiders got home to {} with goods worth {loot}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::Performed {
            citizen,
            form,
            audience,
            score,
        } if score >= sim::NOTABLE_SCORE => format!(
            "{} performed {} for {audience}",
            name(citizen),
            world.people().arts[usize::from(form)].title()
        ),
        Event::LeverPulled { at } => format!("A lever was pulled {}", place(at)),
        Event::TrapSprung { at } => format!("A spike trap sprang {}", place(at)),
        Event::PistonMoved { at, crushed } if crushed > 0 => {
            format!("A piston wall crushed {crushed} {}", place(at))
        }
        Event::RaiderSlain { at } => format!("A raider was killed {}", place(at)),
        Event::MonsterSlain { at } => format!("A monster was killed {}", place(at)),
        _ => return None,
    })
}

/// One tick: the world steps, the news is noted and, if the player set
/// that kind of news to pause, the game pauses.
fn advance(sim: &mut Sim, view: &mut View) {
    sim.world.step();
    sim.watch.observe(&sim.world);
    if sim.dir.is_some()
        && sim.world.tick().is_multiple_of(AUTOSAVE_TICKS)
        && let Err(e) = sim.autosave()
    {
        view.status = Some(format!("Autosave failed: {e}"));
    }
    for e in sim.world.events() {
        if let Some(line) = life_news(&sim.world, e) {
            view.status = Some(line);
        }
        if let Event::CitizenDied { .. } = e {
            sim.deaths += 1;
        }
    }
    if let Some(kind) = sim.watch.take_pause() {
        sim.paused = true;
        view.status = Some(format!("Paused: {}", kind.label()));
    }
}

fn step_sim(time: Res<Time>, mut sim: ResMut<Sim>, mut view: ResMut<View>) {
    let sim = &mut *sim;
    sim.world.apply_pending();
    if !sim.paused {
        sim.accumulator += time.delta_secs().min(MAX_CATCH_UP) * SPEEDS[sim.speed];
        while sim.accumulator >= 1.0 {
            sim.accumulator -= 1.0;
            advance(sim, &mut view);
            if sim.paused {
                sim.accumulator = 0.0;
            }
        }
    }
    if view
        .selected
        .is_some_and(|id| !sim.world.citizens().contains(id))
    {
        view.selected = None;
    }
}

/// Everything drawn over the tiles of level `z`.
fn level_decor(world: &World, z: i32) -> Vec<render::Decor> {
    let map = world.map();
    let lost = world.unreachable_jobs();
    let jobs = world.jobs().iter().map(|(id, j)| {
        let mark = Mark {
            kind: j.kind,
            priority: j.priority,
            blueprint: j.blueprint,
            unreachable: lost.contains(&id),
        };
        (j.target, mark)
    });
    let mut marks = render::designations(map, jobs, z);
    let plans: Vec<Pos> = world
        .jobs()
        .iter()
        .map(|(_, j)| j.target)
        .chain(world.sites().keys().copied())
        .collect();
    render::lay_above(map, &mut marks, plans.iter().copied(), z);
    render::lay_elsewhere(map, &mut marks, plans.iter().copied(), z);
    let piles = world
        .piles()
        .iter()
        .filter_map(|(&p, pile)| Some((p, Goods::new(pile.material, pile.amount)?)))
        .chain(
            world
                .belt_loads()
                .iter()
                .filter_map(|(&p, l)| Some((p, Goods::new(l.material, l.amount)?))),
        )
        .chain(
            world
                .carts()
                .iter()
                .filter_map(|(&p, c)| Some((p, Goods::new(c.material, c.amount)?))),
        );
    render::lay_ground(
        map,
        &mut marks,
        world
            .stockpile()
            .iter()
            .chain(world.planned_stockpile())
            .copied(),
        piles,
        z,
    );
    let sx = map.size().0;
    for tile in world.burrows().values().flat_map(|b| b.tiles.iter()) {
        if tile.z == z {
            marks[(tile.y * sx + tile.x) as usize].burrow = true;
        }
    }
    for p in world.gather_zone() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].gather = true;
        }
    }
    for p in world.fires().keys() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].fire = true;
        }
    }
    for p in world.carts().keys() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].cart = true;
        }
    }
    if world.weather().falls() {
        let weather = world.weather();
        for y in 0..map.size().1 {
            for x in 0..sx {
                let p = Pos::new(x, y, z);
                let covered = map.get(p).is_some_and(|t| t.shape() != Shape::Open);
                if covered && world.open_sky(p) {
                    marks[(y * sx + x) as usize].weather = Some(weather);
                }
            }
        }
    }
    for (p, &depth) in world.flowing_water() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].water = depth;
        }
    }
    for (p, &depth) in world.magma() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].magma = depth;
        }
    }
    render::lay_rooms(
        map,
        &mut marks,
        world.furniture().iter().map(|(&p, &f)| (p, f)),
        world.sites().iter().flat_map(|(&p, s)| {
            let mut tiles = vec![(p, s.piece)];
            if let Piece::Furniture(Furniture::Workshop(kind)) = s.piece {
                let annex = Piece::Furniture(Furniture::Annex);
                tiles.extend(
                    kind.footprint(p)
                        .into_iter()
                        .filter(|&q| q != p)
                        .map(|q| (q, annex)),
                );
            }
            tiles
        }),
        world.zones().iter().map(|(_, z)| (z.area, z.kind)),
        z,
    );
    render::lay_gore(map, &mut marks, world.gore().keys().copied(), z);
    render::lay_mechs(
        map,
        &mut marks,
        world
            .mechanisms()
            .iter()
            .map(|(&p, m)| (p, mech_look(m, world.tick(), world.pipe_wet(p)))),
        z,
    );
    let items = world.item_tiles().iter().filter_map(|(&p, ids)| {
        let item = world.items().get(*ids.first()?)?;
        let mut below = ids[1..].iter().filter_map(|&id| world.items().get(id));
        let look = ItemLook {
            kind: item.kind,
            material: item.material,
            quality: item.quality,
            below: [0; 2].map(|_| below.next().map(|i| (i.kind, i.material))),
            more: ids.len() > 3,
        };
        Some((p, look))
    });
    render::lay_items(map, &mut marks, items, z);
    render::lay_plots(
        map,
        &mut marks,
        world.farms().iter().map(|(&p, plot)| {
            let look = PlotLook {
                crop: plot.crop.map(|c| c.kind),
                ripe: plot.crop.is_some_and(|c| c.ripe()),
                fed: world.fertilized_left(p) > 0,
                soil: false,
            };
            (p, look)
        }),
        z,
    );
    render::lay_plots(
        map,
        &mut marks,
        world.soil_orders().keys().map(|&p| {
            let look = PlotLook {
                crop: None,
                ripe: false,
                fed: false,
                soil: true,
            };
            (p, look)
        }),
        z,
    );
    render::lay_plants(
        map,
        &mut marks,
        world.plants().iter().map(|(&p, plant)| {
            let look = PlantLook {
                kind: plant.kind,
                grown: plant.grown(),
                ripe: plant.ripe,
                season: world.season(),
            };
            (p, look)
        }),
        z,
    );
    render::lay_trees(
        map,
        &mut marks,
        world.trees().iter().map(|(&p, t)| {
            (
                p,
                TreeLook {
                    grown: t.grown(),
                    marked: t.marked,
                },
            )
        }),
        z,
    );
    marks
}

fn draw_map(
    sim: Res<Sim>,
    view: Res<View>,
    mut art: ResMut<MapArt>,
    mut images: ResMut<Assets<Image>>,
) {
    let map = sim.world.map();
    let world = &sim.world;
    let key = (
        [
            sim.era,
            map.version(),
            world.orders_version(),
            world.goods_version(),
            world.reach_version(),
            world.rooms_version(),
            world.trees_version(),
            world.farms_version(),
            world.plants_version(),
            world.weather() as u64,
        ],
        view.z,
        view.deep,
    );
    if art.drawn == Some(key) {
        return;
    }
    let marks = level_decor(world, view.z);
    let art = &mut *art;
    for (cx, cy) in art.cache.dirty_chunks(map, &marks, view.z, view.deep) {
        let handle = &art.chunks[(cy * art.chunks_wide + cx) as usize];
        if let Some(mut image) = images.get_mut(handle)
            && let Some(data) = &mut image.data
        {
            render::draw_chunk(&*art.art, map, &marks, view.z, view.deep, (cx, cy), data);
        }
    }
    art.drawn = Some(key);
}

/// Sim time in ticks, with the fraction of the tick under way.
fn sim_time(sim: &Sim) -> f32 {
    sim.world.tick() as f32 + sim.accumulator
}

/// Shown on the viewed level, and only where the player has seen the
/// ground, so cave animals stay hidden until a breach.
fn seen_on(p: Pos, view: &View, map: &sim::Map) -> Visibility {
    if map.get(p).is_some_and(|t| t.revealed()) {
        visible_on(p.z, view)
    } else {
        Visibility::Hidden
    }
}

fn visible_on(z: i32, view: &View) -> Visibility {
    if z == view.z {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

#[allow(clippy::type_complexity)]
fn sync_citizens(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Res<Looks>,
    view: Res<View>,
    mut sprites: Query<
        (
            Entity,
            &CitizenSprite,
            &mut Glide,
            &mut Sprite,
            &mut Transform,
            &mut Visibility,
        ),
        Without<SelectMarker>,
    >,
    mut select: Query<(&mut Transform, &mut Visibility), With<SelectMarker>>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let now = sim_time(&sim);
    let mut glides = BTreeMap::new();
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let spot = |p: Pos, id: CitizenId| {
        crowd.spot(render::tile_center(size, p.x, p.y), p, Who::citizen(id))
    };
    for (entity, id, mut glide, ..) in &mut sprites {
        let Some(citizen) = world.citizens().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        glide.follow(citizen.pos, spot(citizen.pos, id.0), now, MOVE_TICKS as f32);
        glides.insert(id.0, *glide);
    }

    // Resolve all glides before drawing babies, so a bundle uses the
    // carrier's current animation even if its entity is visited first.
    let pose = |id, p, stage, glide: Glide| {
        if stage == LifeStage::Baby {
            if let Some(carrying) = world.baby_carrier(id) {
                let at = world.citizens().get(carrying).expect("carrier is live").pos;
                let carrier = glides
                    .get(&carrying)
                    .copied()
                    .unwrap_or_else(|| Glide::standing(at, spot(at, carrying)));
                let offset = Vec2::new(if carrier.facing_left { -7.0 } else { 7.0 }, 0.0);
                let held = carrier.drawn(now);
                let z = depth.above(depth.of(held.y, Who::citizen(carrying)));
                return ((held + offset).extend(z), carrier.facing_left, at.z);
            }
            let drawn = glide.drawn(now) - Vec2::Y * 7.0;
            return (
                drawn.extend(depth.of(drawn.y, Who::citizen(id))),
                glide.facing_left,
                p,
            );
        }
        let drawn = glide.drawn(now);
        (
            drawn.extend(depth.of(drawn.y, Who::citizen(id))),
            glide.facing_left,
            p,
        )
    };
    let mut selected = None;
    for (_, id, glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(c) = world.citizens().get(id.0) else {
            continue;
        };
        let look = citizen_look(world, id.0, c);
        let (at, facing_left, z) = pose(id.0, c.pos.z, look.stage, *glide);
        let image = &looks.citizens[&look];
        if sprite.image != *image {
            sprite.image = image.clone();
        }
        transform.translation = at;
        sprite.flip_x = facing_left;
        *visibility = visible_on(z, &view);
        if view.selected == Some(id.0) && z == view.z {
            selected = Some(if look.stage == LifeStage::Baby {
                at.truncate()
            } else {
                glide.at(now)
            });
        }
    }
    for (id, c) in world.citizens().iter() {
        if !glides.contains_key(&id) {
            let look = citizen_look(world, id, c);
            let glide = Glide::standing(c.pos, spot(c.pos, id));
            let (at, facing_left, z) = pose(id, c.pos.z, look.stage, glide);
            let mut sprite = creature(looks.citizens[&look].clone(), 1.0);
            sprite.flip_x = facing_left;
            commands.spawn((
                sprite,
                Transform::from_translation(at),
                visible_on(z, &view),
                glide,
                CitizenSprite(id),
            ));
        }
    }
    if let Ok((mut transform, mut visibility)) = select.single_mut() {
        match selected {
            Some(at) => {
                transform.translation = at.extend(9.0);
                *visibility = Visibility::Inherited;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

fn sync_animals(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Res<Looks>,
    view: Res<View>,
    mut sprites: Query<(
        Entity,
        &AnimalSprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let size = sim.world.map().size();
    let now = sim_time(&sim);
    let crowd = Crowd::of(&sim.world);
    let depth = Depth::new(size);
    let at_depth = |at: Vec2, who| at.extend(depth.of(at.y, who));
    let mut seen = Vec::with_capacity(sim.world.animals().len());
    for (entity, id, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(animal) = sim.world.animals().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        let look = looks.animal(animal.species, animal.tame());
        if sprite.image != look {
            sprite.image = look;
        }
        let habits = animal.species.habits();
        let ticks = if animal.fleeing {
            habits.run_ticks
        } else {
            habits.walk_ticks
        };
        let p = animal.pos;
        let to = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::animal(id.0));
        glide.follow(p, to, now, ticks as f32);
        transform.translation = at_depth(glide.drawn(now), Who::animal(id.0));
        sprite.flip_x = glide.facing_left;
        *visibility = seen_on(p, &view, sim.world.map());
    }
    for (id, animal) in sim.world.animals().iter() {
        if !seen.contains(&id) {
            let p = animal.pos;
            let at = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::animal(id));
            commands.spawn((
                creature(
                    looks.animal(animal.species, animal.tame()),
                    0.9 * animal_scale(animal.species),
                ),
                Transform::from_translation(at_depth(at, Who::animal(id))),
                seen_on(p, &view, sim.world.map()),
                Glide::standing(p, at),
                AnimalSprite(id),
            ));
        }
    }
}

fn sync_raiders(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Res<Looks>,
    view: Res<View>,
    mut sprites: Query<(
        Entity,
        &RaiderSprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let now = sim_time(&sim);
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let at_depth = |at: Vec2, who| at.extend(depth.of(at.y, who));
    let look_of = |person| {
        let p = world.people().get(person);
        looks.raiders[&raider_look(p.folk, p.sex)].clone()
    };
    let mut seen = Vec::new();
    for (entity, id, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(raider) = world.raiders().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        let p = raider.pos;
        let to = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::raider(id.0));
        glide.follow(p, to, now, MOVE_TICKS as f32);
        transform.translation = at_depth(glide.drawn(now), Who::raider(id.0));
        sprite.flip_x = glide.facing_left;
        sprite.color = if raider.body.hurt() {
            Color::srgb(1.0, 0.6, 0.6)
        } else if world.raider_hidden(raider.band) {
            Color::srgba(1.0, 1.0, 1.0, 0.4)
        } else {
            Color::WHITE
        };
        *visibility = visible_on(p.z, &view);
    }
    for (id, raider) in world.raiders().iter() {
        if !seen.contains(&id) {
            let p = raider.pos;
            let at = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::raider(id));
            commands.spawn((
                creature(look_of(raider.person), 0.9),
                Transform::from_translation(at_depth(at, Who::raider(id))),
                visible_on(p.z, &view),
                Glide::standing(p, at),
                RaiderSprite(id),
            ));
        }
    }
}

/// A monster is a plain square, bigger the tougher it is.
fn monster_look(m: &sim::Monster) -> (Color, f32) {
    use sim::MonsterBreed::*;
    match m.breed {
        CaveSpider => (Color::srgb(0.3, 0.2, 0.35), 0.5),
        CaveCrawler => (Color::srgb(0.5, 0.4, 0.25), 0.6),
        Megabeast(_) => (Color::srgb(0.75, 0.25, 0.15), 1.8),
        Forgotten => (Color::srgb(0.55, 0.3, 0.7), 1.5),
        Demon => (Color::srgb(0.9, 0.1, 0.1), 2.0),
    }
}

fn sync_monsters(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut sprites: Query<(Entity, &MonsterSprite, &mut Transform, &mut Visibility)>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let place = |m: &sim::Monster| {
        let (x, y) = render::tile_center(size, m.pos.x, m.pos.y);
        let who = Who::monster(m.id);
        let at = Vec2::new(x, y) + crowd.slot(m.pos, who).unwrap_or(Vec2::ZERO);
        at.extend(depth.of(at.y, who))
    };
    let mut seen = Vec::new();
    for (entity, id, mut transform, mut visibility) in &mut sprites {
        let Some(m) = world.monsters().iter().find(|m| m.id == id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        transform.translation = place(m);
        *visibility = visible_on(m.pos.z, &view);
    }
    for m in world.monsters().iter().filter(|m| !seen.contains(&m.id)) {
        let (color, scale) = monster_look(m);
        commands.spawn((
            Sprite::from_color(color, Vec2::splat(TILE as f32 * scale)),
            Transform::from_translation(place(m)),
            visible_on(m.pos.z, &view),
            MonsterSprite(m.id),
        ));
    }
}

#[allow(clippy::type_complexity)]
fn markers(
    sim: Res<Sim>,
    view: Res<View>,
    mut hover: Query<
        (&mut Transform, &mut Visibility),
        (
            With<HoverMarker>,
            Without<DragMarker>,
            Without<SelectMarker>,
        ),
    >,
    mut drag: Query<
        (&mut Transform, &mut Visibility, &mut Sprite),
        (
            With<DragMarker>,
            Without<HoverMarker>,
            Without<SelectMarker>,
        ),
    >,
) {
    let size = sim.world.map().size();
    let t = TILE as f32;
    if let Ok((mut transform, mut visibility)) = hover.single_mut() {
        match view.hover {
            Some(p) if !view.pointer_on_ui => {
                let (x, y) = render::tile_center(size, p.x, p.y);
                transform.translation = Vec3::new(x, y, 5.0);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
    if let Ok((mut transform, mut visibility, mut sprite)) = drag.single_mut() {
        let corners = match (view.drag_start, view.hover) {
            (Some(a), Some(b)) => Some((a, b)),
            (None, Some(p)) if !view.pointer_on_ui => match view.tool {
                Tool::Build(Piece::Furniture(Furniture::Workshop(kind))) => {
                    let (hx, hy) = kind.half_size();
                    Some((p.offset(-hx, -hy, 0), p.offset(hx, hy, 0)))
                }
                _ => None,
            },
            _ => None,
        };
        match corners {
            Some((a, b)) => {
                let (x0, y0) = render::tile_center(size, a.x.min(b.x), a.y.min(b.y));
                let (x1, y1) = render::tile_center(size, a.x.max(b.x), a.y.max(b.y));
                transform.translation = Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 6.0);
                sprite.custom_size = Some(Vec2::new((x1 - x0).abs() + t, (y0 - y1).abs() + t));
                let [r, g, b] = match view.tool {
                    Tool::Dig(kind) => render::dig_color(kind),
                    Tool::Prioritize | Tool::Activate => [230, 230, 240],
                    Tool::Stockpile(true) => [70, 120, 190],
                    Tool::Farm(true) => [96, 168, 72],
                    Tool::Fertilize(true) => [150, 110, 60],
                    Tool::Soil(true) => [120, 84, 48],
                    Tool::Gather(true) => [232, 112, 168],
                    Tool::Animals(Some(AnimalOrder::Tame)) => [210, 180, 96],
                    Tool::Capture | Tool::Stamp | Tool::FillArea => [200, 200, 120],
                    Tool::Build(piece) => render::piece_color(piece),
                    Tool::Zone(Some(kind)) => render::zone_color(kind),
                    _ => [220, 70, 70],
                };
                sprite.color = Color::srgba_u8(r, g, b, 70);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

#[derive(Component)]
struct PowerMarker;

#[derive(Component)]
struct OverlaySprite;

/// The image the overlay is painted into, a pixel a tile.
#[derive(Resource)]
struct OverlayArt {
    tint: Handle<Image>,
    /// What was last painted: overlay, level and the tick it was worked out.
    drawn: Option<(overlay::Overlay, i32, u64)>,
}

/// Ticks between repaints of a live overlay.
const OVERLAY_REFRESH: u64 = 10;

fn draw_overlay(
    sim: Res<Sim>,
    view: Res<View>,
    mut art: ResMut<OverlayArt>,
    mut images: ResMut<Assets<Image>>,
    mut sprite: Query<&mut Visibility, With<OverlaySprite>>,
) {
    let shown = view.overlay != overlay::Overlay::Off;
    for mut visibility in &mut sprite {
        *visibility = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let key = (view.overlay, view.z, sim.world.tick() / OVERLAY_REFRESH);
    if !shown || art.drawn == Some(key) {
        return;
    }
    if let Some(mut image) = images.get_mut(&art.tint)
        && let Some(data) = &mut image.data
    {
        *data = overlay::paint(&sim.world, view.overlay, view.z);
    }
    art.drawn = Some(key);
}

/// Tiles to tint for power, with the share of full speed each gets: every
/// piece while a power piece is being placed, or the network of the
/// machine whose page is open.
fn power_tiles(world: &World, view: &View) -> Vec<(Pos, u8)> {
    let tiles: Vec<Pos> = match (view.tool, view.site_page) {
        (Tool::Build(Piece::Furniture(f)), _) if f.power_role().is_some() => world
            .furniture()
            .iter()
            .filter(|(_, f)| f.power_role().is_some())
            .map(|(&p, _)| p)
            .collect(),
        (_, Some(hud::SitePage::Power(at))) => world.power_net_tiles(at).to_vec(),
        _ => Vec::new(),
    };
    tiles
        .into_iter()
        .filter(|p| p.z == view.z)
        .map(|p| (p, world.power_ratio(p)))
        .collect()
}

fn power_overlay(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut marks: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<PowerMarker>>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let tiles = power_tiles(world, &view);
    let mut slots = marks.iter_mut();
    for &(p, percent) in &tiles {
        let color = match percent {
            100 => Color::srgba(0.3, 0.8, 0.35, 0.4),
            0 => Color::srgba(0.85, 0.2, 0.2, 0.4),
            _ => Color::srgba(0.9, 0.7, 0.2, 0.4),
        };
        let (x, y) = render::tile_center(size, p.x, p.y);
        if let Some((mut transform, mut sprite, mut visibility)) = slots.next() {
            transform.translation = Vec3::new(x, y, 4.5);
            sprite.color = color;
            *visibility = Visibility::Inherited;
        } else {
            commands.spawn((
                Sprite::from_color(color, Vec2::splat(TILE as f32)),
                Transform::from_xyz(x, y, 4.5),
                PowerMarker,
            ));
        }
    }
    for (_, _, mut visibility) in slots {
        *visibility = Visibility::Hidden;
    }
}

#[allow(clippy::type_complexity)]
fn hud(
    sim: Res<Sim>,
    view: Res<View>,
    mut top: Query<&mut Text, (With<Hud>, Without<ButtonLabel>, Without<Info>)>,
    mut date: Query<
        &mut Text,
        (
            With<DateLabel>,
            Without<Hud>,
            Without<ButtonLabel>,
            Without<Info>,
        ),
    >,
    mut info: Query<(&mut Text, &ChildOf), (With<Info>, Without<ButtonLabel>, Without<Hud>)>,
    mut boxes: Query<&mut Node>,
    mut labels: Query<(&ButtonLabel, &mut Text), (Without<Hud>, Without<Info>)>,
) {
    for (label, mut text) in &mut labels {
        let editing = |field, shown: String| {
            if view.editing == Some(field) {
                format!("{}_", view.typed)
            } else {
                shown
            }
        };
        let s = match label.0 {
            Action::PriorityCycle => format!("Priority {} (- / =)", view.priority.level()),
            Action::Undo => "Undo (Ctrl Z)".to_string(),
            Action::CycleSelect => format!("{} (O)", select_name(view.select)),
            Action::ToggleBlueprint => {
                format!(
                    "Plan only: {} (B)",
                    if view.blueprint { "on" } else { "off" }
                )
            }
            Action::Fix(_) => "Fix".to_string(),
            Action::ToggleSort => format!(
                "Sort: {}",
                if view.attention_sort {
                    "attention"
                } else {
                    "arrived"
                }
            ),
            Action::WellUp => format!("Levels up: {}", view.well_up),
            Action::WellDown => format!("Levels down: {}", view.well_down),
            Action::ToggleBrush => {
                format!("Shape: {} (T)", if view.brush { "paint" } else { "box" })
            }
            Action::Edit(Field::Level) => {
                format!("Level {} (G)", editing(Field::Level, view.z.to_string()))
            }
            Action::Edit(Field::Zoom) => format!(
                "Zoom {} (Z)",
                editing(Field::Zoom, format!("{:.0}%", zoom_percent(view.zoom)))
            ),
            Action::TogglePause => {
                format!("{} (Space)", if sim.paused { "Resume" } else { "Pause" })
            }
            Action::Speed(_)
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::LevelUp
            | Action::Squad(_)
            | Action::Roles(_)
            | Action::Housing(_)
            | Action::Spells(_)
            | Action::Mission(_)
            | Action::Edit(Field::SquadName)
            | Action::Edit(Field::RoleName)
            | Action::Edit(Field::BurrowName)
            | Action::LevelDown => continue,
            Action::ToggleLabor(labor) => {
                let Some(label) = view
                    .selected
                    .and_then(|id| labor_label(&sim.world, id, labor))
                else {
                    continue;
                };
                label
            }
            Action::ToggleDoctor => {
                let Some(c) = view.selected.and_then(|id| sim.world.citizens().get(id)) else {
                    continue;
                };
                format!("[{}] Doctor", if c.doctor { "x" } else { " " })
            }
            Action::WearRing => {
                let Some(id) = view.selected else { continue };
                if sim.world.ring_grips(id) {
                    "Wrench off The One".to_string()
                } else if sim.world.the_one().wearer == Some(id) {
                    "Take off The One".to_string()
                } else if sim.world.ring_free() {
                    "Put on The One".to_string()
                } else {
                    continue;
                }
            }
            Action::MoreShops => {
                if view.more_shops {
                    "Fewer".to_string()
                } else {
                    format!("+{} more", extra_shops())
                }
            }
            Action::WealthMeter => hud::wealth_meter(&sim.world),
            Action::Toggle25d => format!("2.5D view: {} (`)", if view.deep { "on" } else { "off" }),
            Action::CycleOverlay => format!("Overlay: {} (\\)", view.overlay.name()),
            Action::ToggleDebug => {
                format!("Debug: {} (F12)", if view.debug { "on" } else { "off" })
            }
            Action::NextStamp => format!(
                "Stamp: {} (])",
                view.current_stamp().map_or("none", |s| s.name())
            ),
            Action::FixAccept => view
                .fix
                .as_ref()
                .map_or("Accept".to_string(), |f| format!("Accept: {}", f.label)),
            Action::FillMore => format!(
                "More ({} of {})",
                view.fill.shown().len(),
                view.fill.total()
            ),
            Action::CycleHousing => {
                format!("Housing: {}", housing_name(sim.world.housing()))
            }
            Action::Tool(_)
            | Action::Pick(_)
            | Action::Category(_)
            | Action::Panel(_)
            | Action::Menu
            | Action::CloseCard
            | Action::SelectCitizen(_)
            | Action::WorkCell(..)
            | Action::NewBurrow
            | Action::ToggleAlert
            | Action::CycleAlertLevel
            | Action::ToggleAlertAuto
            | Action::PickShelter(_)
            | Action::PickBurrow(_)
            | Action::PickPost(_)
            | Action::PickCrime(_)
            | Action::Appoint(..)
            | Action::Dismiss(_)
            | Action::Sentence(..)
            | Action::TradeLot(..)
            | Action::TradeClear
            | Action::TradeAccept
            | Action::RefuseDemand
            | Action::ToggleBans
            | Action::AutoLevel(..)
            | Action::AutoPreset(_)
            | Action::AutoSetArea(_)
            | Action::AutoClearArea(_)
            | Action::AutoAccept(_)
            | Action::AutoReject(_)
            | Action::AutoAcceptAll
            | Action::AutoUndo(_)
            | Action::CycleDifficulty
            | Action::TogglePauseThreats
            | Action::RemoveBurrow(_)
            | Action::CycleBurrow(_)
            | Action::District(_)
            | Action::PriorityDown
            | Action::PriorityUp
            | Action::RotateStamp
            | Action::MirrorStamp
            | Action::FillFewer
            | Action::FillMost
            | Action::FillAccept
            | Action::FillCancel
            | Action::FixCancel
            | Action::AssignRoom
            | Action::MoreOrders
            | Action::FewerOrders
            | Action::ToggleAllowed
            | Action::MoreKept
            | Action::FewerKept
            | Action::NextRecipe
            | Action::Back
            | Action::ToggleHelp
            | Action::Reclaim
            | Action::Goto(_)
            | Action::QuickSave
            | Action::QuickLoad
            | Action::ToTitle
            | Action::Page(_)
            | Action::CycleOffer
            | Action::CycleEnvoy
            | Action::SendEnvoy
            | Action::Declare(_)
            | Action::MakePeace(_)
            | Action::Terms(..)
            | Action::Shop(..)
            | Action::PickLink(..)
            | Action::Lever(..)
            | Action::Piston(..)
            | Action::Gate(_)
            | Action::TrapReset(_)
            | Action::OpenCage(..)
            | Action::Engine(..)
            | Action::Warehouse(..)
            | Action::GiveRoom(..)
            | Action::OpenBook(_)
            | Action::History(_)
            | Action::OpenSubject(_)
            | Action::TakeBook(_)
            | Action::ToggleCombatLog
            | Action::AlertPause(_)
            | Action::AlertShown(_)
            | Action::Answer(..)
            | Action::RingAnswer(_)
            | Action::Pan(_)
            | Action::PanAlt(_)
            | Action::LevelKey(_)
            | Action::LevelKeyAlt(_)
            | Action::ZoomKeyIn
            | Action::ZoomKeyOut
            | Action::SpawnCitizen
            | Action::KeysPage
            | Action::Rebind(_)
            | Action::KeysReset
            | Action::KeysDfish
            | Action::NextZoomStep
            | Action::NextTrackpad
            | Action::Link(_) => continue,
        };
        if text.0 != s {
            text.0 = s;
        }
    }

    let set = |text: &mut Text, s: String| {
        if text.0 != s {
            text.0 = s;
        }
    };
    if let Ok(mut text) = top.single_mut() {
        set(&mut text, hud::top_line(&sim, &view));
    }
    if let Ok(mut text) = date.single_mut() {
        set(&mut text, hud::date_label(&sim.world));
    }
    if let Ok((mut text, parent)) = info.single_mut() {
        let s = hud::status_text(&view);
        let display = if s.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        set(&mut text, s);
        if let Ok(mut node) = boxes.get_mut(parent.parent())
            && node.display != display
        {
            node.display = display;
        }
    }
}

/// Fills the citizen card from the selected citizen, or hides it.
#[allow(clippy::type_complexity)]
fn citizen_card(
    sim: Res<Sim>,
    view: Res<View>,
    mut panel: Query<&mut Node, (With<CardPanel>, Without<AlertList>, Without<CardBar>)>,
    mut alerts: Query<&mut Node, (With<AlertList>, Without<CardPanel>, Without<CardBar>)>,
    mut texts: Query<(&CardText, &mut Text), Without<CardWord>>,
    mut words: Query<(&CardWord, &mut Text, &mut TextColor), Without<CardText>>,
    mut bars: Query<(&CardBar, &mut Node, &mut BackgroundColor), Without<CardPanel>>,
) {
    let card = hud::card(&sim, &view);
    let display = if card.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok(mut node) = panel.single_mut()
        && node.display != display
    {
        node.display = display;
    }
    let right = Val::Px(if card.is_some() {
        CARD_WIDTH + 24.0
    } else {
        10.0
    });
    if let Ok(mut node) = alerts.single_mut()
        && node.right != right
    {
        node.right = right;
    }
    let Some(card) = card else {
        return;
    };
    for (part, mut text) in &mut texts {
        let s = match part.0 {
            CardPart::Name => card.name.clone(),
            CardPart::Who => card.who.clone(),
            CardPart::State => card.state.clone(),
            CardPart::Injuries => card.injuries.clone(),
            CardPart::Kin => card.kin.clone(),
            CardPart::Bonds => card.bonds.clone(),
            CardPart::Mood => card.mood.clone(),
            CardPart::Thoughts => card.thoughts.clone(),
            CardPart::Ring => card.ring.clone(),
            CardPart::Curse => card.curse.clone(),
            CardPart::Faith => card.faith.clone(),
            CardPart::Show => card.show.clone(),
            CardPart::Bedroom => card.bedroom.clone(),
            CardPart::Skills => card.skills.clone(),
            CardPart::Fame => card.fame.clone(),
            CardPart::Nature => card.nature.clone(),
            CardPart::Debug => card.debug.clone(),
        };
        if text.0 != s {
            text.0 = s;
        }
    }
    for &(need, left, word) in &card.needs {
        let color = match c_stage(left) {
            0 => Color::srgb_u8(90, 200, 90),
            1 => Color::srgb_u8(215, 190, 60),
            2 => Color::srgb_u8(225, 130, 40),
            _ => Color::srgb_u8(210, 55, 55),
        };
        for (bar, mut node, mut back) in &mut bars {
            if bar.0 == need {
                node.width = Val::Percent(left * 100.0);
                back.0 = color;
            }
        }
        for (w, mut text, mut tint) in &mut words {
            if w.0 == need {
                if text.0 != word {
                    text.0 = word.to_string();
                }
                tint.0 = color;
            }
        }
    }
}

/// The bar colour band for how much of a need is left: green, amber,
/// orange, red. The bands follow the need stages' thresholds loosely.
fn c_stage(left: f32) -> u8 {
    match left {
        l if l > 0.7 => 0,
        l if l > 0.45 => 1,
        l if l > 0.2 => 2,
        _ => 3,
    }
}

/// Puts the hover box beside the pointer, on whichever side has room.
fn hover_box(
    windows: Query<&Window>,
    sim: Res<Sim>,
    view: Res<View>,
    mut boxes: Query<&mut Node, With<HoverBox>>,
    mut texts: Query<&mut Text, With<HoverText>>,
    buttons: Query<(&Hovered, &UiButton)>,
) {
    let (Ok(window), Ok(mut node), Ok(mut text)) =
        (windows.single(), boxes.single_mut(), texts.single_mut())
    else {
        return;
    };
    let on_meter = buttons
        .iter()
        .any(|(h, b)| h.get() && b.0 == Action::WealthMeter);
    let words = if on_meter {
        hud::wealth_hover(&sim.world)
    } else {
        hud::hover_text(&sim, &view)
    };
    let cursor = window.cursor_position();
    let show = cursor.is_some() && (on_meter || !view.pointer_on_ui) && !words.is_empty();
    let display = if show { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    if !show {
        return;
    }
    if text.0 != words {
        text.0 = words;
    }
    let Some(at) = cursor else {
        return;
    };
    let gap = 18.0;
    let (left, right) = if at.x > window.width() * 0.6 {
        (Val::Auto, Val::Px(window.width() - at.x + gap))
    } else {
        (Val::Px(at.x + gap), Val::Auto)
    };
    let (top, bottom) = if at.y > window.height() * 0.6 {
        (Val::Auto, Val::Px(window.height() - at.y + gap))
    } else {
        (Val::Px(at.y + gap), Val::Auto)
    };
    node.left = left;
    node.right = right;
    node.top = top;
    node.bottom = bottom;
}

/// Shows the menu while it is open.
fn menu_panel(view: Res<View>, mut panel: Query<&mut Node, With<MenuPanel>>) {
    let display = if view.menu {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel {
        if node.display != display {
            node.display = display;
        }
    }
}

/// Most preview cells drawn at once, so a huge drag stays cheap.
const MAX_GHOSTS: usize = 4_000;

fn stamp_ghosts(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut ghosts: Query<(&mut Transform, &mut Visibility, &mut Sprite), With<StampGhost>>,
) {
    let map = sim.world.map();
    let mut cells = Vec::new();
    let mut copies: Vec<(&Stamp, Pos, &[Pos])> = Vec::new();
    if view.tool == Tool::Stamp
        && !view.pointer_on_ui
        && let (Some(stamp), Some(hover)) = (view.current_stamp(), view.hover)
    {
        let area = Area::new(view.drag_start.unwrap_or(hover), hover);
        copies.extend(
            stamps::copies(stamp, area)
                .into_iter()
                .map(|at| (stamp, at, &[][..])),
        );
    }
    if view.tool == Tool::FillArea {
        copies.extend(
            view.fill
                .shown()
                .iter()
                .map(|c| (&c.stamp, c.at, &c.corridor[..])),
        );
    }
    if let Some(fix) = &view.fix {
        copies.extend(fix.rooms.iter().map(|(stamp, at)| (stamp, *at, &[][..])));
    }
    'copies: for (stamp, at, corridor) in copies {
        for (p, cell) in stamp.place(at).filter(|(p, _)| p.z == view.z) {
            if cells.len() == MAX_GHOSTS {
                break 'copies;
            }
            let [r, g, b] = match cell.dig {
                _ if !stamps::fits(map, p, &cell) => [230, 60, 60],
                _ if cell.furniture.is_some() => render::BED_GHOST,
                None if cell.door => [190, 140, 70],
                None if cell.wall => [150, 150, 150],
                Some(kind) => render::dig_color(kind),
                None if cell.stockpile => [70, 120, 190],
                None => cell.zone.map_or([70, 120, 190], render::zone_color),
            };
            cells.push((p, Color::srgba_u8(r, g, b, 110)));
        }
        let [r, g, b] = render::dig_color(DigKind::Floor);
        for &p in corridor.iter().filter(|p| p.z == view.z) {
            cells.push((p, Color::srgba_u8(r, g, b, 110)));
        }
    }
    if let Some(fix) = &view.fix {
        let [r, g, b] = render::dig_color(DigKind::Floor);
        let digs = fix.digs.iter().map(|&p| (p, [r, g, b]));
        let farms = fix.farms.iter().map(|&p| (p, [90, 160, 70]));
        for (p, [r, g, b]) in digs.chain(farms).filter(|(p, _)| p.z == view.z) {
            cells.push((p, Color::srgba_u8(r, g, b, 110)));
        }
    }
    let size = map.size();
    let mut shown = 0;
    for (mut transform, mut visibility, mut sprite) in &mut ghosts {
        match cells.get(shown) {
            Some(&(p, color)) => {
                let (x, y) = render::tile_center(size, p.x, p.y);
                transform.translation = Vec3::new(x, y, 7.0);
                sprite.color = color;
                *visibility = Visibility::Inherited;
                shown += 1;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
    for &(p, color) in &cells[shown..] {
        let (x, y) = render::tile_center(size, p.x, p.y);
        commands.spawn((
            Sprite::from_color(color, Vec2::splat(TILE as f32)),
            Transform::from_xyz(x, y, 7.0),
            StampGhost,
        ));
    }
}

/// Packs the fill-area box again when the box or the stamp changed.
fn refresh_fill(sim: Res<Sim>, mut view: ResMut<View>) {
    let view = &mut *view;
    if view.tool != Tool::FillArea || view.fill.area.is_none() {
        return;
    }
    let stamp = view.stamps.get(view.stamp);
    let no_room = !view.fill.refresh(&sim.world, stamp);
    if no_room && view.status.is_none() {
        view.status = Some("No room for that stamp in the box".into());
    }
}

/// Shows only the buttons that apply now, and hides rows left empty.
fn toolbar(
    view: Res<View>,
    sim: Res<Sim>,
    mut buttons: Query<(&UiButton, &mut Node), Without<ButtonRow>>,
    mut rows: Query<(&ButtonRow, &mut Node), Without<UiButton>>,
) {
    let display = |on: bool| if on { Display::Flex } else { Display::None };
    for (button, mut node) in &mut buttons {
        let d = display(view.shown(&sim.world, button.0));
        if node.display != d {
            node.display = d;
        }
    }
    for (row, mut node) in &mut rows {
        let d = display(row.0.iter().any(|&a| view.shown(&sim.world, a)));
        if node.display != d {
            node.display = d;
        }
    }
}

/// Lines of the open side panel, each a button when it has an action.
fn panel_lines(sim: &Sim, panel: Panel) -> Vec<(Option<Action>, String)> {
    match panel {
        Panel::Citizens => {
            let mut lines = vec![(None, "Citizens (F2)".to_string())];
            lines.extend(
                hud::citizen_lines(&sim.world, false)
                    .into_iter()
                    .map(|(id, line)| (Some(Action::SelectCitizen(id)), line)),
            );
            lines
        }
        Panel::Stock => vec![
            (None, "Stock (F3)".to_string()),
            (None, hud::stock_text(sim)),
        ],
        Panel::Work => work_lines(&sim.world),
        Panel::Burrows => burrow_lines(&sim.world),
        Panel::Squads => rows_as_lines(squads::rows(&sim.world, None, None)),
        Panel::Roles => rows_as_lines(roles::rows(&sim.world, &roles::State::default(), None)),
        Panel::Missions => rows_as_lines(missions::rows(&sim.world, &missions::Draft::default())),
        Panel::Posts => post_lines(&sim.world),
        Panel::Justice => rows_as_lines(justice_rows(&sim.world, None)),
        Panel::Trade => rows_as_lines(trade_rows(&sim.world)),
        Panel::History => Vec::new(),
        Panel::News => news_lines(&sim.watch),
        Panel::Settings => settings_lines(&feel::Feel::default()),
        Panel::Storyteller => rows_as_lines(storyteller_rows(&sim.world)),
        Panel::AutoFort => rows_as_lines(auto_fort_rows(&sim.world)),
        Panel::Needs => rows_as_lines(planner::rows(None, None)),
        Panel::Housing => rows_as_lines(homes::rows(&sim.world)),
        Panel::Spells => rows_as_lines(spells::rows(&sim.world)),
        Panel::World => std::iter::once((None, "World (F4)".to_string()))
            .chain(
                hud::world_lines(&sim.world)
                    .into_iter()
                    .map(|(page, line)| (page.map(Action::Page), line)),
            )
            .collect(),
    }
}

/// Lines of the side panel: a workshop's or bedroom's page when one is
/// open, else the open panel.
fn side_lines(sim: &Sim, view: &View) -> Vec<PanelLine> {
    match view.site_page {
        Some(page) => pages::site_page_lines(&sim.world, view, page),
        None => view
            .panel
            .map_or_else(Vec::new, |p| shown_lines(sim, view, p)),
    }
}

/// Lines of the open panel, with a world page when one is open.
fn shown_lines(sim: &Sim, view: &View, panel: Panel) -> Vec<PanelLine> {
    match (panel, view.world_page) {
        (Panel::World, Some(page)) => world_page_lines(sim, view, page),
        _ => panel_lines(sim, panel),
    }
}

/// A faction's or a town's page: its name, what is known, actions, Back.
fn world_page_lines(sim: &Sim, view: &View, page: hud::WorldPage) -> Vec<PanelLine> {
    let world = &sim.world;
    let mut lines = match page {
        hud::WorldPage::Faction(f) => faction_page(world, f),
        hud::WorldPage::Town(t) => town_page(world, view, t),
        hud::WorldPage::Diplomacy => diplomacy_page(world),
    };
    lines.push((Some(Action::Back), "Back".to_string()));
    lines
}

fn faction_page(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let map = world.world_map();
    let faction = &map.factions[usize::from(f)];
    let mut lines = vec![
        (None, faction.name.clone()),
        (
            None,
            format!("Standing: {}", sim::standing(map.standing[usize::from(f)])),
        ),
        (None, format!("Traps known: {}", world.traps_known_to(f))),
    ];
    let opinion = hud::opinion_line(world, f);
    if !opinion.is_empty() {
        lines.push((None, opinion));
    }
    let mut towns = faction.towns.clone();
    towns.sort_by_key(|&t| map.days_away[usize::from(t)].unwrap_or(u32::MAX));
    for t in towns {
        let row = hud::town_row(world, t);
        lines.push((Some(Action::Page(hud::WorldPage::Town(t))), row));
    }
    lines.extend(hostility_lines(world, f));
    let mut held = map.treaties.iter().filter(|t| t.faction == f).peekable();
    if held.peek().is_none() {
        lines.push((None, "No treaties".to_string()));
    }
    for t in held {
        lines.push((
            None,
            format!("{}: {}", t.kind.name(), hud::time_left(world, t)),
        ));
    }
    lines
}

/// What the colony may do about a realm's hostility, with the effects
/// on the buttons, and the war if there is one.
fn hostility_lines(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let mut lines = Vec::new();
    if world.world_map().declared(f) {
        lines.push((None, "Declared Hostile".to_string()));
    }
    lines.extend(war_lines(world, f));
    lines.push(match world.declare_blocked(f) {
        None => (
            Some(Action::Declare(f)),
            "Declare Hostile: ends treaties, more raids, no caravans or migrants".to_string(),
        ),
        Some(why) => (None, format!("Declare Hostile: {why}")),
    });
    let price = world.peace_price(f);
    let cost = if price > 0 {
        format!("pay goods worth {price}")
    } else {
        "ends hostility, standing wary".to_string()
    };
    let verb = if world.at_war_with(f) {
        "Sue for peace"
    } else {
        "Make peace"
    };
    lines.push(match world.peace_blocked(f) {
        None => (Some(Action::MakePeace(f)), format!("{verb}: {cost}")),
        Some(why) => (None, format!("{verb}: {why}")),
    });
    lines
}

/// The war with a realm: how tired it is, the battles, and any terms.
fn war_lines(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let Some(w) = world.world_map().war_with(f) else {
        return Vec::new();
    };
    let filled = usize::from(w.exhaustion) / 10;
    let mut lines = vec![
        (None, "War".to_string()),
        (
            None,
            format!(
                "Exhaustion [{}{}] {}",
                "#".repeat(filled),
                "-".repeat(10 - filled),
                w.exhaustion
            ),
        ),
        (
            None,
            format!(
                "{} battles, {} of theirs fell, goods worth {} lost, quiet {} days",
                w.battles,
                w.enemy_losses,
                w.colony_losses,
                world.quiet_days(w)
            ),
        ),
    ];
    if let Some(tribute) = w.terms {
        lines.push((
            None,
            format!("They offer tribute worth {tribute} to end it"),
        ));
        for (reply, verb) in [
            (sim::TermsReply::Accept, "Accept terms"),
            (sim::TermsReply::Refuse, "Refuse terms"),
            (sim::TermsReply::Demand, "Demand more"),
        ] {
            lines.push((Some(Action::Terms(f, reply)), verb.to_string()));
        }
    }
    lines
}

/// "Asks 20 wood in 12 days", or none.
fn request_line(world: &World, town: sim::SettlementId) -> Option<String> {
    let r = world.world_map().request_of(town)?;
    let days = world.request_days_left(r);
    Some(format!(
        "Asks {} {} in {days} day{}",
        r.amount,
        render::material_name(r.material),
        if days == 1 { "" } else { "s" }
    ))
}

/// Realms, standing, treaties, hostility, open requests and the liaison.
fn diplomacy_page(world: &World) -> Vec<PanelLine> {
    let map = world.world_map();
    let mut lines = vec![(None, "Diplomacy".to_string())];
    lines.push(
        match world
            .holder(Post::Liaison)
            .and_then(|id| world.citizens().get(id))
        {
            Some(c) => (
                None,
                format!(
                    "Liaison: {}, envoys +{}%",
                    hud::citizen_name(world, c),
                    (world.envoy_pull() * 100.0).round() as i32
                ),
            ),
            None => (None, "No liaison (appoint one under Posts)".to_string()),
        },
    );
    for (f, faction) in map.factions.iter().enumerate() {
        if faction.is_warren() {
            continue;
        }
        let f = f as sim::FactionId;
        let held: Vec<String> = map
            .treaties
            .iter()
            .filter(|t| t.faction == f)
            .map(|t| t.kind.name().to_string())
            .collect();
        lines.push((
            Some(Action::Page(hud::WorldPage::Faction(f))),
            format!(
                "{}: {}{}, {}",
                faction.name,
                sim::standing(map.standing[usize::from(f)]),
                if world.at_war_with(f) {
                    " (at war)"
                } else if map.declared(f) {
                    " (declared Hostile)"
                } else {
                    ""
                },
                if held.is_empty() {
                    "no treaties".to_string()
                } else {
                    held.join(", ")
                }
            ),
        ));
        let opinion = hud::opinion_line(world, f);
        if !opinion.is_empty() {
            lines.push((None, format!("  {opinion}")));
        }
        for &t in &faction.towns {
            if let Some(ask) = request_line(world, t) {
                lines.push((
                    Some(Action::Page(hud::WorldPage::Town(t))),
                    format!("  {}: {ask}", map.settlements[usize::from(t)].name),
                ));
            }
        }
    }
    lines
}

fn town_page(world: &World, view: &View, t: sim::SettlementId) -> Vec<PanelLine> {
    let map = world.world_map();
    let town = &map.settlements[usize::from(t)];
    let faction = &map.factions[usize::from(town.faction)];
    let standing = sim::standing(map.standing[usize::from(town.faction)]);
    let mut lines = vec![
        (None, format!("Town of {}", town.name)),
        (None, hud::way_text(map, t)),
        (
            None,
            format!("{} living", world.people().living_at(sim::Home::Town(t))),
        ),
        (
            Some(Action::Page(hud::WorldPage::Faction(town.faction))),
            format!("{}: {standing}", faction.name),
        ),
        (
            Some(Action::CycleOffer),
            format!("Offer: {}", view.offer.name()),
        ),
    ];
    lines.extend(request_line(world, t).map(|l| (None, l)));
    let envoy = view.picked_envoy(world);
    if let Some(c) = envoy.and_then(|c| world.citizens().get(c)) {
        lines.push((
            Some(Action::CycleEnvoy),
            format!("Envoy: {}", hud::citizen_name(world, c)),
        ));
    }
    let blocked = match envoy {
        Some(c) => world.envoy_blocked(c, t),
        None if map.days_away[usize::from(t)].is_none() => Some("Across water"),
        None => Some("Needs an adult citizen"),
    };
    lines.push(match blocked {
        Some(why) => (None, format!("Send envoy: {why}")),
        None => (Some(Action::SendEnvoy), "Send envoy".to_string()),
    });
    lines
}

/// The cell that switches citizen lists between arrival order and
/// those needing attention first.
fn sort_cell(attention: bool) -> PanelLine {
    let how = if attention { "attention" } else { "arrived" };
    (Some(Action::ToggleSort), format!("Sort: {how}"))
}

/// The citizens panel: a sort cell, then a row a citizen.
fn citizen_rows(world: &World, attention: bool) -> Vec<PanelRow> {
    let mut rows = vec![vec![(None, "Citizens (F2)".to_string())]];
    rows.push(vec![sort_cell(attention)]);
    rows.extend(
        hud::citizen_lines(world, attention)
            .into_iter()
            .map(|(id, line)| vec![(Some(Action::SelectCitizen(id)), line)]),
    );
    rows
}

/// A side panel line, and what clicking it does.
type PanelLine = (Option<Action>, String);

/// A side panel row: one or more cells, each with what clicking it does.
type PanelRow = Vec<PanelLine>;

/// The rows of the side panel. The work grid and burrows have several
/// cells a row; other panels and pages have one.
fn side_rows(sim: &Sim, view: &View) -> Vec<PanelRow> {
    if view.site_page.is_none() {
        match view.panel {
            Some(Panel::Citizens) => return citizen_rows(&sim.world, view.attention_sort),
            Some(Panel::Work) => return work_rows(&sim.world, view.attention_sort),
            Some(Panel::Burrows) => {
                let typed =
                    (view.editing == Some(Field::BurrowName)).then_some(view.typed.as_str());
                return burrow_rows(&sim.world, view.burrow, typed);
            }
            Some(Panel::Squads) => {
                let typed = (view.editing == Some(Field::SquadName)).then_some(view.typed.as_str());
                return squads::rows(&sim.world, view.squad, typed);
            }
            Some(Panel::Roles) => {
                let typed = (view.editing == Some(Field::RoleName)).then_some(view.typed.as_str());
                return roles::rows(&sim.world, &view.roles, typed);
            }
            Some(Panel::Missions) => return missions::rows(&sim.world, &view.mission),
            Some(Panel::Posts) => return post_rows(&sim.world, view.post),
            Some(Panel::Justice) => return justice_rows(&sim.world, view.crime),
            Some(Panel::Trade) => return trade_rows(&sim.world),
            Some(Panel::History) => return history_rows(&sim.world, view),
            Some(Panel::News) => return news_rows(&sim.watch),
            Some(Panel::Settings) if view.keys_page => {
                return keys::rows(&view.binds, view.rebinding);
            }
            Some(Panel::Settings) => return settings_rows(&view.feel),
            Some(Panel::Storyteller) => return storyteller_rows(&sim.world),
            Some(Panel::AutoFort) => return auto_fort_rows(&sim.world),
            Some(Panel::Needs) => return planner::rows(view.needs.as_ref(), view.fix_row),
            Some(Panel::Housing) => return homes::rows(&sim.world),
            Some(Panel::Spells) => return spells::rows(&sim.world),
            _ => {}
        }
    }
    match view.site_page {
        Some(page) => pages::site_page_rows(&sim.world, view, page),
        None => side_lines(sim, view).into_iter().map(|l| vec![l]).collect(),
    }
}

/// The news panel: a row a kind (its filter, and for kinds that can pause the
/// pause setting), then the log, newest first.
fn news_rows(watch: &alerts::Watch) -> Vec<PanelRow> {
    let settings = watch.settings();
    let mut rows: Vec<PanelRow> = vec![vec![(None, "News (F10)".to_string())]];
    for kind in alerts::Kind::ALL {
        let shown = if settings.shows(kind) {
            "shown"
        } else {
            "hidden"
        };
        let mut row = vec![(
            Some(Action::AlertShown(kind)),
            format!("{}: {shown}", kind.label()),
        )];
        if kind.can_pause() {
            let pause = if settings.pauses(kind) { "on" } else { "off" };
            row.push((Some(Action::AlertPause(kind)), format!("Pause: {pause}")));
        }
        rows.push(row);
    }
    let before = rows.len();
    rows.extend(watch.log().map(|e| {
        let action = e.at.map(Action::Goto);
        let mut row = vec![(action, format!("{}: {}", e.date, e.text))];
        row.extend(e.page.map(|page| {
            let open = match page {
                alerts::Page::Citizen(id) => Action::SelectCitizen(id),
                alerts::Page::Subject(who) => Action::OpenSubject(who),
            };
            (Some(open), "Open".to_string())
        }));
        row
    }));
    if rows.len() == before {
        rows.push(vec![(None, "No news".to_string())]);
    }
    rows
}

/// The settings panel: a row a setting, clicking it moves to the next value.
fn settings_rows(feel: &feel::Feel) -> Vec<PanelRow> {
    vec![
        vec![(None, "Settings (F11)".to_string())],
        vec![(
            Some(Action::NextZoomStep),
            format!("Zoom step: {}%", feel.zoom_step),
        )],
        vec![(
            Some(Action::NextTrackpad),
            format!("Trackpad: {} px a notch", feel.trackpad_pixels),
        )],
        vec![(Some(Action::KeysPage), "Keys".to_string())],
    ]
}

/// The auto fort panel: the presets, a row a part with its level buttons
/// and area, the advice, the pending list and what auto did, newest first.
fn auto_fort_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Auto fort (')".to_string())]];
    rows.push(
        sim::Preset::ALL
            .iter()
            .map(|&p| (Some(Action::AutoPreset(p)), p.name().to_string()))
            .collect(),
    );
    for part in sim::AutoPart::ALL {
        let level = world.auto_level(part);
        let mut row: PanelRow = vec![(
            None,
            format!(
                "{} (max {}/day)",
                part.name(),
                world.auto_caps(part).per_day
            ),
        )];
        for l in 0..=part.max_level() {
            let text = if l == level {
                format!("[{l}]")
            } else {
                l.to_string()
            };
            row.push((Some(Action::AutoLevel(part, l)), text));
        }
        row.push((Some(Action::AutoSetArea(part)), "Set area".to_string()));
        if world.auto_area(part).is_some() {
            row.push((Some(Action::AutoClearArea(part)), "Clear area".to_string()));
        }
        rows.push(row);
    }
    for a in world.auto_advice() {
        let text = format!("{}: {}", a.part.name(), a.label);
        rows.push(vec![(a.at.map(Action::Goto), text)]);
    }
    let pending = world.auto_pending();
    if !pending.is_empty() {
        rows.push(vec![
            (None, format!("Pending ({})", pending.len())),
            (Some(Action::AutoAcceptAll), "Accept all".to_string()),
        ]);
    }
    for p in pending {
        rows.push(vec![
            (
                p.at.map(Action::Goto),
                format!("{}: {}", p.part.name(), p.label),
            ),
            (Some(Action::AutoAccept(p.id)), "Accept".to_string()),
            (Some(Action::AutoReject(p.id)), "Reject".to_string()),
        ]);
    }
    for d in world.auto_log().take(10) {
        let mut row = vec![(
            d.at.map(Action::Goto),
            format!("auto: {}: {}", d.part.name().to_lowercase(), d.label),
        )];
        if d.can_undo() {
            row.push((Some(Action::AutoUndo(d.id)), "Undo".to_string()));
        }
        rows.push(row);
    }
    rows
}

/// The storyteller panel: difficulty and pause rows, the budget and the
/// last decisions, newest first.
fn storyteller_rows(world: &World) -> Vec<PanelRow> {
    let paused = if world.threats_paused() { "on" } else { "off" };
    let mut rows: Vec<PanelRow> = vec![
        vec![(None, "Storyteller".to_string())],
        vec![(
            Some(Action::CycleDifficulty),
            format!("Difficulty: {}", world.difficulty().name()),
        )],
        vec![(
            Some(Action::TogglePauseThreats),
            format!("Pause threats: {paused}"),
        )],
        vec![(None, format!("Threat budget: {}", world.threat_budget()))],
    ];
    if world.recovery_days_left() > 0 {
        rows.push(vec![(
            None,
            format!("Recovering: {} days left", world.recovery_days_left()),
        )]);
    }
    rows.extend(world.director_log().map(|l| vec![(None, l.to_string())]));
    rows
}

fn settings_lines(feel: &feel::Feel) -> Vec<(Option<Action>, String)> {
    settings_rows(feel)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

fn news_lines(watch: &alerts::Watch) -> Vec<(Option<Action>, String)> {
    news_rows(watch)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

/// The history reader's rows, each cell clicking through to its action.
fn history_rows(world: &World, view: &View) -> Vec<PanelRow> {
    let names = legends::names_of_world(world);
    view.legends
        .rows(&names, true)
        .into_iter()
        .map(|row| {
            let first = |i| i == 0;
            row.iter()
                .enumerate()
                .map(|(i, c)| (c.act.map(Action::History), c.spaced(first(i))))
                .collect()
        })
        .collect()
}

/// The colour of each cell of the history reader's rows.
fn history_tints(world: &World, view: &View) -> Vec<Vec<Option<Color>>> {
    let names = legends::names_of_world(world);
    view.legends
        .rows(&names, true)
        .iter()
        .map(|row| row.iter().map(|c| legends::tint(c.look)).collect())
        .collect()
}

/// The cell text for a labor a citizen holds at `level`, or does not.
fn work_cell_text(on: bool, level: u8) -> String {
    if on { level.to_string() } else { "-".into() }
}

const WORK_HEADS: [&str; 11] = [
    "Min", "Hau", "Bui", "Cra", "Woo", "Hun", "Far", "Tam", "Wri", "Smi", "Med",
];

/// Header, then a row for each citizen with name and a priority per labor.
fn work_rows(world: &World, attention: bool) -> Vec<PanelRow> {
    let mut head: PanelRow = vec![(None, "Work (F6)".to_string())];
    head.extend(WORK_HEADS.iter().map(|h| (None, h.to_string())));
    let mut rows = vec![head, vec![sort_cell(attention)]];
    for (id, c) in hud::sorted_citizens(world, attention) {
        let mut row: PanelRow =
            vec![(Some(Action::SelectCitizen(id)), hud::citizen_name(world, c))];
        for (labor, _) in LABORS {
            let text = work_cell_text(c.labors.contains(labor), c.priority(labor).level());
            let open = world.allowed_labors(id).contains(labor);
            row.push((open.then_some(Action::WorkCell(id, labor)), text));
        }
        rows.push(row);
    }
    rows
}

/// Raises the alert in the shelter picked, else the burrow the tools
/// paint, or lifts it when raised.
fn alert_command(world: &World, picked: Option<u32>) -> Option<Command> {
    let alert = world.alert();
    if alert.raised {
        return Some(Command::ReleaseAlert);
    }
    let shelter = alert
        .shelter
        .filter(|b| world.burrows().contains_key(b))
        .or(current_burrow(world, picked))?;
    Some(Command::RaiseAlert { shelter })
}

/// The alert controls: raise or lift, level, auto.
fn alert_rows(world: &World) -> Vec<PanelRow> {
    let alert = world.alert();
    let verb = if alert.raised { "Release" } else { "Raise" };
    let auto = if alert.auto { "on" } else { "off" };
    vec![vec![
        (Some(Action::ToggleAlert), format!("{verb} alert")),
        (
            Some(Action::CycleAlertLevel),
            format!("Level: {}", alert.level.name()),
        ),
        (Some(Action::ToggleAlertAuto), format!("Auto: {auto}")),
    ]]
}

/// The alert, new burrow, then each burrow with its size, a shelter
/// button and a remove button, then each citizen with the burrow they
/// are held to.
fn burrow_rows(world: &World, picked: Option<u32>, typed: Option<&str>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Burrows (F7)".to_string())]];
    rows.extend(alert_rows(world));
    rows.push(vec![(Some(Action::NewBurrow), "New burrow".to_string())]);
    let current = current_burrow(world, picked);
    for (&id, b) in world.burrows() {
        let mark = if current == Some(id) { "> " } else { "" };
        rows.push(vec![
            (
                Some(Action::PickBurrow(id)),
                format!("{mark}{}: {} tiles", world.district_name(id), b.tiles.len()),
            ),
            (
                Some(Action::PickShelter(id)),
                if world.alert().shelter == Some(id) {
                    "Shelter *".to_string()
                } else {
                    "Shelter".to_string()
                },
            ),
            (Some(Action::RemoveBurrow(id)), "Remove".to_string()),
        ]);
        if current == Some(id) {
            rows.extend(district_rows(world, id, typed));
        }
    }
    let mut all: Vec<_> = world.citizens().iter().collect();
    all.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in all {
        let held = c
            .burrow
            .map_or("no burrow".to_string(), |b| world.district_name(b));
        rows.push(vec![
            (Some(Action::SelectCitizen(id)), hud::citizen_name(world, c)),
            (Some(Action::CycleBurrow(id)), held),
        ]);
    }
    rows
}

/// The name field, housing, spare beds and member count of one district.
fn district_rows(world: &World, id: u32, typed: Option<&str>) -> Vec<PanelRow> {
    let Some(b) = world.burrows().get(&id) else {
        return Vec::new();
    };
    let name = typed.map_or_else(|| world.district_name(id), |t| format!("{t}_"));
    let housing = b.housing.as_ref().map_or("colony's", housing_name);
    let members = world
        .citizens()
        .iter()
        .filter(|(_, c)| c.burrow == Some(id))
        .count();
    vec![
        vec![(
            Some(Action::Edit(Field::BurrowName)),
            format!("Name: {name}"),
        )],
        vec![(
            Some(Action::District(District::Housing(id))),
            format!("Housing: {housing}"),
        )],
        vec![
            (None, format!("Spare beds {}", b.spare_beds)),
            (
                Some(Action::District(District::SpareDown(id))),
                "-".to_string(),
            ),
            (
                Some(Action::District(District::SpareUp(id))),
                "+".to_string(),
            ),
        ],
        vec![(None, format!("Members {members}"))],
    ]
}

/// The command a click on a district row makes.
fn district_command(world: &World, edit: District) -> Option<Command> {
    match edit {
        District::Housing(burrow) => {
            let now = world.burrows().get(&burrow)?.housing.as_ref();
            let next = match now {
                None => Some(0),
                Some(h) => Some(housing_index(h) + 1).filter(|&i| i < HOUSING.len()),
            };
            Some(Command::SetBurrowHousing {
                burrow,
                housing: next.map(|i| housing(HOUSING[i].0)),
            })
        }
        District::SpareUp(burrow) | District::SpareDown(burrow) => {
            let now = world.burrows().get(&burrow)?.spare_beds;
            let spare = if matches!(edit, District::SpareUp(_)) {
                now.saturating_add(1)
            } else {
                now.saturating_sub(1)
            };
            Some(Command::SetBurrowSpare { burrow, spare })
        }
    }
}

/// Each post with its holder and a remove button, then the citizens
/// to appoint to the post picked.
fn post_rows(world: &World, picked: Option<Post>) -> Vec<PanelRow> {
    let current = picked.unwrap_or(Post::ALL[0]);
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Posts (4)".to_string())]];
    for post in Post::ALL {
        let mark = if post == current { "> " } else { "" };
        let who = world
            .holder(post)
            .and_then(|id| world.citizens().get(id))
            .map_or("empty".to_string(), |c| hud::citizen_name(world, c));
        if !post.appointable() {
            let title = world.rank().title();
            rows.push(vec![(None, format!("{title}: {who}"))]);
            continue;
        }
        let mut row = vec![(
            Some(Action::PickPost(post)),
            format!("{mark}{}: {who}", post.name()),
        )];
        if world.has_post(post) {
            row.push((Some(Action::Dismiss(post)), "Remove".to_string()));
        }
        rows.push(row);
    }
    rows.extend(noble_rows(world));
    rows.extend(guild_rows(world));
    rows.push(vec![(None, format!("Appoint {}", current.name()))]);
    rows.push(vec![(None, current.unlocks().to_string())]);
    let mut all: Vec<_> = world
        .citizens()
        .iter()
        .filter(|(id, _)| world.can_appoint(*id) && world.post_of(*id) != Some(Post::Noble))
        .collect();
    all.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in all {
        let held = world
            .post_of(id)
            .map_or(String::new(), |p| format!(" ({})", p.name()));
        rows.push(vec![(
            Some(Action::Appoint(current, id)),
            format!("{}{held}", hud::citizen_name(world, c)),
        )]);
    }
    rows
}

/// Each crime, newest first, then the one picked with its evidence and
/// the verdicts open for it, each with what it does.
fn justice_rows(world: &World, picked: Option<u32>) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Justice (6)".to_string())]];
    let crimes = world.crimes();
    if crimes.is_empty() {
        rows.push(vec![(None, "No crimes".to_string())]);
    }
    let current = picked
        .filter(|&id| crimes.iter().any(|c| c.id == id))
        .or_else(|| crimes.last().map(|c| c.id));
    for c in crimes.iter().rev() {
        let mark = if current == Some(c.id) { "> " } else { "" };
        let who = if c.solved {
            c.culprit_name.as_str()
        } else {
            "unsolved"
        };
        rows.push(vec![(
            Some(Action::PickCrime(c.id)),
            format!(
                "{mark}Day {} {}: {who}, {}",
                c.tick / sim::DAY_TICKS + 1,
                c.kind.name(),
                crime_state(c)
            ),
        )]);
    }
    if let Some(c) = crimes.iter().find(|c| Some(c.id) == current) {
        rows.extend(crime_rows(world, c));
    }
    let mut held: Vec<_> = world
        .citizens()
        .iter()
        .filter_map(|(id, c)| c.jail.map(|j| (id, c, j)))
        .collect();
    held.sort_by_key(|(_, c, _)| c.arrived);
    for (id, c, j) in held {
        let days = j
            .until
            .saturating_sub(world.tick())
            .div_ceil(sim::DAY_TICKS);
        rows.push(vec![(
            Some(Action::SelectCitizen(id)),
            format!("Jailed: {}, {days} days left", hud::citizen_name(world, c)),
        )]);
    }
    rows
}

fn crime_state(c: &sim::Crime) -> String {
    match c.fate {
        Some(sim::Fate::Jailed(d)) => format!("jailed {d} days"),
        Some(sim::Fate::Exiled) => "exiled".to_string(),
        Some(sim::Fate::Pardoned) => "pardoned".to_string(),
        Some(sim::Fate::Gone) => "culprit gone".to_string(),
        None if c.solved => "awaiting your word".to_string(),
        None => "open".to_string(),
    }
}

/// Evidence and verdict buttons for one crime.
fn crime_rows(world: &World, c: &sim::Crime) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = Vec::new();
    if let Some(victim) = &c.victim {
        rows.push(vec![(None, format!("Victim: {victim}"))]);
    }
    rows.push(vec![(
        None,
        if c.witnesses.is_empty() {
            "Seen by no one".to_string()
        } else {
            format!("Seen by {}", c.witnesses.join(", "))
        },
    )]);
    if !c.solved {
        let line = if world.has_post(Post::Sheriff) {
            "The sheriff is investigating"
        } else {
            "Appoint a sheriff to name the culprit"
        };
        rows.push(vec![(None, line.to_string())]);
        return rows;
    }
    rows.push(vec![(None, format!("Culprit: {}", c.culprit_name))]);
    if !c.awaiting() {
        return rows;
    }
    let cells = world
        .citizens()
        .get(c.culprit)
        .map_or(0, |cit| world.free_cells(cit.pos).len());
    for days in sim::JAIL_CHOICES {
        rows.push(vec![
            (
                (cells > 0).then_some(Action::Sentence(c.id, sim::Verdict::Jail(days))),
                format!("Jail {days} days"),
            ),
            (
                None,
                format!("held in a cell, unhappy there; {cells} free cells"),
            ),
        ]);
    }
    rows.push(vec![
        (
            Some(Action::Sentence(c.id, sim::Verdict::Exile)),
            "Exile".to_string(),
        ),
        (None, "leaves the colony for good".to_string()),
    ]);
    rows.push(vec![
        (
            Some(Action::Sentence(c.id, sim::Verdict::Pardon)),
            "Pardon".to_string(),
        ),
        (None, "no punishment, the matter is closed".to_string()),
    ]);
    rows
}

/// The trade screen: their goods at the left, yours at the right, each
/// with its value, then the offer and the buttons.
fn trade_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Trade (5)".to_string())]];
    let Some(visit) = world.visit() else {
        rows.push(vec![(None, "No caravan at the depot".to_string())]);
        return rows;
    };
    let map = world.world_map();
    let town = &map.settlements[usize::from(visit.party.from)].name;
    rows.push(vec![(
        None,
        format!("Caravan from {town}, {} days left", visit.days_left),
    )]);
    if let Some(ask) = request_line(world, visit.party.from) {
        rows.push(vec![(None, format!("{town} {}", ask.to_lowercase()))]);
    }
    let Some(broker) = world
        .holder(Post::Broker)
        .and_then(|id| world.citizens().get(id))
    else {
        rows.push(vec![(None, "Appoint a broker to trade".to_string())]);
        return rows;
    };
    rows.push(vec![(
        None,
        format!(
            "Broker {}: presence {}, {}% off",
            hud::citizen_name(world, broker),
            broker.mind.attribute(sim::Attribute::Presence),
            world.broker_edge()
        ),
    )]);
    rows.push(vec![
        (None, "Their goods".to_string()),
        (None, "Your goods".to_string()),
    ]);
    let theirs: Vec<PanelLine> = visit
        .goods
        .iter()
        .map(|&(m, n)| {
            let left = n - sim_amount(&visit.ask, m);
            (
                Some(Action::TradeLot(sim::TradeSide::Ask, m, true)),
                goods_line(m, u32::from(left)),
            )
        })
        .collect();
    let mine: Vec<PanelLine> = world
        .trade_stock()
        .into_iter()
        .map(|(m, n)| {
            let left = n.saturating_sub(u32::from(sim_amount(&visit.give, m)));
            (
                Some(Action::TradeLot(sim::TradeSide::Give, m, true)),
                if world.export_banned(m) {
                    format!("{} (banned: fails the demand)", goods_line(m, left))
                } else {
                    goods_line(m, left)
                },
            )
        })
        .collect();
    for i in 0..theirs.len().max(mine.len()) {
        let blank = || (None, String::new());
        rows.push(vec![
            theirs.get(i).cloned().unwrap_or_else(blank),
            mine.get(i).cloned().unwrap_or_else(blank),
        ]);
    }
    rows.push(vec![(None, "Offer".to_string())]);
    for (side, list, word) in [
        (sim::TradeSide::Ask, &visit.ask, "Ask"),
        (sim::TradeSide::Give, &visit.give, "Give"),
    ] {
        for &(m, n) in list {
            rows.push(vec![(
                Some(Action::TradeLot(side, m, false)),
                format!("{word} {}", goods_line(m, u32::from(n))),
            )]);
        }
    }
    rows.push(vec![(
        None,
        format!(
            "You give {}, they ask {}",
            visit.give_value(),
            world.trade_price()
        ),
    )]);
    let accept = match world.trade_blocked() {
        None => (Some(Action::TradeAccept), "Accept".to_string()),
        Some(why) => (None, format!("Accept ({why})")),
    };
    rows.push(vec![
        accept,
        (Some(Action::TradeClear), "Clear".to_string()),
    ]);
    rows
}

/// A material, its units and what they are worth.
fn goods_line(material: sim::MaterialId, units: u32) -> String {
    format!(
        "{} {units} ({})",
        render::material_name(material),
        u64::from(units) * sim::unit_value(material)
    )
}

fn sim_amount(list: &[(sim::MaterialId, u16)], material: sim::MaterialId) -> u16 {
    list.iter()
        .find(|(m, _)| *m == material)
        .map_or(0, |&(_, n)| n)
}

fn rows_as_lines(rows: Vec<PanelRow>) -> Vec<PanelLine> {
    rows.into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

/// The rank, the noble's demand with what failing costs and when, and
/// the policy toggle.
fn noble_rows(world: &World) -> Vec<PanelRow> {
    let rank = world.rank();
    let mut rows: Vec<PanelRow> = vec![vec![(None, hud::rank_line(world))]];
    if let Some(d) = world.demand() {
        rows.push(vec![(None, hud::demand_line(world, d))]);
        rows.push(vec![(None, hud::demand_cost(world, d))]);
        rows.push(vec![(Some(Action::RefuseDemand), "Refuse".to_string())]);
    } else if world.noble().is_some() {
        rows.push(vec![(
            None,
            format!("The {} asks nothing now", rank.title()),
        )]);
    }
    let on = if world.allows_bans() { "yes" } else { "no" };
    rows.push(vec![(
        Some(Action::ToggleBans),
        format!("Allow export bans: {on}"),
    )]);
    rows
}

/// Each guild with its demand and what failing costs, then its members
/// to click.
fn guild_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = Vec::new();
    for g in world.guilds() {
        rows.push(vec![(None, hud::guild_line(world, g))]);
        if let Some(cost) = hud::guild_cost(g) {
            rows.push(vec![(None, cost)]);
        }
        for chunk in g.members.chunks(3) {
            rows.push(
                chunk
                    .iter()
                    .filter_map(|&id| Some((id, world.citizens().get(id)?)))
                    .map(|(id, c)| (Some(Action::SelectCitizen(id)), hud::citizen_name(world, c)))
                    .collect(),
            );
        }
    }
    rows
}

fn post_lines(world: &World) -> Vec<(Option<Action>, String)> {
    post_rows(world, None)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

/// The burrow the tools paint: the one picked, else the newest.
fn current_burrow(world: &World, picked: Option<u32>) -> Option<u32> {
    picked
        .filter(|b| world.burrows().contains_key(b))
        .or_else(|| world.burrows().keys().next_back().copied())
}

fn burrow_lines(world: &World) -> Vec<(Option<Action>, String)> {
    burrow_rows(world, None, None)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

fn work_lines(world: &World) -> Vec<(Option<Action>, String)> {
    work_rows(world, false)
        .into_iter()
        .map(|row| row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "))
        .map(|l| (None, l))
        .collect()
}

/// Off goes to priority 1, a number to the next, and 7 to off.
fn work_cell_command(world: &World, citizen: CitizenId, labor: Labors) -> Option<Command> {
    let c = world.citizens().get(citizen)?;
    if !world.allowed_labors(citizen).contains(labor) {
        return None;
    }
    if !c.labors.contains(labor) {
        return Some(Command::SetLaborPriority {
            citizen,
            labor,
            priority: Priority::HIGHEST,
        });
    }
    let level = c.priority(labor).level();
    if level == Priority::LOWEST.level() {
        return Some(Command::SetLabors {
            citizen,
            labors: c.labors.toggle(labor),
        });
    }
    Some(Command::SetLaborPriority {
        citizen,
        labor,
        priority: Priority::new(level + 1),
    })
}

/// Keeps the burrow the tools paint real: the one picked while it exists,
/// else the newest, else none.
fn keep_burrow(sim: Res<Sim>, mut view: ResMut<View>) {
    view.roles.keep_bulk(&sim.world);
    let now = current_burrow(&sim.world, view.burrow);
    if view.burrow != now {
        view.burrow = now;
    }
}

/// Opens the trade panel the moment a caravan can be traded with.
fn open_trade(sim: Res<Sim>, mut view: ResMut<View>, mut was: Local<bool>) {
    let now = sim.world.trade_open();
    if now && !*was {
        view.panel = Some(Panel::Trade);
    }
    *was = now;
}

/// The history's own place and the panel's scrollbar, kept the same.
fn history_scroll(
    sim: Res<Sim>,
    mut view: ResMut<View>,
    mut list: Query<&mut scroll::Scroll, With<SideList>>,
    mut last: Local<usize>,
) {
    let Ok(mut list) = list.single_mut() else {
        return;
    };
    if view.panel != Some(Panel::History) || view.site_page.is_some() || list.measured {
        return;
    }
    let names = legends::names_of_world(&sim.world);
    legends::sync(&mut list, &mut view.legends, &names, true, &mut last);
}

/// Reads the world for the Needs panel while it is open, not every frame.
fn refresh_needs(sim: Res<Sim>, mut view: ResMut<View>) {
    if view.panel != Some(Panel::Needs) {
        return;
    }
    let tick = sim.world.tick();
    if view.needs.as_ref().is_none_or(|s| s.stale(tick)) {
        view.needs = Some(planner::Snapshot::take(&sim.world));
    }
}

/// Rebuilds the side panel when what it says changes. The list keeps its
/// place through that, and starts at the top when the title line changes.
#[allow(clippy::type_complexity)]
fn side_panel(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut shown: Local<(Option<Entity>, Vec<PanelRow>, Vec<Vec<Option<Color>>>)>,
    mut panel: Query<&mut Node, With<SidePanel>>,
    mut list: Query<(Entity, &mut scroll::Scroll, &mut ScrollPosition), With<SideList>>,
) {
    let (Ok(mut node), Ok((entity, mut bar, mut position))) =
        (panel.single_mut(), list.single_mut())
    else {
        return;
    };
    let now = side_rows(&sim, &view);
    let reading = view.panel == Some(Panel::History) && view.site_page.is_none();
    if reading == bar.measured {
        *bar = if reading {
            legends::row_scroll()
        } else {
            scroll::Scroll::pixels()
        };
        position.0 = Vec2::ZERO;
    }
    let title = |rows: &[PanelRow]| rows.first().and_then(|r| r.first()).map(|c| c.1.clone());
    if title(&now) != title(&shown.1) {
        bar.bar.move_to(0.0);
    }
    let width = Val::Px(PANEL_WIDTH);
    if node.width != width {
        node.width = width;
    }
    let display = if now.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    let tints = if reading {
        history_tints(&sim.world, &view)
    } else if view.panel == Some(Panel::Needs) && view.site_page.is_none() {
        planner::tints(view.needs.as_ref())
    } else {
        Vec::new()
    };
    if shown.0 == Some(entity) && shown.1 == now && shown.2 == tints {
        return;
    }
    commands.entity(entity).despawn_related::<Children>();
    for (i, row) in now.iter().enumerate() {
        let cells: Vec<Entity> = row
            .iter()
            .enumerate()
            .map(|(j, (action, line))| {
                let tint = tints.get(i).and_then(|r| r.get(j)).copied().flatten();
                let text = (
                    Text::new(line.clone()),
                    TextFont {
                        font_size: FontSize::Px(if i == 0 { 15.0 } else { 14.0 }),
                        ..default()
                    },
                    TextColor(tint.unwrap_or(Color::WHITE)),
                );
                let width = if row.len() > 1 && !reading {
                    Val::Px(if j == 0 {
                        190.0f32.max(line.len() as f32 * 9.0 + 16.0)
                    } else {
                        38.0f32.max(line.len() as f32 * 9.0 + 16.0)
                    })
                } else {
                    Val::Auto
                };
                match action {
                    Some(action) => commands
                        .spawn((
                            Hovered::default(),
                            Node {
                                padding: UiRect::axes(
                                    Val::Px(if reading { 3.0 } else { 8.0 }),
                                    Val::Px(3.0),
                                ),
                                width,
                                ..default()
                            },
                            BackgroundColor(button_color(false, false)),
                            UiButton(*action),
                        ))
                        .with_child(text)
                        .id(),
                    None => commands.spawn((Node { width, ..default() }, text)).id(),
                }
            })
            .collect();
        let line = commands
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: if reading {
                    FlexWrap::Wrap
                } else {
                    FlexWrap::NoWrap
                },
                ..default()
            })
            .add_children(&cells)
            .id();
        commands.entity(entity).add_child(line);
    }
    *shown = (Some(entity), now, tints);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Rng;

    #[test]
    fn every_buildable_piece_costs_only_build_materials() {
        for piece in PIECES {
            for part in piece.cost() {
                for m in part.materials {
                    assert!(
                        sim::BUILD_MATERIALS.contains(m),
                        "{piece:?} costs material {m:?}, which sites cannot hold"
                    );
                }
            }
        }
    }
    #[test]
    fn a_site_colony_camps_on_its_own_ground() {
        let atlas = sim::Atlas::generate(5, 65);
        let hills = (0..65)
            .flat_map(|y| (0..65).map(move |x| (x, y)))
            .find(|&(x, y)| atlas.get(x, y).biome == sim::Biome::Hills)
            .expect("hills in world 5");
        let ground = atlas.ground(hills.0, hills.1, AREA, DEPTH);
        let plan = founding::Plan::standard(&atlas.people, atlas.site_seed(hills.0, hills.1));
        let sim = site_sim(&atlas, hills, AREA, &plan);
        let start = ground.start;
        let at: Vec<Pos> = sim.world.citizens().iter().map(|(_, c)| c.pos).collect();
        assert_eq!(at.len(), START_CITIZENS as usize);
        assert!(
            at.iter().all(|p| p.y == start.y && p.z == start.z),
            "{at:?}"
        );
        assert_eq!(sim.world.stock(material::FOOD), u32::from(START_SUPPLIES));
        assert_eq!(sim.world.trees().len(), ground.trees.len());
        assert_eq!(sim.world.animals().len(), ground.animals.len());
        assert_eq!(sim.surface, surface(&ground.map));
        assert_ne!(
            sim.surface, SURFACE,
            "hills ground is not the flat test map"
        );
    }

    #[test]
    fn the_world_panel_lists_factions_by_their_nearest_town() {
        let atlas = sim::Atlas::generate(5, 65);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let nearest = |map: &sim::WorldMap, f: &sim::Faction| {
            f.towns
                .iter()
                .filter_map(|&t| map.days_away[usize::from(t)])
                .min()
                .unwrap_or(u32::MAX)
        };
        let site = (0..atlas.size * atlas.size)
            .map(|i| (i % atlas.size, i / atlas.size))
            .filter(|&(x, y)| atlas.can_settle(x, y))
            .find(|&s| {
                let map = sim::WorldMap::new(&atlas, s);
                let d: Vec<u32> = map.factions.iter().map(|f| nearest(&map, f)).collect();
                d.windows(2).any(|w| w[0] > w[1])
            })
            .expect("a site nearer a later faction");
        let sim = site_sim(&atlas, site, AREA, &plan);
        let map = sim.world.world_map();
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let near = |f: &sim::Faction| {
            f.towns
                .iter()
                .filter(|&&t| known.place(t))
                .filter_map(|&t| map.days_away[usize::from(t)])
                .min()
                .unwrap_or(u32::MAX)
        };
        let mut want: Vec<(usize, &sim::Faction)> = map
            .factions
            .iter()
            .enumerate()
            .filter(|&(f, _)| known.realm(f as sim::FactionId))
            .collect();
        want.sort_by_key(|&(_, f)| near(f));
        let heads: Vec<String> = panel_lines(&sim, Panel::World)
            .into_iter()
            .filter(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .map(|(_, l)| l)
            .collect();
        assert!(!heads.is_empty());
        assert_eq!(heads.len(), want.len());
        for (head, (_, f)) in heads.iter().zip(want) {
            assert!(head.starts_with(&format!("{}:", f.name)), "{head}");
        }
    }

    #[test]
    fn the_world_panel_shows_each_ruler_and_lists_warrens_under_goblin_factions() {
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let sim = site_sim(&atlas, site, AREA, &plan);
        let lines: Vec<String> = panel_lines(&sim, Panel::World)
            .into_iter()
            .map(|(_, l)| l)
            .collect();
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let mut shown = 0;
        for (f, faction) in atlas.factions.iter().enumerate() {
            let ruler = atlas.people.get(faction.ruler.unwrap());
            let head = lines
                .iter()
                .find(|l| l.starts_with(&format!("{}:", faction.name)));
            if !known.realm(f as sim::FactionId) {
                assert!(head.is_none(), "an unheard realm is not listed");
                continue;
            }
            shown += 1;
            let head = head.unwrap();
            assert!(
                head.contains(&format!(", ruled by {}", ruler.name())),
                "{head}"
            );
            assert_eq!(head.ends_with(", a demon"), ruler.demon, "{head}");
            let noun = if faction.is_warren() {
                "warren"
            } else {
                "town"
            };
            assert!(head.contains(&format!(" {noun}")), "{head}");
        }
        assert!(shown > 0);
        for (i, warren) in atlas.settlements.iter().enumerate() {
            if warren.kind != sim::SettlementKind::Warren {
                continue;
            }
            let listed = lines
                .iter()
                .any(|l| l.starts_with(&format!("  Warren of {}:", warren.name)));
            let in_a_realm = atlas.factions[usize::from(warren.faction)]
                .towns
                .contains(&(i as sim::SettlementId));
            let heard =
                known.place(i as sim::SettlementId) && known.realm(warren.faction) && in_a_realm;
            assert_eq!(listed, heard, "{}", warren.name);
        }
    }

    #[test]
    fn the_world_panel_lists_towns_nearest_first() {
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let sim = site_sim(&atlas, site, AREA, &plan);
        let lines = panel_lines(&sim, Panel::World);
        assert_eq!(lines[0].1, "World (F4)");
        let map = sim.world.world_map();
        // Only the realms and towns the colony has heard of are listed, and
        // a town the history ruined belongs to no realm.
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let heard = |f: usize| known.realm(f as sim::FactionId);
        let shown = |f: usize| -> Vec<sim::SettlementId> {
            map.factions[f]
                .towns
                .iter()
                .copied()
                .filter(|&t| known.place(t))
                .collect()
        };
        let realms = (0..map.factions.len()).filter(|&f| heard(f)).count();
        let held: usize = (0..map.factions.len())
            .filter(|&f| heard(f))
            .map(|f| shown(f).len())
            .sum();
        assert!(realms > 0 && held > 0);
        assert!(held < atlas.settlements.len());
        let listed = lines
            .iter()
            .filter(|(a, _)| {
                matches!(
                    a,
                    Some(Action::Page(
                        hud::WorldPage::Faction(_) | hud::WorldPage::Town(_)
                    ))
                )
            })
            .count();
        assert_eq!(listed, held + realms);
        let first = lines
            .iter()
            .position(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .unwrap();
        let (i, town) = (0..atlas.settlements.len())
            .filter(|&i| heard(usize::from(atlas.settlements[i].faction)))
            .filter(|&i| known.place(i as sim::SettlementId))
            .filter_map(|i| map.days_away[i].map(|d| (d, i)))
            .min()
            .map(|(_, i)| (i, &atlas.settlements[i]))
            .unwrap();
        let days = map.days_away[i].unwrap();
        let living = sim
            .world
            .people()
            .living_at(sim::Home::Town(i as sim::SettlementId));
        assert!(living > 0);
        let f = usize::from(town.faction);
        let faction = &atlas.factions[f];
        let from_there = plan
            .founders
            .iter()
            .filter(|&&p| {
                matches!(atlas.people.get(p).home,
                    sim::Home::Town(t) if atlas.settlements[usize::from(t)].faction == town.faction)
            })
            .count() as i8;
        let standing = (from_there * sim::FOUNDER_GOODWILL).min(sim::MOST_GOODWILL);
        assert_eq!(sim.world.world_map().standing[f], standing);
        let n = shown(f).len();
        assert_eq!(
            lines[first].1,
            format!(
                "{}: {}, {n} town{}, ruled by {}",
                faction.name,
                sim::standing(standing),
                if n == 1 { "" } else { "s" },
                atlas.people.get(faction.ruler.unwrap()).name()
            )
        );
        assert_eq!(
            lines[first + 1].1,
            format!(
                "  Town of {}: {} day{} {}, {living} living",
                town.name,
                days,
                if days == 1 { "" } else { "s" },
                sim::direction(site, (town.x, town.y))
            )
        );
        let bare = new_sim(1, AREA);
        assert_eq!(
            panel_lines(&bare, Panel::World)[1].1,
            "This colony has no map of the world"
        );
        assert!(hud::date_label(&bare.world).starts_with("Spring 1, Year "));
    }

    fn world_sim() -> Sim {
        world_sim_seeded(5)
    }

    fn world_sim_seeded(seed: u64) -> Sim {
        let atlas = sim::Atlas::generate(seed, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        site_sim(&atlas, site, AREA, &plan)
    }

    /// The first town the colony can walk to.
    fn near_town(sim: &Sim) -> sim::SettlementId {
        let map = sim.world.world_map();
        (0..map.settlements.len() as sim::SettlementId)
            .find(|&t| map.days_away[usize::from(t)].is_some())
            .unwrap()
    }

    #[test]
    fn faction_and_town_rows_open_pages_and_esc_goes_back_to_the_list() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let lines = shown_lines(&sim, &view, Panel::World);
        let faction_row = lines
            .iter()
            .find(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .unwrap();
        let town_row = lines
            .iter()
            .find(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Town(_)))))
            .unwrap();
        let Some(Action::Page(hud::WorldPage::Town(t))) = town_row.0 else {
            unreachable!()
        };
        dispatch(&mut view, &mut sim, town_row.0.unwrap());
        let page = shown_lines(&sim, &view, Panel::World);
        let town = &sim.world.world_map().settlements[usize::from(t)];
        assert_eq!(page[0].1, format!("Town of {}", town.name));
        assert!(page.iter().any(|(_, l)| l.ends_with(" living")));
        assert_eq!(
            page.last().unwrap(),
            &(Some(Action::Back), "Back".to_string())
        );
        assert!(page.iter().any(|(a, _)| *a == Some(Action::SendEnvoy)));
        let sideways = page
            .iter()
            .find_map(|(a, _)| match a {
                Some(Action::Page(hud::WorldPage::Faction(f))) => Some(*f),
                _ => None,
            })
            .expect("a link to the faction");
        dispatch(
            &mut view,
            &mut sim,
            Action::Page(hud::WorldPage::Faction(sideways)),
        );
        let page = shown_lines(&sim, &view, Panel::World);
        assert_eq!(
            page[0].1,
            sim.world.world_map().factions[usize::from(sideways)].name
        );
        assert!(page.iter().any(|(_, l)| l == "No treaties"));
        assert!(page.iter().any(|(_, l)| l.starts_with("  Town of ")));
        assert!(faction_row.1.contains(&page[0].1));
        view.act(Action::Back);
        assert_eq!(view.world_page, None);
        assert_eq!(view.panel, Some(Panel::World));
        assert_eq!(shown_lines(&sim, &view, Panel::World)[0].1, "World (F4)");
        view.act(Action::Back);
        assert_eq!(view.panel, None);
    }

    #[test]
    fn a_faction_page_reached_by_clicking_shows_how_many_traps_it_knows() {
        let mut sim = world_sim();
        let at = |x| sim::Pos::new(x, 5, 5);
        sim.world.teach_trap_for_tests(0, at(1));
        sim.world.teach_trap_for_tests(0, at(2));
        sim.world.teach_trap_for_tests(1, at(3));
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let row = shown_lines(&sim, &view, Panel::World)
            .into_iter()
            .find_map(|(a, _)| match a {
                Some(Action::Page(hud::WorldPage::Faction(0))) => a,
                _ => None,
            })
            .expect("a clickable row for the first faction");
        dispatch(&mut view, &mut sim, row);
        let page = shown_lines(&sim, &view, Panel::World);
        assert!(page.iter().any(|(_, l)| l == "Traps known: 2"), "{page:?}");
        assert!(page.iter().all(|(_, l)| !l.contains("5, 5")), "no tiles");
    }

    #[test]
    fn a_faction_page_shows_its_treaties_with_the_time_left() {
        let mut sim = world_sim();
        let mut map = sim.world.world_map().clone();
        map.sign(0, TreatyKind::Trade, 7 * sim::DAY_TICKS + sim.world.tick());
        sim.world.set_world_map(map);
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        view.act(Action::Page(hud::WorldPage::Faction(0)));
        let page = shown_lines(&sim, &view, Panel::World);
        assert!(
            page.iter().any(|(_, l)| l == "Trade: 7 days left"),
            "{page:?}"
        );
    }

    #[test]
    fn send_envoy_says_why_it_cannot_and_sends_when_it_can() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let t = near_town(&sim);
        view.act(Action::Page(hud::WorldPage::Town(t)));
        let send = |sim: &Sim, view: &View| {
            shown_lines(sim, view, Panel::World)
                .into_iter()
                .find(|(_, l)| l.starts_with("Send envoy"))
                .unwrap()
        };
        assert_eq!(
            send(&sim, &view),
            (Some(Action::SendEnvoy), "Send envoy".into())
        );
        view.act(Action::CycleOffer);
        assert_eq!(view.offer, TreatyKind::Migration);
        let before = sim.world.citizens().len();
        dispatch(&mut view, &mut sim, Action::SendEnvoy);
        sim.world.apply_pending();
        sim.world.step();
        assert_eq!(sim.world.citizens().len(), before);
        assert!(sim.world.parties().is_empty());
        for _ in 0..20_000 {
            if !sim.world.parties().is_empty() {
                break;
            }
            sim.world.step();
        }
        assert_eq!(sim.world.citizens().len(), before - 1);
        let party = &sim.world.parties()[0];
        assert_eq!(party.purpose, sim::Purpose::Envoy);
        assert_eq!(party.treaty, Some(TreatyKind::Migration));
        let mut map = sim.world.world_map().clone();
        map.days_away[usize::from(t)] = None;
        sim.world.set_world_map(map);
        assert_eq!(send(&sim, &view), (None, "Send envoy: Across water".into()));
    }

    #[test]
    fn every_envoy_action_is_a_clickable_line() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let list = shown_lines(&sim, &view, Panel::World);
        assert!(
            list.iter()
                .any(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_))))),
            "a faction row opens its page"
        );
        let t = near_town(&sim);
        assert!(
            list.iter()
                .any(|(a, _)| *a == Some(Action::Page(hud::WorldPage::Town(t)))),
            "a town row opens its page"
        );
        view.act(Action::Page(hud::WorldPage::Town(t)));
        let page = shown_lines(&sim, &view, Panel::World);
        for (label, action) in [
            ("Offer", Action::CycleOffer),
            ("Envoy", Action::CycleEnvoy),
            ("Send envoy", Action::SendEnvoy),
            ("Back", Action::Back),
        ] {
            assert!(
                page.iter()
                    .any(|(a, l)| *a == Some(action) && l.starts_with(label)),
                "{label} is a button: {page:?}"
            );
        }
        assert!(
            page.iter()
                .any(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_))))),
            "the faction row opens its page"
        );
        dispatch(&mut view, &mut sim, Action::Back);
        assert!(view.world_page.is_none());
    }

    #[test]
    fn the_envoy_button_cycles_through_adults() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        view.act(Action::Page(hud::WorldPage::Town(near_town(&sim))));
        let adults = View::adults(&sim.world);
        assert!(adults.len() >= 2);
        let first = view.picked_envoy(&sim.world).unwrap();
        dispatch(&mut view, &mut sim, Action::CycleEnvoy);
        assert_ne!(view.envoy, Some(first));
        assert!(adults.contains(&view.envoy.unwrap()));
    }

    #[test]
    fn a_colony_is_founded_with_the_plan_and_the_world_register() {
        use founding::Supply;
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let mut plan = founding::Plan::standard(&atlas.people, 3);
        plan.founders.truncate(4);
        for (i, supply) in Supply::ALL.into_iter().enumerate() {
            plan.amounts[i] = match supply {
                Supply::Goods(_) => 30,
                Supply::Item(_) => 2,
                Supply::Tame(_) => 1,
            };
        }
        let sim = site_sim(&atlas, site, AREA, &plan);
        let world = &sim.world;
        assert_eq!(world.people().len(), atlas.people.len());
        assert_eq!(world.year(), atlas.people.year);
        for id in 0..atlas.people.len() as sim::PersonId {
            let mut expected = atlas.people.get(id).clone();
            if plan.founders.contains(&id) {
                expected.home = sim::Home::Colony;
                expected.allegiance = sim::Allegiance::Colony;
            }
            assert_eq!(world.people().get(id), &expected);
        }
        let mut map = sim::WorldMap::new(&atlas, site);
        map.welcome(plan.founders.iter().map(|&p| atlas.people.get(p).home));
        assert_eq!(world.world_map(), &map);
        assert_ne!(map.standing, vec![0; map.factions.len()]);
        let mut people: Vec<_> = world.citizens().iter().map(|(_, c)| c.person).collect();
        people.sort();
        let mut want: Vec<_> = plan.founders.iter().copied().map(Some).collect();
        want.sort();
        assert_eq!(people, want);
        for m in [
            material::WOOD,
            material::STONE,
            material::METAL,
            material::DIMCAP_SEED,
        ] {
            assert_eq!(world.stock(m), 30, "{}", render::material_name(m));
        }
        let picks = world
            .items()
            .iter()
            .filter(|(_, i)| i.kind == sim::ItemKind::Pick);
        assert_eq!(picks.count(), 2);
        assert_eq!(world.items().len(), 4);
        let tame: Vec<_> = world.animals().iter().filter(|(_, a)| a.tame()).collect();
        assert_eq!(tame.len(), 3);
    }

    #[test]
    fn a_click_picks_the_nearest_creature_within_reach() {
        let drawn = [(1, Vec2::new(0.0, 0.0)), (2, Vec2::new(10.0, 0.0))];
        assert_eq!(nearest(Vec2::new(6.0, 0.0), drawn.into_iter()), Some(2));
        assert_eq!(nearest(Vec2::new(4.0, 1.0), drawn.into_iter()), Some(1));
        assert_eq!(nearest(Vec2::new(40.0, 0.0), drawn.into_iter()), None);
    }

    #[test]
    fn brush_line_has_no_gaps() {
        let stroke = line(Pos::new(0, 0, 3), Pos::new(5, 2, 3));
        assert_eq!(stroke.len(), 6);
        assert_eq!(stroke.first(), Some(&Pos::new(0, 0, 3)));
        assert_eq!(stroke.last(), Some(&Pos::new(5, 2, 3)));
        assert!(stroke.windows(2).all(|w| w[0].touches_horizontally(w[1])));
        assert_eq!(
            line(Pos::new(2, 2, 0), Pos::new(2, 2, 4)),
            vec![Pos::new(2, 2, 4)]
        );
    }

    #[test]
    fn typed_levels_clamp_onto_the_map() {
        assert_eq!(parse_level(" 12 ", 32), Some(12));
        assert_eq!(parse_level("-4", 32), Some(0));
        assert_eq!(parse_level("99", 32), Some(31));
        assert_eq!(parse_level("", 32), None);
    }

    #[test]
    fn typed_zoom_is_a_percent() {
        assert_eq!(parse_zoom("200"), Some(0.5));
        assert_eq!(parse_zoom("50%"), Some(2.0));
        assert_eq!(parse_zoom("1"), Some(MAX_ZOOM));
        assert_eq!(parse_zoom("0"), None);
        assert_eq!(parse_zoom("abc"), None);
        assert_eq!(zoom_percent(0.5), 200.0);
    }

    #[test]
    fn a_work_cell_cycles_off_then_one_to_seven_then_off() {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        w.apply_pending();
        let id = w.citizens().iter().next().unwrap().0;
        let step = |w: &mut World| {
            let c = work_cell_command(w, id, Labors::MINING).unwrap();
            w.submit(c);
            w.apply_pending();
            let c = w.citizens().get(id).unwrap();
            (
                c.labors.contains(Labors::MINING),
                c.priority(Labors::MINING).level(),
            )
        };
        assert_eq!(step(&mut w), (true, 5));
        for level in 6..=7 {
            assert_eq!(step(&mut w), (true, level));
        }
        assert!(!step(&mut w).0);
        assert_eq!(step(&mut w), (true, 1));
        let rows = work_rows(&w, false);
        assert_eq!(rows.len(), 3, "heads, the sort row, then one citizen");
        assert_eq!(rows[2].len(), 1 + LABORS.len());
    }

    #[test]
    fn the_work_grid_is_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Work))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Work));
        assert_eq!(view.panel, Some(Panel::Work));
        let rows = side_rows(&sim, &view);
        assert!(rows[1][0].0.is_some(), "the sort row is a button");
        let cell = rows[2][1].0.expect("an adult's labor cell is a button");
        dispatch(&mut view, &mut sim, cell);
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .priority(Labors::MINING)
                .level(),
            5
        );
    }

    fn history_sim() -> Sim {
        let atlas = sim::Atlas::generate(5, 65);
        let plan = founding::Plan::standard(&atlas.people, 3);
        site_sim(&atlas, (30, 30), AREA, &plan)
    }

    #[test]
    fn the_history_is_reachable_by_clicking_and_opens_names() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::History))
        );
        let mut sim = history_sim();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        assert_eq!(view.panel, Some(Panel::History));
        let rows = side_rows(&sim, &view);
        let click = |rows: &[PanelRow], want: &str| {
            rows.iter()
                .flatten()
                .find_map(|(a, t)| (t.trim() == want).then_some(*a)?)
                .unwrap_or_else(|| panic!("no {want} button"))
        };
        dispatch(&mut view, &mut sim, click(&rows, "Realms"));
        assert_eq!(view.legends.page(), legends::Page::Realms);
        let rows = side_rows(&sim, &view);
        let realm = rows[3][0].0.expect("a realm name is a button");
        dispatch(&mut view, &mut sim, realm);
        assert!(matches!(
            view.legends.page(),
            legends::Page::Of(sim::Subject::Realm(_))
        ));
        let colony = side_rows(&sim, &view);
        assert!(colony.iter().any(|r| r.iter().any(|c| c.0.is_some())));
        view.act(Action::Back);
        assert_eq!(view.legends.page(), legends::Page::Realms);
        assert_eq!(view.panel, Some(Panel::History), "back steps one page");
        view.act(Action::Back);
        assert_eq!(view.panel, None, "then the panel closes");
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        dispatch(&mut view, &mut sim, Action::History(legends::Act::Close));
        assert_eq!(view.panel, None, "Close is a button too");
    }

    #[test]
    fn the_history_key_is_f8_and_the_colony_page_lists_its_own_founding() {
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F8, Action::Panel(Panel::History)))
        );
        let mut sim = history_sim();
        for _ in 0..2 * sim::DAY_TICKS {
            sim.world.step();
        }
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        dispatch(
            &mut view,
            &mut sim,
            Action::History(legends::Act::Go(legends::Page::Of(sim::Subject::Colony))),
        );
        let lines: Vec<String> = side_rows(&sim, &view)
            .iter()
            .map(|r| r.iter().map(|c| c.1.as_str()).collect::<String>())
            .collect();
        assert!(lines.iter().any(|l| l.contains("founded")), "{lines:?}");
    }

    #[test]
    fn the_date_label_is_big_plain_ascii() {
        let sim = new_sim(1, AREA);
        let label = hud::date_label(&sim.world);
        assert!(label.is_ascii());
        assert_eq!(
            label,
            format!("Spring {}, Year {}", sim.world.day(), sim.world.year())
        );
        assert!(!hud::top_line(&sim, &test_view()).contains("year"));
    }

    #[test]
    fn pause_and_speed_buttons_are_in_the_top_bar_and_work() {
        let actions: Vec<_> = CLOCK_BUTTONS.iter().map(|b| b.0).collect();
        for want in [
            Action::TogglePause,
            Action::Speed(0),
            Action::Speed(1),
            Action::Speed(2),
        ] {
            assert!(actions.contains(&want));
        }
        let fields: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.0).collect();
        assert!(fields.contains(&Action::ZoomIn) && fields.contains(&Action::ZoomOut));
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(!sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        assert!(sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        assert!(!sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        dispatch(&mut view, &mut sim, Action::Speed(2));
        assert_eq!(sim.speed, 2);
        assert!(!sim.paused, "picking a speed resumes");
        dispatch(&mut view, &mut sim, Action::Speed(1));
        assert_eq!(sim.speed, 1);
    }

    #[test]
    fn zoom_buttons_queue_one_notch_each() {
        let mut view = test_view();
        view.act(Action::ZoomIn);
        view.act(Action::ZoomIn);
        view.act(Action::ZoomOut);
        assert_eq!(view.zoom_notches, 1.0);
        assert!(!view.active(Action::ZoomIn));
    }

    const STEP: f32 = 1.05;

    #[test]
    fn a_zoom_step_is_five_percent_and_keeps_the_pointer_tile_put() {
        let step = feel::Feel::default().step_factor();
        assert!((step - 1.05).abs() < 1e-6);
        let (scale, centre) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, 1.0, step);
        assert!((scale - 1.0 / STEP).abs() < 1e-6);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, _) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, -1.0, step);
        assert!((scale - STEP).abs() < 1e-6);

        let (centre, offset) = (Vec2::new(100.0, -50.0), Vec2::new(200.0, 80.0));
        let before = centre + offset * 1.0;
        let (scale, moved) = zoom_step(1.0, centre, offset, 2.0, step);
        assert!(scale < 1.0);
        let after = moved + offset * scale;
        assert!((before - after).length() < 1e-3, "{before} {after}");
        let (scale, moved) = zoom_step(1.0, centre, offset, -2.0, step);
        assert!(scale > 1.0);
        assert!((before - (moved + offset * scale)).length() < 1e-3);
    }

    #[test]
    fn zoom_is_clamped_and_stops_moving_at_the_limit() {
        let o = Vec2::new(50.0, 50.0);
        let (scale, centre) = zoom_step(MIN_ZOOM, Vec2::ZERO, o, 3.0, STEP);
        assert_eq!(scale, MIN_ZOOM);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, centre) = zoom_step(MAX_ZOOM, Vec2::ZERO, o, -3.0, STEP);
        assert_eq!(scale, MAX_ZOOM);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, _) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, 100.0, STEP);
        assert_eq!(scale, MIN_ZOOM);
    }

    #[test]
    fn mouse_lines_and_trackpad_pixels_both_make_notches() {
        let px = feel::Feel::default().trackpad_pixels as f32;
        assert_eq!(px, 40.0);
        assert_eq!(scroll_notches(1.0, MouseScrollUnit::Line, px), 1.0);
        assert_eq!(scroll_notches(-2.0, MouseScrollUnit::Line, px), -2.0);
        assert_eq!(scroll_notches(px, MouseScrollUnit::Pixel, px), 1.0);
        assert_eq!(scroll_notches(px / 4.0, MouseScrollUnit::Pixel, px), 0.25);
        assert_eq!(
            scroll_notches(5000.0, MouseScrollUnit::Pixel, px),
            MAX_NOTCHES_PER_FRAME
        );
        assert_eq!(
            scroll_notches(-50.0, MouseScrollUnit::Line, px),
            -MAX_NOTCHES_PER_FRAME
        );
        assert_eq!(
            scroll_notches(40.0, MouseScrollUnit::Pixel, 80.0),
            0.5,
            "a bigger setting is a slower trackpad"
        );
    }

    #[test]
    fn plus_and_minus_keys_zoom_by_a_notch_and_cancel_each_other() {
        assert_eq!(zoom_key_notches(true, false), 1.0);
        assert_eq!(zoom_key_notches(false, true), -1.0);
        assert_eq!(zoom_key_notches(true, true), 0.0);
        assert_eq!(zoom_key_notches(false, false), 0.0);
    }

    #[test]
    fn the_settings_panel_is_reachable_and_each_row_cycles_and_is_kept() {
        assert!(
            menu_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Settings))
        );
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F11, Action::Panel(Panel::Settings)))
        );
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let dir = std::env::temp_dir().join(format!("rl-settings-{}", std::process::id()));
        view.feel_dir = Some(dir.clone());
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Settings));
        assert_eq!(view.panel, Some(Panel::Settings));
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[0][0].1, "Settings (F11)");
        assert_eq!(rows[1][0].1, "Zoom step: 5%");
        assert_eq!(rows[2][0].1, "Trackpad: 40 px a notch");
        let click = rows[1][0].0.expect("zoom step is a button");
        dispatch(&mut view, &mut sim, click);
        assert_eq!(view.feel.zoom_step, 10);
        let click = rows[2][0].0.expect("trackpad is a button");
        dispatch(&mut view, &mut sim, click);
        assert_eq!(view.feel.trackpad_pixels, 80);
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[1][0].1, "Zoom step: 10%");
        assert_eq!(rows[2][0].1, "Trackpad: 80 px a notch");
        assert_eq!(feel::Feel::load(&dir), view.feel, "kept for next time");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_pointer_offset_is_from_the_centre_with_y_up() {
        let window = Vec2::new(800.0, 600.0);
        assert_eq!(pointer_offset(Vec2::new(400.0, 300.0), window), Vec2::ZERO);
        assert_eq!(
            pointer_offset(Vec2::new(500.0, 100.0), window),
            Vec2::new(100.0, 200.0)
        );
    }

    #[test]
    fn the_gather_zone_is_reachable_by_clicking_and_picks_ripe_berries() {
        assert_eq!(Tool::Gather(true).category(), Some(Category::Zones));
        assert_eq!(Tool::Gather(false).category(), Some(Category::Zones));
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let (bush, tree) = (Pos::new(8, 8, 10), Pos::new(9, 8, 10));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        for (at, kind) in [
            (bush, sim::PlantKind::Berrybush),
            (tree, sim::PlantKind::Apple),
        ] {
            sim.world.submit(Command::PlantWild {
                at,
                kind,
                grown: true,
            });
        }
        sim.world.submit(Command::AddGoods {
            at: Pos::new(3, 2, 10),
            material: material::FOOD,
            amount: 40,
        });
        sim.world.submit(Command::AddGoods {
            at: Pos::new(4, 2, 10),
            material: material::DRINK,
            amount: 40,
        });
        sim.world.apply_pending();
        let mut view = test_view();
        view.act(Action::Category(Category::Zones));
        view.act(Action::Pick(Tool::Gather(true)));
        assert_eq!(view.tool, Tool::Gather(true));
        let area = Area::new(Pos::new(7, 7, 10), Pos::new(10, 9, 10));
        sim.world
            .submit(view.command(area).expect("the order acts on a drag"));
        sim.world.apply_pending();
        assert!(sim.world.gather_zone().contains(&bush));
        assert!(sim.world.gather_zone().contains(&tree));
        let mut picked = false;
        while sim.world.tick() < 4 * 5_000 / 3 + 2_000 {
            sim.world.step();
            picked |= sim.world.stock(material::BERRIES) > 0;
        }
        let ripe = &sim.world.plants()[&bush];
        assert!(hud::plant_text(&sim.world, bush, ripe).contains("berry bush"));
        assert!(picked, "a citizen picked berries from the marked bush");
        let text = hud::plant_text(&sim.world, tree, &sim.world.plants()[&tree]);
        assert!(text.contains("apple tree"));
        while !sim.world.plants()[&tree].ripe {
            sim.world.step();
        }
        let text = hud::plant_text(&sim.world, tree, &sim.world.plants()[&tree]);
        assert!(
            text.contains("ripe") && text.contains("picked by climbing"),
            "{text}"
        );
        assert!(!text.contains("ladder"), "{text}");
        let mut up = String::new();
        while sim.world.season() == sim::Season::Summer && sim.world.stock(material::APPLES) == 0 {
            sim.world.step();
            for (id, c) in sim.world.citizens().iter() {
                if c.perch.is_some() {
                    up = hud::doing(&sim.world, id, c);
                }
            }
        }
        assert_eq!(up, "Up a tree");
        assert!(
            sim.world.stock(material::APPLES) > 0,
            "the apples were picked"
        );
        view.act(Action::Pick(Tool::Gather(false)));
        assert_eq!(view.tool, Tool::Gather(false));
        sim.world
            .submit(view.command(area).expect("acts on a drag"));
        sim.world.apply_pending();
        assert!(sim.world.gather_zone().is_empty());
    }

    #[test]
    fn squads_are_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Squads))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        for x in 0..2 {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(2 + x, 2, 10),
            });
        }
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Squads));
        assert_eq!(view.panel, Some(Panel::Squads));
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::New));
        sim.world.apply_pending();
        assert_eq!(sim.world.squads().len(), 1);
        view.squad = Some(0);
        let rows = side_rows(&sim, &view);
        let cells: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        for want in [
            Action::Squad(squads::Edit::Remove),
            Action::Squad(squads::Edit::EquipAll),
            Action::Squad(squads::Edit::Schedule(squads::Pick::Train)),
            Action::Squad(squads::Edit::ClearOrder),
            Action::Tool(Tool::Squad(squads::Aim::Order)),
            Action::Tool(Tool::Squad(squads::Aim::Station)),
            Action::Edit(Field::SquadName),
        ] {
            assert!(cells.contains(&want), "{want:?} is a button");
        }
        let id = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::Join(id)));
        sim.world.apply_pending();
        assert_eq!(sim.world.squad_of(id), Some(0));
        dispatch(
            &mut view,
            &mut sim,
            Action::Squad(squads::Edit::Schedule(squads::Pick::Train)),
        );
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].schedule, sim::Schedule::Train);
        view.act(Action::Tool(Tool::Squad(squads::Aim::Order)));
        let at = Pos::new(5, 5, 10);
        let order = view
            .command_in(Some(&sim.world), Area::single(at))
            .expect("the order tool acts on a click");
        sim.world.submit(order);
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].order, Some(sim::Order::Move(at)));
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::ClearOrder));
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].order, None);
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::Remove));
        sim.world.apply_pending();
        assert!(sim.world.squads().is_empty());
    }

    #[test]
    fn burrows_are_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Burrows))
        );
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Burrow(on)),
                "burrow tool {on} has a button"
            );
        }
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Burrows));
        assert_eq!(view.panel, Some(Panel::Burrows));
        let rows = side_rows(&sim, &view);
        let new = rows
            .iter()
            .flatten()
            .find_map(|(a, _)| a.filter(|&a| a == Action::NewBurrow))
            .expect("New burrow is a button");
        dispatch(&mut view, &mut sim, new);
        sim.world.apply_pending();
        assert_eq!(sim.world.burrows().len(), 1);
        view.burrow = current_burrow(&sim.world, view.burrow);
        assert_eq!(view.burrow, Some(0));
        view.act(Action::Tool(Tool::Burrow(true)));
        let area = Area::single(Pos::new(2, 2, 10));
        let paint = view.command(area).expect("the paint tool acts on a drag");
        sim.world.submit(paint);
        sim.world.apply_pending();
        assert_eq!(sim.world.burrows()[&0].tiles.len(), 1);
        let rows = side_rows(&sim, &view);
        let held = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::CycleBurrow(_)) => c.0,
                _ => None,
            })
            .expect("each citizen row is a button");
        dispatch(&mut view, &mut sim, held);
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(sim.world.citizens().get(id).unwrap().burrow, Some(0));
        let rows = side_rows(&sim, &view);
        let remove = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::RemoveBurrow(_)) => c.0,
                _ => None,
            })
            .expect("Remove is a button");
        dispatch(&mut view, &mut sim, remove);
        sim.world.apply_pending();
        assert!(sim.world.burrows().is_empty());
        assert_eq!(sim.world.citizens().get(id).unwrap().burrow, None);
    }

    #[test]
    fn the_fire_tools_are_buttons_and_light_and_put_out() {
        let area = Area::single(Pos::new(2, 2, 10));
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Fire(on)),
                "fire tool {on} has a button"
            );
            let mut view = test_view();
            view.act(Action::Tool(Tool::Fire(on)));
            assert_eq!(view.command(area), Some(Command::LightFire { area, on }));
        }
    }

    #[test]
    fn the_water_tools_are_buttons_and_pour_and_drain() {
        let area = Area::single(Pos::new(2, 2, 10));
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Water(on)),
                "water tool {on} has a button"
            );
            let mut view = test_view();
            view.act(Action::Tool(Tool::Water(on)));
            assert_eq!(view.command(area), Some(Command::PourWater { area, on }));
        }
    }

    #[test]
    fn no_two_bindings_share_a_key_and_modifier() {
        let mut seen = std::collections::BTreeSet::new();
        for &(when, key, ..) in &KEYS {
            assert!(seen.insert(format!("{when:?} {key:?}")), "{when:?} {key:?}");
        }
    }

    #[test]
    fn tool_buttons_carry_no_key_hints_whether_or_not_a_key_picks_them() {
        for &(tool, label) in CATEGORIES.iter().flat_map(|c| c.2.iter()) {
            let picks = |a: Action| a == Action::Tool(tool) || a == Action::Pick(tool);
            match KEYS.iter().find(|k| picks(k.2)) {
                Some(&(when, key, ..)) => {
                    let _ = (when, key);
                    assert!(!label.contains('('), "{label} carries a key hint");
                }
                None => assert!(!label.contains('('), "{label} names a key it lacks"),
            }
        }
    }

    #[test]
    fn every_tool_the_keys_reach_opens_its_category() {
        for &(_, _, action, _) in &KEYS {
            let (Action::Tool(_) | Action::Pick(_)) = action else {
                continue;
            };
            let mut view = test_view();
            for _ in 0..=PIECES.len() {
                view.act(action);
                assert!(
                    view.tool == Tool::Select || view.tool.category().is_some(),
                    "{:?} is on no toolbar row",
                    view.tool
                );
                assert_eq!(view.category, view.tool.category());
            }
        }
    }

    #[test]
    fn a_tool_button_picks_its_tool_where_the_key_cycles() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(BED)));
        view.act(Action::Pick(Tool::Build(BED)));
        assert_eq!(view.tool, Tool::Build(BED));
        view.act(Action::Tool(Tool::Build(BED)));
        assert_eq!(view.tool, Tool::Build(PIECES[1]));
    }

    #[test]
    fn options_show_only_while_the_tool_uses_them() {
        let world = new_sim(1, AREA).world;
        let mut view = test_view();
        let mine = Action::Pick(Tool::Dig(DigKind::Floor));
        assert!(!view.shown(&world, mine));
        assert!(!view.shown(&world, Action::PriorityCycle));
        view.act(Action::Category(Category::Dig));
        assert!(view.shown(&world, mine));
        assert!(!view.shown(&world, Action::Pick(Tool::Stamp)));

        view.act(mine);
        for a in [
            Action::PriorityCycle,
            Action::CycleSelect,
            Action::ToggleBlueprint,
            Action::ToggleBrush,
        ] {
            assert!(view.shown(&world, a), "{a:?}");
        }
        assert!(!view.shown(&world, Action::RotateStamp));
        assert!(!view.shown(&world, Action::CycleHousing));

        view.act(Action::Pick(Tool::Build(BED)));
        assert!(!view.shown(&world, Action::PriorityCycle));
        assert!(view.shown(&world, Action::ToggleBrush));

        view.act(Action::Tool(Tool::Stamp));
        assert!(view.shown(&world, Action::RotateStamp));
        assert!(view.shown(&world, Action::PriorityCycle));
        assert!(!view.shown(&world, Action::CycleSelect));
        assert!(!view.shown(&world, Action::ToggleBrush));

        view.act(Action::Pick(Tool::Zone(None)));
        assert!(view.shown(&world, Action::CycleHousing));

        let labor = Action::ToggleLabor(Labors::MINING);
        assert!(!view.shown(&world, labor));
        view.selected = world.citizens().iter().next().map(|(id, _)| id);
        assert!(view.shown(&world, labor));

        view.act(Action::Category(Category::Zones));
        assert_eq!(view.category, None);
        assert!(!view.shown(&world, Action::Pick(Tool::Zone(None))));
    }

    #[test]
    fn the_selected_citizen_reads_as_an_elder_past_old_age() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let (id, c) = sim.world.citizens().iter().next().unwrap();
        let born = sim.world.people().get(c.person.unwrap()).born;
        view.selected = Some(id);
        let mut people = sim.world.people().clone();
        people.year = born + sim::Folk::Men.old_age() - 1;
        sim.world.set_people(people.clone());
        assert!(!hud::info_text(&sim, &view).contains("elder"));
        people.year += 1;
        sim.world.set_people(people);
        let info = hud::info_text(&sim, &view);
        assert!(
            info.contains(&format!("Human, {}, elder", sim::Folk::Men.old_age())),
            "{info}"
        );
    }

    #[test]
    fn a_child_reads_as_one_and_labors_past_their_age_read_too_young() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let (id, c) = sim.world.citizens().iter().next().unwrap();
        let born = sim.world.people().get(c.person.unwrap()).born;
        view.selected = Some(id);
        let label = |sim: &Sim, labor| labor_label(&sim.world, id, labor).unwrap();
        assert_eq!(label(&sim, Labors::MINING), "[x] Mining");
        assert_eq!(label(&sim, Labors::HUNTING), "[ ] Hunting");
        let mut people = sim.world.people().clone();
        people.year = born + sim::Folk::Men.hauling_age();
        sim.world.set_people(people.clone());
        let info = hud::info_text(&sim, &view);
        assert!(
            info.contains(&format!("Human, {}, child", sim::Folk::Men.hauling_age())),
            "{info}"
        );
        assert_eq!(label(&sim, Labors::MINING), "Mining (young)");
        assert_eq!(label(&sim, Labors::HAULING), "[x] Hauling");
        assert_eq!(label(&sim, Labors::FARMING), "Farming (young)");
        people.year = born;
        sim.world.set_people(people);
        assert!(hud::info_text(&sim, &view).contains("Human, 0, baby"));
        assert_eq!(label(&sim, Labors::HAULING), "Hauling (young)");
    }

    #[test]
    fn a_baby_sprite_follows_the_carrier_and_changes_when_the_child_grows() {
        let mut sim = new_sim(1, AREA);
        let mut people = sim.world.people().clone();
        let (mother, p, baby) = {
            let mut founders = sim.world.citizens().iter();
            let (mother, carrier) = founders.next().unwrap();
            let (_, father) = founders.next().unwrap();
            let baby = people.birth(
                carrier.person.unwrap(),
                father.person.unwrap(),
                &mut sim::Rng::new(1),
            );
            (mother, carrier.pos, baby)
        };
        sim.world.set_people(people);
        sim.world.submit(Command::SpawnPerson {
            at: p,
            person: baby,
        });
        sim.world.apply_pending();
        let baby = sim.world.citizens().iter().last().unwrap().0;
        assert_eq!(sim.world.baby_carrier(baby), Some(mother));
        let size = sim.world.map().size();

        let mut view = test_view();
        view.z = p.z;
        let images = Assets::<Image>::default();
        let citizens: HashMap<_, _> = CitizenLook::colony_variants()
            .map(|look| (look, images.reserve_handle()))
            .collect();
        let look = citizen_look(&sim.world, baby, sim.world.citizens().get(baby).unwrap());
        let baby_image = citizens[&look].clone();
        let child_image = citizens[&CitizenLook {
            stage: LifeStage::Child,
            ..look
        }]
            .clone();
        let mut app = App::new();
        app.insert_resource(Looks {
            citizens,
            raiders: HashMap::new(),
            animals: Vec::new(),
        })
        .insert_resource(sim)
        .insert_resource(view)
        .add_systems(Update, sync_citizens);
        app.update();

        let world = app.world_mut();
        let mut sprites = world.query::<(Entity, &CitizenSprite, &Sprite, &Transform)>();
        let mother_entity = sprites
            .iter(world)
            .find(|(_, id, ..)| id.0 == mother)
            .unwrap()
            .0;
        let baby_entity = sprites
            .iter(world)
            .find(|(_, id, ..)| id.0 == baby)
            .unwrap()
            .0;
        assert_eq!(world.get::<Sprite>(baby_entity).unwrap().image, baby_image);

        let from = p.offset(1, 0, 0);
        let spot = |p: Pos| motion::spot(render::tile_center(size, p.x, p.y), Who::citizen(mother));
        let mut walking = Glide::standing(from, spot(from));
        walking.follow(p, spot(p), 0.0, MOVE_TICKS as f32);
        *world.get_mut::<Glide>(mother_entity).unwrap() = walking;
        world.resource_mut::<Sim>().accumulator = 1.0;
        app.update();

        let world = app.world_mut();
        let mother_at = world.get::<Transform>(mother_entity).unwrap().translation;
        let baby_at = world.get::<Transform>(baby_entity).unwrap().translation;
        assert_eq!(
            baby_at.truncate(),
            mother_at.truncate() + Vec2::new(-7.0, 0.0)
        );
        assert!(baby_at.z > mother_at.z);
        assert!(world.get::<Sprite>(baby_entity).unwrap().flip_x);

        let sim = &mut *world.resource_mut::<Sim>();
        let mut people = sim.world.people().clone();
        people.year += 1;
        sim.world.set_people(people);
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Sprite>(baby_entity).unwrap().image, child_image);
    }

    #[test]
    fn births_couples_and_losses_make_the_news() {
        let sim = new_sim(1, AREA);
        let w = &sim.world;
        let mut ids = w.citizens().iter().map(|(id, _)| id);
        let (a, b) = (ids.next().unwrap(), ids.next().unwrap());
        let name = |id| hud::citizen_name(w, w.citizens().get(id).unwrap());
        let at = Pos::new(1, 2, 3);
        assert_eq!(
            life_news(w, &Event::Paired { a, b }).unwrap(),
            format!("{} and {} are now partners", name(a), name(b))
        );
        assert_eq!(
            life_news(
                w,
                &Event::CitizenBorn {
                    citizen: a,
                    mother: b,
                    at
                }
            )
            .unwrap(),
            format!("{} was born to {} at (1, 2, 3)", name(a), name(b))
        );
        assert_eq!(
            life_news(w, &Event::CitizenSpiritedAway { citizen: a, at }).unwrap(),
            "A child was spirited away by a higher power at (1, 2, 3)"
        );
        assert_eq!(
            life_news(
                w,
                &Event::CitizenDied {
                    citizen: a,
                    at,
                    cause: sim::Death::OldAge
                }
            )
            .unwrap(),
            "A citizen died of old age at (1, 2, 3)"
        );
        assert_eq!(life_news(w, &Event::ColonyLost), None);
    }

    #[test]
    fn a_citizen_list_click_selects_and_centres_on_them() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Citizens));
        assert_eq!(view.panel, Some(Panel::Citizens));
        let lines = panel_lines(&sim, Panel::Citizens);
        assert_eq!(lines.len(), START_CITIZENS as usize + 1);
        let first = sim.world.citizens().iter().find(|(_, c)| c.arrived == 0);
        let person = first.and_then(|(_, c)| c.person).expect("a person");
        let name = sim.world.people().get(person).name();
        assert!(
            lines[1].1.starts_with(&format!("{name}: ")),
            "{}",
            lines[1].1
        );
        let Some(click @ Action::SelectCitizen(id)) = lines[2].0 else {
            panic!("{:?}", lines[2]);
        };
        dispatch(&mut view, &mut sim, click);
        let pos = sim.world.citizens().get(id).expect("alive").pos;
        assert_eq!(view.selected, Some(id));
        assert_eq!((view.look_at, view.z), (Some(pos), pos.z));
        let c = sim.world.citizens().get(id).unwrap();
        let p = sim.world.people().get(c.person.unwrap());
        let info = hud::info_text(&sim, &view);
        let head = format!("{}\nHuman, {}", p.name(), p.age(sim.world.year()));
        assert!(info.contains(&head), "{info}");
        let kin = hud::kin_line(&sim.world, c).unwrap();
        assert!(
            info.contains(&kin.replacen(", partner of ", "\nPartner: ", 1)),
            "{info}"
        );
        let skills = hud::skills_line(c);
        assert!(
            skills.starts_with("Skills: ") && info.contains(skills.trim_start_matches("Skills: ")),
            "{info}"
        );
        let mother = sim.world.people().get(p.mother.unwrap()).name();
        let child = if p.sex == sim::Sex::Female {
            "Daughter"
        } else {
            "Son"
        };
        assert!(
            kin.starts_with(&format!("{child} of {mother} and ")),
            "{kin}"
        );
        view.hover = Some(pos);
        assert!(hud::info_text(&sim, &view).contains(&format!(
            "{} ({})",
            p.name(),
            p.age(sim.world.year())
        )));
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Stock));
        assert_eq!(view.panel, Some(Panel::Stock));
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Stock));
        assert_eq!(view.panel, None);
    }

    #[test]
    fn the_top_line_counts_food_and_drink_by_what_relieves_each_need() {
        let mut sim = new_sim(1, AREA);
        let at = Pos::new(2, 2, SURFACE);
        sim.world.submit(Command::AddGoods {
            at,
            material: material::MEAL,
            amount: 7,
        });
        sim.world.apply_pending();
        let view = test_view();
        let sum = |sim: &Sim, need: Need| -> u32 {
            need.relief().iter().map(|&m| sim.world.stock(m)).sum()
        };
        let (food, drink) = (sum(&sim, Need::Hunger), sum(&sim, Need::Thirst));
        assert_ne!(food, drink);
        let line = hud::top_line(&sim, &view);
        assert!(line.contains(&format!("Food {food} ")), "{line}");
        assert!(line.contains(&format!("Drink {drink} ")), "{line}");
        assert!(
            line.contains(&format!("{START_CITIZENS} citizens ")),
            "{line}"
        );
        assert!(!line.contains('\n'));
    }

    #[test]
    fn the_info_box_is_empty_until_there_is_something_to_say() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert_eq!(hud::info_text(&sim, &view), "");
        view.hover = Some(Pos::new(3, 3, SURFACE));
        let text = hud::info_text(&sim, &view);
        assert!(!text.is_empty() && !text.contains("(3, 3"), "{text}");
        view.debug = true;
        let text = hud::info_text(&sim, &view);
        assert!(
            text.contains(&format!("Debug: tile 3, 3, {SURFACE}")),
            "{text}"
        );
        view.debug = false;
        view.hover = None;
        view.act(Action::Pick(Tool::Build(BED)));
        assert_eq!(hud::info_text(&sim, &view), Tool::Build(BED).name());
    }

    #[test]
    fn the_stock_panel_sums_both_kinds_of_seed() {
        let sim = new_sim(1, AREA);
        let seeds =
            sim.world.stock(material::SUNROOT_SEED) + sim.world.stock(material::DIMCAP_SEED);
        assert!(seeds > 0);
        let text = hud::stock_text(&sim);
        let seeds = seeds.to_string();
        assert!(
            text.lines()
                .any(|l| l.split_whitespace().eq(["Seeds", seeds.as_str()])),
            "{text}"
        );
    }

    #[test]
    fn the_help_lists_every_binding() {
        let help = help_text(&KEYS);
        for &(_, key, _, what) in &KEYS {
            assert!(
                help.contains(&format!("{:<6} {what}", key_name(key))),
                "{what}"
            );
        }
        for (key, what) in OTHER_KEYS {
            assert!(help.contains(key) && help.contains(what), "{what}");
        }
    }

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ring-legends-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Renders the surface and the level below a short-played colony to
    /// raw RGBA files, for looking at the art without opening a window.
    /// `cargo test -p game preview -- --ignored`
    #[test]
    #[ignore]
    fn preview() {
        let mut sim = new_sim(1, AREA);
        let (sx, sy, _) = sim.world.map().size();
        let (cx, cy) = (sx / 2, sy / 2);
        let w = &mut sim.world;
        w.submit(Command::Designate {
            area: Area::single(Pos::new(cx + 6, cy, SURFACE)),
            order: DigOrder::new(DigKind::Stair),
        });
        w.submit(Command::Designate {
            area: Area::single(Pos::new(cx + 6, cy, SURFACE - 1)),
            order: DigOrder::new(DigKind::Stair),
        });
        w.submit(Command::Designate {
            area: Area::new(
                Pos::new(cx + 2, cy - 4, SURFACE - 1),
                Pos::new(cx + 12, cy + 3, SURFACE - 1),
            ),
            order: DigOrder::new(DigKind::Floor),
        });
        w.submit(Command::SetStockpile {
            area: Area::new(
                Pos::new(cx - 6, cy + 4, SURFACE),
                Pos::new(cx - 2, cy + 7, SURFACE),
            ),
            on: true,
        });
        w.submit(Command::SetFarm {
            area: Area::new(
                Pos::new(cx - 12, cy - 6, SURFACE),
                Pos::new(cx - 6, cy - 2, SURFACE),
            ),
            on: true,
        });
        for _ in 0..2_500 {
            sim.world.step();
        }
        let world = &sim.world;
        use render::Art;
        let art = render::Baked::new();
        let (tile, sprite) = (art.px() as usize, art.sprite_px());
        let side = tile * sx as usize;
        for z in [SURFACE, SURFACE - 1] {
            let mut out = vec![0; side * side * 4];
            render::draw_level(&art, world.map(), &level_decor(world, z), z, &mut out);
            let mut stamp = |at: Pos, rgba: &[u8]| {
                if at.z != z {
                    return;
                }
                for (i, px) in rgba.chunks(4).enumerate() {
                    if px[3] == 0 {
                        continue;
                    }
                    let (x, y) = (i % sprite, i / sprite);
                    let o = ((at.y as usize * tile + y) * side + at.x as usize * tile + x) * 4;
                    out[o..o + 4].copy_from_slice(px);
                }
            };
            for (id, c) in world.citizens().iter() {
                stamp(c.pos, &art.citizen(citizen_look(world, id, c)));
            }
            for (_, a) in world.animals().iter() {
                stamp(a.pos, &art.animal(a.species, a.tame()));
            }
            std::fs::write(format!("/tmp/rl_preview_{z}.rgba"), out).unwrap();
        }
    }

    #[test]
    fn the_level_buttons_are_beside_the_level_field_and_step_and_clamp() {
        let actions: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.0).collect();
        let at = |a| actions.iter().position(|&x| x == a).unwrap();
        let level = at(Action::Edit(Field::Level));
        assert_eq!(at(Action::LevelDown) + 1, level);
        assert_eq!(at(Action::LevelUp), level + 1);
        let labels: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.1).collect();
        assert_eq!((labels[level - 1], labels[level + 1]), ("z - 1", "z + 1"));
        let mut sim = new_sim(1, AREA);
        let top = sim.world.map().size().2 - 1;
        let mut view = test_view();
        view.z = 5;
        dispatch(&mut view, &mut sim, Action::LevelUp);
        assert_eq!(view.z, 6);
        dispatch(&mut view, &mut sim, Action::LevelDown);
        dispatch(&mut view, &mut sim, Action::LevelDown);
        assert_eq!(view.z, 4);
        view.z = 0;
        dispatch(&mut view, &mut sim, Action::LevelDown);
        assert_eq!(view.z, 0);
        view.z = top;
        dispatch(&mut view, &mut sim, Action::LevelUp);
        assert_eq!(view.z, top);
        assert!(!view.active(Action::LevelUp) && !view.active(Action::LevelDown));
    }

    #[test]
    fn built_pieces_and_plans_above_show_as_ghosts_and_markers_on_other_levels() {
        let mut sim = world_sim();
        let wall = sim::Tile::new(sim::material::STONE, sim::Shape::Wall);
        let mut map = sim::Map::new(1, 1, 1, wall);
        for (x, y) in (0..6).flat_map(|x| (0..4).map(move |y| (x, y))) {
            map.set(
                Pos::new(x, y, 5),
                sim::Tile::new(sim::material::STONE, sim::Shape::Floor),
            );
        }
        let built = |m, shape| sim::Tile::new(m, shape).with_revealed(true);
        map.set(
            Pos::new(1, 1, 6),
            built(sim::material::BLOCK, sim::Shape::Wall),
        );
        map.set(
            Pos::new(2, 1, 6),
            built(sim::material::WOOD, sim::Shape::Floor),
        );
        map.set(
            Pos::new(3, 1, 6),
            built(sim::material::WOOD, sim::Shape::Stair),
        );
        map.reveal_from([Pos::new(0, 0, 5)]);
        sim.world = World::new(map);
        for at in [Pos::new(3, 2, 6), Pos::new(1, 2, 4), Pos::new(2, 2, 7)] {
            sim.world.submit(Command::Designate {
                area: Area::single(at),
                order: sim::DigOrder::new(sim::DigKind::Floor),
            });
        }
        sim.world.apply_pending();
        assert_eq!(sim.world.jobs().iter().count(), 3);
        let sx = sim.world.map().size().0;
        let tile = |z, x: i32, y: i32| level_decor(&sim.world, z)[(y * sx + x) as usize];
        use render::Ghost;
        assert_eq!(tile(5, 1, 1).ghost, Some(Ghost::Wall));
        assert_eq!(tile(5, 2, 1).ghost, Some(Ghost::Floor));
        assert_eq!(tile(5, 3, 1).ghost, Some(Ghost::Floor));
        assert_eq!(tile(5, 3, 2).ghost, Some(Ghost::Plan));
        assert_eq!(tile(5, 4, 1).ghost, None, "natural rock is not a ghost");
        assert_eq!(tile(4, 1, 1).ghost, None, "only the level above ghosts");
        assert!(tile(5, 3, 2).up && !tile(5, 3, 2).down);
        assert!(tile(5, 1, 2).down && !tile(5, 1, 2).up);
        assert!(tile(5, 2, 2).up, "a plan two levels up is a marker too");
        assert!(!tile(6, 3, 2).up && !tile(6, 3, 2).down);
        assert!(tile(6, 3, 2).mark.is_some());
        assert!(tile(4, 3, 2).up && tile(6, 1, 2).down);
    }

    #[test]
    fn a_quicksave_loads_back_the_same_colony() {
        let dir = scratch_dir("quicksave");
        let mut sim = new_sim(3, AREA);
        for _ in 0..200 {
            sim.world.step();
        }
        let saved = (sim.world.tick(), sim.world.state_hash());
        assert!(sim.save(&dir, saves::QUICK).starts_with("Saved to"));
        for _ in 0..50 {
            sim.world.step();
        }
        let mut view = test_view();
        view.z = 999;
        let status = sim.load(&dir, saves::QUICK, &mut view);
        assert!(status.starts_with("Loaded"), "{status}");
        assert_eq!((sim.world.tick(), sim.world.state_hash()), saved);
        assert_eq!(sim.era, 1, "the map is redrawn even if versions match");
        assert!(view.z < sim.world.map().size().2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_load_leaves_the_running_colony_alone() {
        let dir = scratch_dir("noload");
        let mut sim = new_sim(3, AREA);
        sim.world.step();
        let before = sim.world.state_hash();
        let mut view = test_view();
        assert!(
            sim.load(&dir, saves::QUICK, &mut view)
                .starts_with("Could not load")
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(saves::path(&dir, saves::QUICK), b"not a save").unwrap();
        let status = sim.load(&dir, saves::QUICK, &mut view);
        assert!(status.contains("not a Ring Legends save"), "{status}");
        assert_eq!(sim.world.state_hash(), before);
        assert_eq!(sim.era, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reclaiming_is_offered_only_once_the_colony_is_lost() {
        let mut world = World::new(Map::layered(1, 1, 2, SURFACE, &mut Rng::new(1)));
        world.set_migration(false);
        world.submit(Command::SpawnCitizen {
            at: Pos::new(8, 8, SURFACE),
        });
        world.apply_pending();
        let view = test_view();
        assert_eq!(view.world_command(Action::Reclaim, &world), None);
        let limit = u64::from(sim::NEEDS[sim::Need::Thirst as usize].limit);
        for _ in 0..limit + 50 {
            world.step();
        }
        assert!(world.lost());
        let Some(Command::SendSettlers { count, provisions }) =
            view.world_command(Action::Reclaim, &world)
        else {
            panic!("no reclaim offered");
        };
        assert_eq!(i32::from(count), START_CITIZENS);
        assert!(provisions.contains(&(material::DRINK, START_SUPPLIES)));
    }

    #[test]
    fn an_alert_click_shows_its_level_and_centres_on_it() {
        let mut view = test_view();
        let at = Pos::new(3, 4, 7);
        view.act(Action::Goto(at));
        assert_eq!(view.z, 7);
        assert_eq!(view.look_at, Some(at));
    }

    fn light_fire(sim: &mut Sim) -> Pos {
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        sim.world.submit(Command::LightFire {
            area: Area::single(at),
            on: true,
        });
        at
    }

    #[test]
    fn urgent_news_pauses_the_game_only_when_set_to() {
        for on in [true, false] {
            let mut sim = history_sim();
            let mut view = test_view();
            assert!(!sim.watch.settings().pauses(alerts::Kind::FireStarted));
            if on {
                dispatch(
                    &mut view,
                    &mut sim,
                    Action::AlertPause(alerts::Kind::FireStarted),
                );
            }
            light_fire(&mut sim);
            sim.world.apply_pending();
            advance(&mut sim, &mut view);
            assert_eq!(sim.paused, on, "fire with pause {on}");
            assert_eq!(
                view.status.as_deref() == Some("Paused: Fire started"),
                on,
                "{:?}",
                view.status
            );
        }
        let mut sim = history_sim();
        let mut view = test_view();
        assert!(sim.watch.settings().pauses(alerts::Kind::RaidSeen));
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertPause(alerts::Kind::RaidSeen),
        );
        assert!(!sim.watch.settings().pauses(alerts::Kind::RaidSeen));
    }

    #[test]
    fn the_news_panel_is_reachable_by_clicking_and_its_toggles_work() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::News))
        );
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F10, Action::Panel(Panel::News)))
        );
        let mut sim = history_sim();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::News));
        assert_eq!(view.panel, Some(Panel::News));
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[0][0].1, "News (F10)");
        assert_eq!(rows.last().unwrap()[0].1, "No news");
        let dir = std::env::temp_dir().join(format!("rl-news-{}", std::process::id()));
        sim.dir = Some(dir.clone());
        for kind in alerts::Kind::ALL {
            let row = side_rows(&sim, &view)
                .into_iter()
                .find(|r| r[0].1.starts_with(kind.label()))
                .unwrap_or_else(|| panic!("no row for {kind:?}"));
            assert_eq!(row.len(), if kind.can_pause() { 2 } else { 1 });
            let before = sim.watch.settings().clone();
            dispatch(&mut view, &mut sim, row[0].0.expect("filter is a button"));
            assert_ne!(sim.watch.settings().shows(kind), before.shows(kind));
            if kind.can_pause() {
                let click = row[1].0.expect("pause is a button");
                dispatch(&mut view, &mut sim, click);
                assert_ne!(sim.watch.settings().pauses(kind), before.pauses(kind));
            }
        }
        assert_eq!(alerts::Settings::load(&dir), sim.watch.settings().clone());
        let kept = sim.watch.settings().clone();
        let name = saves::named(&sim.colony, saves::QUICK);
        saves::write(&dir, &name, &sim.world).unwrap();
        assert!(sim.load(&dir, &name, &mut view).starts_with("Loaded"));
        assert_eq!(sim.watch.settings(), &kept, "loading keeps the settings");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_news_row_with_a_place_jumps_there_and_one_without_does_nothing() {
        let mut sim = history_sim();
        let mut view = test_view();
        let at = light_fire(&mut sim);
        sim.world.apply_pending();
        advance(&mut sim, &mut view);
        sim.watch.note(
            &sim.world,
            &[Event::RaidSeen {
                party: 0,
                from: 0,
                count: 3,
                days: 1,
            }],
        );
        view.panel = Some(Panel::News);
        let rows = side_rows(&sim, &view);
        let row = |text: &str| {
            rows.iter()
                .map(|r| &r[0])
                .find(|c| c.1.ends_with(text))
                .unwrap_or_else(|| panic!("no {text} row"))
        };
        let fire = row("Fire started");
        assert!(fire.1.contains("Year"), "dated: {}", fire.1);
        assert_eq!(fire.0, Some(Action::Goto(at)));
        assert_eq!(row("day away").0, None);
        view.z = 0;
        dispatch(&mut view, &mut sim, fire.0.unwrap());
        assert_eq!((view.z, view.look_at), (at.z, Some(at)));
        let banner = sim.watch.alerts(&sim.world);
        let loud = banner.iter().find(|a| a.kind == alerts::Kind::FireStarted);
        assert_eq!(loud.map(|a| a.at), Some(Some(at)), "the banner jumps too");
    }

    #[test]
    fn the_news_filters_hide_and_show_log_rows_and_a_long_log_lists_them_all() {
        let mut sim = history_sim();
        let mut view = test_view();
        view.panel = Some(Panel::News);
        let event = Event::FireStarted {
            at: Pos::new(3, 3, SURFACE),
        };
        let burning = vec![event; 150];
        sim.watch.note(&sim.world, &burning);
        let count = |sim: &Sim, view: &View| {
            side_rows(sim, view)
                .iter()
                .filter(|r| r[0].1.ends_with("Fire started"))
                .count()
        };
        assert_eq!(count(&sim, &view), 150);
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertShown(alerts::Kind::FireStarted),
        );
        assert_eq!(count(&sim, &view), 0);
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertShown(alerts::Kind::FireStarted),
        );
        assert_eq!(count(&sim, &view), 150);
    }

    #[test]
    fn esc_steps_back_one_level_at_a_time() {
        let mut view = test_view();
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::Escape, Action::Back))
        );
        let sim = new_sim(1, AREA);
        view.selected = sim.world.citizens().iter().next().map(|(id, _)| id);
        view.act(Action::Tool(Tool::Dig(DigKind::Floor)));
        view.act(Action::Panel(Panel::World));
        view.act(Action::ToggleHelp);
        view.drag_start = Some(Pos::new(1, 1, 0));
        view.act(Action::Back);
        assert_eq!(view.drag_start, None);
        assert!(view.help);
        view.act(Action::Back);
        assert!(!view.help);
        assert_eq!(view.panel, Some(Panel::World));
        view.act(Action::Back);
        assert_eq!(view.panel, None);
        assert!(view.category.is_some());
        view.act(Action::Back);
        assert_eq!(view.category, None);
        assert_eq!(view.tool, Tool::Dig(DigKind::Floor));
        view.act(Action::Back);
        assert_eq!(view.tool, Tool::Select);
        assert!(view.selected.is_some());
        view.act(Action::Back);
        assert_eq!(view.selected, None);
    }

    #[test]
    fn f1_toggles_the_help() {
        let mut view = test_view();
        view.act(Action::ToggleHelp);
        assert!(view.help);
        view.act(Action::ToggleHelp);
        assert!(!view.help);
    }

    pub(crate) fn test_view() -> View {
        View {
            help: false,
            look_at: None,
            z: 0,
            tool: Tool::Select,
            hover: None,
            drag_start: None,
            well_up: 0,
            well_down: 0,
            selected: None,
            pointer_on_ui: false,
            priority: Priority::LOWEST,
            select: Select::All,
            blueprint: false,
            brush: false,
            painted: None,
            burrow: None,
            auto_part: None,
            squad: None,
            roles: roles::State::default(),
            mission: missions::Draft::default(),
            post: None,
            crime: None,
            editing: None,
            typed: String::new(),
            keys_taken: false,
            zoom: 1.0,
            zoom_request: None,
            zoom_notches: 0.0,
            feel: feel::Feel::default(),
            binds: KEYS.to_vec(),
            rebinding: None,
            keys_page: false,
            feel_dir: None,
            stamps: stamps::starter(),
            stamp: 0,
            fill: stamps::Fill::default(),
            fix: None,
            fix_row: None,
            status: None,
            undo: undo::Undo::default(),
            site_page: None,
            linking: None,
            write_medium: sim::Medium::Scroll,
            choose_workers: false,
            lever_link: false,
            category: None,
            menu: false,
            more_shops: false,
            debug: false,
            deep: false,
            overlay: overlay::Overlay::Off,
            panel: None,
            legends: legends::State::default(),
            needs: None,
            attention_sort: false,
            world_page: None,
            offer: TreatyKind::Trade,
            envoy: None,
            combat_log_open: false,
        }
    }

    #[test]
    fn priority_button_wraps_and_keys_clamp() {
        let mut view = test_view();
        view.act(Action::PriorityCycle);
        assert_eq!(view.priority, Priority::HIGHEST);
        view.act(Action::PriorityDown);
        assert_eq!(view.priority, Priority::HIGHEST);
        view.act(Action::CycleSelect);
        view.act(Action::ToggleBlueprint);
        let order = view.order(DigKind::Floor);
        assert_eq!(order.select, Select::Ore);
        assert!(order.blueprint);
        assert_eq!(order.priority, Priority::HIGHEST);
    }

    #[test]
    fn housing_cycles_its_presets_and_j_gives_the_hovered_bedroom() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        for expect in [1, 2, 3, 0] {
            let command = view
                .world_command(Action::CycleHousing, &sim.world)
                .unwrap();
            sim.world.submit(command);
            sim.world.apply_pending();
            assert_eq!(housing_index(sim.world.housing()), expect);
        }
        let (sx, sy, _) = sim.world.map().size();
        let at = Pos::new(sx / 2, sy / 2 + 3, SURFACE);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        assert_eq!(view.world_command(Action::AssignRoom, &sim.world), None);
        view.hover = Some(at);
        let zone = sim.world.zone_at(at).unwrap().0;
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        assert_eq!(
            view.world_command(Action::AssignRoom, &sim.world),
            Some(Command::AssignBedroom {
                zone,
                citizen: Some(id)
            })
        );
    }

    #[test]
    fn labor_buttons_flip_the_selected_citizens_labor() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let toggle = Action::ToggleLabor(Labors::HAULING);
        assert_eq!(view.world_command(toggle, &sim.world), None);
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        let command = view.world_command(toggle, &sim.world).unwrap();
        assert_eq!(
            command,
            Command::SetLabors {
                citizen: id,
                labors: Labors::default().toggle(Labors::HAULING)
            }
        );
        sim.world.submit(command);
        sim.world.apply_pending();
        assert_eq!(
            sim.world.citizens().get(id).unwrap().labors,
            Labors::default().toggle(Labors::HAULING)
        );
        assert_eq!(view.world_command(Action::PriorityUp, &sim.world), None);
    }

    #[test]
    fn embark_brings_every_species_onto_the_surface() {
        let sim = new_sim(1, AREA);
        let animals = sim.world.animals();
        assert_eq!(animals.len(), START_ANIMALS);
        assert!(animals.iter().all(|(_, a)| a.pos.z == SURFACE));
        for species in Species::ALL {
            assert!(animals.iter().any(|(_, a)| a.species == species));
        }
    }

    #[test]
    fn stockpile_tools_set_and_clear() {
        let mut view = test_view();
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(Action::Tool(Tool::Stockpile(true)));
        assert_eq!(
            view.command(area),
            Some(Command::SetStockpile { area, on: true })
        );
        view.act(Action::Tool(Tool::Stockpile(false)));
        assert_eq!(
            view.command(area),
            Some(Command::SetStockpile { area, on: false })
        );
    }

    #[test]
    fn stamp_tool_places_one_copy_per_tile_of_the_drag() {
        let mut view = test_view();
        view.act(Action::NextStamp);
        assert_eq!(view.tool, Tool::Stamp);
        let (w, _, _) = view.current_stamp().unwrap().size();
        let area = Area::new(Pos::new(0, 0, 9), Pos::new(2 * w - 1, 0, 9));
        let placed = view.stamp_commands(area);
        assert_eq!(placed.len(), 2);
        assert!(matches!(
            placed[1],
            Command::PlaceStamp { at, .. } if at == Pos::new(w, 0, 9)
        ));
        assert_eq!(view.command(area), None);
    }

    #[test]
    fn rotating_changes_the_current_stamp_only() {
        let mut view = test_view();
        let before = view.stamps.clone();
        view.act(Action::RotateStamp);
        assert_eq!(view.stamps[0], before[0].rotated());
        assert_eq!(view.stamps[1..], before[1..]);
        view.act(Action::MirrorStamp);
        assert_eq!(view.stamps[0], before[0].rotated().mirrored());
    }

    #[test]
    fn capturing_nothing_keeps_the_library() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        let n = view.stamps.len();
        view.capture(&sim.world, Area::single(Pos::new(0, 0, 0)));
        assert_eq!(view.stamps.len(), n);
        assert!(view.status.is_some());
    }

    #[test]
    fn the_embark_brings_food_and_drink_that_keeps_everyone_alive() {
        let mut sim = new_sim(1, AREA);
        assert_eq!(sim.world.stock(material::FOOD), u32::from(START_SUPPLIES));
        assert_eq!(sim.world.stock(material::DRINK), u32::from(START_SUPPLIES));
        let limit = u64::from(sim::NEEDS[Need::Thirst as usize].limit);
        for _ in 0..limit + 100 {
            sim.world.step();
        }
        assert_eq!(sim.world.citizens().len(), START_CITIZENS as usize);
        assert!(sim.world.stock(material::DRINK) < u32::from(START_SUPPLIES));
    }

    #[test]
    fn the_zone_tool_cycles_through_its_kinds() {
        let mut view = test_view();
        let zone = Action::Tool(Tool::Zone(Some(ZoneKind::Bedroom)));
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(zone);
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Bedroom)
            })
        );
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Dormitory)));
        assert!(view.active(zone));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Hospital)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Pasture)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Temple)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Tavern)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Jail)));
        for kind in [
            ZoneKind::Guildhall,
            ZoneKind::Vault,
            ZoneKind::Tomb,
            ZoneKind::Office,
            ZoneKind::Library,
            ZoneKind::Armory,
            ZoneKind::Barracks,
            ZoneKind::ArcheryRange,
            ZoneKind::Warehouse,
        ] {
            view.act(zone);
            assert_eq!(view.tool, Tool::Zone(Some(kind)));
        }
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(None));
        assert!(!view.tool.paints());
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Bedroom)));
    }

    #[test]
    fn the_build_tool_cycles_through_beds_workshops_and_walls() {
        let mut view = test_view();
        let tool = Action::Tool(Tool::Build(BED));
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(tool);
        assert_eq!(
            view.command(area),
            Some(Command::PlanFurniture {
                area,
                furniture: Furniture::Bed
            })
        );
        view.act(tool);
        let shop = Furniture::Workshop(WorkshopKind::Stonecutter);
        assert_eq!(view.tool, Tool::Build(Piece::Furniture(shop)));
        assert!(view.active(tool));
        let mut presses = 0;
        while view.tool != Tool::Build(Piece::Wall) {
            view.act(tool);
            presses += 1;
            assert!(presses < PIECES.len(), "the cycle never reaches the wall");
        }
        assert_eq!(view.command(area), Some(Command::PlanWall { area }));
        for kind in [
            MechKind::Lever,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
            MechKind::Piston,
            MechKind::PlumbPipe,
            MechKind::Floodgate,
            MechKind::Grate,
            MechKind::Door,
            MechKind::Hatch,
            MechKind::PressurePlate,
            MechKind::StockpileSensor,
            MechKind::EnemySensor,
            MechKind::WaterSensor,
        ] {
            view.act(tool);
            assert_eq!(
                view.command(area),
                Some(Command::PlanMechanism { area, kind })
            );
        }
        view.act(tool);
        assert_eq!(view.command(area), Some(Command::PlanFloor { area }));
        view.act(tool);
        assert_eq!(view.command(area), Some(Command::PlanStairwell { area }));
        view.act(tool);
        assert_eq!(view.command(area), Some(Command::PlanRamp { area }));
        view.act(tool);
        assert_eq!(view.tool, Tool::Build(BED));
        assert_eq!(
            cost_text(Piece::Furniture(shop)),
            "2 stone or ore + 1 metal"
        );
        assert_eq!(
            cost_text(Piece::Furniture(Furniture::Table)),
            "1 table of any material"
        );
    }

    #[test]
    fn order_keys_change_the_workshop_under_the_pointer() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        assert_eq!(view.world_command(Action::MoreOrders, &sim.world), None);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Smelter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(
            view.world_command(Action::FewerOrders, &sim.world),
            Some(Command::SetOrders { at, orders: 0 })
        );
        let more = view.world_command(Action::MoreOrders, &sim.world).unwrap();
        assert_eq!(more, Command::SetOrders { at, orders: 1 });
        sim.world.submit(more);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].orders, 1);
    }

    #[test]
    fn shift_j_toggles_the_selected_citizen_at_the_workshop() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(view.world_command(Action::ToggleAllowed, &sim.world), None);
        let citizen = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(citizen);
        let add = view
            .world_command(Action::ToggleAllowed, &sim.world)
            .unwrap();
        assert_eq!(
            add,
            Command::SetAllowed {
                at,
                citizen,
                allowed: true
            }
        );
        sim.world.submit(add);
        sim.world.apply_pending();
        assert!(sim.world.workshops()[&at].allowed.contains(&citizen));
        assert_eq!(
            view.world_command(Action::ToggleAllowed, &sim.world),
            Some(Command::SetAllowed {
                at,
                citizen,
                allowed: false
            })
        );
    }

    #[test]
    fn shift_brackets_change_the_standing_order() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(
            view.world_command(Action::FewerKept, &sim.world),
            Some(Command::SetKeep { at, keep: 0 })
        );
        let more = view.world_command(Action::MoreKept, &sim.world).unwrap();
        assert_eq!(
            more,
            Command::SetKeep {
                at,
                keep: KEEP_STEP
            }
        );
        sim.world.submit(more);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].keep, KEEP_STEP);
    }

    #[test]
    fn shift_r_cycles_the_recipe_of_the_workshop_under_the_pointer() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let (at, smelter) = (Pos::new(3, 3, SURFACE), Pos::new(7, 3, SURFACE));
        for (p, kind) in [(at, WorkshopKind::Forge), (smelter, WorkshopKind::Smelter)] {
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(p),
                furniture: Furniture::Workshop(kind),
            });
        }
        sim.world.apply_pending();
        view.hover = Some(at);
        let count = WorkshopKind::Forge.recipes().len();
        assert!(count >= 2);
        for want in (1..count).chain([0]) {
            let next = view.world_command(Action::NextRecipe, &sim.world).unwrap();
            assert_eq!(
                next,
                Command::SetRecipe {
                    at,
                    recipe: want as u8
                }
            );
            sim.world.submit(next);
            sim.world.apply_pending();
        }
        assert_eq!(
            product_text(sim.world.workshops()[&at].recipe()),
            product_text(WorkshopKind::Forge.recipes()[0])
        );
        view.hover = Some(smelter);
        assert_eq!(view.world_command(Action::NextRecipe, &sim.world), None);
    }

    #[test]
    fn shift_k_picks_a_workshop_then_links_a_stockpile() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        let tile = Pos::new(4, 1, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.submit(Command::SetStockpile {
            area: Area::new(tile, tile.offset(1, 0, 0)),
            on: true,
        });
        sim.world.apply_pending();
        let take = Action::Link(Link::TakeFrom);
        view.hover = Some(tile);
        assert_eq!(view.world_command(take, &sim.world), None);
        view.hover = Some(at);
        assert_eq!(view.world_command(take, &sim.world), None);
        dispatch(&mut view, &mut sim, take);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.hover = Some(tile);
        let link = view.world_command(take, &sim.world).unwrap();
        assert_eq!(
            link,
            Command::LinkStockpile {
                at,
                tile,
                link: Link::TakeFrom,
                on: true
            }
        );
        sim.world.submit(link);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].take_from.len(), 2);
        let Some(Command::LinkStockpile { on, .. }) = view.world_command(take, &sim.world) else {
            panic!("links");
        };
        assert!(!on);
    }

    /// Puts a workshop on the first free tile near the first citizen.
    fn place_shop(sim: &mut Sim, kind: WorkshopKind) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-6..=6).flat_map(|dx| (-6..=6).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture: Furniture::Workshop(kind),
            });
            sim.world.apply_pending();
            if sim.world.workshops().contains_key(&at) {
                return at;
            }
        }
        panic!("no room for a workshop");
    }

    /// Opens the workshop's page by clicking it on the map.
    fn open_shop_page(sim: &mut Sim, view: &mut View, at: Pos) {
        view.hover = Some(at);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.hover = None;
    }

    /// Clicks the button whose line starts with `label`, as the side panel
    /// would, then lets the world carry out the order.
    fn click_line(sim: &mut Sim, view: &mut View, label: &str) {
        let action = side_lines(sim, view)
            .into_iter()
            .find(|(a, line)| a.is_some() && line.starts_with(label))
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .0
            .unwrap();
        dispatch(view, sim, action);
        sim.world.apply_pending();
    }

    /// Clicks the cell labelled `cell` in the row that starts with `row`.
    fn click_cell(sim: &mut Sim, view: &mut View, row: &str, cell: &str) {
        let action = side_rows(sim, view)
            .into_iter()
            .filter(|r| r[0].1.starts_with(row))
            .find_map(|r| r.into_iter().find(|c| c.1 == cell && c.0.is_some()))
            .unwrap_or_else(|| panic!("no cell {cell:?} in row {row:?}"))
            .0
            .unwrap();
        dispatch(view, sim, action);
        sim.world.apply_pending();
    }

    /// Clicks the first `cell` after the cell `marker` in the row that
    /// starts with `row`.
    fn click_after(sim: &mut Sim, view: &mut View, row: &str, marker: &str, cell: &str) {
        let action = side_rows(sim, view)
            .into_iter()
            .find(|r| r[0].1.starts_with(row))
            .and_then(|r| {
                let at = r.iter().position(|c| c.1 == marker)?;
                r.into_iter().skip(at).find(|c| c.1 == cell)
            })
            .unwrap_or_else(|| panic!("no cell {cell:?} after {marker:?} in row {row:?}"))
            .0
            .unwrap();
        dispatch(view, sim, action);
        sim.world.apply_pending();
    }

    fn place_mech(sim: &mut Sim, kind: MechKind, skip: &[Pos]) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-8..=8).flat_map(|dx| (-8..=8).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            if skip.contains(&at) {
                continue;
            }
            sim.world.submit(Command::PlaceMechanism {
                area: Area::single(at),
                kind,
            });
            sim.world.apply_pending();
            if sim.world.mechanisms().contains_key(&at) {
                return at;
            }
        }
        panic!("no room for a mechanism");
    }

    #[test]
    fn a_lever_is_built_linked_and_pulled_by_clicking() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let trap = place_mech(&mut sim, MechKind::Trap, &[lever]);
        view.hover = Some(lever);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Lever(lever)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Lever");
        assert_eq!(lines.last().unwrap().1, "Back");
        click_line(&mut sim, &mut view, "Link to...");
        assert!(view.lever_link);
        view.hover = Some(lever);
        assert_eq!(view.click_site(&sim.world), None, "a lever drives no lever");
        view.hover = Some(trap);
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(view.lever_link, "stays armed for more links");
        click_line(&mut sim, &mut view, "Unlink spike trap");
        assert!(!lever_links(&sim, lever).contains(&trap));
        view.act(Action::Back);
        assert!(!view.lever_link && view.site_page.is_some());
        view.hover = Some(trap);
        click_line(&mut sim, &mut view, "Link to...");
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(lever_links(&sim, lever).contains(&trap));
        click_line(&mut sim, &mut view, "Pull lever");
        assert!(matches!(
            sim.world.mechanisms().get(&lever),
            Some(Mech::Lever(l)) if l.queued
        ));
    }

    /// Like `place_mech`, over a wider square, for pages that need many.
    fn place_mech_wide(sim: &mut Sim, kind: MechKind, skip: &[Pos]) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-30..=30).flat_map(|dx| (-30..=30).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            if skip.contains(&at) {
                continue;
            }
            sim.world.submit(Command::PlaceMechanism {
                area: Area::single(at),
                kind,
            });
            sim.world.apply_pending();
            if sim.world.mechanisms().contains_key(&at) {
                return at;
            }
        }
        panic!("no room for a {kind:?}");
    }

    const M8_PIECES: [Piece; 29] = [
        Piece::Furniture(Furniture::Axle),
        Piece::Furniture(Furniture::Gear),
        Piece::Furniture(Furniture::WaterWheel),
        Piece::Furniture(Furniture::Windmill),
        Piece::Furniture(Furniture::Treadmill),
        Piece::Furniture(Furniture::Motor),
        Piece::Furniture(Furniture::Pump),
        Piece::Furniture(Furniture::ScrewPump),
        Piece::Furniture(Furniture::Cistern),
        Piece::Furniture(Furniture::Bellows),
        Piece::Furniture(Furniture::Belt(0)),
        Piece::Furniture(Furniture::Chute),
        Piece::Furniture(Furniture::Lift),
        Piece::Furniture(Furniture::Track),
        Piece::Furniture(Furniture::MotorTrack),
        Piece::Furniture(Furniture::TrackStop),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)),
        Piece::Mechanism(MechKind::CageTrap),
        Piece::Mechanism(MechKind::StoneFallTrap),
        Piece::Mechanism(MechKind::WeaponTrap),
        Piece::Mechanism(MechKind::Floodgate),
        Piece::Mechanism(MechKind::Grate),
        Piece::Mechanism(MechKind::Door),
        Piece::Mechanism(MechKind::Hatch),
        Piece::Mechanism(MechKind::PlumbPipe),
        Piece::Mechanism(MechKind::Trap),
    ];

    #[test]
    fn every_m8_piece_is_in_the_tray_and_is_picked_and_planned_by_clicking() {
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for piece in M8_PIECES {
            let tool = Tool::Build(piece);
            assert!(PIECES.contains(&piece), "{piece:?} in PIECES");
            assert!(in_category(Category::Build, tool), "{piece:?} in the tray");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert!(tool.name().starts_with("Build: "), "{piece:?} named");
            let planned = match piece {
                Piece::Furniture(furniture) => Command::PlanFurniture { area, furniture },
                Piece::Mechanism(kind) => Command::PlanMechanism { area, kind },
                _ => unreachable!(),
            };
            assert_eq!(view.command(area), Some(planned), "{piece:?} plans");
            assert!(!cost_text(piece).is_empty());
        }
    }

    #[test]
    fn the_cart_and_warehouse_tools_are_picked_by_clicking() {
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for on in [true, false] {
            let tool = Tool::Cart(on);
            assert!(
                CATEGORIES
                    .iter()
                    .any(|c| c.2.iter().any(|&(t, _)| t == tool))
            );
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::PlaceCart { at, on }));
        }
        let tool = Tool::Zone(Some(ZoneKind::Warehouse));
        assert!(in_category(Category::Zones, tool));
        view.act(Action::Pick(tool));
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Warehouse)
            })
        );
    }

    #[test]
    fn the_belt_tool_turns_on_a_rotate_click() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(Piece::Furniture(
            Furniture::Belt(0),
        ))));
        assert!(view.tool.is_belt());
        for want in [1, 2, 3, 0] {
            view.act(Action::RotateStamp);
            assert_eq!(
                view.tool,
                Tool::Build(Piece::Furniture(Furniture::Belt(want)))
            );
        }
        assert!(KEYS.iter().any(|k| k.2 == Action::RotateStamp));
    }

    #[test]
    fn a_gate_page_is_reached_by_clicking_and_shuts_and_opens_the_gate() {
        // A hatch only fits a stair tile; it shares the Gate action.
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for (kind, name, open_verb, shut_verb) in [
            (
                MechKind::Floodgate,
                "Floodgate",
                "Open floodgate",
                "Shut floodgate",
            ),
            (MechKind::Grate, "Grate", "Open grate", "Shut grate"),
            (MechKind::Door, "Door", "Unlock door", "Lock door"),
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Gate(at)));
            let shut = |sim: &Sim| {
                sim.world
                    .mechanisms()
                    .get(&at)
                    .and_then(|m| m.gate())
                    .unwrap()
                    .shut
            };
            let before = shut(&sim);
            assert_eq!(side_lines(&sim, &view)[0].1, name);
            let first = if before { open_verb } else { shut_verb };
            click_line(&mut sim, &mut view, first);
            assert_ne!(shut(&sim), before, "{name} flips");
            let second = if before { shut_verb } else { open_verb };
            click_line(&mut sim, &mut view, second);
            assert_eq!(shut(&sim), before, "{name} flips back");
        }
        let pipe = place_mech_wide(&mut sim, MechKind::PlumbPipe, &taken);
        view.hover = Some(pipe);
        view.click_site(&sim.world);
        assert_eq!(view.site_page, Some(hud::SitePage::Gate(pipe)));
        assert_eq!(side_lines(&sim, &view)[0].1, "Pipe");
    }

    #[test]
    fn a_trap_page_toggles_its_reset_and_the_cage_buttons_send_their_commands() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for kind in [
            MechKind::Trap,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Sink(at)), "{kind:?}");
            let by_hand = |sim: &Sim| match sim.world.mechanisms().get(&at) {
                Some(Mech::Trap(t)) => t.by_hand,
                _ => panic!("no trap"),
            };
            let before = by_hand(&sim);
            let label = if before {
                "Reset: by hand"
            } else {
                "Reset: automatic"
            };
            assert!(side_lines(&sim, &view).iter().any(|l| l.1 == label));
            click_line(&mut sim, &mut view, "Reset:");
            assert_ne!(by_hand(&sim), before, "{kind:?} reset flips");
            click_line(&mut sim, &mut view, "Reset:");
            assert_eq!(by_hand(&sim), before);
        }
        let at = taken[1];
        assert_eq!(
            view.world_command(Action::OpenCage(at, true), &sim.world),
            Some(Command::OpenCage { at, tame: true })
        );
        assert_eq!(
            view.world_command(Action::OpenCage(at, false), &sim.world),
            Some(Command::OpenCage { at, tame: false })
        );
        view.act(Action::OpenCage(at, false));
        assert_eq!(view.site_page, Some(hud::SitePage::Sink(at)));
    }

    #[test]
    fn a_warehouse_page_is_reached_by_clicking_and_edits_its_filter_and_priority() {
        let mut sim = world_sim();
        let mut view = test_view();
        let (sx, sy, _) = sim.world.map().size();
        let min = Pos::new(sx / 2 + 6, sy / 2 + 6, SURFACE);
        let area = Area::new(min, min.offset(1, 1, 0));
        view.act(Action::Pick(Tool::Zone(Some(ZoneKind::Warehouse))));
        let command = view.command(area).expect("zone command");
        sim.world.submit(command);
        sim.world.apply_pending();
        let id = sim.world.zone_at(min).expect("a zone").0;
        view.hover = Some(min);
        view.act(Action::Pick(Tool::Select));
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Warehouse(id)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Warehouse");
        assert!(lines.iter().any(|l| l.1 == "Takes: any goods"));
        assert!(
            lines.iter().any(|l| l.1.starts_with("Priority:")),
            "{lines:?}"
        );
        let zone = |sim: &Sim| {
            sim.world
                .zones()
                .get(id)
                .map(|z| (z.filter, z.priority))
                .unwrap()
        };
        click_line(&mut sim, &mut view, "Takes:");
        assert_eq!(zone(&sim).0, Some(sim::WAREHOUSE_FILTERS[0]));
        for _ in 0..sim::WAREHOUSE_FILTERS.len() {
            click_line(&mut sim, &mut view, "Takes:");
        }
        assert_eq!(zone(&sim).0, None, "the filters wrap to any goods");
        let start = zone(&sim).1;
        for step in 1..=sim::WAREHOUSE_TOP + 1 {
            click_line(&mut sim, &mut view, "Priority:");
            assert_eq!(zone(&sim).1, (start + step) % (sim::WAREHOUSE_TOP + 1));
        }
        assert_eq!(zone(&sim).1, start, "the priorities wrap");
    }

    #[test]
    fn power_belt_cart_and_cistern_pages_are_reached_by_clicking_a_piece() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let mut row = 0;
        for (furniture, title) in [
            (Furniture::Axle, "Axle"),
            (Furniture::Gear, "Gear"),
            (Furniture::WaterWheel, "Water wheel"),
            (Furniture::Windmill, "Windmill"),
            (Furniture::Treadmill, "Treadmill"),
            (Furniture::Motor, "Motor"),
            (Furniture::Pump, "Pump"),
            (Furniture::ScrewPump, "Screw pump"),
            (Furniture::Bellows, "Bellows"),
            (Furniture::Lift, "Lift"),
            (Furniture::MotorTrack, "Motor track"),
            (Furniture::Cistern, "Cistern"),
            (Furniture::Belt(2), "Belt, south"),
            (Furniture::Chute, "Chute"),
            (Furniture::Track, "Track"),
            (Furniture::TrackStop, "Track stop"),
        ] {
            let at = start.offset(-3 + (row % 7), 3 + row / 7, 0);
            row += 1;
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture,
            });
            sim.world.apply_pending();
            if sim.world.furniture().get(&at) != Some(&furniture) {
                continue;
            }
            for _ in 0..12 {
                sim.world.step();
            }
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            let Some(hud::SitePage::Power(page)) = view.site_page else {
                panic!("{title}: no power page ({:?})", view.site_page);
            };
            assert_eq!(page, at);
            let lines = side_lines(&sim, &view);
            assert_eq!(lines[0].1, title, "{furniture:?}");
            assert_eq!(lines.last().unwrap().1, "Back");
        }
        assert!(row >= 16);
    }

    #[test]
    fn a_sensor_page_is_reached_by_clicking_and_links_watches_and_sets_its_level() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for kind in [
            MechKind::StockpileSensor,
            MechKind::EnemySensor,
            MechKind::WaterSensor,
            MechKind::PressurePlate,
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Lever(at)), "{kind:?}");
            assert!(
                side_lines(&sim, &view)
                    .iter()
                    .any(|l| l.1.starts_with("Link to..."))
            );
        }
        let (sensor, door_spot) = (taken[2], place_mech_wide(&mut sim, MechKind::Door, &taken));
        let level = |sim: &Sim| match sim.world.mechanisms().get(&sensor) {
            Some(Mech::Sensor(s)) => s.level,
            _ => panic!("no sensor"),
        };
        view.hover = Some(sensor);
        view.click_site(&sim.world);
        let start = level(&sim);
        click_line(&mut sim, &mut view, "Raise level");
        assert_eq!(level(&sim), start + 1);
        click_line(&mut sim, &mut view, "Lower level");
        click_line(&mut sim, &mut view, "Lower level");
        assert_eq!(level(&sim), start - 1);
        click_line(&mut sim, &mut view, "Link to...");
        view.hover = Some(door_spot);
        let command = view.click_site(&sim.world).expect("links the door");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Unlink door"))
        );
        click_line(&mut sim, &mut view, "Unlink door");
        assert!(
            !side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Unlink door"))
        );
        assert!(view.lever_link, "linking stays armed");
        let near = sim.world.citizens().iter().next().unwrap().1.pos;
        view.hover = Some(near);
        let command = view.click_site(&sim.world).expect("a tile to watch");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Watching"))
        );
    }

    fn piston_of(sim: &Sim, at: Pos) -> sim::Piston {
        match sim.world.mechanisms().get(&at) {
            Some(Mech::Piston(p)) => *p,
            _ => panic!("no piston"),
        }
    }

    #[test]
    fn a_piston_wall_page_is_reached_by_clicking_and_edits_reach_facing_and_safety() {
        let mut sim = world_sim();
        let mut view = test_view();
        let piston = place_mech(&mut sim, MechKind::Piston, &[]);
        view.hover = Some(piston);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Piston(piston)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Piston wall");
        assert_eq!(lines.last().unwrap().1, "Back");
        assert!(piston_of(&sim, piston).safety, "on by default");
        click_line(&mut sim, &mut view, "Safety");
        assert!(!piston_of(&sim, piston).safety);
        click_line(&mut sim, &mut view, "Facing");
        assert_eq!(piston_of(&sim, piston).facing, 1);
        for _ in 0..5 {
            click_line(&mut sim, &mut view, "More reach");
        }
        assert_eq!(piston_of(&sim, piston).reach, sim::PISTON_REACH);
        click_line(&mut sim, &mut view, "Less reach");
        assert_eq!(piston_of(&sim, piston).reach, sim::PISTON_REACH - 1);
        for _ in 0..5 {
            click_line(&mut sim, &mut view, "Less reach");
        }
        assert_eq!(piston_of(&sim, piston).reach, 1);
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn a_lever_links_a_piston_and_says_when_a_citizen_is_in_the_way() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let piston = place_mech(&mut sim, MechKind::Piston, &[lever]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        click_line(&mut sim, &mut view, "Link to...");
        view.hover = Some(piston);
        let command = view.click_site(&sim.world).expect("links a piston");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(lever_links(&sim, lever).contains(&piston));
        let lines = side_lines(&sim, &view);
        assert!(
            lines
                .iter()
                .any(|(_, l)| l.starts_with("Unlink piston wall"))
        );
        assert!(!lines.iter().any(|(_, l)| l == "Citizen in the way"));
    }

    #[test]
    fn the_lever_page_says_citizen_in_the_way_while_the_safety_holds_a_piston() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let piston = place_mech(&mut sim, MechKind::Piston, &[lever]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        sim.world.submit(Command::LinkLever {
            lever,
            target: piston,
            on: true,
        });
        let Some(Mech::Piston(p)) = sim.world.mechanisms().get(&piston) else {
            panic!("a piston")
        };
        let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][usize::from(p.facing)];
        let in_zone = piston.offset(dx, dy, 0);
        sim.world.submit(Command::SpawnCitizen { at: lever });
        sim.world.submit(Command::SpawnCitizen { at: in_zone });
        sim.world.apply_pending();
        let (stuck, _) = sim
            .world
            .citizens()
            .iter()
            .find(|(_, c)| c.pos == in_zone)
            .expect("a citizen spawned in the zone");
        sim.world.submit(Command::SetLabors {
            citizen: stuck,
            labors: sim::Labors::NONE,
        });
        click_line(&mut sim, &mut view, "Pull lever");
        let mut said = false;
        for _ in 0..600 {
            sim.world.step();
            let lines = side_lines(&sim, &view);
            let shown = lines.iter().any(|(_, l)| l == "Citizen in the way");
            assert_eq!(shown, sim.world.piston_blocked(piston));
            said |= shown;
        }
        assert!(said, "the page never said so");
    }

    fn lever_links(sim: &Sim, lever: Pos) -> Vec<Pos> {
        match sim.world.mechanisms().get(&lever) {
            Some(Mech::Lever(l)) => l.links.iter().copied().collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn every_tool_in_the_menus_is_named_and_the_mechanisms_are_buildable() {
        for kind in [
            MechKind::Lever,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::Piston,
        ] {
            let tool = Tool::Build(Piece::Mechanism(kind));
            assert!(
                CATEGORIES
                    .iter()
                    .any(|(_, _, tools)| tools.iter().any(|&(t, _)| t == tool))
            );
            assert!(tool.name().starts_with("Build: "));
            assert!(PIECES.contains(&Piece::Mechanism(kind)));
        }
        assert_eq!(
            cost_text(Piece::Mechanism(MechKind::Trap)),
            "1 mechanism + 1 metal"
        );
    }

    #[test]
    fn the_floor_tool_is_a_button_in_build_and_a_drag_plans_floors() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        let tool = Tool::Build(Piece::Floor);
        assert!(
            build
                .2
                .iter()
                .any(|&(t, l)| t == tool && l == "Floor or roof")
        );
        let area = Area::new(Pos::new(0, 0, 3), Pos::new(2, 2, 3));
        let mut view = test_view();
        view.act(Action::Pick(tool));
        assert_eq!(view.tool, tool);
        assert!(view.tool.paints());
        assert_eq!(view.command(area), Some(Command::PlanFloor { area }));
        assert_eq!(cost_text(Piece::Floor), "1 of any material");
    }

    #[test]
    fn a_roofed_sunroot_plot_says_it_is_stalled_and_a_dragged_floor_spans_from_a_wall() {
        let z = 10;
        let mut map = Map::layered(1, 1, 1, z, &mut Rng::new(1));
        map.set(
            Pos::new(5, 4, z),
            sim::Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
        );
        let mut sim = Sim::running(World::new(map));
        let plot = Pos::new(6, 4, z);
        for command in [
            Command::SpawnCitizen {
                at: Pos::new(2, 2, z),
            },
            Command::SetFarm {
                area: Area::single(plot),
                on: true,
            },
            Command::AddGoods {
                at: Pos::new(3, 2, z),
                material: material::SUNROOT_SEED,
                amount: 2,
            },
            Command::AddGoods {
                at: Pos::new(4, 2, z),
                material: material::BLOCK,
                amount: 6,
            },
            Command::AddGoods {
                at: Pos::new(3, 3, z),
                material: material::FOOD,
                amount: 100,
            },
            Command::AddGoods {
                at: Pos::new(4, 3, z),
                material: material::DRINK,
                amount: 100,
            },
            Command::AddItem {
                at: Pos::new(2, 3, z),
                kind: sim::ItemKind::Stool,
                material: material::WOOD,
            },
        ] {
            sim.world.submit(command);
        }
        sim.world.apply_pending();
        let mut guard = 0;
        while sim.world.farms()[&plot].crop.is_none() {
            sim.world.step();
            guard += 1;
            assert!(guard < 3000, "the crop was never planted");
        }
        let mut view = test_view();
        view.hover = Some(plot);
        assert!(
            hud::info_text(&sim, &view)
                .to_lowercase()
                .contains("sunroot growing")
        );
        view.act(Action::Pick(Tool::Build(Piece::Floor)));
        let area = Area::new(Pos::new(5, 4, z + 1), Pos::new(7, 4, z + 1));
        sim.world
            .submit(view.command(area).expect("the floor tool acts on a drag"));
        sim.world.apply_pending();
        assert_eq!(sim.world.sites().len(), 3);
        while sim.world.map().get(plot.up()).unwrap().shape() != Shape::Floor {
            sim.world.step();
            guard += 1;
            assert!(guard < 6000, "the roof was never built");
        }
        let grown = sim.world.farms()[&plot].crop.expect("kept").growth;
        for _ in 0..3 * sim::GROW_PERIOD {
            sim.world.step();
        }
        assert_eq!(sim.world.farms()[&plot].crop.expect("kept").growth, grown);
        view.tool = Tool::Select;
        let text = hud::info_text(&sim, &view);
        assert!(
            text.to_lowercase().contains("sunroot stalled under a roof"),
            "{text}"
        );
    }

    #[test]
    fn the_stair_and_ramp_buttons_pick_their_tools_and_a_drag_plans_them() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for (piece, label, plan) in [
            (Piece::Stair, "Stair", Command::PlanStairwell { area }),
            (Piece::Ramp, "Ramp", Command::PlanRamp { area }),
        ] {
            let tool = Tool::Build(piece);
            assert!(build.2.iter().any(|&(t, l)| t == tool && l == label));
            assert!(PIECES.contains(&piece));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(
                tool.name().to_lowercase(),
                if piece == Piece::Stair {
                    "build: stairwell"
                } else {
                    "build: ramp"
                }
            );
            assert_eq!(view.command(area), Some(plan), "a drag with {label}");
            assert_eq!(cost_text(piece), "2 of any material");
        }
    }

    #[test]
    fn the_stairwell_tool_is_the_only_stair_button_and_u_picks_it() {
        let all: Vec<_> = CATEGORIES.iter().flat_map(|c| c.2.iter()).collect();
        assert!(!all.iter().any(|&&(t, _)| t == Tool::Dig(DigKind::Stair)));
        let (_, _, action, _) = KEYS
            .iter()
            .find(|k| k.1 == KeyCode::KeyU)
            .expect("U is bound");
        assert_eq!(*action, Action::Pick(Tool::Build(Piece::Stair)));
    }

    #[test]
    fn the_level_buttons_stretch_a_stairwell_drag_up_and_down() {
        let world = new_sim(1, AREA).world;
        let mut view = test_view();
        let (up, down) = (Action::WellUp, Action::WellDown);
        assert!(!view.shown(&world, up) && !view.shown(&world, down));
        view.act(Action::Pick(Tool::Build(Piece::Stair)));
        assert!(view.shown(&world, up) && view.shown(&world, down));
        let area = Area::new(Pos::new(2, 3, 5), Pos::new(4, 3, 5));
        assert_eq!(view.command(area), Some(Command::PlanStairwell { area }));
        view.act(up);
        view.act(up);
        view.act(down);
        let tall = Area::new(Pos::new(2, 3, 4), Pos::new(4, 3, 7));
        assert_eq!(
            view.command(area),
            Some(Command::PlanStairwell { area: tall })
        );
        for _ in 0..MAX_WELL {
            view.act(up);
        }
        assert_eq!(view.well_up, 1, "the count wraps to none and on");
        view.act(Action::Pick(Tool::Build(Piece::Ramp)));
        assert!(!view.shown(&world, up));
    }

    #[test]
    fn the_swap_button_picks_a_tool_and_a_drag_swaps_stairs_and_ramps() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        assert!(build.2.iter().any(|&(t, _)| t == Tool::Convert));
        let area = Area::new(Pos::new(1, 1, 5), Pos::new(2, 2, 5));
        let mut view = test_view();
        view.act(Action::Pick(Tool::Convert));
        assert_eq!(view.command(area), Some(Command::SwapSlopes { area }));
        assert_eq!(view.tool.name(), "Swap stair and ramp");
    }

    #[test]
    fn a_stair_drag_puts_a_stair_site_in_the_world() {
        let mut sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(Piece::Stair)));
        let command = view.command(area).expect("a stair plan");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert_eq!(
            sim.world.sites().get(&at).map(|s| s.piece),
            Some(Piece::Stair)
        );
    }

    #[test]
    fn the_clean_orders_are_buttons_in_orders_and_a_drag_marks_or_unmarks_gore() {
        let orders = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Orders)
            .expect("orders category");
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        for (on, label) in [(true, "Clean"), (false, "Unmark cleaning")] {
            let tool = Tool::Clean(on);
            assert!(orders.2.iter().any(|&(t, l)| t == tool && l == label));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(tool.name(), label);
            assert_eq!(
                view.command(area),
                Some(Command::MarkGore { area, on }),
                "a drag with {label} sends the order"
            );
        }
    }

    #[test]
    fn the_compost_tools_are_buttons_and_drags_send_their_orders() {
        let zones = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Zones)
            .expect("zones category");
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        for on in [true, false] {
            let tool = Tool::Fertilize(on);
            assert!(zones.2.iter().any(|&(t, _)| t == tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::SetFertilize { area, on }));
            let tool = Tool::Soil(on);
            assert!(zones.2.iter().any(|&(t, _)| t == tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::SpreadSoil { area, on }));
        }
    }

    #[test]
    fn the_compost_bin_is_a_build_button() {
        let tool = Tool::Build(Piece::Furniture(Furniture::CompostBin));
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        assert!(build.2.iter().any(|&(t, _)| t == tool));
        let mut view = test_view();
        view.act(Action::Pick(tool));
        assert_eq!(view.tool, tool);
    }

    #[test]
    fn a_lever_with_nothing_to_pull_still_shows_its_page_and_a_gone_lever_closes_it() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        view.drop_stale_page(&sim.world);
        assert!(view.site_page.is_some());
        let other = lever.offset(1, 0, 0);
        view.site_page = Some(hud::SitePage::Lever(other));
        view.drop_stale_page(&sim.world);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn clicking_a_workshop_opens_its_page_and_esc_steps_back() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.act(Action::Panel(Panel::Citizens));
        open_shop_page(&mut sim, &mut view, at);
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Forge");
        assert_eq!(lines.last().unwrap().1, "Back");
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
        assert_eq!(side_lines(&sim, &view)[0].1, "Citizens (F2)");
        open_shop_page(&mut sim, &mut view, at);
        view.hover = Some(at.offset(0, 0, 0));
        dispatch(&mut view, &mut sim, Action::Back);
        assert_eq!(view.site_page, None);
        open_shop_page(&mut sim, &mut view, at);
        view.hover = Some(Pos::new(0, 0, at.z));
        view.click_site(&sim.world);
        assert_eq!(view.site_page, None, "bare ground closes the page");
    }

    #[test]
    fn the_workshop_page_buttons_do_what_the_keys_do() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let shop = |sim: &Sim| sim.world.workshops()[&at].clone();
        click_cell(&mut sim, &mut view, "Orders ", "+");
        click_cell(&mut sim, &mut view, "Orders ", "+");
        assert_eq!(shop(&sim).orders, 2);
        click_cell(&mut sim, &mut view, "Orders ", "-");
        assert_eq!(shop(&sim).orders, 1);
        click_cell(&mut sim, &mut view, "Keep", "+");
        click_cell(&mut sim, &mut view, "Keep", "+");
        assert_eq!(shop(&sim).keep, 2 * KEEP_STEP);
        click_cell(&mut sim, &mut view, "Keep", "-");
        assert_eq!(shop(&sim).keep, KEEP_STEP);
        let shown: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        assert!(shown.contains(&"Orders 1".to_string()), "{shown:?}");
        assert!(shown.iter().any(|l| l.starts_with("Keep 5 ")), "{shown:?}");
        let second = Action::Shop(at, ShopEdit::SetRecipe(1));
        let row = side_lines(&sim, &view)
            .into_iter()
            .find(|l| l.0 == Some(second))
            .expect("a second recipe row");
        dispatch(&mut view, &mut sim, row.0.unwrap());
        sim.world.apply_pending();
        assert_eq!(shop(&sim).recipe, 1);
    }

    #[test]
    fn a_one_recipe_workshop_says_so_instead_of_offering_next_recipe() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Smelter);
        open_shop_page(&mut sim, &mut view, at);
        let lines = side_lines(&sim, &view);
        let recipe = lines.iter().find(|l| l.1.contains(" <- ")).unwrap();
        assert_eq!(recipe.0, None, "one recipe is not a button");
        assert!(
            lines
                .iter()
                .all(|l| !matches!(l.0, Some(Action::Shop(_, ShopEdit::SetRecipe(_)))))
        );
    }

    #[test]
    fn clicking_a_worker_allows_then_forbids_them() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Stonecutter);
        open_shop_page(&mut sim, &mut view, at);
        let (unassigned, _) = pages::worker_sections(&sim.world);
        let id = unassigned[0];
        let name = pages::name_of(&sim.world, id);
        click_line(&mut sim, &mut view, "Choose workers");
        click_line(&mut sim, &mut view, &format!("{name}:"));
        assert!(sim.world.workshops()[&at].allowed.contains(&id));
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with(&name) && l.1.ends_with(", allowed"))
        );
        click_line(&mut sim, &mut view, &format!("{name}:"));
        assert!(sim.world.workshops()[&at].allowed.is_empty());
    }

    #[test]
    fn the_link_buttons_arm_linking_and_the_next_stockpile_click_links() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Stonecutter);
        let tile = at.offset(0, 2, 0);
        sim.world.submit(Command::SetStockpile {
            area: Area::single(tile),
            on: true,
        });
        sim.world.apply_pending();
        assert!(sim.world.stockpile().contains(&tile));
        open_shop_page(&mut sim, &mut view, at);
        for (label, link) in [("Input from", Link::TakeFrom), ("Product to", Link::GiveTo)] {
            click_line(&mut sim, &mut view, label);
            assert_eq!(view.linking, Some(link));
            assert!(
                side_lines(&sim, &view)
                    .iter()
                    .any(|l| l.1 == format!("{label}: click a stockpile"))
            );
            view.hover = Some(at);
            assert_eq!(
                view.click_site(&sim.world),
                None,
                "a workshop is no stockpile"
            );
            assert_eq!(view.linking, Some(link));
            view.hover = Some(tile);
            let command = view.click_site(&sim.world).expect("links");
            assert_eq!(view.linking, None);
            sim.world.submit(command);
            sim.world.apply_pending();
            assert!(sim.world.workshops()[&at].links(link).contains(&tile));
        }
        click_line(&mut sim, &mut view, "Input from");
        click_line(&mut sim, &mut view, "Input from");
        assert_eq!(view.linking, None, "the button again disarms");
        click_line(&mut sim, &mut view, "Input from");
        view.act(Action::Back);
        assert_eq!((view.linking, view.site_page.is_some()), (None, true));
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn clicking_a_bedroom_opens_its_page_where_a_row_gives_the_room() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(view.click_site(&sim.world), None);
        let Some(hud::SitePage::Bedroom(zone)) = view.site_page else {
            panic!("bedroom page");
        };
        assert_eq!(side_lines(&sim, &view)[0].1, "Bedroom");
        let (unassigned, _) = pages::sleeper_sections(&sim.world);
        let id = unassigned[0];
        let name = pages::name_of(&sim.world, id);
        click_line(&mut sim, &mut view, &name);
        assert_eq!(sim.world.zones().get(zone).unwrap().owner, Some(id));
        assert!(sim.world.zones().get(zone).unwrap().locked);
        click_line(&mut sim, &mut view, "Free the room");
        assert_eq!(sim.world.zones().get(zone).unwrap().owner, None);
    }

    #[test]
    fn a_page_closes_when_its_workshop_is_gone() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        view.act(Action::PickLink(at, Link::GiveTo));
        view.drop_stale_page(&sim.world);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.site_page = Some(hud::SitePage::Workshop(at.offset(1, 0, 0)));
        view.drop_stale_page(&sim.world);
        assert_eq!((view.site_page, view.linking), (None, None));
    }

    #[test]
    fn workers_list_the_unassigned_first_each_best_crafter_first() {
        let mut sim = world_sim_seeded(1);
        let a = place_shop(&mut sim, WorkshopKind::Stonecutter);
        let b = place_shop(&mut sim, WorkshopKind::Forge);
        let level = |sim: &Sim, id| {
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .skills
                .level(Labors::CRAFTING)
        };
        let (all, rest) = pages::worker_sections(&sim.world);
        assert!(rest.is_empty(), "nobody is assigned yet");
        let levels: Vec<u8> = all.iter().map(|&id| level(&sim, id)).collect();
        assert!(levels.len() >= 4, "{levels:?}");
        assert!(levels.windows(2).all(|w| w[0] >= w[1]), "{levels:?}");
        assert!(
            levels[0] > levels[levels.len() - 1],
            "skills differ: {levels:?}"
        );
        for w in all.windows(2) {
            if level(&sim, w[0]) == level(&sim, w[1]) {
                assert!(w[0] < w[1], "ties go by id");
            }
        }
        let best = all[0];
        let worst = all[all.len() - 1];
        for (at, citizen) in [(a, worst), (b, best)] {
            sim.world.submit(Command::SetAllowed {
                at,
                citizen,
                allowed: true,
            });
        }
        sim.world.apply_pending();
        let (unassigned, assigned) = pages::worker_sections(&sim.world);
        assert!(!unassigned.contains(&best) && !unassigned.contains(&worst));
        assert_eq!(assigned, vec![best, worst], "ranked by skill");
        assert_eq!(unassigned.len(), all.len() - 2);
        let mut view = test_view();
        open_shop_page(&mut sim, &mut view, a);
        click_line(&mut sim, &mut view, "Choose workers");
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        let at = |s: &str| lines.iter().position(|l| l == s).unwrap();
        assert!(at("Unassigned") < at("Assigned"));
        let first = pages::name_of(&sim.world, unassigned[0]);
        assert!(lines[at("Unassigned") + 1].starts_with(&first));
        let top = pages::name_of(&sim.world, best);
        assert!(lines[at("Assigned") + 1].starts_with(&top));
    }

    #[test]
    fn bedroom_list_puts_citizens_without_a_bedroom_first_in_panel_order() {
        let mut sim = world_sim();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        let zone = sim.world.zone_at(at).unwrap().0;
        let order: Vec<CitizenId> = hud::citizen_lines(&sim.world, false)
            .into_iter()
            .map(|l| l.0)
            .collect();
        let (all, none) = pages::sleeper_sections(&sim.world);
        assert!(none.is_empty());
        assert_eq!(all, order, "panel order inside a section");
        let owner = order[1];
        sim.world.submit(Command::AssignBedroom {
            zone,
            citizen: Some(owner),
        });
        sim.world.apply_pending();
        let (unassigned, housed) = pages::sleeper_sections(&sim.world);
        assert_eq!(housed, vec![owner]);
        let rest: Vec<CitizenId> = order.iter().copied().filter(|&c| c != owner).collect();
        assert_eq!(unassigned, rest);
    }

    #[test]
    fn hover_text_never_names_a_key() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        let tile = at.offset(0, 2, 0);
        sim.world.submit(Command::SetStockpile {
            area: Area::single(tile),
            on: true,
        });
        sim.world.apply_pending();
        open_shop_page(&mut sim, &mut view, at);
        for p in [at, tile] {
            view.hover = Some(p);
            let text = hud::info_text(&sim, &view);
            assert!(!text.contains("Shift"), "{text}");
        }
        view.hover = Some(at);
        assert!(hud::info_text(&sim, &view).contains(&format!(
            "recipe 1 of {})",
            WorkshopKind::Forge.recipes().len()
        )));
        view.hover = Some(tile);
        click_line(&mut sim, &mut view, "Input from");
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Input for the forge"), "{text}");
    }

    #[test]
    fn hovering_a_job_above_reach_says_which_step_it_needs() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut map = sim::Map::new(
            1,
            1,
            1,
            sim::Tile::new(sim::material::STONE, sim::Shape::Wall),
        );
        for (x, y) in (0..6).flat_map(|x| (0..4).map(move |y| (x, y))) {
            map.set(
                Pos::new(x, y, 5),
                sim::Tile::new(sim::material::STONE, sim::Shape::Floor),
            );
        }
        map.reveal_from([Pos::new(0, 0, 5)]);
        sim.world = World::new(map);
        let start = Pos::new(0, 0, 5);
        sim.world.submit(Command::SpawnCitizen { at: start });
        let target = Pos::new(3, 2, 6);
        sim.world.submit(Command::Designate {
            area: Area::single(target),
            order: sim::DigOrder::new(sim::DigKind::Floor),
        });
        sim.world.apply_pending();
        view.hover = Some(target);
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Needs a stool\nNone free\nWaits"), "{text}");
        sim.world.submit(Command::AddItem {
            at: start,
            kind: sim::ItemKind::Stool,
            material: sim::material::WOOD,
        });
        sim.world.apply_pending();
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Needs a stool"), "{text}");
        assert!(!text.contains("None free"), "{text}");
        sim.world.submit(Command::AddItem {
            at: start,
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        let mut said = String::new();
        for _ in 0..600 {
            sim.world.step();
            let c = sim.world.citizens().get(id).unwrap();
            if c.climb.is_some_and(|k| k.up) {
                said = hud::doing(&sim.world, id, c);
                break;
            }
        }
        assert!(said.contains(", up on a stool"), "{said}");
    }

    #[test]
    fn the_side_panel_and_help_are_scrolling_lists() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = bevy::ecs::world::World::new();
        world
            .run_system_once(|mut commands: Commands| spawn_panels(&mut commands))
            .unwrap();
        let mut lists = world.query_filtered::<Entity, With<SideList>>();
        let side = lists.single(&world).unwrap();
        scroll::assert_has_bar(&mut world, side);
        assert!(world.get::<scroll::Scroll>(side).unwrap().measured);
        let mut help = world.query_filtered::<&Children, With<HelpPanel>>();
        let wrapper = help.single(&world).unwrap();
        let viewport = wrapper[0];
        scroll::assert_has_bar(&mut world, viewport);
    }

    #[test]
    fn the_workshop_page_edits_ingredients_burrow_input_and_skill_range_by_click() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Brewery);
        view.act(Action::Panel(Panel::Citizens));
        open_shop_page(&mut sim, &mut view, at);
        let shop = |sim: &Sim| sim.world.workshops()[&at].clone();
        assert!(!shop(&sim).burrow_input);
        click_line(&mut sim, &mut view, "Burrow only");
        assert!(shop(&sim).burrow_input);
        let lines = side_lines(&sim, &view);
        assert!(lines.iter().any(|l| l.1 == "Burrow only: on"));
        assert!(shop(&sim).refused.is_empty());
        let takes: Vec<String> = lines
            .iter()
            .filter(|l| matches!(l.0, Some(Action::Shop(_, ShopEdit::Ingredient(_)))))
            .map(|l| l.1.clone())
            .collect();
        assert_eq!(takes.len(), 2, "{takes:?}");
        assert!(takes.iter().all(|t| t.ends_with(": on")));
        click_line(&mut sim, &mut view, &takes[0]);
        assert_eq!(shop(&sim).refused.len(), 1);
        click_line(&mut sim, &mut view, &takes[0].replace(": on", ": off"));
        assert!(shop(&sim).refused.is_empty());
        let before = shop(&sim);
        click_after(&mut sim, &mut view, "Crafting skill", "least", "+");
        assert_eq!(
            shop(&sim).min_skill,
            (before.min_skill + 1).min(sim::MAX_LEVEL)
        );
        click_after(&mut sim, &mut view, "Crafting skill", "least", "-");
        assert_eq!(shop(&sim).min_skill, before.min_skill);
        click_after(&mut sim, &mut view, "Crafting skill", "most", "-");
        assert_eq!(shop(&sim).max_skill, before.max_skill.saturating_sub(1));
        click_after(&mut sim, &mut view, "Crafting skill", "most", "+");
        assert_eq!(shop(&sim).max_skill, before.max_skill);
        let lines = side_lines(&sim, &view);
        assert!(lines.iter().any(|l| l.1.starts_with("Crafting skill ")));
    }

    #[test]
    fn every_category_opens_its_tray_and_the_build_tray_hides_extra_workshops() {
        let world = new_sim(1, AREA).world;
        for &(category, ..) in &CATEGORIES {
            let mut view = test_view();
            view.act(Action::Category(category));
            assert_eq!(view.category, Some(category));
            let shown = CATEGORIES
                .iter()
                .find(|c| c.0 == category)
                .unwrap()
                .2
                .iter()
                .filter(|&&(t, _)| view.shown(&world, Action::Pick(t)))
                .count();
            assert!(shown > 0, "{category:?} shows nothing");
            view.act(Action::Category(category));
            assert_eq!(view.category, None, "a second click closes it");
        }
        let mut view = test_view();
        view.act(Action::Category(Category::Build));
        assert!(view.shown(&world, Action::MoreShops));
        let count = |view: &View| {
            PIECES
                .iter()
                .filter(|&&p| view.shown(&world, Action::Pick(Tool::Build(p))))
                .count()
        };
        let few = count(&view);
        view.act(Action::MoreShops);
        assert!(view.more_shops);
        assert_eq!(count(&view), few + extra_shops());
        view.act(Action::MoreShops);
        assert!(!view.more_shops);
        assert_eq!(count(&view), few);
        view.act(Action::Category(Category::Dig));
        assert!(!view.shown(&world, Action::MoreShops));
    }

    #[test]
    fn every_tool_is_reachable_from_a_tray() {
        let tools: Vec<Tool> = CATEGORIES
            .iter()
            .flat_map(|c| c.2.iter())
            .map(|t| t.0)
            .collect();
        for tool in [
            Tool::Fertilize(true),
            Tool::Fertilize(false),
            Tool::Soil(true),
            Tool::Soil(false),
            Tool::Zone(Some(ZoneKind::Hospital)),
            Tool::Build(Piece::Furniture(Furniture::CompostBin)),
        ] {
            assert!(tools.contains(&tool), "{tool:?} has no button");
        }
        for &(tool, _) in CATEGORIES.iter().flat_map(|c| c.2.iter()) {
            assert!(tool.category().is_some(), "{tool:?}");
        }
        let land = CATEGORIES
            .iter()
            .find(|c| c.2.iter().any(|t| t.0 == Tool::Soil(true)))
            .unwrap();
        assert_eq!(land.0, Category::Zones);
    }

    #[test]
    fn the_menu_holds_its_buttons_and_esc_opens_and_closes_it() {
        let names: Vec<Action> = menu_buttons().iter().map(|b| b.0).collect();
        for want in [
            Action::QuickSave,
            Action::QuickLoad,
            Action::Panel(Panel::Settings),
            Action::ToggleHelp,
            Action::ToTitle,
        ] {
            assert!(names.contains(&want), "{want:?}");
        }
        let mut view = test_view();
        view.act(Action::Menu);
        assert!(view.menu);
        view.act(Action::Back);
        assert!(!view.menu);
        view.act(Action::Menu);
        view.act(Action::Menu);
        assert!(!view.menu);
        view.act(Action::Menu);
        view.act(Action::Tool(Tool::Dig(DigKind::Floor)));
        view.act(Action::Back);
        assert!(!view.menu, "Esc closes the menu first");
        assert_eq!(view.tool, Tool::Dig(DigKind::Floor));
    }

    #[test]
    fn a_citizen_row_opens_the_card_and_close_clears_it() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(hud::card(&sim, &view).is_none());
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.act(Action::SelectCitizen(id));
        let card = hud::card(&sim, &view).expect("a card");
        assert!(!card.name.is_empty());
        assert!(card.debug.is_empty(), "debug is off");
        view.act(Action::ToggleDebug);
        assert!(!hud::card(&sim, &view).unwrap().debug.is_empty());
        view.act(Action::CloseCard);
        assert!(hud::card(&sim, &view).is_none());
    }

    #[test]
    fn the_doctor_button_toggles_the_selected_citizen() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        assert_eq!(view.world_command(Action::ToggleDoctor, &sim.world), None);
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        for on in [true, false] {
            let command = view
                .world_command(Action::ToggleDoctor, &sim.world)
                .unwrap();
            assert_eq!(command, Command::SetDoctor { citizen: id, on });
            sim.world.submit(command);
            sim.world.apply_pending();
            assert_eq!(sim.world.citizens().get(id).unwrap().doctor, on);
        }
    }

    #[test]
    fn the_hospital_zone_button_paints_a_hospital() {
        let mut view = test_view();
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(1, 1, 0));
        view.act(Action::Pick(Tool::Zone(Some(ZoneKind::Hospital))));
        assert!(view.tool.drags());
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Hospital)
            })
        );
    }

    #[test]
    fn f12_toggles_debug_and_the_key_table_has_seventy_eight_bindings() {
        assert_eq!(KEYS.len(), 80);
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F12, Action::ToggleDebug))
        );
        let mut view = test_view();
        assert!(!view.debug);
        view.act(Action::ToggleDebug);
        assert!(view.debug);
        view.act(Action::ToggleDebug);
        assert!(!view.debug);
    }

    #[test]
    fn opening_build_after_shift_x_leaves_the_select_tool() {
        let mut view = test_view();
        view.act(Action::Tool(Tool::Fell(true)));
        assert_eq!(view.tool, Tool::Fell(true));
        view.act(Action::Category(Category::Build));
        assert_eq!(view.category, Some(Category::Build));
        assert_eq!(view.tool, Tool::Select);
    }

    fn in_category(category: Category, tool: Tool) -> bool {
        CATEGORIES
            .iter()
            .find(|c| c.0 == category)
            .is_some_and(|c| c.2.iter().any(|&(t, _)| t == tool))
    }

    #[test]
    fn replace_and_engrave_are_buttons_and_drags_send_their_orders() {
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        assert!(in_category(Category::Build, Tool::Replace));
        view.act(Action::Pick(Tool::Replace));
        assert_eq!(view.tool, Tool::Replace);
        assert!(view.tool.drags());
        assert_eq!(view.command(area), Some(Command::PlanReplace { area }));
        for on in [true, false] {
            let tool = Tool::Engrave(on);
            assert!(in_category(Category::Orders, tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert!(view.tool.drags());
            assert_eq!(view.command(area), Some(Command::MarkEngrave { area, on }));
        }
        view.act(Action::Tool(Tool::Engrave(true)));
        view.act(Action::Tool(Tool::Engrave(true)));
        assert_eq!(
            view.tool,
            Tool::Engrave(false),
            "the key flips engrave and unmark"
        );
        assert_eq!(Tool::Engrave(true).name(), "Engrave");
        assert_eq!(Tool::Engrave(false).name(), "Unmark engraving");
    }

    #[test]
    fn the_temple_tavern_and_jail_zones_and_the_depot_and_offering_place_are_buttons() {
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(1, 1, 0));
        let mut view = test_view();
        for kind in [ZoneKind::Temple, ZoneKind::Tavern, ZoneKind::Jail] {
            let tool = Tool::Zone(Some(kind));
            assert!(in_category(Category::Zones, tool), "{kind:?}");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(
                view.command(area),
                Some(Command::SetZone {
                    area,
                    zone: Some(kind)
                })
            );
        }
        for furniture in [Furniture::Depot, Furniture::OfferingPlace] {
            let tool = Tool::Build(Piece::Furniture(furniture));
            assert!(PIECES.contains(&Piece::Furniture(furniture)));
            assert!(in_category(Category::Build, tool), "{furniture:?}");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
        }
        assert_eq!(PIECES.len(), 65);
    }

    #[test]
    fn the_two_and_a_half_d_toggle_is_a_button_and_the_backquote_key() {
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::Backquote, Action::Toggle25d))
        );
        let mut view = test_view();
        assert!(!view.deep);
        view.act(Action::Toggle25d);
        assert!(view.deep);
        assert!(view.active(Action::Toggle25d));
        view.act(Action::Toggle25d);
        assert!(!view.deep);
        assert!(!view.active(Action::Toggle25d));
        let sim = new_sim(1, AREA);
        assert!(
            view.world_command(Action::Toggle25d, &sim.world).is_none(),
            "a view change sends no command"
        );
    }

    #[test]
    fn the_posts_panel_lists_each_post_and_appoints_and_removes_by_click() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        view.act(Action::Panel(Panel::Posts));
        assert_eq!(Post::ALL.len(), 7);
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        for post in Post::ALL.into_iter().filter(|p| p.appointable()) {
            assert!(
                lines
                    .iter()
                    .any(|(a, _)| *a == Some(Action::PickPost(post))),
                "{post:?} is a button"
            );
        }
        assert!(
            !lines
                .iter()
                .any(|(a, _)| *a == Some(Action::PickPost(Post::Noble))),
            "the noble is not the player's to appoint"
        );
        let post = Post::Sheriff;
        view.act(Action::PickPost(post));
        let who = sim.world.citizens().iter().next().unwrap().0;
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        assert!(
            lines
                .iter()
                .any(|(a, _)| *a == Some(Action::Appoint(post, who)))
        );
        assert!(
            !lines
                .iter()
                .any(|(a, _)| matches!(a, Some(Action::Dismiss(_))))
        );
        dispatch(&mut view, &mut sim, Action::Appoint(post, who));
        sim.world.apply_pending();
        assert_eq!(sim.world.holder(post), Some(who));
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        assert!(lines.iter().any(|(a, _)| *a == Some(Action::Dismiss(post))));
        dispatch(&mut view, &mut sim, Action::Dismiss(post));
        sim.world.apply_pending();
        assert_eq!(sim.world.holder(post), None);
    }

    fn crime(solved: bool, fate: Option<sim::Fate>, culprit: CitizenId) -> sim::Crime {
        sim::Crime {
            id: 7,
            kind: sim::CrimeKind::Theft,
            tick: 0,
            at: Pos::new(0, 0, 0),
            culprit,
            culprit_name: "Tester".to_string(),
            victim: None,
            witnesses: Vec::new(),
            progress: 0,
            solved,
            fate,
        }
    }

    #[test]
    fn a_solved_crime_offers_jail_exile_and_pardon_and_each_click_sends_the_sentence() {
        let sim = new_sim(1, AREA);
        let who = sim.world.citizens().iter().next().unwrap().0;
        let open = crime_rows(&sim.world, &crime(false, None, who));
        let flat: Vec<_> = open.iter().flatten().collect();
        assert!(flat.iter().any(|(_, l)| l == "Seen by no one"));
        assert!(flat.iter().any(|(_, l)| l.contains("Appoint a sheriff")));
        assert!(
            !flat
                .iter()
                .any(|(a, _)| matches!(a, Some(Action::Sentence(..))))
        );
        let done = crime_rows(&sim.world, &crime(true, Some(sim::Fate::Pardoned), who));
        assert!(
            !done.iter().flatten().any(|(a, _)| a.is_some()),
            "a judged crime has no buttons"
        );
        let rows = crime_rows(&sim.world, &crime(true, None, who));
        let buttons: Vec<Action> = rows.iter().flatten().filter_map(|(a, _)| *a).collect();
        assert_eq!(
            buttons,
            [
                Action::Sentence(7, sim::Verdict::Exile),
                Action::Sentence(7, sim::Verdict::Pardon)
            ],
            "with no cell free the jail lines are not buttons"
        );
        let labels: Vec<_> = rows.iter().flatten().map(|(_, l)| l.clone()).collect();
        for days in sim::JAIL_CHOICES {
            assert!(labels.contains(&format!("Jail {days} days")));
        }
        let view = test_view();
        for verdict in [
            sim::Verdict::Exile,
            sim::Verdict::Pardon,
            sim::Verdict::Jail(3),
        ] {
            assert_eq!(
                view.world_command(Action::Sentence(7, verdict), &sim.world),
                Some(Command::Sentence { crime: 7, verdict })
            );
        }
    }

    #[test]
    fn the_justice_and_trade_panels_say_so_when_there_is_nothing_to_show() {
        let sim = new_sim(1, AREA);
        let justice = justice_rows(&sim.world, None);
        assert!(justice.iter().flatten().any(|(_, l)| l == "No crimes"));
        let trade = trade_rows(&sim.world);
        assert!(
            trade
                .iter()
                .flatten()
                .any(|(_, l)| l == "No caravan at the depot")
        );
        assert!(!trade.iter().flatten().any(|(a, _)| a.is_some()));
    }

    #[test]
    fn the_trade_buttons_send_their_commands_and_the_ban_toggle_flips() {
        let sim = new_sim(1, AREA);
        let view = test_view();
        let wood = sim::material::WOOD;
        for (side, add) in [
            (sim::TradeSide::Ask, true),
            (sim::TradeSide::Give, true),
            (sim::TradeSide::Ask, false),
        ] {
            assert_eq!(
                view.world_command(Action::TradeLot(side, wood, add), &sim.world),
                Some(Command::TradeLot {
                    side,
                    material: wood,
                    add
                })
            );
        }
        assert_eq!(
            view.world_command(Action::TradeClear, &sim.world),
            Some(Command::TradeClear)
        );
        assert_eq!(
            view.world_command(Action::TradeAccept, &sim.world),
            Some(Command::TradeAccept)
        );
        assert_eq!(
            view.world_command(Action::RefuseDemand, &sim.world),
            Some(Command::RefuseDemand)
        );
        assert_eq!(
            view.world_command(Action::ToggleBans, &sim.world),
            Some(Command::AllowBans {
                on: !sim.world.allows_bans()
            })
        );
    }
    #[test]
    fn the_storyteller_is_reached_by_the_menu_and_its_rows_change_the_world() {
        assert!(
            menu_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Storyteller))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Storyteller));
        assert_eq!(view.panel, Some(Panel::Storyteller));
        let rows = storyteller_rows(&sim.world);
        let cells: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        assert!(cells.contains(&Action::CycleDifficulty));
        assert!(cells.contains(&Action::TogglePauseThreats));
        let before = sim.world.difficulty();
        dispatch(&mut view, &mut sim, Action::CycleDifficulty);
        sim.world.apply_pending();
        assert_eq!(sim.world.difficulty(), before.next());
        assert!(!sim.world.threats_paused());
        dispatch(&mut view, &mut sim, Action::TogglePauseThreats);
        sim.world.apply_pending();
        assert!(sim.world.threats_paused());
        dispatch(&mut view, &mut sim, Action::TogglePauseThreats);
        sim.world.apply_pending();
        assert!(!sim.world.threats_paused());
    }

    #[test]
    fn the_alert_rows_raise_set_the_level_and_the_auto_switch() {
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        let level = sim.world.alert().level;
        dispatch(&mut view, &mut sim, Action::CycleAlertLevel);
        sim.world.apply_pending();
        assert_eq!(sim.world.alert().level, level.next());
        let auto = sim.world.alert().auto;
        dispatch(&mut view, &mut sim, Action::ToggleAlertAuto);
        sim.world.apply_pending();
        assert_eq!(sim.world.alert().auto, !auto);
        let cells: Vec<Action> = alert_rows(&sim.world)
            .iter()
            .flatten()
            .filter_map(|c| c.0)
            .collect();
        for want in [
            Action::ToggleAlert,
            Action::CycleAlertLevel,
            Action::ToggleAlertAuto,
        ] {
            assert!(cells.contains(&want), "{want:?} is a button");
        }
    }

    #[test]
    fn the_missions_panel_is_reached_by_clicking_and_its_picks_stick() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Missions))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Missions));
        assert_eq!(view.panel, Some(Panel::Missions));
        for kind in [sim::MissionKind::Tribute, sim::MissionKind::Raid] {
            dispatch(
                &mut view,
                &mut sim,
                Action::Mission(missions::Pick::Kind(kind)),
            );
            assert!(view.mission.is_picked(missions::Pick::Kind(kind)));
        }
        let cells: Vec<Action> = missions::rows(&sim.world, &view.mission)
            .iter()
            .flatten()
            .filter_map(|c| c.0)
            .collect();
        assert!(
            !cells.contains(&Action::Mission(missions::Pick::Send)),
            "no squad, nothing to send"
        );
    }
}

#[cfg(test)]
mod gate_m3b_tests {
    use super::*;

    fn colony_sim(citizens: i32) -> Sim {
        let mut sim = Sim::running(World::new(Map::layered(2, 2, 1, 10, &mut sim::Rng::new(3))));
        sim.world.set_migration(false);
        for i in 0..citizens {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(8 + i, 8, 10),
            });
        }
        for m in [
            sim::material::FOOD,
            sim::material::DRINK,
            sim::material::STONE,
        ] {
            sim.world.submit(Command::AddGoods {
                at: Pos::new(8, 11, 10),
                material: m,
                amount: 400,
            });
        }
        sim.world.apply_pending();
        sim
    }

    fn view() -> View {
        let mut view = tests_view();
        view.panel = None;
        view
    }

    fn tests_view() -> View {
        crate::tests::test_view()
    }

    fn all_buttons() -> Vec<(Action, &'static str)> {
        let mut all = bar_buttons();
        all.extend(menu_buttons());
        all
    }

    #[test]
    fn every_m3b_panel_has_a_button_and_a_key() {
        for (panel, key) in [
            (Panel::Needs, KeyCode::Digit0),
            (Panel::Housing, KeyCode::Semicolon),
            (Panel::Roles, KeyCode::Digit9),
            (Panel::AutoFort, KeyCode::Quote),
        ] {
            assert!(
                all_buttons().iter().any(|b| b.0 == Action::Panel(panel)),
                "{panel:?} has no button"
            );
            assert!(
                KEYS.iter()
                    .any(|k| k.1 == key && k.2 == Action::Panel(panel)),
                "{panel:?} has no key"
            );
        }
    }

    #[test]
    fn the_panels_open_and_close_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        for panel in [Panel::Needs, Panel::Housing, Panel::Roles, Panel::AutoFort] {
            v.needs = Some(planner::Snapshot::take(&sim.world));
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            assert_eq!(v.panel, Some(panel));
            assert!(side_rows(&sim, &v).len() > 1, "{panel:?} is empty");
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            assert_eq!(v.panel, None);
        }
    }

    #[test]
    fn the_auto_fort_panel_controls_all_send_orders() {
        let mut sim = colony_sim(3);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::AutoFort));
        let rows = side_rows(&sim, &v);
        let preset = rows[1]
            .iter()
            .find(|c| c.1 == sim::Preset::Overseer.name())
            .and_then(|c| c.0)
            .expect("a button per preset");
        dispatch(&mut v, &mut sim, preset);
        sim.world.apply_pending();
        assert_eq!(sim.world.auto_level(sim::AutoPart::Zones), 2);
        let rows = side_rows(&sim, &v);
        let zones = rows
            .iter()
            .find(|r| r[0].1.starts_with("Zones"))
            .expect("a row per part");
        let set = zones
            .iter()
            .find(|c| c.1 == "1")
            .and_then(|c| c.0)
            .expect("a level button");
        dispatch(&mut v, &mut sim, set);
        sim.world.apply_pending();
        assert_eq!(sim.world.auto_level(sim::AutoPart::Zones), 1);
        let area = zones
            .iter()
            .find(|c| c.1 == "Set area")
            .and_then(|c| c.0)
            .unwrap();
        dispatch(&mut v, &mut sim, area);
        assert_eq!(v.tool, Tool::AutoArea);
        assert_eq!(v.auto_part, Some(sim::AutoPart::Zones));
        sim.world.submit(Command::SetAutoArea {
            part: sim::AutoPart::Zones,
            area: Some(Area::new(Pos::new(0, 0, 10), Pos::new(5, 5, 10))),
        });
        sim.world.apply_pending();
        let rows = side_rows(&sim, &v);
        let clear = rows
            .iter()
            .flatten()
            .find(|c| c.1 == "Clear area")
            .and_then(|c| c.0)
            .expect("Clear area shows once an area is set");
        dispatch(&mut v, &mut sim, clear);
        sim.world.apply_pending();
        assert!(sim.world.auto_area(sim::AutoPart::Zones).is_none());
    }

    #[test]
    fn pending_changes_accept_reject_undo_by_clicking() {
        let mut sim = colony_sim(12);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::AutoFort));
        dispatch(&mut v, &mut sim, Action::AutoPreset(sim::Preset::Overseer));
        for _ in 0..(sim::DAY_TICKS * 6) {
            sim.world.step();
        }
        assert!(
            !sim.world.auto_pending().is_empty(),
            "an Overseer colony queues changes"
        );
        let rows = side_rows(&sim, &v);
        let all: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        assert!(all.contains(&Action::AutoAcceptAll));
        let first = sim.world.auto_pending().first().unwrap().id;
        assert!(all.contains(&Action::AutoAccept(first)));
        assert!(all.contains(&Action::AutoReject(first)));
        dispatch(&mut v, &mut sim, Action::AutoReject(first));
        sim.world.apply_pending();
        assert!(sim.world.auto_pending().iter().all(|p| p.id != first));
        dispatch(&mut v, &mut sim, Action::AutoAcceptAll);
        sim.world.apply_pending();
        assert!(sim.world.auto_pending().is_empty());
        dispatch(&mut v, &mut sim, Action::AutoPreset(sim::Preset::FullAuto));
        for _ in 0..(sim::DAY_TICKS * 6) {
            sim.world.step();
        }
        let undo = side_rows(&sim, &v)
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::AutoUndo(id)) => Some(id),
                _ => None,
            });
        if let Some(id) = undo {
            dispatch(&mut v, &mut sim, Action::AutoUndo(id));
            sim.world.apply_pending();
            assert!(sim.world.check_invariants().is_ok());
        }
    }

    #[test]
    fn fix_opens_the_needs_panel_and_accept_or_cancel_closes_the_preview() {
        let mut sim = colony_sim(12);
        let mut v = view();
        v.needs = Some(planner::Snapshot::take(&sim.world));
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Needs));
        let rows = side_rows(&sim, &v);
        let fixes: Vec<alerts::FixKind> = rows
            .iter()
            .flatten()
            .filter_map(|c| match c.0 {
                Some(Action::Fix(k)) => Some(k),
                _ => None,
            })
            .collect();
        assert!(!fixes.is_empty(), "twelve citizens lack something");
        let kind = fixes[0];
        v.panel = None;
        dispatch(&mut v, &mut sim, Action::Fix(kind));
        assert_eq!(v.panel, Some(Panel::Needs));
        assert_eq!(v.fix_row, Some(kind));
        let marked = side_rows(&sim, &v)
            .iter()
            .flatten()
            .any(|c| c.1.starts_with("> "));
        assert!(marked, "the fixed row is marked");
        dispatch(&mut v, &mut sim, Action::FixCancel);
        assert!(v.fix.is_none());
        let before = sim.world.state_hash();
        dispatch(&mut v, &mut sim, Action::Fix(kind));
        assert_eq!(sim.world.state_hash(), before, "a preview changes nothing");
        if v.fix.is_some() {
            dispatch(&mut v, &mut sim, Action::FixAccept);
            assert!(v.fix.is_none());
            sim.world.apply_pending();
            assert_ne!(sim.world.state_hash(), before, "accepting sends the orders");
        }
    }

    #[test]
    fn the_sort_row_flips_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        for panel in [Panel::Citizens, Panel::Work] {
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            let rows = side_rows(&sim, &v);
            let sort = rows
                .iter()
                .flatten()
                .find(|c| c.0 == Some(Action::ToggleSort))
                .unwrap_or_else(|| panic!("{panel:?} has a sort button"));
            let _ = sort;
            let was = v.attention_sort;
            dispatch(&mut v, &mut sim, Action::ToggleSort);
            assert_ne!(v.attention_sort, was);
            dispatch(&mut v, &mut sim, Action::ToggleSort);
            assert_eq!(v.attention_sort, was);
        }
    }

    #[test]
    fn the_housing_panel_edits_the_rules_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        sim.world.submit(Command::SetHousing {
            housing: sim::Housing {
                rules: vec![
                    sim::HousingRule::Seniority,
                    sim::HousingRule::Family,
                    sim::HousingRule::NearWork,
                ],
            },
        });
        sim.world.apply_pending();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Housing));
        let before = sim.world.housing().rules.clone();
        let rows = side_rows(&sim, &v);
        let click_of = |rows: &[PanelRow], text: &str| {
            rows.iter()
                .flatten()
                .find(|c| c.1 == text)
                .and_then(|c| c.0)
        };
        let up = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::Housing(homes::Click::Up(i))) => Some(i),
                _ => None,
            })
            .expect("an Up button past the first rule");
        dispatch(&mut v, &mut sim, Action::Housing(homes::Click::Up(up)));
        sim.world.apply_pending();
        let after = sim.world.housing().rules.clone();
        assert_eq!(after[up - 1], before[up]);
        assert_eq!(after[up], before[up - 1]);
        dispatch(&mut v, &mut sim, Action::Housing(homes::Click::Drop(0)));
        sim.world.apply_pending();
        assert_eq!(sim.world.housing().rules.len(), before.len() - 1);
        let rows = side_rows(&sim, &v);
        let add = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(a @ Action::Housing(homes::Click::Add(_))) => Some(a),
                _ => None,
            })
            .expect("a dropped rule can be added back");
        dispatch(&mut v, &mut sim, add);
        sim.world.apply_pending();
        assert_eq!(sim.world.housing().rules.len(), before.len());
        let _ = click_of;
    }

    #[test]
    fn the_roles_panel_edits_roles_by_clicking() {
        let mut sim = colony_sim(3);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Roles));
        let n = sim.world.roles().len();
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::New));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 1);
        let newest = *sim.world.roles().keys().max().unwrap();
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Pick(newest)));
        assert_eq!(v.roles.role, Some(newest));
        dispatch(
            &mut v,
            &mut sim,
            Action::Roles(roles::Edit::Labor(Labors::MINING)),
        );
        sim.world.apply_pending();
        assert!(sim.world.roles()[&newest].labors.contains(Labors::MINING));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Doctor));
        sim.world.apply_pending();
        assert!(sim.world.roles()[&newest].doctor);
        let id = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Toggle(id)));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Set(newest)));
        sim.world.apply_pending();
        assert!(
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .roles
                .contains(&newest)
        );
        dispatch(
            &mut v,
            &mut sim,
            Action::Roles(roles::Edit::NoHousing(true)),
        );
        sim.world.apply_pending();
        assert!(sim.world.citizens().get(id).unwrap().no_housing);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Clear));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Copy));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 2);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Remove));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 1);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::FreeBeds));
        sim.world.apply_pending();
        assert!(sim.world.check_invariants().is_ok());
    }

    #[test]
    fn burrow_buttons_send_orders() {
        let mut sim = colony_sim(2);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::NewBurrow);
        sim.world.apply_pending();
        let id = *sim.world.burrows().keys().next().expect("a burrow");
        dispatch(&mut v, &mut sim, Action::PickBurrow(id));
        assert_eq!(v.burrow, Some(id));
        let cid = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut v, &mut sim, Action::CycleBurrow(cid));
        sim.world.apply_pending();
        assert_eq!(sim.world.citizens().get(cid).unwrap().burrow, Some(id));
        dispatch(&mut v, &mut sim, Action::RemoveBurrow(id));
        sim.world.apply_pending();
        assert!(sim.world.burrows().is_empty());
    }

    #[test]
    fn the_fill_and_smooth_tools_are_picked_by_clicking() {
        let all = bar_buttons();
        let _ = all;
        let mut sim = colony_sim(1);
        let mut v = view();
        for tool in [Tool::FillArea, Tool::Smooth(true), Tool::Capture] {
            let listed = CATEGORIES
                .iter()
                .any(|c| c.2.iter().any(|&(t, _)| t == tool));
            assert!(listed, "{tool:?} is in a tray");
            dispatch(&mut v, &mut sim, Action::Tool(tool));
            assert_eq!(v.tool, tool);
        }
        let on = Tool::Smooth(true);
        assert!(
            CATEGORIES
                .iter()
                .any(|c| c.2.iter().any(|&(t, _)| t == Tool::Smooth(false)))
        );
        dispatch(&mut v, &mut sim, Action::Tool(on));
        dispatch(&mut v, &mut sim, Action::Tool(Tool::Smooth(false)));
        assert_eq!(v.tool, Tool::Smooth(false));
        assert!(
            !v.shown(&sim.world, Action::FillAccept),
            "no plan, no Accept"
        );
    }
}
