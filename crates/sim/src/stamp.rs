//! Stamps: saved plans for an area, placed in one order.
//!
//! A stamp is a grid of cells relative to its anchor, the top-left tile of
//! its top level. Levels below have negative `dz`. Each cell can ask for a
//! dig and a stockpile. Stamps are stored as plain text grids:
//!
//! ```text
//! stamp Store room
//! level 0
//! .m.
//! MMM
//! ```
//!
//! `m u h r e` are mine, stairs, channel, ramp and remove, as on the
//! keyboard. Upper case adds a stockpile once the dig is done, `s` is a
//! stockpile alone and `.` is nothing.
//!
//! A level may follow its grid with a `rooms` grid of the same shape:
//!
//! ```text
//! rooms 0
//! .b.
//! BbB
//! ```
//!
//! `b` and `d` are bedroom and dormitory, upper case with a bed, `x` is a
//! bed in neither and `.` is nothing. Each connected patch of one zone
//! kind on a level places as one zone over the box around it.
//!
//! A level may also have a `floors` grid, `f` for a floor or roof to
//! build and `.` for nothing:
//!
//! ```text
//! floors 0
//! fff
//! ```
//!
//! Further grids per level, each `.` for nothing: `walls` with `w` for a
//! wall and `d` for a door to build, `smooth` with `s` and `engrave` with
//! `e` for the stone to finish. A `pieces` list names any furniture, one
//! cell a line, `<column> <row> <name> [<name> ...]`. The first name is
//! the piece wanted, the others are variants built instead where it
//! cannot go, in order.

use std::collections::BTreeMap;

use crate::{Area, DigKind, Furniture, Map, Pos, Shape, WorkshopKind, ZoneKind, material};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    pub dx: i32,
    pub dy: i32,
    /// Zero on the top level, negative below it.
    pub dz: i32,
    pub dig: Option<DigKind>,
    pub stockpile: bool,
    /// Built once the dig is done.
    pub furniture: Option<Furniture>,
    pub zone: Option<ZoneKind>,
    /// A floor or roof to build, where it can be held up.
    pub floor: bool,
    /// The wall or floor already here is swapped for a new one.
    pub replace: bool,
    /// A wall to build, once the dig is done.
    pub wall: bool,
    /// A door to build, once the dig is done.
    pub door: bool,
    /// The stone here is to be smoothed.
    pub smooth: bool,
    /// The stone here is to be engraved.
    pub engrave: bool,
    /// Pieces built where `furniture` cannot go, tried in order.
    pub variants: Vec<Furniture>,
}

impl Cell {
    /// A cell at the offset that asks for nothing.
    pub fn at(dx: i32, dy: i32, dz: i32) -> Cell {
        Cell {
            dx,
            dy,
            dz,
            dig: None,
            stockpile: false,
            furniture: None,
            zone: None,
            floor: false,
            replace: false,
            wall: false,
            door: false,
            smooth: false,
            engrave: false,
            variants: Vec::new(),
        }
    }

    /// The furniture to try, the wanted piece first.
    pub fn choices(&self) -> impl Iterator<Item = Furniture> + '_ {
        self.furniture
            .into_iter()
            .chain(self.variants.iter().copied())
    }

    fn empty(&self) -> bool {
        self.dig.is_none()
            && !self.stockpile
            && self.furniture.is_none()
            && self.zone.is_none()
            && !self.floor
            && !self.replace
            && !self.wall
            && !self.door
            && !self.smooth
            && !self.engrave
    }

    /// A bed alone fits the rooms grid. Other pieces and variants go in
    /// the pieces list.
    fn grid_bed(&self) -> Option<Furniture> {
        self.furniture
            .filter(|&f| f == Furniture::Bed && self.variants.is_empty())
    }

    fn has_room(&self) -> bool {
        self.grid_bed().is_some() || self.zone.is_some()
    }

    fn has_piece(&self) -> bool {
        self.furniture.is_some() && self.grid_bed().is_none()
    }
}

