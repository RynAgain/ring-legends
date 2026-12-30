//! The fort plan: one fixed fort for about 250 people, written in code as
//! ordered phases of stamps. Pure data and builders; `world/fortrun.rs` places
//! it phase by phase (`Command::PlaceFortPhase`), for the Fort plan buttons
//! and the soak driver alike.
//!
//! Fort frame: `x` and `y` run 0..40 and the plan's origin is its (0, 0)
//! corner. `z` is relative to the flattened surface (0), so the stone band
//! is `-5` down to `-10`.
//!
//! The plan is written as reusable pieces, not one grid. A [`Block`] is a
//! room that draws itself from its corner (dormitory, hospital, bench bay,
//! hall, well court...). A [`Level`] is a list of corridors and a list of
//! [`Room`]s, each a block in a slot of the same grid: three east-west
//! corridors at [`CORRIDORS`], a north and a south room row on each, four
//! columns at [`COLS`]. Two stair cores sit on the north-south spine at
//! [`CORE_A`] and [`CORE_B`], so the walk from a bed to a hall is short. A
//! later layout (a tower, a warren) can reuse the blocks and the level
//! builder with its own slots.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::OnceLock;

use crate::{
    Area, Cell, Command, DigKind, Furniture, MechKind, Pos, Stamp, WorkshopKind, ZoneKind,
};

/// Fort frame tiles each side.
pub const SIZE: i32 = 40;
/// Frame tile that goes under the embark centre.
pub const CENTRE: (i32, i32) = (19, 19);
/// Rows of the three east-west corridors.
pub const CORRIDORS: [i32; 3] = [7, 19, 31];
/// First tile of each room column; rooms are 7 wide.
pub const COLS: [i32; 4] = [3, 11, 21, 29];
/// Column of the north-south spine that joins the corridors.
pub const SPINE: i32 = 19;
/// The two stair cores: the stair tile, with a floor tile east of it.
pub const CORE_A: (i32, i32) = (19, 13);
pub const CORE_B: (i32, i32) = (19, 25);
/// The surface compound: corner tiles of the wall ring, inclusive.
pub const YARD: (i32, i32) = (4, 35);
/// Levels above the surface that the site cut takes off.
pub const CUT: i32 = 2;
/// Width of the ring of ground the site cut flattens inside the wall.
pub const RING: i32 = 3;
/// First level of the stone band and the last one the plan digs.
pub const BAND_TOP: i32 = -5;
pub const BAND_BOTTOM: i32 = -10;
/// The level of the soil cellar for dimcap.
pub const CELLAR: i32 = -1;

/// What a tile of the plan is for, for drawing and counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Use {
    Cut,
    Wall,
    Gate,
    Defence,
    Farm,
    Stair,
    Corridor,
    Store,
    Workshop,
    Dorm,
    Hospital,
    Warehouse,
    Dining,
    Guild,
    Temple,
    Library,
    Barracks,
    Armory,
    Water,
    Bedroom,
}

impl Use {
    pub const ALL: [Use; 20] = [
        Use::Cut,
        Use::Wall,
        Use::Gate,
        Use::Defence,
        Use::Farm,
        Use::Stair,
        Use::Corridor,
        Use::Store,
        Use::Workshop,
        Use::Dorm,
        Use::Hospital,
        Use::Warehouse,
        Use::Dining,
        Use::Guild,
        Use::Temple,
        Use::Library,
        Use::Barracks,
        Use::Armory,
        Use::Water,
        Use::Bedroom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Use::Cut => "site cut",
            Use::Wall => "wall",
            Use::Gate => "gate",
            Use::Defence => "defence",
            Use::Farm => "farm",
            Use::Stair => "stair",
            Use::Corridor => "corridor",
            Use::Store => "store",
            Use::Workshop => "workshop",
            Use::Dorm => "dormitory",
            Use::Hospital => "hospital",
            Use::Warehouse => "warehouse",
            Use::Dining => "dining",
            Use::Guild => "guildhall",
            Use::Temple => "temple",
            Use::Library => "library",
            Use::Barracks => "barracks",
            Use::Armory => "armory",
            Use::Water => "water",
            Use::Bedroom => "bedroom",
        }
    }
}

/// Orders a stamp cannot say, sent with the phase as plain commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    /// Farm plots over the box, once its dig is done.
    Farm {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        z: i32,
    },
    /// Sites for a mechanism over the box.
    Mech {
        kind: MechKind,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        z: i32,
    },
}

impl Extra {
    fn area(self, origin: Pos) -> Area {
        let (Extra::Farm { x, y, w, h, z } | Extra::Mech { x, y, w, h, z, .. }) = self;
        Area::new(
            origin.offset(x, y, z),
            origin.offset(x + w - 1, y + h - 1, z),
        )
    }

    /// The command that orders it, with the frame origin at `origin`.
    pub fn command(self, origin: Pos) -> Command {
        let area = self.area(origin);
        match self {
            Extra::Farm { .. } => Command::SetFarm { area, on: true },
            Extra::Mech { kind, .. } => Command::PlanMechanism { area, kind },
        }
    }

    /// Whether it waits for the phase's digging to be done.
    pub fn after_dig(self) -> bool {
        matches!(self, Extra::Farm { .. })
    }
}

/// One stamp of a phase and where it goes.
#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    /// Parts of a lower wave are done before the next wave is placed.
    pub wave: u8,
    pub stamp: Stamp,
    /// The stamp's anchor from the fort origin.
    pub at: (i32, i32, i32),
    /// What each cell is for, by frame position.
    pub uses: BTreeMap<(i32, i32, i32), Use>,
    /// Needs open water in reach of its well ([`crate::WELL_REACH`] across,
    /// [`crate::WELL_DEPTH`] down): without it the piece is never built, so the
    /// driver leaves the part out.
    pub wet: bool,
}

