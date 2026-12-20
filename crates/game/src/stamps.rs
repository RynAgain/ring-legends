//! The stamp library and placement helpers. Pure code, no Bevy types.

use std::path::{Path, PathBuf};

use sim::{Area, Cell, DigKind, Map, Pos, Shape, Stamp, material};

const STARTER: [&str; 9] = [
    include_str!("../../../assets/stamps/bedroom.txt"),
    include_str!("../../../assets/stamps/bedroom-row.txt"),
    include_str!("../../../assets/stamps/dormitory.txt"),
    include_str!("../../../assets/stamps/store-room.txt"),
    include_str!("../../../assets/stamps/stairwell.txt"),
    include_str!("../../../assets/stamps/corridor.txt"),
    include_str!("../../../assets/stamps/family-suite.txt"),
    include_str!("../../../assets/stamps/dining-hall.txt"),
    include_str!("../../../assets/stamps/workshop-bay.txt"),
];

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

/// Whether the cell can do its work at `p`.
pub fn fits(map: &Map, p: Pos, cell: &Cell) -> bool {
    misfit(map, p, cell).is_none()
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
            DigKind::Floor | DigKind::Remove => Shape::Floor,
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

/// A short name for a new captured stamp, unique in `library`.
pub fn fresh_name(library: &[Stamp]) -> String {
    (1..)
        .map(|n| format!("Captured {n}"))
        .find(|name| library.iter().all(|s| s.name() != name))
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Furniture, Rng, Tile, ZoneKind, material};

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
