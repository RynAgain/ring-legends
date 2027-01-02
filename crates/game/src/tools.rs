//! The tools, their categories and the pieces the build tray offers.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    Select,
    Dig(DigKind),
    /// Levels a dragged box to the level it is dragged on.
    Flatten,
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
    /// Order citizens to scrub the blood from marked tiles, or take it back.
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
    /// A map tool of the Debug panel.
    Debug(crate::panels::DebugTool),
}

impl Tool {
    pub(crate) fn category(self) -> Option<Category> {
        CATEGORIES
            .iter()
            .find(|(_, _, tools)| tools.iter().any(|&(t, _)| t == self))
            .map(|&(c, ..)| c)
    }

    /// Whether `category`'s tray lists this tool. Cancel sits in two.
    pub(crate) fn listed_in(self, category: Category) -> bool {
        CATEGORIES
            .iter()
            .any(|(c, _, tools)| *c == category && tools.iter().any(|&(t, _)| t == self))
    }

    /// The tray to show for this tool: the open one if it lists the tool,
    /// so picking Cancel in Orders does not jump to Dig.
    pub(crate) fn home(self, open: Option<Category>) -> Option<Category> {
        open.filter(|&c| self.listed_in(c))
            .or_else(|| self.category())
    }

    /// Whether the priority applies to what this tool orders.
    pub(crate) fn uses_priority(self) -> bool {
        matches!(
            self,
            Tool::Dig(_) | Tool::Prioritize | Tool::Stamp | Tool::FillArea
        )
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Dig(kind) => dig_name(kind),
            Tool::Flatten => "Flatten area",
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
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::Jeweler))) => {
                "Build: jeweler"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaForge))) => {
                "Build: magma forge"
            }
            Tool::Build(Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaSmelter))) => {
                "Build: magma smelter"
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
            Tool::Build(Piece::Furniture(Furniture::Coffin)) => "Set up: coffin",
            Tool::Build(Piece::Furniture(Furniture::Statue)) => "Set up: statue",
            Tool::Build(Piece::Furniture(Furniture::Chest)) => "Set up: chest",
            Tool::Build(Piece::Furniture(Furniture::Wardrobe)) => "Set up: wardrobe",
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
            Tool::Zone(Some(ZoneKind::ThroneRoom)) => "Zone: throne room",
            Tool::Zone(Some(ZoneKind::BurialPit)) => "Zone: burial pit",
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
            Tool::Debug(t) => t.label(),
        }
    }

    /// Pressing the furniture tool again moves to the next piece.
    pub(crate) fn next_piece(piece: Piece) -> Piece {
        let at = PIECES.iter().position(|&p| p == piece).unwrap_or(0);
        PIECES[(at + 1) % PIECES.len()]
    }

    /// Pressing the zone tool again moves to the next zone kind.
    pub(crate) fn next_zone(kind: Option<ZoneKind>) -> Option<ZoneKind> {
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
            Some(ZoneKind::Warehouse) => Some(ZoneKind::ThroneRoom),
            Some(ZoneKind::ThroneRoom) => Some(ZoneKind::BurialPit),
            Some(ZoneKind::BurialPit) => None,
            None => Some(ZoneKind::Bedroom),
        }
    }

    /// Whether the tool lays belts, which turn on a rotate.
    pub(crate) fn is_belt(self) -> bool {
        matches!(self, Tool::Build(Piece::Furniture(Furniture::Belt(_))))
    }

    pub(crate) fn drags(self) -> bool {
        self != Tool::Select
    }

    /// Whether the paint shape applies. Stamps and zones always use a
    /// box, since each painted tile would replace the zone before it.
    pub(crate) fn paints(self) -> bool {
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

pub(crate) const BELT_TOOL: Tool = Tool::Build(Piece::Furniture(Furniture::Belt(0)));
pub(crate) const BED: Piece = Piece::Furniture(Furniture::Bed);

/// A toolbar button that opens a row of related tools.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Category {
    Dig,
    Zones,
    Build,
    Orders,
    Animals,
    Stamps,
}