impl Part {
    /// Where to place the stamp when the fort origin is at `origin`.
    pub fn anchor(&self, origin: Pos) -> Pos {
        origin.offset(self.at.0, self.at.1, self.at.2)
    }

    /// Each cell by frame position.
    pub fn cells(&self) -> impl Iterator<Item = ((i32, i32, i32), &Cell)> + '_ {
        self.stamp
            .cells()
            .iter()
            .map(|c| ((self.at.0 + c.dx, self.at.1 + c.dy, self.at.2 + c.dz), c))
    }
}

/// What a phase asks for, counted from its cells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub dig: usize,
    /// Tiles dug in the stone band.
    pub stone: usize,
    pub walls: usize,
    pub doors: usize,
    pub floors: usize,
    pub beds: usize,
    pub benches: usize,
    pub other_furniture: usize,
    pub levels: Vec<i32>,
    pub rooms: Vec<String>,
}

impl Stats {
    /// Dig jobs plus the pieces to build.
    pub fn labour(&self) -> usize {
        self.dig
            + self.walls
            + self.doors
            + self.floors
            + self.beds
            + self.benches
            + self.other_furniture
    }
}

#[derive(Debug, Clone)]
pub struct Phase {
    pub name: &'static str,
    pub parts: Vec<Part>,
    pub extras: Vec<Extra>,
}

impl Phase {
    pub fn waves(&self) -> u8 {
        self.parts.iter().map(|p| p.wave + 1).max().unwrap_or(0)
    }

    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        let mut levels = std::collections::BTreeSet::new();
        for part in &self.parts {
            s.rooms.push(part.name.clone());
            for ((_, _, z), c) in part.cells() {
                if c.dig.is_some() {
                    s.dig += 1;
                    if z <= BAND_TOP {
                        s.stone += 1;
                    }
                }
                s.walls += usize::from(c.wall);
                s.doors += usize::from(c.door);
                s.floors += usize::from(c.floor);
                match c.furniture {
                    Some(Furniture::Bed) => s.beds += 1,
                    Some(Furniture::Workshop(_)) => s.benches += 1,
                    Some(_) => s.other_furniture += 1,
                    None => {}
                }
                levels.insert(z);
            }
        }
        s.levels = levels.into_iter().rev().collect();
        s
    }

    /// Workshop kinds the phase builds.
    pub fn workshops(&self) -> Vec<WorkshopKind> {
        self.parts
            .iter()
            .flat_map(|p| p.stamp.cells().iter())
            .filter_map(|c| match c.furniture {
                Some(Furniture::Workshop(k)) => Some(k),
                _ => None,
            })
            .collect()
    }
}

/// Cells being drawn in the fort frame.
#[derive(Default)]
struct Draw {
    cells: BTreeMap<(i32, i32, i32), Cell>,
    uses: BTreeMap<(i32, i32, i32), Use>,
}

impl Draw {
    fn at(&mut self, x: i32, y: i32, z: i32, u: Use) -> &mut Cell {
        self.uses.insert((x, y, z), u);
        self.cells
            .entry((x, y, z))
            .or_insert_with(|| Cell::at(x, y, z))
    }

    fn dig(&mut self, x: i32, y: i32, z: i32, w: i32, h: i32, u: Use) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.at(xx, yy, z, u).dig = Some(DigKind::Floor);
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // a rectangle, a zone kind and a use
    fn zone(&mut self, x: i32, y: i32, z: i32, w: i32, h: i32, zone: ZoneKind, u: Use) {
        for yy in y..y + h {
            for xx in x..x + w {
                let c = self.at(xx, yy, z, u);
                c.dig = Some(DigKind::Floor);
                c.zone = Some(zone);
            }
        }
    }

    fn piece(&mut self, x: i32, y: i32, z: i32, f: Furniture) {
        self.cells
            .entry((x, y, z))
            .or_insert_with(|| Cell::at(x, y, z))
            .furniture = Some(f);
    }

    fn stockpile(&mut self, x: i32, y: i32, z: i32, w: i32, h: i32, u: Use) {
        for yy in y..y + h {
            for xx in x..x + w {
                let c = self.at(xx, yy, z, u);
                c.dig = Some(DigKind::Floor);
                c.stockpile = true;
            }
        }
    }

    /// A chair, a table and a chair down each of `cols`, from row `row`.
    fn seats(&mut self, x: i32, y: i32, z: i32, cols: &[i32], row: i32) {
        for &rx in cols {
            self.piece(x + rx, y + row, z, Furniture::Chair);
            self.piece(x + rx, y + row + 1, z, Furniture::Table);
            self.piece(x + rx, y + row + 2, z, Furniture::Chair);
        }
    }

    fn part(self, name: &str, wave: u8) -> Part {
        let (x0, y0, z0) = self
            .cells
            .keys()
            .fold((i32::MAX, i32::MAX, i32::MIN), |m, k| {
                (m.0.min(k.0), m.1.min(k.1), m.2.max(k.2))
            });
        let stamp = Stamp::new(name, self.cells.into_values()).expect("a part draws something");
        Part {
            name: name.to_string(),
            wave,
            stamp,
            at: (x0, y0, z0),
            uses: self.uses,
            wet: false,
        }
    }
}

fn part(name: &str, wave: u8, f: impl FnOnce(&mut Draw)) -> Part {
    let mut d = Draw::default();
    f(&mut d);
    d.part(name, wave)
}

/// A room that draws itself from its top-left corner. Every block but the
/// 3 by 3 bedroom is 7 by 5, so any slot takes any block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// 12 beds on every other tile of rows 0, 2, 4.
    Dorm,
    /// 6 beds.
    Hospital,
    /// A bench bay: one bench every 4 tiles, a stockpile row along the foot.
    Bay(&'static [WorkshopKind]),
    /// Three tables with chairs.
    Dining,
    /// Two tables with chairs.
    Guild,
    Temple,
    Library,
    Warehouse,
    /// 6 beds.
    Barracks,
    Armory,
    /// A stockpile.
    Store,
    /// A well court: a well in the middle of bare floor.
    Well,
}

