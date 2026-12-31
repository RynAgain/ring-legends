//! The stamp library and placement helpers. Pure code, no Bevy types.

use std::path::{Path, PathBuf};

use sim::layout::{self, Placement, Target};
use sim::{Area, Command, DigKind, DigOrder, Pos, Priority, Stamp, World, ZoneKind};
#[cfg(test)]
use sim::{Cell, Map};

const STARTER: [&str; 17] = [
    include_str!("../../../assets/stamps/bedroom.txt"),
    include_str!("../../../assets/stamps/bedroom-row.txt"),
    include_str!("../../../assets/stamps/dormitory.txt"),
    include_str!("../../../assets/stamps/store-room.txt"),
    include_str!("../../../assets/stamps/stairwell.txt"),
    include_str!("../../../assets/stamps/corridor.txt"),
    include_str!("../../../assets/stamps/family-suite.txt"),
    include_str!("../../../assets/stamps/dining-hall.txt"),
    include_str!("../../../assets/stamps/workshop-bay.txt"),
    include_str!("../../../assets/stamps/guild-hall.txt"),
    include_str!("../../../assets/stamps/tavern.txt"),
    include_str!("../../../assets/stamps/temple.txt"),
    include_str!("../../../assets/stamps/library.txt"),
    include_str!("../../../assets/stamps/hospital.txt"),
    include_str!("../../../assets/stamps/barracks.txt"),
    include_str!("../../../assets/stamps/office.txt"),
    include_str!("../../../assets/stamps/tower-level.txt"),
];

/// The built-in stamps' names, in the order of `starter()`, for the Build
/// tray's Rooms buttons.
pub const STARTER_NAMES: [&str; 17] = [
    "Bedroom",
    "Bedroom row",
    "Dormitory",
    "Store room",
    "Stairwell",
    "Corridor",
    "Family suite",
    "Dining hall",
    "Workshop bay",
    "Guild hall",
    "Tavern",
    "Temple",
    "Library",
    "Hospital",
    "Barracks",
    "Office",
    "Tower level",
];

/// The Rooms tray's headings and the `STARTER_NAMES` indexes under each, so
/// seventeen buttons read as four short rows.
pub const STARTER_SECTIONS: [(&str, &[usize]); 4] = [
    ("Rooms: sleeping", &[0, 1, 2, 6, 14]),
    ("Rooms: halls", &[7, 10, 9, 11, 12, 13, 15]),
    ("Rooms: work and storage", &[8, 3]),
    ("Rooms: passages", &[4, 5, 16]),
];

/// A stamp's name with its footprint, for the current-stamp button: "Tavern
/// 7x5", with its level count when it spans more than one.
pub fn describe(stamp: &Stamp) -> String {
    format!("{} {}", stamp.name(), size_words(stamp))
}

/// A stamp's footprint: "7x5", with its level count when it has more.
pub fn size_words(stamp: &Stamp) -> String {
    let (w, h, levels) = stamp.size();
    if levels > 1 {
        format!("{w}x{h}, {levels} levels")
    } else {
        format!("{w}x{h}")
    }
}

pub fn starter() -> Vec<Stamp> {
    STARTER
        .iter()
        .map(|t| Stamp::from_text(t).expect("starter stamps are valid"))
        .collect()
}

/// Where the player's own stamps are saved.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".ring-legends").join("stamps"))
}

/// Every readable stamp file in `dir`, by file name. Files that do not
/// parse are skipped.
pub fn load_dir(dir: &Path) -> Vec<Stamp> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|p| Stamp::from_text(&std::fs::read_to_string(p).ok()?).ok())
        .collect()
}

pub fn save(dir: &Path, stamp: &Stamp) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let slug: String = stamp
        .name()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let path = dir.join(format!("{slug}.txt"));
    std::fs::write(&path, stamp.to_text())?;
    Ok(path)
}

/// The stamp as a drag over `area` places it. A stamp with a stair goes
/// one on another for each of its heights that the drag covers.
pub fn stacked(stamp: &Stamp, area: Area) -> Stamp {
    if !stamp.stacks() {
        return stamp.clone();
    }
    stamp.stacked((area.max().z - area.min().z + 1) / stamp.size().2)
}

/// Anchors for as many copies of `stamp` as fit side by side in `area`,
/// from its top-left, on the area's top level. At least one copy.
pub fn copies(stamp: &Stamp, area: Area) -> Vec<Pos> {
    let (w, h, _) = stamp.size();
    let (min, max) = (area.min(), area.max());
    let across = ((max.x - min.x + 1) / w).max(1);
    let down = ((max.y - min.y + 1) / h).max(1);
    (0..down)
        .flat_map(|j| (0..across).map(move |i| Pos::new(min.x + i * w, min.y + j * h, max.z)))
        .collect()
}

