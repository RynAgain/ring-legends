//! Bones: what is left of a beast once its meat is gone.
//!
//! The butcher gives [`BUTCHER_BONES`] for each carcass, so a big animal,
//! which leaves more carcasses, gives more. A carcass that rots leaves a
//! bone for each unit lost, and one that still lies off the stockpiles
//! after [`CARCASS_PASSES`] rot passes is down to its bones at once. A
//! great beast leaves its own bones, which keep the name of its kind. A
//! demon has none: it falls apart into [`ASH_LEFT`] of ash, which keeps the
//! name of what it was made of and is set like a cut gem.
//!
//! Plain bones over [`BONES_KEPT`] crumble, so a store nobody works them
//! from does not fill up. What crumbles goes the way of rotted food: to
//! the compost bin, if there is one. A citizen's body is no goods and is
//! never any of this (see [`super::tombs`]).

use super::beastform::Stuff;
use super::{Monster, MonsterBreed, World};
use crate::{BeastKind, MaterialId, Pos, material};

/// Bones a butcher gets from one carcass.
pub const BUTCHER_BONES: u16 = 1;
/// Rot passes until a carcass left lying is bones, two days each.
pub const CARCASS_PASSES: u16 = 5;
/// Bones a great beast leaves.
pub const BEAST_BONES_LEFT: u16 = 12;
/// Ash a demon falls apart into.
pub const ASH_LEFT: u16 = 3;
/// Plain bones the colony keeps; of those over it half crumble each rot pass.
pub const BONES_KEPT: u32 = 80;

fn bones_of(kind: BeastKind) -> Option<MaterialId> {
    Some(match kind {
        BeastKind::Wyrm => material::WYRM_BONE,
        BeastKind::Giant => material::GIANT_BONE,
        BeastKind::Roc => material::ROC_BONE,
        BeastKind::Hydra => material::HYDRA_BONE,
        BeastKind::Titan => material::TITAN_BONE,
        BeastKind::Demon => return None,
    })
}

impl World {
    /// The bones a slain monster would leave: none for cave fauna and
    /// demons, nor for a body of ice, smoke or the like.
    fn beast_bones(&self, m: &Monster) -> Option<MaterialId> {
        let bones = match m.breed {
            MonsterBreed::Megabeast(b) => {
                bones_of(self.people.lore.beasts.get(usize::from(b))?.kind)?
            }
            MonsterBreed::Forgotten => material::BEAST_BONE,
            _ => return None,
        };
        let stuff: Stuff = self.monster_stuff(m);
        (!stuff.is_mythical()).then_some(bones)
    }

    fn demon_ash(&self, m: &Monster) -> Option<MaterialId> {
        let demon = match m.breed {
            MonsterBreed::Megabeast(b) => {
                self.people.lore.beasts.get(usize::from(b))?.kind == BeastKind::Demon
            }
            breed => breed == MonsterBreed::Demon,
        };
        demon.then(|| self.monster_stuff(m).ash())?
    }

    /// Lays down what is left of a slain monster: its bones or its ash.
    pub(super) fn leave_remains(&mut self, m: &Monster) {
        let bones = self.beast_bones(m).map(|b| (b, BEAST_BONES_LEFT));
        let left = bones.or_else(|| Some((self.demon_ash(m)?, ASH_LEFT)));
        if let Some((material, amount)) = left {
            self.goods_version += 1;
            self.drop_goods(m.pos, material, amount);
        }
    }

    /// Crumbles half of the plain bones over [`BONES_KEPT`]: those lying
    /// about first, then the smallest piles, which frees tiles soonest.
    pub(super) fn crumble_bones(&mut self) {
        let mut piles: Vec<(bool, u16, Pos)> = self
            .piles
            .iter()
            .filter(|(_, pile)| pile.material == material::BONE)
            .map(|(&p, pile)| (self.stockpile.contains(&p), pile.amount, p))
            .collect();
        let all: u32 = piles.iter().map(|&(_, n, _)| u32::from(n)).sum();
        let mut left = all.saturating_sub(BONES_KEPT).div_ceil(2);
        piles.sort();
        for (_, _, p) in piles {
            let pile = self.piles.get_mut(&p).expect("listed");
            let gone = left.min(u32::from(pile.amount - pile.reserved)) as u16;
            if gone == 0 {
                continue;
            }
            pile.amount -= gone;
            left -= u32::from(gone);
            self.goods_version += 1;
            self.prune(p);
            self.leave_scraps(p, gone);
        }
    }
}

#[cfg(test)]
#[path = "bones_tests.rs"]
mod tests;
