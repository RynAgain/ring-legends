//! Worlds on disk. Each world is a folder named after it, holding its map
//! and the saves of every colony settled in it. Pure code, no Bevy types.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sim::Atlas;

use crate::saves::{self, Saved};

pub const WORLD_FILE: &str = "world.rlworld";
/// Shown for the saves made before worlds had folders.
pub const OLDER: &str = "Older saves";

pub fn root() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".ring-legends").join("worlds"))
}

/// A world folder, or the folder of older saves, and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub dir: PathBuf,
    pub name: String,
    /// False for the older saves, which have no map to settle again.
    pub has_map: bool,
    pub saves: Vec<Saved>,
    /// Bytes the folder's files take.
    pub bytes: u64,
    /// The newest save, or when the world was made if it has none.
    pub written: SystemTime,
}

/// Makes a folder for a new world and writes its map there. A second
/// world with the same name gets a number after it.
pub fn create(root: &Path, atlas: &Atlas) -> io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    let dir = (1..)
        .map(|n| match n {
            1 => root.join(&atlas.name),
            n => root.join(format!("{} {n}", atlas.name)),
        })
        .find(|d| !d.exists())
        .expect("some name is free");
    std::fs::create_dir(&dir)?;
    let partial = dir.join(format!("{WORLD_FILE}.partial"));
    std::fs::write(&partial, atlas.save_bytes())?;
    std::fs::rename(&partial, dir.join(WORLD_FILE))?;
    Ok(dir)
}

pub fn read(dir: &Path) -> Result<Atlas, String> {
    let path = dir.join(WORLD_FILE);
    let bytes =
        std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    Atlas::load_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The world as the most recently played colony left it, or as it was made
/// if it holds no save this version can read.
pub fn read_as_played(dir: &Path) -> Result<Atlas, String> {
    let mut atlas = read(dir)?;
    let newest = saves::list(dir)
        .into_iter()
        .find_map(|s| saves::read(dir, &s.name).ok());
    if let Some(world) = newest {
        let map = world.world_map();
        atlas.people = world.people().clone();
        atlas.settlements.clone_from(&map.settlements);
        atlas.factions.clone_from(&map.factions);
        atlas.relations = map.relations.clone();
        atlas.roads.clone_from(&map.roads);
        atlas.claim_territory();
    }
    Ok(atlas)
}

fn known(dir: PathBuf, name: String, has_map: bool) -> Option<Known> {
    let saves = saves::list(&dir);
    let made = || {
        std::fs::metadata(dir.join(WORLD_FILE))
            .ok()?
            .modified()
            .ok()
    };
    let written = saves.first().map(|s| s.written).or_else(made)?;
    let bytes = folder_bytes(&dir);
    Some(Known {
        dir,
        name,
        has_map,
        saves,
        bytes,
        written,
    })
}

fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// A size for people: whole bytes, KB or MB.
pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_024 => format!("{bytes} B"),
        1_024..1_048_576 => format!("{} KB", bytes / 1_024),
        _ => format!("{} MB", bytes / 1_048_576),
    }
}

/// True when `dir` is a real folder (not a link) straight under `root`, or
/// is the older-saves folder itself. Nothing else may be deleted.
fn deletable(root: &Path, older: Option<&Path>, dir: &Path) -> bool {
    let plain = |p: &Path| {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
            && !p.components().any(|c| c == std::path::Component::ParentDir)
    };
    plain(dir) && (dir.parent() == Some(root) || older == Some(dir))
}

/// Deletes one save of a world, or the whole world with its map. The
/// older-saves folder only ever loses its saves, never the folder.
pub fn delete(
    root: &Path,
    older: Option<&Path>,
    dir: &Path,
    save: Option<&str>,
) -> Result<(), String> {
    if !deletable(root, older, dir) {
        return Err(format!("{} is not a world", dir.display()));
    }
    let fail = |e: io::Error| format!("could not delete: {e}");
    let remove = |name: &str| {
        let path = saves::path(dir, name);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            std::fs::remove_file(path).map_err(fail)?;
        }
        Ok(())
    };
    match save {
        Some(name) if name.contains(['/', '\\']) || name.contains("..") => {
            Err(format!("{name} is not a save name"))
        }
        Some(name) => remove(name),
        None if older == Some(dir) => saves::list(dir).iter().try_for_each(|s| remove(&s.name)),
        None => std::fs::remove_dir_all(dir).map_err(fail),
    }
}

/// Every world under `root`, then the older saves in `older` if there are
/// any, newest first.
pub fn list(root: &Path, older: Option<&Path>) -> Vec<Known> {
    let mut out: Vec<Known> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(WORLD_FILE).is_file())
        .filter_map(|e| known(e.path(), e.file_name().to_str()?.to_owned(), true))
        .collect();
    if let Some(older) = older
        && !saves::list(older).is_empty()
    {
        out.extend(known(older.to_owned(), OLDER.to_owned(), false));
    }
    out.sort_by(|a, b| b.written.cmp(&a.written).then(a.name.cmp(&b.name)));
    out
}