/// The fill-area tool: the dragged box, the copies that fit in it, and how
/// many of them to place.
#[derive(Default)]
pub struct Fill {
    pub area: Option<Area>,
    plan: Vec<Placement>,
    /// Copies to place; `None` for as many as fit.
    count: Option<usize>,
    /// The plan is out of date with the box or the stamp.
    stale: bool,
}

impl Fill {
    pub fn pick(&mut self, area: Area) {
        self.area = Some(area);
        self.count = None;
        self.stale = true;
    }

    pub fn clear(&mut self) {
        *self = Fill::default();
    }

    pub fn restamp(&mut self) {
        self.stale = true;
    }

    pub fn has_plan(&self) -> bool {
        !self.plan.is_empty()
    }

    /// Packs the current stamp into the box again, if the plan is old.
    /// Returns false when nothing fits.
    pub fn refresh(&mut self, world: &World, stamp: Option<&Stamp>) -> bool {
        if !self.stale {
            return true;
        }
        self.stale = false;
        self.plan = match (self.area, stamp) {
            (Some(area), Some(stamp)) => layout::fill(world, area, stamp, Target::AsManyAsFit),
            _ => Vec::new(),
        };
        self.has_plan()
    }

    /// The copies that will be placed.
    pub fn shown(&self) -> &[Placement] {
        let n = self.count.unwrap_or(self.plan.len());
        &self.plan[..n.min(self.plan.len())]
    }

    pub fn total(&self) -> usize {
        self.plan.len()
    }

    pub fn more(&mut self) {
        let n = self.shown().len() + 1;
        self.count = Some(n.min(self.plan.len()));
    }

    pub fn fewer(&mut self) {
        self.count = Some(self.shown().len().saturating_sub(1).max(1));
    }

    pub fn most(&mut self) {
        self.count = None;
    }

    /// A stamp placement per copy, and a floor dig for each corridor tile.
    pub fn commands(
        &self,
        priority: Priority,
        blueprint: bool,
        material: Option<sim::MaterialId>,
    ) -> Vec<Command> {
        let order = DigOrder::new(DigKind::Floor)
            .priority(priority)
            .blueprint(blueprint);
        let mut out = Vec::new();
        for copy in self.shown() {
            for &p in &copy.corridor {
                out.push(Command::Designate {
                    area: Area::single(p),
                    order,
                });
            }
            out.push(Command::PlaceStamp {
                stamp: copy.stamp.clone(),
                at: copy.at,
                priority,
                blueprint,
                owner: None,
                material,
            });
        }
        out
    }
}

/// Placements held back while the player picks who gets the room they make.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// The kind of room being given: a bedroom or an office.
    pub kind: ZoneKind,
    pub commands: Vec<Command>,
}

/// The kind of owned room the first placement among `commands` makes, a
/// bedroom before an office.
pub fn owned_kind(commands: &[Command]) -> Option<ZoneKind> {
    let kinds: Vec<ZoneKind> = commands
        .iter()
        .filter_map(|c| match c {
            Command::PlaceStamp { stamp, at, .. } => Some(stamp.zones(*at)),
            _ => None,
        })
        .flatten()
        .map(|(_, kind)| kind)
        .collect();
    [ZoneKind::Bedroom, ZoneKind::Office]
        .into_iter()
        .find(|k| kinds.contains(k))
}

impl Pending {
    /// The commands with `owner` set on the first placement that makes
    /// this kind of room.
    pub fn with_owner(mut self, owner: Option<sim::CitizenId>) -> Vec<Command> {
        let kind = self.kind;
        let first = self.commands.iter_mut().find_map(|c| match c {
            Command::PlaceStamp {
                stamp, at, owner, ..
            } if stamp.zones(*at).iter().any(|(_, k)| *k == kind) => Some(owner),
            _ => None,
        });
        if let Some(slot) = first {
            *slot = owner;
        }
        self.commands
    }
}

/// Whether the cell can do its work at `p`.
#[cfg(test)]
pub fn fits(map: &Map, p: Pos, cell: &Cell) -> bool {
    misfit(map, p, cell).is_none()
}

#[cfg(test)]
pub use sim::misfit;

/// How many stamps come built in; the library lists them first.
pub fn starter_count() -> usize {
    STARTER.len()
}

/// The file in `dir` holding the stamp called `name`.
pub fn file_of(dir: &Path, name: &str) -> Option<PathBuf> {
    let files = std::fs::read_dir(dir).ok()?;
    files
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .find(|p| {
            std::fs::read_to_string(p)
                .ok()
                .and_then(|t| Stamp::from_text(&t).ok())
                .is_some_and(|s| s.name() == name)
        })
}