impl Block {
    pub fn name(self) -> String {
        match self {
            Block::Dorm => "Dormitory".into(),
            Block::Hospital => "Hospital".into(),
            Block::Bay(kinds) => format!("{kinds:?} bay"),
            Block::Dining => "Dining hall".into(),
            Block::Guild => "Guildhall".into(),
            Block::Temple => "Temple".into(),
            Block::Library => "Library".into(),
            Block::Warehouse => "Warehouse".into(),
            Block::Barracks => "Barracks".into(),
            Block::Armory => "Armory".into(),
            Block::Store => "Store room".into(),
            Block::Well => "Well court".into(),
        }
    }

    fn draw(self, d: &mut Draw, x: i32, y: i32, z: i32) {
        match self {
            Block::Dorm => {
                d.zone(x, y, z, 7, 5, ZoneKind::Dormitory, Use::Dorm);
                for ry in [0, 2, 4] {
                    for rx in [0, 2, 4, 6] {
                        d.piece(x + rx, y + ry, z, Furniture::Bed);
                    }
                }
            }
            Block::Hospital => {
                d.zone(x, y, z, 7, 5, ZoneKind::Hospital, Use::Hospital);
                for ry in [1, 3] {
                    for rx in [1, 3, 5] {
                        d.piece(x + rx, y + ry, z, Furniture::Bed);
                    }
                }
            }
            Block::Bay(kinds) => {
                let w = 4 * kinds.len() as i32 - 1;
                d.dig(x, y, z, w, 4, Use::Workshop);
                d.stockpile(x, y + 4, z, w, 1, Use::Workshop);
                for (i, &k) in kinds.iter().enumerate() {
                    d.piece(x + 1 + 4 * i as i32, y + 2, z, Furniture::Workshop(k));
                }
            }
            Block::Dining => {
                d.zone(x, y, z, 7, 5, ZoneKind::Tavern, Use::Dining);
                d.seats(x, y, z, &[1, 3, 5], 0);
                for rx in [1, 3, 5] {
                    d.piece(x + rx, y + 3, z, Furniture::Chair);
                    d.piece(x + rx, y + 4, z, Furniture::Table);
                }
            }
            Block::Guild => {
                d.zone(x, y, z, 7, 5, ZoneKind::Guildhall, Use::Guild);
                d.seats(x, y, z, &[1, 5], 0);
            }
            Block::Temple => {
                d.zone(x, y, z, 5, 5, ZoneKind::Temple, Use::Temple);
                d.piece(x + 2, y + 2, z, Furniture::OfferingPlace);
            }
            Block::Library => {
                d.zone(x, y, z, 7, 5, ZoneKind::Library, Use::Library);
                for rx in [1, 3, 5] {
                    d.piece(x + rx, y, z, Furniture::Bookcase);
                }
                d.piece(x + 3, y + 3, z, Furniture::Table);
                d.piece(x + 2, y + 3, z, Furniture::Chair);
                d.piece(x + 4, y + 3, z, Furniture::Chair);
            }
            Block::Warehouse => d.zone(x, y, z, 7, 5, ZoneKind::Warehouse, Use::Warehouse),
            Block::Barracks => {
                d.zone(x, y, z, 7, 5, ZoneKind::Barracks, Use::Barracks);
                for ry in [1, 3] {
                    for rx in [1, 3, 5] {
                        d.piece(x + rx, y + ry, z, Furniture::Bed);
                    }
                }
            }
            Block::Armory => {
                d.zone(x, y, z, 5, 5, ZoneKind::Armory, Use::Armory);
                for rx in [1, 3] {
                    d.piece(x + rx, y + 1, z, Furniture::WeaponRack);
                    d.piece(x + rx, y + 3, z, Furniture::ArmorStand);
                }
            }
            Block::Store => d.stockpile(x, y, z, 5, 5, Use::Store),
            Block::Well => {
                d.dig(x, y, z, 7, 5, Use::Water);
                d.piece(x + 3, y + 2, z, Furniture::Well);
            }
        }
    }
}

/// A block in a slot of the level grid: `col` indexes [`COLS`], `row` is
/// two a corridor, the even one the north side of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub block: Block,
    pub col: usize,
    pub row: usize,
}

impl Room {
    /// The block's top-left tile.
    pub fn corner(self) -> (i32, i32) {
        let c = CORRIDORS[self.row / 2];
        (
            COLS[self.col],
            if self.row.is_multiple_of(2) {
                c - 5
            } else {
                c + 1
            },
        )
    }
}

fn room(block: Block, col: usize, row: usize) -> Room {
    Room { block, col, row }
}

/// One level of a layout: corridors by index, the spine's span and rooms.
#[derive(Debug, Clone)]
pub struct Level {
    pub z: i32,
    pub corridors: Vec<usize>,
    /// First and last row of the north-south spine.
    pub spine: (i32, i32),
    pub rooms: Vec<Room>,
}

impl Level {
    /// The halls, then one part for each room.
    pub fn parts(&self, label: &str) -> Vec<Part> {
        let mut parts = vec![part(&format!("Halls {label}"), 0, |d| {
            for &i in &self.corridors {
                d.dig(
                    COLS[0],
                    CORRIDORS[i],
                    self.z,
                    COLS[3] + 7 - COLS[0],
                    1,
                    Use::Corridor,
                );
            }
            d.dig(
                SPINE,
                self.spine.0,
                self.z,
                1,
                self.spine.1 - self.spine.0 + 1,
                Use::Corridor,
            );
        })];
        for r in &self.rooms {
            let (x, y) = r.corner();
            let mut p = part(&format!("{} {label}", r.block.name()), 0, |d| {
                r.block.draw(d, x, y, self.z);
            });
            p.wet = r.block == Block::Well;
            parts.push(p);
        }
        parts
    }
}