/// The save to carry on from: the newest one in any world.
pub fn newest(known: &[Known]) -> Option<(&Known, &Saved)> {
    known
        .iter()
        .filter_map(|k| Some((k, k.saves.first()?)))
        .max_by_key(|(_, s)| s.written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rl-worlds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn touch_back(dir: &Path, name: &str, ago: u64) {
        let f = std::fs::File::options()
            .write(true)
            .open(saves::path(dir, name))
            .unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(ago))
            .unwrap();
    }

    fn touch(dir: &Path, name: &str, ago: u64) {
        let f = std::fs::File::create(saves::path(dir, name)).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(ago))
            .unwrap();
    }

    #[test]
    fn a_world_is_a_folder_named_after_it_and_its_map_reads_back() {
        let root = scratch("create");
        let atlas = Atlas::generate(9, 65);
        let first = create(&root, &atlas).unwrap();
        let second = create(&root, &atlas).unwrap();
        assert_eq!(first, root.join(&atlas.name));
        assert_eq!(second, root.join(format!("{} 2", atlas.name)));
        assert_eq!(read(&first), Ok(atlas));
        assert!(read(&root).unwrap_err().contains(WORLD_FILE));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_world_reads_as_its_newest_colony_left_it() {
        let root = scratch("played");
        let atlas = Atlas::generate(5, 65);
        let dir = create(&root, &atlas).unwrap();
        assert_eq!(read_as_played(&dir), Ok(atlas.clone()), "no colony yet");

        let site = crate::site::start(&atlas);
        let plan = crate::founding::Plan::standard(&atlas.people, 3);
        let mut old = crate::site_sim(&atlas, site, crate::AREA, &plan);
        saves::write(&dir, "old", &old.world).unwrap();
        for _ in 0..2 * sim::DAY_TICKS {
            old.world.step();
        }
        assert!(old.world.people().history.len() > atlas.people.history.len());
        saves::write(&dir, "new", &old.world).unwrap();
        touch_back(&dir, "old", 60);
        let played = read_as_played(&dir).unwrap();
        assert_eq!(&played.people, old.world.people());
        assert!(played.people.history.colony_founded());
        assert_eq!(played.settlements, old.world.world_map().settlements);
        assert_eq!(played.factions, old.world.world_map().factions);
        assert_eq!(read(&dir), Ok(atlas), "the world file is left as made");

        touch(&dir, "broken", 0);
        assert_eq!(read_as_played(&dir), Ok(played), "a save too old to read");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn worlds_list_newest_first_with_older_saves_after_their_age() {
        let root = scratch("list");
        let older = scratch("older");
        let quiet = create(&root, &Atlas::generate(1, 65)).unwrap();
        let busy = create(&root, &Atlas::generate(2, 65)).unwrap();
        touch(&busy, saves::AUTO, 0);
        touch(&busy, saves::QUICK, 900);
        std::fs::create_dir_all(root.join("not a world")).unwrap();
        assert_eq!(
            list(&root, Some(&older)).len(),
            2,
            "no older saves, no entry"
        );
        std::fs::create_dir_all(&older).unwrap();
        touch(&older, saves::AUTO, 60);
        let found = list(&root, Some(&older));
        let dirs: Vec<_> = found.iter().map(|k| k.dir.clone()).collect();
        assert_eq!(dirs, [busy.clone(), quiet.clone(), older.clone()]);
        assert_eq!(found[0].saves.len(), 2);
        assert!(found[1].saves.is_empty() && found[1].has_map);
        assert_eq!((found[2].name.as_str(), found[2].has_map), (OLDER, false));
        let (world, save) = newest(&found).unwrap();
        assert_eq!((&world.dir, save.name.as_str()), (&busy, saves::AUTO));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&older);
    }
    #[test]
    fn delete_removes_one_save_or_the_whole_world_and_nothing_else() {
        let root = scratch("delete");
        let older = scratch("delete-older");
        let w = create(&root, &Atlas::generate(3, 65)).unwrap();
        touch(&w, saves::AUTO, 10);
        touch(&w, saves::QUICK, 20);
        delete(&root, Some(&older), &w, Some(saves::QUICK)).unwrap();
        let names: Vec<_> = saves::list(&w).into_iter().map(|s| s.name).collect();
        assert_eq!(names, [saves::AUTO.to_string()]);
        assert!(w.join(WORLD_FILE).is_file(), "the map stays");
        delete(&root, Some(&older), &w, None).unwrap();
        assert!(!w.exists(), "the whole world goes");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_refuses_paths_that_are_not_worlds() {
        let root = scratch("refuse");
        let other = scratch("refuse-other");
        std::fs::create_dir_all(root.join("a").join("deep")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let w = create(&root, &Atlas::generate(4, 65)).unwrap();
        touch(&w, saves::AUTO, 1);
        let bad = [
            root.join("a").join("deep"),
            root.join("a").join("..").join(w.file_name().unwrap()),
            other.clone(),
            root.clone(),
        ];
        for dir in &bad {
            assert!(delete(&root, None, dir, None).is_err(), "{dir:?}");
        }
        assert!(delete(&root, None, &w, Some("../x")).is_err());
        assert!(delete(&root, None, &w, Some("a/b")).is_err());
        assert!(w.exists() && root.join("a").join("deep").exists() && other.exists());
        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(&other, &link).unwrap();
            assert!(delete(&root, None, &link, None).is_err());
            assert!(other.exists(), "a link never takes its target with it");
        }
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn deleting_older_saves_removes_only_saves_and_keeps_the_folder() {
        let root = scratch("older-root");
        let older = scratch("older-dir");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&older).unwrap();
        touch(&older, saves::AUTO, 5);
        touch(&older, saves::QUICK, 9);
        std::fs::write(older.join("notes.txt"), "mine").unwrap();
        delete(&root, Some(&older), &older, None).unwrap();
        assert!(saves::list(&older).is_empty());
        assert!(older.join("notes.txt").is_file(), "only .rlsave files go");
        assert!(older.is_dir());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&older);
    }
}
