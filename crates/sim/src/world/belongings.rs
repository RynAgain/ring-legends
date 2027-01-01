//! The chest and the wardrobe a citizen has in the bedroom they sleep in.

use super::{CitizenId, Furniture, World, ZoneId};
use crate::Pos;

impl World {
    /// Those who sleep in a bedroom, the owner first.
    fn sleepers(&self, room: ZoneId) -> Vec<CitizenId> {
        let z = self.zones.get(room).expect("live");
        z.owner
            .into_iter()
            .chain(z.shared.iter().copied())
            .filter(|&c| self.citizens.get(c).is_some())
            .collect()
    }

    /// The chest or wardrobe `cid` has in the bedroom they sleep in. The
    /// pieces there go round its sleepers in turn, so with fewer of them
    /// some share one.
    pub fn own_piece(&self, cid: CitizenId, piece: Furniture) -> Option<Pos> {
        let room = self.sleeps_in(cid)?;
        let area = self.zones.get(room)?.area;
        let stand: Vec<Pos> = area
            .positions()
            .filter(|p| self.furniture.get(p) == Some(&piece))
            .collect();
        let place = self.sleepers(room).iter().position(|&c| c == cid)?;
        (!stand.is_empty()).then(|| stand[place % stand.len()])
    }

    /// Whose chest or wardrobe stands at `at`.
    pub fn piece_owners(&self, at: Pos) -> Vec<CitizenId> {
        let Some(&piece @ (Furniture::Chest | Furniture::Wardrobe)) = self.furniture.get(&at)
        else {
            return Vec::new();
        };
        let Some((room, _)) = self.zone_at(at) else {
            return Vec::new();
        };
        let mut all = self.sleepers(room);
        all.retain(|&c| self.own_piece(c, piece) == Some(at));
        all
    }

    /// Whether `cid`'s spare clothes hang in a wardrobe.
    pub fn hangs_clothes(&self, cid: CitizenId) -> bool {
        self.own_piece(cid, Furniture::Wardrobe).is_some()
    }

    /// Someone woke in their own bedroom: they change if their clothes are
    /// due.
    pub(super) fn wake_among_things(&mut self, cid: CitizenId) {
        if self.clothes_left(cid) <= super::clothes::REPLACE_AT && self.hangs_clothes(cid) {
            self.change_from_pack(cid);
        }
    }
}

#[cfg(test)]
#[path = "belongings_tests.rs"]
mod tests;
