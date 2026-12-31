//! Saved games: a short header, then the world in postcard's compact
//! binary form. Scratch buffers and derived lookups are not saved; loading
//! rebuilds them from the map.

use std::fmt;

use crate::{Atlas, World};

pub(crate) const MAGIC: &[u8; 4] = b"RLSV";
/// Bump whenever a saved type changes shape, so old saves are refused
/// instead of misread.
pub const SAVE_VERSION: u32 = 78;
/// The oldest save still read; its labor experience counts on the old
/// curve.
pub(crate) const OLD_CURVE_VERSION: u32 = 74;
/// The first version that saves waiting farms and order marks, last in
/// the world. Older ones are laid out as today but for those.
const TREE_ORDERS_VERSION: u32 = 78;
pub(crate) const HEADER: usize = MAGIC.len() + 4;
const ATLAS_MAGIC: &[u8; 4] = b"RLWD";
pub const ATLAS_VERSION: u32 = 25;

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
        if !(OLD_CURVE_VERSION..=SAVE_VERSION).contains(&version) {
            return Err(LoadError::Version(version));
        }
        let mut body = std::borrow::Cow::Borrowed(&bytes[HEADER..]);
        if version < TREE_ORDERS_VERSION {
            // Two empty sets.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        let (mut world, rest): (World, _) =
            postcard::take_from_bytes(&body).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if !rest.is_empty() {
            return Err(LoadError::Corrupt(format!("{} trailing bytes", rest.len())));
        }
        world.rebuild_scratch();
        world.drop_hauler_guild();
        if version == OLD_CURVE_VERSION {
            world.rescale_labor_experience();
        }
        world
            .check_invariants()
            .map_err(|v| LoadError::Corrupt(v.to_string()))?;
        Ok(world)
    }
}

impl Atlas {
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER);
        out.extend_from_slice(ATLAS_MAGIC);
        out.extend_from_slice(&ATLAS_VERSION.to_le_bytes());
        postcard::to_extend(self, out).expect("an atlas always serializes")
    }

    pub fn load_bytes(bytes: &[u8]) -> Result<Atlas, LoadError> {
        if bytes.len() < HEADER || &bytes[..ATLAS_MAGIC.len()] != ATLAS_MAGIC {
            return Err(LoadError::NotASave);
        }
        let version = u32::from_le_bytes(bytes[ATLAS_MAGIC.len()..HEADER].try_into().unwrap());
        if version != ATLAS_VERSION {
            return Err(LoadError::Version(version));
        }
        let (atlas, rest): (Atlas, _) = postcard::take_from_bytes(&bytes[HEADER..])
            .map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if !rest.is_empty() || atlas.regions().len() != (atlas.size * atlas.size) as usize {
            return Err(LoadError::Corrupt("world map has the wrong size".into()));
        }
        Ok(atlas)
    }
}