/// A stair core from level `from` down to `to`: a stair tile and a floor
/// tile beside it on every level.
fn stair_part(name: &str, core: (i32, i32), from: i32, to: i32) -> Part {
    part(name, 0, |d| {
        for z in to..=from {
            d.at(core.0, core.1, z, Use::Stair).dig = Some(DigKind::Stair);
            d.at(core.0 + 1, core.1, z, Use::Stair).dig = Some(DigKind::Floor);
        }
    })
}

/// One order of the pump house, which a stamp cannot hold: a wall block or
/// a ramp on bare ground, a floor over open air, or a piece of furniture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Step {
    Wall,
    Ramp,
    Floor,
    Cistern,
    ScrewPump,
}

/// A step at a tile, in the wave in which it is ordered. A wave is ordered
/// when the ones before it are built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Order {
    pub wave: u8,
    pub step: Step,
    pub at: (i32, i32, i32),
}

/// The pump house for a shore where a plain ground tile `pump` has open
/// water on a side, at its level or the one below. It is five orders, with
/// nothing dug, so nothing opens onto water but the pump's own tile:
///
/// 0. a wall block on the ground tile `wall_dir` away from the pump, and a
///    ramp on the one `ramp_dir` away from that,
/// 1. a floor over the wall block, held up by it and reached by the ramp,
/// 2. a cistern on that floor, level above and beside the pump (pump.rs
///    `pump_outlet` takes a cistern there before it would pour on the tile
///    above, so water meets a store that stops at its capacity),
/// 3. the screw pump on the shore tile, turned by hand: no axle, no pipes.
///
/// The cistern is ordered before the pump, so there is no moment when the
/// pump could pour loose water. `ramp_dir` must not point back at the pump.
pub fn pump_house(pump: (i32, i32, i32), wall_dir: (i32, i32), ramp_dir: (i32, i32)) -> Vec<Order> {
    let (x, y, z) = pump;
    let wall = (x + wall_dir.0, y + wall_dir.1, z);
    let ramp = (wall.0 + ramp_dir.0, wall.1 + ramp_dir.1, z);
    let order = |wave, step, at| Order { wave, step, at };
    vec![
        order(0, Step::Wall, wall),
        order(0, Step::Ramp, ramp),
        order(1, Step::Floor, (wall.0, wall.1, z + 1)),
        order(2, Step::Cistern, (wall.0, wall.1, z + 1)),
        order(3, Step::ScrewPump, pump),
    ]
}

/// A run of `n` 3 by 3 bedrooms along a corridor at row `c`, on its north or
/// south side from column `x0`: a bed in the middle, one door tile on the
/// corridor side, solid rock all round.
fn bedroom_run(c: i32, x0: i32, n: i32, south: bool, z: i32) -> Part {
    let side = if south { "south" } else { "north" };
    part(
        &format!("Bedrooms {side} of corridor {c}, from column {x0}"),
        0,
        |d| {
            let (top, door) = if south {
                (c + 2, c + 1)
            } else {
                (c - 4, c - 1)
            };
            for i in 0..n {
                let x = x0 + 4 * i;
                d.zone(x, top, z, 3, 3, ZoneKind::Bedroom, Use::Bedroom);
                d.piece(x + 1, top + 1, z, Furniture::Bed);
                let cell = d.at(x + 1, door, z, Use::Bedroom);
                cell.dig = Some(DigKind::Floor);
                cell.door = true;
            }
        },
    )
}

fn site() -> Phase {
    let (lo, hi) = YARD;
    let flatten = part("Flatten the wall ring", 0, |d| {
        for z in (0..=CUT).rev() {
            let kind = if z == 0 {
                DigKind::Floor
            } else {
                DigKind::Channel
            };
            for y in lo..=hi {
                for x in lo..=hi {
                    let edge = (x - lo).min(hi - x).min(y - lo).min(hi - y);
                    if edge < RING {
                        d.at(x, y, z, Use::Cut).dig = Some(kind);
                    }
                }
            }
        }
    });
    let walls = part("Wall, gate and ballistas", 1, |d| {
        for i in lo..=hi {
            for (x, y) in [(i, lo), (i, hi), (lo, i), (hi, i)] {
                d.at(x, y, 0, Use::Wall).wall = true;
            }
        }
        for x in [CENTRE.0, CENTRE.0 + 1] {
            let c = d.at(x, hi, 0, Use::Gate);
            c.wall = false;
            c.door = true;
        }
        for (x, y) in [
            (lo + 2, lo + 2),
            (hi - 2, lo + 2),
            (lo + 2, hi - 2),
            (hi - 2, hi - 2),
        ] {
            d.at(x, y, 0, Use::Defence);
            d.piece(x, y, 0, Furniture::Ballista);
        }
        for x in [CENTRE.0 - 2, CENTRE.0 + 3] {
            d.at(x, hi - 2, 0, Use::Defence);
            d.piece(x, hi - 2, 0, Furniture::Ballista);
        }
    });
    Phase {
        name: "1 Site",
        parts: vec![flatten, walls],
        extras: vec![
            Extra::Mech {
                kind: MechKind::Trap,
                x: CENTRE.0 - 2,
                y: hi + 2,
                w: 6,
                h: 2,
                z: 0,
            },
            Extra::Mech {
                kind: MechKind::Lever,
                x: CENTRE.0 + 4,
                y: hi - 1,
                w: 1,
                h: 1,
                z: 0,
            },
        ],
    }
}

fn cellar(name: &str, x: i32) -> Part {
    part(name, 0, |d| d.dig(x, 9, CELLAR, 8, 5, Use::Farm))
}

