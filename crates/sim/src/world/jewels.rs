//! Gems cut at the jeweler's workshop (see 03).

use super::World;
use crate::{MaterialId, Pos, Quality, Rng, material, skills::shift_roll};

/// Ticks to cut one gem.
pub const CUT_TICKS: u32 = 80;
/// Mixed into the roll of a cut, so it is not the roll of an item.
const CUT_SALT: u64 = 0x6a65_7765_6c73_2121;

/// How well work of this quality cuts a gem.
fn cut_by(quality: Quality) -> u16 {
    match quality {
        Quality::Plain | Quality::Good => 0,
        Quality::Fine | Quality::Superior => 1,
        Quality::Masterwork => 2,
    }
}

impl World {
    /// The gem a crafter of `level` cuts from `rough` at the bench at `at`.
    pub(super) fn cut_gem(&self, at: Pos, rough: MaterialId, level: u8) -> MaterialId {
        let place = (at.x as u64) << 40 ^ (at.y as u64) << 20 ^ at.z as u64;
        let roll = Rng::mixed(self.tick ^ place ^ CUT_SALT).next_u64() % 100;
        let quality = Quality::from_roll(shift_roll(roll as u32, level));
        material::cut_of(rough, cut_by(quality))
    }
}

#[cfg(test)]
mod tests;
