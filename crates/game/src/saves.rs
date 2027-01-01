//! Saved colonies on disk. Pure code, no Bevy types.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sim::World;

pub const QUICK: &str = "quick";
pub const AUTO: &str = "auto";

/// The save name for a kind of save of a colony. Saves from before
/// colonies had names are the bare kind.
pub fn named(colony: &str, kind: &str) -> String {
    match colony {
        "" => kind.to_owned(),
        _ => format!("{colony} {kind}"),
    }
}

/// The colony and kind of a save name, the other way from [`named`].
pub fn split(name: &str) -> (&str, &str) {
    name.rsplit_once(' ').unwrap_or(("", name))
}

/// A colony name not yet used by any save in `dir`: `base`, else `base 2`
/// and so on.
pub fn free_colony(dir: &Path, base: &str) -> String {
    let taken: Vec<String> = list(dir)
        .into_iter()
        .map(|s| split(&s.name).0.to_owned())
        .collect();
    (1..)
        .map(|n| match n {
            1 => base.to_owned(),
            n => format!("{base} {n}"),
        })
        .find(|c| !taken.contains(c))
        .expect("some name is free")
}

/// The folder saves went to before worlds had folders.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".ring-legends").join("saves"))
}

pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.rlsave"))
}

/// Writes beside the old save and then swaps it in, so a crash mid-write
/// leaves the previous save whole.
pub fn write(dir: &Path, name: &str, world: &World) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = path(dir, name);
    let partial = path.with_extension("rlsave.partial");
    std::fs::write(&partial, world.save_bytes())?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

pub fn read(dir: &Path, name: &str) -> Result<World, String> {
    let path = path(dir, name);
    let bytes = std::fs::read(&path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("no save at {}", path.display()),
        _ => format!("could not read {}: {e}", path.display()),
    })?;
    World::load_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// A save on disk and when it was last written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub written: SystemTime,
    /// A debug action was used in this fort.
    pub debug: bool,
}

fn marked(path: &Path) -> bool {
    let read = || -> io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let mut head = [0; 8];
        let mut last = [0; 1];
        file.read_exact(&mut head)?;
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        Ok(sim::save_debug_used(&head, last[0]))
    };
    read().unwrap_or(false)
}

/// Saves in `dir`, newest first. A missing folder holds none.
pub fn list(dir: &Path) -> Vec<Saved> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Saved> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            (path.extension()? == "rlsave").then_some(())?;
            Some(Saved {
                name: path.file_stem()?.to_str()?.to_owned(),
                written: e.metadata().ok()?.modified().ok()?,
                debug: marked(&path),
            })
        })
        .collect();
    out.sort_by(|a, b| b.written.cmp(&a.written).then(a.name.cmp(&b.name)));
    out
}

/// How long ago `then` was, in the largest whole unit.
pub fn age(now: SystemTime, then: SystemTime) -> String {
    let secs = now.duration_since(then).map_or(0, |d| d.as_secs());
    let (n, unit) = match secs {
        0..60 => return "just now".into(),
        60..3_600 => (secs / 60, "minute"),
        3_600..86_400 => (secs / 3_600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn saves_list_newest_first_and_skip_other_files() {
        let dir = std::env::temp_dir().join(format!("rl-saves-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(list(&dir).is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        let old = SystemTime::now() - Duration::from_secs(600);
        for (name, at) in [("old", old), ("new", SystemTime::now())] {
            let f = std::fs::File::create(path(&dir, name)).unwrap();
            f.set_modified(at).unwrap();
        }
        std::fs::write(dir.join("auto.rlsave.partial"), b"").unwrap();
        std::fs::write(dir.join("notes.txt"), b"").unwrap();
        let names: Vec<_> = list(&dir).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["new", "old"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_names_carry_the_colony_and_a_second_colony_gets_a_number() {
        assert_eq!(named("Kelmor", AUTO), "Kelmor auto");
        assert_eq!(named("", QUICK), QUICK);
        assert_eq!(split("Kelmor 2 auto"), ("Kelmor 2", AUTO));
        assert_eq!(split(AUTO), ("", AUTO));
        let dir = std::env::temp_dir().join(format!("rl-saves-free-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(free_colony(&dir, "Kelmor"), "Kelmor");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path(&dir, &named("Kelmor", AUTO)), b"").unwrap();
        std::fs::write(path(&dir, &named("Kelmor 2", QUICK)), b"").unwrap();
        assert_eq!(free_colony(&dir, "Kelmor"), "Kelmor 3");
        assert_eq!(free_colony(&dir, "Vaen"), "Vaen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ages_read_in_the_largest_whole_unit() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let ago = |s| age(now, now - Duration::from_secs(s));
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(7_199), "1 hour ago");
        assert_eq!(ago(7_200), "2 hours ago");
        assert_eq!(ago(3 * 86_400), "3 days ago");
        assert_eq!(age(now, now + Duration::from_secs(5)), "just now");
    }
}