fn entry() -> Phase {
    let level = Level {
        z: BAND_TOP,
        corridors: vec![1],
        spine: (CORE_A.1, CORRIDORS[1]),
        rooms: vec![
            room(Block::Store, 0, 2),
            room(
                Block::Bay(&[WorkshopKind::Kitchen, WorkshopKind::Brewery]),
                1,
                2,
            ),
            room(
                Block::Bay(&[WorkshopKind::Carpenter, WorkshopKind::Stonecutter]),
                2,
                2,
            ),
            room(Block::Dorm, 1, 3),
            room(Block::Dorm, 2, 3),
        ],
    };
    let mut parts = vec![
        stair_part("Stair A to level -5", CORE_A, 0, BAND_TOP),
        cellar("Soil cellar 1", 11),
    ];
    parts.extend(level.parts("-5"));
    Phase {
        name: "0 Entry",
        parts,
        extras: vec![
            Extra::Farm {
                x: 5,
                y: 5,
                w: 12,
                h: 6,
                z: 0,
            },
            Extra::Farm {
                x: 11,
                y: 9,
                w: 8,
                h: 5,
                z: CELLAR,
            },
        ],
    }
}

fn core() -> Phase {
    let z = BAND_TOP - 1;
    let level = Level {
        z,
        corridors: vec![1, 2],
        spine: (CORE_A.1, CORRIDORS[2]),
        rooms: vec![
            room(
                Block::Bay(&[WorkshopKind::Mechanic, WorkshopKind::Loom]),
                0,
                2,
            ),
            room(
                Block::Bay(&[WorkshopKind::Forge, WorkshopKind::Smelter]),
                1,
                2,
            ),
            room(
                Block::Bay(&[WorkshopKind::Butcher, WorkshopKind::Smokehouse]),
                2,
                2,
            ),
            room(
                Block::Bay(&[WorkshopKind::Tannery, WorkshopKind::Scriptorium]),
                3,
                2,
            ),
            room(Block::Warehouse, 0, 3),
            room(Block::Hospital, 1, 3),
            room(Block::Hospital, 2, 3),
            room(Block::Warehouse, 3, 3),
            room(Block::Warehouse, 0, 4),
            room(Block::Well, 1, 4),
            room(Block::Bay(&[WorkshopKind::Quern]), 2, 4),
        ],
    };
    let mut parts = vec![
        stair_part("Stair A to level -6", CORE_A, z, z),
        stair_part("Stair B to level -6", CORE_B, 0, z),
        part("Spine -5 to stair B", 0, |d| {
            d.dig(
                SPINE,
                CORRIDORS[1] + 1,
                BAND_TOP,
                1,
                CORE_B.1 - CORRIDORS[1],
                Use::Corridor,
            );
        }),
        cellar("Soil cellar 2", 21),
    ];
    parts.extend(level.parts("-6"));
    Phase {
        name: "2 Core",
        parts,
        extras: vec![
            Extra::Farm {
                x: 22,
                y: 5,
                w: 12,
                h: 6,
                z: 0,
            },
            Extra::Farm {
                x: 21,
                y: 9,
                w: 8,
                h: 5,
                z: CELLAR,
            },
        ],
    }
}

fn housing() -> Phase {
    let z = BAND_TOP - 2;
    let level = Level {
        z,
        corridors: vec![1],
        spine: (CORE_A.1, CORE_B.1),
        rooms: (0..8)
            .map(|i| room(Block::Dorm, [1, 2, 0, 3][i / 2], 2 + i % 2))
            .collect(),
    };
    let mut parts = vec![
        stair_part("Stair A to level -7", CORE_A, z, z),
        stair_part("Stair B to level -7", CORE_B, z, z),
    ];
    parts.extend(level.parts("-7"));
    Phase {
        name: "3 Housing",
        parts,
        extras: vec![Extra::Farm {
            x: 5,
            y: 28,
            w: 12,
            h: 6,
            z: 0,
        }],
    }
}

/// The ten guilds: one for each labor but hauling.
pub const GUILDS: [&str; 10] = [
    "Mining",
    "Building",
    "Crafting",
    "Woodcutting",
    "Hunting",
    "Farming",
    "Taming",
    "Writing",
    "Smithing",
    "Medicine",
];

fn halls() -> Phase {
    let z = BAND_TOP - 3;
    let mut rooms = vec![
        room(Block::Dining, 1, 2),
        room(Block::Dining, 2, 2),
        room(Block::Dining, 1, 3),
        room(Block::Dining, 2, 3),
        room(Block::Library, 0, 2),
        room(Block::Temple, 3, 2),
        room(Block::Guild, 0, 3),
        room(Block::Guild, 3, 3),
    ];
    rooms.extend((0..8).map(|i| room(Block::Guild, i / 2, i % 2)));
    let level = Level {
        z,
        corridors: vec![0, 1],
        spine: (CORRIDORS[0], CORE_B.1),
        rooms,
    };
    let mut parts = vec![
        stair_part("Stair A to level -8", CORE_A, z, z),
        stair_part("Stair B to level -8", CORE_B, z, z),
    ];
    parts.extend(level.parts("-8"));
    for (p, name) in parts
        .iter_mut()
        .filter(|p| p.name.starts_with("Guildhall"))
        .zip(GUILDS)
    {
        p.name = format!("{name} guildhall");
    }
    Phase {
        name: "4 Halls",
        parts,
        extras: Vec::new(),
    }
}

