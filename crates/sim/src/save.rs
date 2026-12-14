//! Saved games: a short header, then the world in postcard's compact
//! binary form. Scratch buffers and derived lookups are not saved; loading
//! rebuilds them from the map.

use std::fmt;

use crate::World;

const MAGIC: &[u8; 4] = b"RLSV";
/// Bump whenever a saved type changes shape, so old saves are refused
/// instead of misread.
pub const SAVE_VERSION: u32 = 1;
const HEADER: usize = MAGIC.len() + 4;

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    NotASave,
    Version(u32),
    Corrupt(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotASave => write!(f, "not a Ring Legends save"),
            LoadError::Version(v) => {
                write!(
                    f,
                    "save version {v} is not supported (expected {SAVE_VERSION})"
                )
            }
            LoadError::Corrupt(why) => write!(f, "save is damaged: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl World {
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&SAVE_VERSION.to_le_bytes());
        postcard::to_extend(self, out).expect("a world always serializes")
    }

    pub fn load_bytes(bytes: &[u8]) -> Result<World, LoadError> {
        if bytes.len() < HEADER || &bytes[..MAGIC.len()] != MAGIC {
            return Err(LoadError::NotASave);
        }
        let version = u32::from_le_bytes(bytes[MAGIC.len()..HEADER].try_into().unwrap());
        if version != SAVE_VERSION {
            return Err(LoadError::Version(version));
        }
        let (mut world, rest): (World, _) = postcard::take_from_bytes(&bytes[HEADER..])
            .map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if !rest.is_empty() {
            return Err(LoadError::Corrupt(format!("{} trailing bytes", rest.len())));
        }
        world.rebuild_scratch();
        world
            .check_invariants()
            .map_err(|v| LoadError::Corrupt(v.to_string()))?;
        Ok(world)
    }
}