/// Deletes the file of the stamp called `name`.
pub fn remove(dir: &Path, name: &str) -> std::io::Result<()> {
    match file_of(dir, name) {
        Some(path) => std::fs::remove_file(path),
        None => Ok(()),
    }
}

/// A short name for a new captured stamp, unique in `library`.
pub fn fresh_name(library: &[Stamp]) -> String {
    (1..)
        .map(|n| format!("Captured {n}"))
        .find(|name| library.iter().all(|s| s.name() != name))
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_starter_stamp_is_in_exactly_one_section() {
        let mut seen: Vec<usize> = STARTER_SECTIONS
            .iter()
            .flat_map(|(_, list)| list.iter().copied())
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..STARTER_NAMES.len()).collect::<Vec<_>>());
        for (name, _) in STARTER_SECTIONS {
            assert!(name.starts_with("Rooms: "));
        }
    }

    #[test]
    fn describe_gives_the_footprint() {
        let stamps = starter();
        for stamp in &stamps {
            let (w, h, levels) = stamp.size();
            let text = describe(stamp);
            assert!(text.starts_with(stamp.name()), "{text}");
            assert!(text.contains(&format!("{w}x{h}")), "{text}");
            assert_eq!(text.contains("levels"), levels > 1, "{text}");
        }
    }

    use super::*;
    use sim::{DigKind, Furniture, Rng, Shape, Tile, ZoneKind, material};

    #[test]
    fn starter_stamps_parse() {
        let names: Vec<String> = starter().iter().map(|s| s.name().to_string()).collect();
        assert!(names.contains(&"Bedroom".to_string()));
        assert_eq!(names.len(), STARTER.len());
    }

    #[test]
    fn copies_tile_the_box_from_its_top_left() {
        let stamp = Stamp::from_text("stamp A\nlevel 0\nmmm\nmmm\n").unwrap();
        let one = copies(&stamp, Area::single(Pos::new(4, 4, 9)));
        assert_eq!(one, vec![Pos::new(4, 4, 9)]);
        let row = copies(&stamp, Area::new(Pos::new(0, 0, 9), Pos::new(10, 1, 9)));
        assert_eq!(
            row,
            vec![Pos::new(0, 0, 9), Pos::new(3, 0, 9), Pos::new(6, 0, 9)]
        );
        assert_eq!(
            copies(&stamp, Area::new(Pos::new(0, 0, 7), Pos::new(2, 3, 9))).len(),
            2
        );
    }

    #[test]
    fn cells_fit_where_their_dig_applies_or_is_done() {
        let mut map = Map::layered(1, 1, 1, 8, &mut Rng::new(1));
        let mine = Cell {
            dig: Some(DigKind::Floor),
            ..Cell::at(0, 0, 0)
        };
        assert!(fits(&map, Pos::new(2, 2, 7), &mine), "rock");
        assert!(fits(&map, Pos::new(2, 2, 8), &mine), "already floor");
        assert!(!fits(&map, Pos::new(2, 2, 9), &mine), "open air");
        assert!(!fits(&map, Pos::new(-1, 2, 7), &mine), "off the map");
        map.set(Pos::new(3, 3, 8), Tile::new(material::SOIL, Shape::Stair));
        assert!(!fits(&map, Pos::new(3, 3, 8), &mine));
        let store = Cell {
            dig: None,
            stockpile: true,
            ..mine.clone()
        };
        assert!(fits(&map, Pos::new(2, 2, 8), &store));
        assert!(!fits(&map, Pos::new(2, 2, 7), &store));
        let zone = Cell {
            dig: None,
            zone: Some(ZoneKind::Bedroom),
            ..mine.clone()
        };
        assert!(fits(&map, Pos::new(2, 2, 7), &zone), "zones go anywhere");
        let bed = Cell {
            dig: None,
            furniture: Some(Furniture::Bed),
            ..mine
        };
        assert!(fits(&map, Pos::new(2, 2, 8), &bed));
        assert!(!fits(&map, Pos::new(2, 2, 7), &bed), "beds need a floor");
    }

    #[test]
    fn saved_stamps_load_back() {
        let dir = std::env::temp_dir().join(format!("rl-stamps-{}", std::process::id()));
        let stamp = Stamp::from_text("stamp My Room!\nlevel 0\nmM\n").unwrap();
        let path = save(&dir, &stamp).unwrap();
        assert!(path.ends_with("my-room-.txt"));
        std::fs::write(dir.join("broken.txt"), "nonsense").unwrap();
        assert_eq!(load_dir(&dir), vec![stamp]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(load_dir(&dir).is_empty());
    }

    #[test]
    fn fresh_names_skip_taken_ones() {
        let lib = vec![Stamp::from_text("stamp Captured 1\nlevel 0\nm\n").unwrap()];
        assert_eq!(fresh_name(&lib), "Captured 2");
    }
}