fn full() -> Phase {
    let z = BAND_BOTTOM + 1;
    let mut rooms: Vec<Room> = (0..8)
        .map(|i| room(Block::Dorm, [1, 2, 0, 3][i / 2], 2 + i % 2))
        .collect();
    rooms.extend([0, 1, 2].map(|c| room(Block::Dorm, c, 4)));
    rooms.push(room(Block::Barracks, 3, 4));
    rooms.push(room(Block::Armory, 1, 5));
    let level = Level {
        z,
        corridors: vec![1, 2],
        spine: (CORE_A.1, CORRIDORS[2]),
        rooms,
    };
    let mut parts = vec![
        stair_part("Stair A to level -9", CORE_A, z, z),
        stair_part("Stair B to level -9", CORE_B, z, z),
    ];
    parts.extend(level.parts("-9"));
    parts.push(part("Deep ballistas", 0, |d| {
        // a ballista is 3 by 3: each gets a small hall off a corridor end
        for x in [COLS[0] - 2, COLS[3] + 8] {
            d.dig(x - 1, CORRIDORS[1] - 1, z, 3, 3, Use::Defence);
            d.piece(x, CORRIDORS[1], z, Furniture::Ballista);
        }
    }));
    let hatch = |core: (i32, i32)| Extra::Mech {
        kind: MechKind::Hatch,
        x: core.0,
        y: core.1,
        w: 1,
        h: 1,
        z,
    };
    Phase {
        name: "5 Full",
        parts,
        extras: vec![
            Extra::Farm {
                x: 22,
                y: 28,
                w: 12,
                h: 6,
                z: 0,
            },
            hatch(CORE_A),
            hatch(CORE_B),
        ],
    }
}

/// The bedroom block: 3 by 3 private rooms in runs of four off the three
/// corridors of level -10. Each run is its own part, so housing can be
/// added a run at a time.
fn bedrooms() -> Phase {
    let z = BAND_BOTTOM;
    let rows = [9, 19, 29];
    let mut parts = vec![
        stair_part("Stair A to level -10", CORE_A, z, z),
        stair_part("Stair B to level -10", CORE_B, z, z),
        part("Halls -10", 0, |d| {
            for c in rows {
                d.dig(COLS[0], c, z, 34, 1, Use::Corridor);
            }
            d.dig(SPINE, rows[0], z, 1, rows[2] - rows[0] + 1, Use::Corridor);
        }),
    ];
    for c in rows {
        for south in [false, true] {
            for x0 in [3, 22] {
                parts.push(bedroom_run(c, x0, 4, south, z));
            }
        }
    }
    Phase {
        name: "6 Bedrooms",
        parts,
        extras: Vec::new(),
    }
}

/// The whole fort, phase by phase.
pub fn plan() -> Vec<Phase> {
    vec![
        entry(),
        site(),
        core(),
        housing(),
        halls(),
        full(),
        bedrooms(),
    ]
}

/// The phases' names in order. Kept, as the Fort plan buttons ask for them
/// every frame and [`plan`] draws the whole fort.
pub fn names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| plan().iter().map(|p| p.name).collect())
}