/// Why the cell cannot do its work at `p`: it is off the map, unexplored,
/// its dig does not apply, or a later layer has no ground. `None` when it
/// fits. A cell with a dig only needs the dig, as the layers after it wait.
pub fn misfit(map: &Map, p: Pos, cell: &Cell) -> Option<&'static str> {
    let Some(tile) = map.get(p) else {
        return Some("Off the map");
    };
    if let Some(kind) = cell.dig {
        let done = match kind {
            DigKind::Floor | DigKind::Remove | DigKind::Deconstruct => Shape::Floor,
            DigKind::Stair => Shape::Stair,
            DigKind::Channel => Shape::Open,
            DigKind::Ramp => Shape::Ramp,
        };
        let ok = kind.can_dig(tile.shape()) || tile.shape() == done;
        return (!ok).then_some("Cannot dig here");
    }
    let builds = cell.furniture.is_some() || cell.wall || cell.door;
    if builds && tile.shape() != Shape::Floor {
        return Some("Needs a floor");
    }
    if cell.stockpile && !tile.walkable() {
        return Some("Needs a floor to store on");
    }
    if cell.floor && !matches!(tile.shape(), Shape::Open | Shape::Liquid) {
        return Some("Needs open space");
    }
    if cell.replace && !matches!(tile.shape(), Shape::Wall | Shape::Floor) {
        return Some("Nothing to replace");
    }
    let stone =
        matches!(tile.shape(), Shape::Wall | Shape::Floor) && material::is_rock(tile.material());
    if (cell.engrave || cell.smooth) && !stone {
        return Some("Needs bare stone");
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Stamp {
    name: String,
    /// Sorted top level first, then by row and column.
    cells: Vec<Cell>,
}

impl Stamp {
    /// A stamp from cells at any offsets, shifted so the anchor is the
    /// top-left of the top level. `None` when no cell asks for anything.
    pub fn new(name: impl Into<String>, cells: impl IntoIterator<Item = Cell>) -> Option<Stamp> {
        let mut cells: Vec<Cell> = cells.into_iter().filter(|c| !c.empty()).collect();
        let x0 = cells.iter().map(|c| c.dx).min()?;
        let y0 = cells.iter().map(|c| c.dy).min()?;
        let z0 = cells.iter().map(|c| c.dz).max()?;
        for c in &mut cells {
            c.dx -= x0;
            c.dy -= y0;
            c.dz -= z0;
        }
        cells.sort_by_key(|c| (-c.dz, c.dy, c.dx));
        cells.dedup_by_key(|c| (c.dx, c.dy, c.dz));
        Some(Stamp {
            name: name.into(),
            cells,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the stamp makes a room: it names a zone, a stockpile or
    /// furniture, so it wants walls, a door and a roof where there is none.
    pub fn is_room(&self) -> bool {
        self.cells
            .iter()
            .any(|c| c.zone.is_some() || c.stockpile || c.furniture.is_some())
    }

    /// Tiles of outline a placement adds around the stamp on each side: one
    /// for a room that spells no wall or door itself, else none.
    pub fn margin(&self) -> i32 {
        let spelled = self.cells.iter().any(|c| c.wall || c.door);
        i32::from(self.is_room() && !spelled)
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Width, height and levels.
    pub fn size(&self) -> (i32, i32, i32) {
        let max = |f: fn(&Cell) -> i32| self.cells.iter().map(f).max().unwrap_or(0);
        (max(|c| c.dx) + 1, max(|c| c.dy) + 1, max(|c| -c.dz) + 1)
    }

    /// Each cell's map position with the anchor at `at`.
    pub fn place(&self, at: Pos) -> impl Iterator<Item = (Pos, Cell)> + '_ {
        self.cells
            .iter()
            .map(move |c| (at.offset(c.dx, c.dy, c.dz), c.clone()))
    }

    /// One box per connected patch of each zone kind on each level, with
    /// the anchor at `at`.
    pub fn zones(&self, at: Pos) -> Vec<(Area, ZoneKind)> {
        let kinds: BTreeMap<(i32, i32, i32), ZoneKind> = self
            .cells
            .iter()
            .filter_map(|c| Some(((c.dx, c.dy, c.dz), c.zone?)))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for (&start, &kind) in &kinds {
            if !seen.insert(start) {
                continue;
            }
            let (mut lo, mut hi) = (start, start);
            let mut todo = vec![start];
            while let Some((x, y, z)) = todo.pop() {
                lo = (lo.0.min(x), lo.1.min(y), z);
                hi = (hi.0.max(x), hi.1.max(y), z);
                for n in [(x - 1, y, z), (x + 1, y, z), (x, y - 1, z), (x, y + 1, z)] {
                    if kinds.get(&n) == Some(&kind) && seen.insert(n) {
                        todo.push(n);
                    }
                }
            }
            out.push((
                Area::new(at.offset(lo.0, lo.1, lo.2), at.offset(hi.0, hi.1, hi.2)),
                kind,
            ));
        }
        out
    }

    /// Whether this is a tower level, which copies can go one on another:
    /// it has a stair and a wall spelled on its own floor.
    pub fn stacks(&self) -> bool {
        self.cells.iter().any(|c| c.dig == Some(DigKind::Stair))
            && self.cells.iter().any(|c| c.floor && c.wall)
    }

    /// This stamp repeated `times` over, each copy under the one before.
    pub fn stacked(&self, times: i32) -> Stamp {
        let levels = self.size().2;
        let cells = (0..times.max(1)).flat_map(|i| {
            self.cells.iter().map(move |c| Cell {
                dz: c.dz - i * levels,
                ..c.clone()
            })
        });
        Stamp::new(self.name.clone(), cells).expect("stacking keeps the cells")
    }

    /// Turned a quarter clockwise as seen on screen, where y grows down.
    pub fn rotated(&self) -> Stamp {
        let h = self.size().1;
        self.remap(|c| Cell {
            dx: h - 1 - c.dy,
            dy: c.dx,
            ..c
        })
    }

    /// Flipped left to right.
    pub fn mirrored(&self) -> Stamp {
        let w = self.size().0;
        self.remap(|c| Cell {
            dx: w - 1 - c.dx,
            ..c
        })
    }

    fn remap(&self, f: impl Fn(Cell) -> Cell) -> Stamp {
        Stamp::new(self.name.clone(), self.cells.iter().map(|c| f(c.clone())))
            .expect("remapping keeps the cells")
    }

    pub fn to_text(&self) -> String {
        let (w, h, d) = self.size();
        let mut grid = vec![b'.'; (w * h * d) as usize];
        let mut rooms = grid.clone();
        let mut floors = grid.clone();
        let mut replaces = grid.clone();
        let mut walls = grid.clone();
        let mut smooth = grid.clone();
        let mut engrave = grid.clone();
        for c in &self.cells {
            let i = ((-c.dz * h + c.dy) * w + c.dx) as usize;
            grid[i] = cell_char(c.dig, c.stockpile);
            rooms[i] = room_char(c.grid_bed(), c.zone);
            floors[i] = if c.floor { b'f' } else { b'.' };
            replaces[i] = if c.replace { b'w' } else { b'.' };
            walls[i] = match (c.door, c.wall) {
                (true, _) => b'd',
                (_, true) => b'w',
                _ => b'.',
            };
            smooth[i] = if c.smooth { b's' } else { b'.' };
            engrave[i] = if c.engrave { b'e' } else { b'.' };
        }
        let level_of = |level: i32| (level * h * w) as usize..((level + 1) * h * w) as usize;
        let rows = |out: &mut String, cells: &[u8]| {
            for row in cells.chunks(w as usize) {
                *out += std::str::from_utf8(row).expect("cell chars are ascii");
                out.push('\n');
            }
        };
        let mut out = format!("stamp {}\n", self.name);
        for level in 0..d {
            out += &format!("level {}\n", -level);
            rows(&mut out, &grid[level_of(level)]);
            if self.cells.iter().any(|c| c.dz == -level && c.has_room()) {
                out += &format!("rooms {}\n", -level);
                rows(&mut out, &rooms[level_of(level)]);
            }
            if self.cells.iter().any(|c| c.dz == -level && c.floor) {
                out += &format!("floors {}\n", -level);
                rows(&mut out, &floors[level_of(level)]);
            }
            if self.cells.iter().any(|c| c.dz == -level && c.replace) {
                out += &format!("replaces {}\n", -level);
                rows(&mut out, &replaces[level_of(level)]);
            }
            let extra = [
                (
                    "walls",
                    &walls,
                    self.cells
                        .iter()
                        .any(|c| c.dz == -level && (c.wall || c.door)),
                ),
                (
                    "smooth",
                    &smooth,
                    self.cells.iter().any(|c| c.dz == -level && c.smooth),
                ),
                (
                    "engrave",
                    &engrave,
                    self.cells.iter().any(|c| c.dz == -level && c.engrave),
                ),
            ];
            for (head, layer, used) in extra {
                if used {
                    out += &format!("{head} {}\n", -level);
                    rows(&mut out, &layer[level_of(level)]);
                }
            }
            let mut pieces = self
                .cells
                .iter()
                .filter(|c| c.dz == -level && c.has_piece())
                .peekable();
            if pieces.peek().is_some() {
                out += &format!("pieces {}\n", -level);
                for c in pieces {
                    let names: Vec<String> = c.choices().map(furniture_name).collect();
                    out += &format!("{} {} {}\n", c.dx, c.dy, names.join(" "));
                }
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Result<Stamp, String> {
        let mut lines = text.lines().enumerate();
        let name = match lines.next() {
            Some((_, l)) => l
                .strip_prefix("stamp ")
                .ok_or("line 1: expected \"stamp <name>\"")?,
            None => return Err("empty stamp".into()),
        };
        let mut cells: BTreeMap<(i32, i32, i32), Cell> = BTreeMap::new();
        let mut level = None;
        let mut grid = Grid::Digs;
        let mut row = 0;
        for (i, line) in lines {
            let header = [
                ("level ", Grid::Digs),
                ("rooms ", Grid::Rooms),
                ("floors ", Grid::Floors),
                ("replaces ", Grid::Replaces),
                ("walls ", Grid::Walls),
                ("smooth ", Grid::Smooth),
                ("engrave ", Grid::Engrave),
                ("pieces ", Grid::Pieces),
            ]
            .into_iter()
            .find_map(|(prefix, g)| Some((line.strip_prefix(prefix)?, g)));
            if let Some((z, g)) = header {
                level = Some(
                    z.trim()
                        .parse::<i32>()
                        .map_err(|_| format!("line {}: bad level", i + 1))?,
                );
                grid = g;
                row = 0;
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let dz = level.ok_or(format!("line {}: cells before a level line", i + 1))?;
            if grid == Grid::Pieces {
                let (dx, dy, piece, variants) =
                    parse_piece(line).ok_or(format!("line {}: bad piece", i + 1))?;
                let cell = cells.entry((dx, dy, dz)).or_insert(Cell::at(dx, dy, dz));
                cell.furniture = Some(piece);
                cell.variants = variants;
                continue;
            }
            for (dx, ch) in line.chars().enumerate() {
                let bad = || format!("line {}: unknown cell {ch:?}", i + 1);
                let key = (dx as i32, row, dz);
                let cell = cells.entry(key).or_insert(Cell::at(key.0, key.1, key.2));
                match grid {
                    Grid::Rooms => (cell.furniture, cell.zone) = parse_room(ch).ok_or_else(bad)?,
                    Grid::Floors => cell.floor = parse_floor(ch).ok_or_else(bad)?,
                    Grid::Replaces => cell.replace = parse_replace(ch).ok_or_else(bad)?,
                    Grid::Walls => {
                        (cell.wall, cell.door) = match ch {
                            '.' | ' ' => (false, false),
                            'w' => (true, false),
                            'd' => (false, true),
                            _ => return Err(bad()),
                        }
                    }
                    Grid::Smooth => cell.smooth = parse_flag(ch, 's').ok_or_else(bad)?,
                    Grid::Engrave => cell.engrave = parse_flag(ch, 'e').ok_or_else(bad)?,
                    Grid::Pieces => unreachable!("pieces lines are read above"),
                    Grid::Digs => (cell.dig, cell.stockpile) = parse_cell(ch).ok_or_else(bad)?,
                }
            }
            row += 1;
        }
        Stamp::new(name.trim(), cells.into_values()).ok_or_else(|| "stamp has no cells".into())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Grid {
    Digs,
    Rooms,
    Floors,
    Replaces,
    Walls,
    Smooth,
    Engrave,
    Pieces,
}

fn parse_flag(ch: char, on: char) -> Option<bool> {
    match ch {
        '.' | ' ' => Some(false),
        c if c == on => Some(true),
        _ => None,
    }
}

/// Every piece a stamp can name, with its text name from
/// [`furniture_name`].
fn all_furniture() -> Vec<Furniture> {
    use Furniture::*;
    let mut all: Vec<Furniture> = [
        Bed,
        Chair,
        Table,
        Well,
        CompostBin,
        OfferingPlace,
        Annex,
        Depot,
        Bookcase,
        WeaponRack,
        ArmorStand,
        ArcheryTarget,
        Ballista,
        Catapult,
        Axle,
        Gear,
        WaterWheel,
        Windmill,
        Treadmill,
        Motor,
        Pump,
        ScrewPump,
        Cistern,
        Bellows,
        Chute,
        Lift,
        Track,
        MotorTrack,
        TrackStop,
        Coffin,
        Statue,
        Chest,
        Wardrobe,
    ]
    .into();
    all.extend(WorkshopKind::ALL.map(Workshop));
    all.extend((0..4).map(Belt));
    all
}

/// The plain word for a piece in stamp text.
pub fn furniture_name(f: Furniture) -> String {
    match f {
        Furniture::Workshop(kind) => format!("{kind:?}"),
        Furniture::Belt(way) => format!("Belt{way}"),
        other => format!("{other:?}"),
    }
}

fn parse_piece(line: &str) -> Option<(i32, i32, Furniture, Vec<Furniture>)> {
    let mut words = line.split_whitespace();
    let dx = words.next()?.parse().ok()?;
    let dy = words.next()?.parse().ok()?;
    let all = all_furniture();
    let mut named = words
        .map(|w| all.iter().copied().find(|&f| furniture_name(f) == w))
        .collect::<Option<Vec<_>>>()?
        .into_iter();
    let first = named.next()?;
    Some((dx, dy, first, named.collect()))
}

fn parse_replace(ch: char) -> Option<bool> {
    match ch {
        '.' | ' ' => Some(false),
        'w' => Some(true),
        _ => None,
    }
}

fn parse_floor(ch: char) -> Option<bool> {
    match ch {
        '.' | ' ' => Some(false),
        'f' => Some(true),
        _ => None,
    }
}

const DIG_CHARS: [(DigKind, u8); 5] = [
    (DigKind::Floor, b'm'),
    (DigKind::Stair, b'u'),
    (DigKind::Channel, b'h'),
    (DigKind::Ramp, b'r'),
    (DigKind::Remove, b'e'),
];

fn cell_char(dig: Option<DigKind>, stockpile: bool) -> u8 {
    match dig {
        None if stockpile => b's',
        None => b'.',
        Some(kind) => {
            let c = DIG_CHARS
                .iter()
                .find(|(k, _)| *k == kind)
                .expect("all kinds")
                .1;
            if stockpile { c.to_ascii_uppercase() } else { c }
        }
    }
}

const ROOM_CHARS: [(Option<ZoneKind>, u8); 19] = [
    (None, b'x'),
    (Some(ZoneKind::Bedroom), b'b'),
    (Some(ZoneKind::Dormitory), b'd'),
    (Some(ZoneKind::Hospital), b'h'),
    (Some(ZoneKind::Pasture), b'p'),
    (Some(ZoneKind::Temple), b't'),
    (Some(ZoneKind::Tavern), b'v'),
    (Some(ZoneKind::Jail), b'j'),
    (Some(ZoneKind::Guildhall), b'g'),
    (Some(ZoneKind::Library), b'l'),
    (Some(ZoneKind::Vault), b'k'),
    (Some(ZoneKind::Tomb), b'z'),
    (Some(ZoneKind::Office), b'o'),
    (Some(ZoneKind::Armory), b'a'),
    (Some(ZoneKind::Barracks), b'r'),
    (Some(ZoneKind::ArcheryRange), b'y'),
    (Some(ZoneKind::Warehouse), b'w'),
    (Some(ZoneKind::ThroneRoom), b'h'),
    (Some(ZoneKind::BurialPit), b'q'),
];

fn room_char(furniture: Option<Furniture>, zone: Option<ZoneKind>) -> u8 {
    if furniture.is_none() && zone.is_none() {
        return b'.';
    }
    let c = ROOM_CHARS
        .iter()
        .find(|(z, _)| *z == zone)
        .expect("all zones")
        .1;
    if furniture.is_some() && zone.is_some() {
        c.to_ascii_uppercase()
    } else {
        c
    }
}

fn parse_room(ch: char) -> Option<(Option<Furniture>, Option<ZoneKind>)> {
    match ch {
        '.' | ' ' => Some((None, None)),
        'x' => Some((Some(Furniture::Bed), None)),
        _ => {
            let lower = ch.to_ascii_lowercase() as u8;
            let zone = ROOM_CHARS
                .iter()
                .find(|(z, c)| *c == lower && z.is_some())?
                .0;
            let bed = ch.is_ascii_uppercase().then_some(Furniture::Bed);
            Some((bed, zone))
        }
    }
}

fn parse_cell(ch: char) -> Option<(Option<DigKind>, bool)> {
    match ch {
        '.' | ' ' => Some((None, false)),
        's' => Some((None, true)),
        _ => {
            let lower = ch.to_ascii_lowercase() as u8;
            let kind = DIG_CHARS.iter().find(|(_, c)| *c == lower)?.0;
            Some((Some(kind), ch.is_ascii_uppercase()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Stamp {
        Stamp::from_text("stamp Room\nlevel 0\nmm.\nMMs\nlevel -1\n..u\n").unwrap()
    }

    #[test]
    fn text_round_trips() {
        let stamp = room();
        assert_eq!(stamp.name(), "Room");
        assert_eq!(stamp.size(), (3, 2, 2), "the box around the cells");
        assert_eq!(Stamp::from_text(&stamp.to_text()), Ok(stamp));
    }

    #[test]
    fn cells_are_anchored_at_the_top_left_of_the_top_level() {
        let stamp = Stamp::new(
            "x",
            [Cell {
                dig: Some(DigKind::Floor),
                ..Cell::at(5, -3, 7)
            }],
        )
        .unwrap();
        assert_eq!(
            (
                stamp.cells()[0].dx,
                stamp.cells()[0].dy,
                stamp.cells()[0].dz
            ),
            (0, 0, 0)
        );
        assert_eq!(Stamp::new("empty", []), None);
    }

    #[test]
    fn four_turns_or_two_mirrors_change_nothing() {
        let stamp = room();
        let turned = stamp.rotated();
        assert_eq!(turned.size(), (2, 3, 2));
        assert_ne!(turned, stamp);
        assert_eq!(turned.rotated().rotated().rotated(), stamp);
        assert_eq!(stamp.mirrored().mirrored(), stamp);
    }

    #[test]
    fn a_turn_moves_the_top_left_to_the_top_right() {
        let wide = Stamp::from_text("stamp L\nlevel 0\nmh\n").unwrap();
        assert_eq!(wide.rotated().to_text(), "stamp L\nlevel 0\nm\nh\n");
        let tall = Stamp::from_text("stamp L\nlevel 0\nm\n.\nh\n").unwrap();
        assert_eq!(tall.rotated().to_text(), "stamp L\nlevel 0\nh.m\n");
    }

    fn suite() -> Stamp {
        Stamp::from_text("stamp Suite\nlevel 0\nmmm.m\nmmm.m\nrooms 0\nBb.dD\nbb.x.\n").unwrap()
    }

    #[test]
    fn rooms_round_trip_and_turn_with_the_digs() {
        let stamp = suite();
        assert_eq!(Stamp::from_text(&stamp.to_text()), Ok(stamp.clone()));
        let turned = stamp.rotated();
        assert_eq!(
            turned.to_text(),
            "stamp Suite\nlevel 0\nmm\nmm\nmm\n..\nmm\nrooms 0\nbB\nbb\n..\nxd\n.D\n"
        );
        assert_eq!(turned.rotated().rotated().rotated(), stamp);
        assert_eq!(Stamp::from_text(&turned.to_text()), Ok(turned));
    }

    #[test]
    fn each_patch_of_a_zone_kind_is_one_box() {
        let at = Pos::new(10, 20, 5);
        let zones = suite().zones(at);
        assert_eq!(
            zones,
            [
                (Area::new(at, at.offset(1, 1, 0)), ZoneKind::Bedroom),
                (
                    Area::new(at.offset(3, 0, 0), at.offset(4, 0, 0)),
                    ZoneKind::Dormitory
                ),
            ]
        );
    }

    #[test]
    fn floors_round_trip_and_turn_with_the_digs() {
        let stamp = Stamp::from_text("stamp Deck\nlevel 0\nm.\nfloors 0\n.f\nff\n").unwrap();
        assert_eq!(stamp.cells().iter().filter(|c| c.floor).count(), 3);
        assert_eq!(Stamp::from_text(&stamp.to_text()), Ok(stamp.clone()));
        let turned = stamp.rotated();
        assert_eq!(turned.rotated().rotated().rotated(), stamp);
        assert_eq!(turned.cells().iter().filter(|c| c.floor).count(), 3);
        assert!(Stamp::from_text("stamp A\nlevel 0\nm\nfloors 0\nq\n").is_err());
    }

    #[test]
    fn a_level_without_rooms_writes_no_rooms_grid() {
        assert!(!room().to_text().contains("rooms"));
    }

    #[test]
    fn bad_text_says_where() {
        assert!(
            Stamp::from_text("stamp A\nlevel 0\nmx\n")
                .unwrap_err()
                .contains("line 3")
        );
        assert!(Stamp::from_text("stamp A\nmm\n").is_err());
        assert!(Stamp::from_text("stamp A\nlevel 0\n...\n").is_err());
        assert!(
            Stamp::from_text("stamp A\nlevel 0\nm\nrooms 0\n!\n")
                .unwrap_err()
                .contains("line 5")
        );
        assert!(Stamp::from_text("stamp A\nlevel 0\nm\nrooms 0\nX\n").is_err());
    }

    #[test]
    fn a_stair_stacks_only_with_a_wall_on_its_own_floor() {
        let mut stair = Cell::at(0, 0, 0);
        stair.dig = Some(DigKind::Stair);
        let mut floor = Cell::at(1, 0, 0);
        floor.floor = true;
        let mut wall = Cell::at(2, 0, 0);
        wall.wall = true;
        let apart = Stamp::new("Apart", [stair.clone(), floor.clone(), wall]).unwrap();
        assert!(!apart.stacks());
        floor.wall = true;
        assert!(Stamp::new("Tower", [stair, floor]).unwrap().stacks());
    }

    #[test]
    fn a_stacked_copy_goes_wholly_under_the_one_before() {
        let two = room();
        assert_eq!(two.size().2, 2);
        let six = two.stacked(3);
        assert_eq!(six.size(), (3, 2, 6));
        assert_eq!(six.cells().len(), 3 * two.cells().len());
    }
}