pub(crate) const fn shop(kind: WorkshopKind) -> Tool {
    Tool::Build(Piece::Furniture(Furniture::Workshop(kind)))
}

pub(crate) type ToolButtons = &'static [(Tool, &'static str)];

/// Every tool by category, as the toolbar lists them.
pub(crate) const CATEGORIES: [(Category, &str, ToolButtons); 6] = [
    (
        Category::Dig,
        "Dig",
        &[
            (Tool::Dig(DigKind::Floor), "Mine"),
            (Tool::Dig(DigKind::Channel), "Channel"),
            (Tool::Dig(DigKind::Ramp), "Ramp"),
            (Tool::Dig(DigKind::Remove), "Remove stairs"),
            (Tool::Dig(DigKind::Deconstruct), "Deconstruct"),
            (Tool::Flatten, "Flatten"),
            (Tool::Cancel, "Cancel plans"),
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
            (Tool::Zone(Some(ZoneKind::BurialPit)), "Burial pit"),
            (Tool::Zone(Some(ZoneKind::Office)), "Office"),
            (Tool::Zone(Some(ZoneKind::Library)), "Library"),
            (Tool::Zone(Some(ZoneKind::Armory)), "Armory"),
            (Tool::Zone(Some(ZoneKind::Barracks)), "Barracks"),
            (Tool::Zone(Some(ZoneKind::ArcheryRange)), "Archery range"),
            (Tool::Zone(Some(ZoneKind::Warehouse)), "Warehouse"),
            (Tool::Zone(Some(ZoneKind::ThroneRoom)), "Throne room"),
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
            (Tool::Build(Piece::Furniture(Furniture::Chest)), "Chest"),
            (
                Tool::Build(Piece::Furniture(Furniture::Wardrobe)),
                "Wardrobe",
            ),
            (Tool::Build(Piece::Furniture(Furniture::Coffin)), "Coffin"),
            (Tool::Build(Piece::Furniture(Furniture::Statue)), "Statue"),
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
            (shop(WorkshopKind::Jeweler), "Jeweler"),
            (shop(WorkshopKind::MagmaForge), "Magma forge"),
            (shop(WorkshopKind::MagmaSmelter), "Magma smelter"),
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
pub(crate) fn tool_group(tool: Tool) -> &'static str {
    match tool {
        Tool::Select
        | Tool::Dig(_)
        | Tool::Flatten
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
        Tool::Debug(_) => "Debug",
        Tool::Cart(_) | Tool::Build(_) | Tool::Convert | Tool::Replace => {
            build_group(tool).map_or("", BuildGroup::name)
        }
        Tool::Fell(_) | Tool::Clean(_) | Tool::Engrave(_) | Tool::Smooth(_) => "Work",
        Tool::Prioritize | Tool::Activate | Tool::Cancel => "Plans",
    }
}

/// The workshops past the first few, which hide behind "+N more".
pub(crate) fn extra_shop(tool: Tool) -> bool {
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
pub(crate) fn extra_shops() -> usize {
    PIECES
        .iter()
        .filter(|&&p| extra_shop(Tool::Build(p)))
        .count()
}

/// What a Build tray piece is for, so the tray can show one purpose at a
/// time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BuildGroup {
    Furniture,
    Structure,
    Workshops,
    Storage,
    Defence,
    Mechanisms,
    Power,
    Water,
    Transport,
    Magic,
    /// The built-in stamps, whole rooms placed in one drag.
    Rooms,
}

impl BuildGroup {
    pub(crate) const ALL: [BuildGroup; 11] = [
        BuildGroup::Furniture,
        BuildGroup::Structure,
        BuildGroup::Workshops,
        BuildGroup::Storage,
        BuildGroup::Defence,
        BuildGroup::Mechanisms,
        BuildGroup::Power,
        BuildGroup::Water,
        BuildGroup::Transport,
        BuildGroup::Magic,
        BuildGroup::Rooms,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            BuildGroup::Furniture => "Furniture",
            BuildGroup::Structure => "Structure",
            BuildGroup::Workshops => "Workshops",
            BuildGroup::Storage => "Storage",
            BuildGroup::Defence => "Defence",
            BuildGroup::Mechanisms => "Mechanisms",
            BuildGroup::Power => "Power",
            BuildGroup::Water => "Water",
            BuildGroup::Transport => "Transport",
            BuildGroup::Magic => "Magic",
            BuildGroup::Rooms => "Rooms",
        }
    }
}

/// The purpose group of a tool in the Build tray; none for other tools.
pub(crate) fn build_group(tool: Tool) -> Option<BuildGroup> {
    Some(match tool {
        Tool::Convert | Tool::Replace => BuildGroup::Structure,
        Tool::Cart(_) => BuildGroup::Transport,
        Tool::Build(piece) => match piece {
            Piece::Wall | Piece::Floor | Piece::Stair | Piece::Ramp => BuildGroup::Structure,
            Piece::Mechanism(kind) => match kind {
                MechKind::Trap
                | MechKind::CageTrap
                | MechKind::StoneFallTrap
                | MechKind::WeaponTrap => BuildGroup::Defence,
                MechKind::PlumbPipe | MechKind::Floodgate | MechKind::WaterSensor => {
                    BuildGroup::Water
                }
                _ => BuildGroup::Mechanisms,
            },
            Piece::Furniture(furniture) => match furniture {
                Furniture::Workshop(_) => BuildGroup::Workshops,
                Furniture::Bookcase
                | Furniture::WeaponRack
                | Furniture::ArmorStand
                | Furniture::Depot => BuildGroup::Storage,
                Furniture::ArcheryTarget | Furniture::Ballista | Furniture::Catapult => {
                    BuildGroup::Defence
                }
                Furniture::Axle
                | Furniture::Gear
                | Furniture::WaterWheel
                | Furniture::Windmill
                | Furniture::Treadmill
                | Furniture::Motor
                | Furniture::Bellows => BuildGroup::Power,
                Furniture::Well | Furniture::Pump | Furniture::ScrewPump | Furniture::Cistern => {
                    BuildGroup::Water
                }
                Furniture::Belt(_)
                | Furniture::Chute
                | Furniture::Lift
                | Furniture::Track
                | Furniture::MotorTrack
                | Furniture::TrackStop => BuildGroup::Transport,
                Furniture::OfferingPlace => BuildGroup::Magic,
                _ => BuildGroup::Furniture,
            },
        },
        _ => return None,
    })
}

/// Whether the tool's button words hold `find`, in any case; empty finds all.
pub(crate) fn build_find_matches(tool: Tool, find: &str) -> bool {
    let find = find.trim().to_lowercase();
    find.is_empty()
        || CATEGORIES
            .iter()
            .flat_map(|c| c.2.iter())
            .any(|&(t, label)| t == tool && label.to_lowercase().contains(&find))
}

/// A category's tools in runs under one heading. A heading that comes
/// again later keeps its tools together.
pub(crate) fn tool_groups(tools: ToolButtons) -> Vec<(&'static str, Vec<(Tool, &'static str)>)> {
    let mut groups: Vec<(&'static str, Vec<(Tool, &'static str)>)> = Vec::new();
    for &(tool, label) in tools {
        match groups
            .iter_mut()
            .find(|(heading, _)| *heading == tool_group(tool))
        {
            Some((_, list)) => list.push((tool, label)),
            None => groups.push((tool_group(tool), vec![(tool, label)])),
        }
    }
    groups
}

pub(crate) const PIECES: [Piece; 72] = [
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
    Piece::Furniture(Furniture::Workshop(WorkshopKind::Jeweler)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaForge)),
    Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaSmelter)),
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
    Piece::Furniture(Furniture::Coffin),
    Piece::Furniture(Furniture::Statue),
    Piece::Furniture(Furniture::Chest),
    Piece::Furniture(Furniture::Wardrobe),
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