/// The longest walk, in tiles with a level change a tile, from any bed in
/// a dormitory, barracks or bedroom to the nearest dining hall tile, over
/// the whole plan dug. `None` if a bed cannot reach one.
pub fn longest_bed_walk() -> Option<usize> {
    let mut open = BTreeSet::new();
    let mut stairs = BTreeSet::new();
    let mut beds = Vec::new();
    let mut dining = Vec::new();
    for part in plan().iter().flat_map(|p| p.parts.iter()) {
        for (at, c) in part.cells() {
            if at.2 >= 0 {
                continue;
            }
            if c.dig.is_some() {
                open.insert(at);
            }
            if c.dig == Some(DigKind::Stair) {
                stairs.insert(at);
            }
            let u = part.uses.get(&at).copied();
            if c.furniture == Some(Furniture::Bed)
                && matches!(u, Some(Use::Dorm | Use::Barracks | Use::Bedroom))
            {
                beds.push(at);
            }
            if u == Some(Use::Dining) {
                dining.push(at);
            }
        }
    }
    let mut dist: BTreeMap<(i32, i32, i32), usize> = dining.iter().map(|&p| (p, 0)).collect();
    let mut queue: VecDeque<_> = dining.into_iter().collect();
    while let Some(p @ (x, y, z)) = queue.pop_front() {
        let mut next = vec![(x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z)];
        if stairs.contains(&p) {
            next.extend([(x, y, z + 1), (x, y, z - 1)]);
        }
        for n in next {
            if open.contains(&n) && !dist.contains_key(&n) {
                dist.insert(n, dist[&p] + 1);
                queue.push_back(n);
            }
        }
    }
    beds.iter()
        .map(|b| dist.get(b).copied())
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beds(p: &Phase) -> usize {
        p.stats().beds
    }

    #[test]
    fn phases_come_in_order_entry_first() {
        let plan = plan();
        let names: Vec<_> = plan.iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "0 Entry",
                "1 Site",
                "2 Core",
                "3 Housing",
                "4 Halls",
                "5 Full",
                "6 Bedrooms"
            ]
        );
        assert_eq!(plan[0].waves(), 1);
        assert_eq!(plan[1].waves(), 2);
    }

    #[test]
    fn bed_counts_by_phase() {
        let plan = plan();
        let b: Vec<_> = plan.iter().map(beds).collect();
        assert_eq!(b, [24, 0, 12, 96, 0, 138, 48]);
        assert_eq!(b.iter().sum::<usize>(), 318);
    }

    #[test]
    fn bedrooms_are_three_by_three_with_a_door_each() {
        let plan = plan();
        let last = &plan[6];
        let s = last.stats();
        assert_eq!((s.beds, s.doors, s.levels.clone()), (48, 48, vec![-10]));
        let rooms = last
            .parts
            .iter()
            .flat_map(|p| p.uses.values())
            .filter(|u| **u == Use::Bedroom)
            .count();
        assert_eq!(rooms, 48 * 10);
    }

    #[test]
    fn the_site_is_small_beside_the_rest() {
        let plan = plan();
        let site = plan[1].stats();
        assert_eq!((site.dig, site.walls, site.doors), (1044, 122, 2));
        assert_eq!(site.stone, 0);
        assert!(site.dig < plan[2..].iter().map(|p| p.stats().dig).sum::<usize>());
    }

    #[test]
    fn stone_phases_stay_in_the_band() {
        for (i, p) in plan().iter().enumerate() {
            let s = p.stats();
            if i == 1 {
                assert_eq!(s.stone, 0);
                continue;
            }
            assert!(s.stone > 0, "{i}");
            assert!(
                s.levels.iter().all(|&z| (BAND_BOTTOM..=0).contains(&z)),
                "{i}"
            );
            assert!(s.levels.iter().any(|&z| z <= BAND_TOP), "{i}");
        }
    }

    #[test]
    fn rooms_on_a_level_do_not_overlap() {
        let mut owner: BTreeMap<(i32, i32, i32), (usize, Use)> = BTreeMap::new();
        for (n, part) in plan().iter().flat_map(|p| p.parts.iter()).enumerate() {
            for (at, c) in part.cells() {
                if c.dig.is_none() || at.2 >= 0 {
                    continue;
                }
                let u = part.uses[&at];
                if let Some((m, v)) = owner.insert(at, (n, u)) {
                    let shared = |u: Use| matches!(u, Use::Corridor | Use::Stair);
                    assert!(m == n || (shared(u) && shared(v)), "{at:?} {u:?} {v:?}");
                }
                assert!(
                    (0..SIZE).contains(&at.0) && (0..SIZE).contains(&at.1),
                    "{at:?}"
                );
            }
        }
    }

    #[test]
    fn corners_follow_the_columns_and_corridor_sides() {
        let r = room(Block::Dorm, 2, 3);
        assert_eq!(r.corner(), (COLS[2], CORRIDORS[1] + 1));
        let r = room(Block::Dorm, 1, 4);
        assert_eq!(r.corner(), (COLS[1], CORRIDORS[2] - 5));
    }

    #[test]
    fn a_bay_is_four_tiles_a_bench() {
        let mut d = Draw::default();
        Block::Bay(&[WorkshopKind::Carpenter, WorkshopKind::Stonecutter]).draw(&mut d, 0, 0, -6);
        let part = d.part("bay", 0);
        assert_eq!(
            part.stamp
                .cells()
                .iter()
                .filter(|c| matches!(c.furniture, Some(Furniture::Workshop(_))))
                .count(),
            2
        );
    }

    #[test]
    fn two_stair_cores_make_every_bed_a_short_walk_from_dinner() {
        let walk = longest_bed_walk().expect("every bed reaches dining");
        assert_eq!(walk, 37);
    }

    #[test]
    fn stairs_line_up_on_both_cores() {
        let plan = plan();
        for core in [CORE_A, CORE_B] {
            let mut zs: Vec<i32> = plan
                .iter()
                .flat_map(|p| p.parts.iter())
                .flat_map(|p| p.cells())
                .filter(|(at, c)| (at.0, at.1) == core && c.dig == Some(DigKind::Stair))
                .map(|(at, _)| at.2)
                .collect();
            zs.sort_unstable();
            zs.dedup();
            assert!(zs.contains(&BAND_BOTTOM) || core == CORE_A, "{core:?}");
            assert!(zs.contains(&-6), "{core:?}");
        }
    }

    #[test]
    fn the_pump_house_builds_the_cistern_over_the_wall_before_the_pump() {
        let orders = pump_house((10, 20, 5), (0, 1), (1, 0));
        let at = |step| orders.iter().find(|o| o.step == step).copied().unwrap();
        assert_eq!(at(Step::Wall).at, (10, 21, 5));
        assert_eq!(at(Step::Ramp).at, (11, 21, 5));
        assert_eq!(at(Step::Floor).at, (10, 21, 6));
        assert_eq!(at(Step::Cistern).at, (10, 21, 6));
        assert_eq!(at(Step::ScrewPump).at, (10, 20, 5));
        assert!(at(Step::Wall).wave < at(Step::Floor).wave);
        assert!(at(Step::Floor).wave < at(Step::Cistern).wave);
        assert!(at(Step::Cistern).wave < at(Step::ScrewPump).wave);
        assert_eq!(at(Step::Ramp).wave, at(Step::Wall).wave);
    }

    #[test]
    fn only_the_well_court_needs_water_in_reach() {
        let wet: Vec<_> = plan()
            .iter()
            .flat_map(|p| p.parts.iter())
            .filter(|p| p.wet)
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(wet.len(), 1, "{wet:?}");
    }

    #[test]
    fn the_pump_house_follows_the_directions_given() {
        let o = pump_house((10, 20, 5), (1, 0), (0, 1));
        assert_eq!(o[0].at, (11, 20, 5));
        assert_eq!(o[1].at, (11, 21, 5));
        let o = pump_house((10, 20, 5), (0, -1), (-1, 0));
        assert_eq!(o[0].at, (10, 19, 5));
        assert_eq!(o[1].at, (9, 19, 5));
    }

    #[test]
    fn furniture_stands_in_the_room_made_for_it() {
        let want = |f: Furniture| -> &'static [Use] {
            match f {
                Furniture::Workshop(_) => &[Use::Workshop],
                Furniture::OfferingPlace => &[Use::Temple],
                Furniture::Bookcase => &[Use::Library],
                Furniture::Table | Furniture::Chair => &[Use::Dining, Use::Library, Use::Guild],
                Furniture::WeaponRack | Furniture::ArmorStand => &[Use::Armory],
                Furniture::Well => &[Use::Water],
                Furniture::Ballista => &[Use::Defence],
                Furniture::Bed => &[Use::Dorm, Use::Barracks, Use::Bedroom, Use::Hospital],
                _ => &[],
            }
        };
        let mut seen = BTreeSet::new();
        for part in plan().iter().flat_map(|p| p.parts.iter()) {
            for (at, c) in part.cells() {
                if let Some(f) = c.furniture {
                    let u = part.uses.get(&at).copied();
                    assert!(
                        u.is_some_and(|u| want(f).contains(&u)),
                        "{} {f:?} at {at:?} is in {u:?}",
                        part.name
                    );
                    seen.insert(format!("{f:?}").split('(').next().unwrap().to_string());
                }
            }
        }
        assert!(seen.len() >= 9, "{}", seen.len());
    }

    #[test]
    fn every_ballista_has_its_three_by_three_clear_and_open_ground() {
        let mut seen = 0;
        for part in plan().iter().flat_map(|p| p.parts.iter()) {
            let cells: BTreeMap<_, _> = part.cells().collect();
            for (&at, c) in &cells {
                if c.furniture != Some(Furniture::Ballista) {
                    continue;
                }
                seen += 1;
                for q in Furniture::Ballista.footprint(Pos::new(at.0, at.1, at.2)) {
                    let other = cells.get(&(q.x, q.y, q.z));
                    assert!(
                        other.is_none_or(
                            |o| !o.wall && (o.furniture.is_none() || (q.x, q.y, q.z) == at)
                        ),
                        "{} ballista at {at:?} is blocked at {q:?}",
                        part.name
                    );
                    if at.2 < 0 {
                        assert!(
                            other.is_some_and(|o| o.dig.is_some()),
                            "{} ballista at {at:?} has no floor at {q:?}",
                            part.name
                        );
                    }
                    assert!((0..SIZE).contains(&q.x) && (0..SIZE).contains(&q.y));
                }
            }
        }
        assert_eq!(seen, 8);
    }

    #[test]
    fn every_workshop_table_and_chair_has_its_own_floor_cell() {
        for part in plan().iter().flat_map(|p| p.parts.iter()) {
            let mut at = BTreeSet::new();
            for (p, c) in part.cells() {
                if c.furniture.is_some() {
                    assert!(at.insert(p), "{} doubles up at {p:?}", part.name);
                }
            }
        }
    }

    #[test]
    fn the_yard_holds_its_ballistas_inside_the_wall_and_the_gate_faces_south() {
        let (lo, hi) = YARD;
        let plan = plan();
        let mut ballistas = BTreeSet::new();
        let mut gate = BTreeSet::new();
        let mut cut = BTreeMap::new();
        for part in &plan[1].parts {
            for (p, c) in part.cells() {
                if c.furniture == Some(Furniture::Ballista) {
                    ballistas.insert((p.0, p.1, p.2));
                }
                if c.door {
                    gate.insert(p);
                }
                if part.uses.get(&p) == Some(&Use::Cut) {
                    cut.insert(p, c.dig);
                }
            }
        }
        let expect = BTreeSet::from([
            (lo + 2, lo + 2, 0),
            (hi - 2, lo + 2, 0),
            (lo + 2, hi - 2, 0),
            (hi - 2, hi - 2, 0),
            (CENTRE.0 - 2, hi - 2, 0),
            (CENTRE.0 + 3, hi - 2, 0),
        ]);
        assert_eq!(ballistas, expect);
        assert_eq!(
            gate,
            BTreeSet::from([(CENTRE.0, hi, 0), (CENTRE.0 + 1, hi, 0)])
        );
        for (p, dig) in cut {
            let want = if p.2 == 0 {
                DigKind::Floor
            } else {
                DigKind::Channel
            };
            assert_eq!(dig, Some(want), "{p:?}");
        }
        let lever = plan[1].extras.iter().find_map(|e| match e {
            Extra::Mech {
                kind: MechKind::Lever,
                ..
            } => Some(e.area(Pos::new(0, 0, 0))),
            _ => None,
        });
        let lever = lever.expect("a lever");
        assert_eq!(lever.positions().count(), 1);
        let trap = plan[1].extras.iter().find_map(|e| match e {
            Extra::Mech {
                kind: MechKind::Trap,
                ..
            } => Some(e.area(Pos::new(0, 0, 0))),
            _ => None,
        });
        assert_eq!(trap.expect("a trap").positions().count(), 12);
    }

    #[test]
    fn bedroom_doors_face_the_corridor_and_the_yard_extras_sit_where_set() {
        let mut runs = 0;
        for part in plan()
            .iter()
            .flat_map(|p| p.parts.iter())
            .filter(|p| p.name.starts_with("Bedrooms "))
        {
            let c: i32 = part
                .name
                .split("corridor ")
                .nth(1)
                .and_then(|r| r.split(',').next())
                .and_then(|n| n.parse().ok())
                .expect("a corridor row");
            let south = part.name.contains("south");
            assert!(south || part.name.contains("north"), "{}", part.name);
            for (at, cell) in part.cells() {
                if cell.door {
                    assert_eq!(at.1, if south { c + 1 } else { c - 1 }, "{}", part.name);
                    runs += 1;
                }
                if cell.furniture == Some(Furniture::Bed) {
                    assert_eq!(at.1, if south { c + 3 } else { c - 3 }, "{}", part.name);
                }
            }
        }
        assert_eq!(runs, 48);
        let o = Pos::new(0, 0, 0);
        let hi = YARD.1;
        let areas: Vec<_> = plan()[1]
            .extras
            .iter()
            .map(|e| {
                let a = e.area(o);
                (a.min(), a.max())
            })
            .collect();
        assert_eq!(
            areas,
            [
                (
                    Pos::new(CENTRE.0 - 2, hi + 2, 0),
                    Pos::new(CENTRE.0 + 3, hi + 3, 0)
                ),
                (
                    Pos::new(CENTRE.0 + 4, hi - 1, 0),
                    Pos::new(CENTRE.0 + 4, hi - 1, 0)
                )
            ]
        );
    }
}
