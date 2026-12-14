//! Saved colonies on disk. Pure code, no Bevy types.

use std::io;
use std::path::{Path, PathBuf};

use sim::World;

pub const QUICK: &str = "quick";
pub const AUTO: &str = "auto";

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
