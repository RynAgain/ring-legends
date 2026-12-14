//! The colony as a whole. It is lost once no citizen is left alive; the
//! map, buildings and goods stay. Settlers sent to reclaim it walk in at
//! a random edge of the map with the provisions they carry.

use super::{Citizen, CitizenId, World};
use crate::{Event, Labors, MaterialId, Needs, Pos, Rng};

const SETTLE_SALT: u64 = 0x6a09_e667_f3bc_c909;

impl World {
    /// No citizen is left alive.
    pub fn lost(&self) -> bool {
        self.lost
    }

    pub(super) fn add_citizen(&mut self, at: Pos) -> CitizenId {
        let citizen = self.citizens.insert(Citizen {
            pos: at,
            job: None,
            path: Vec::new(),
            move_cooldown: 0,
            labors: Labors::default(),
            haul: None,
            needs: Needs::staggered(self.spawned),
            errand: None,
            build: None,
            craft: None,
            fell: None,
            carry: None,
            hunt: None,
            farm: None,
            arrived: self.spawned,
        });
        self.spawned += 1;
        self.reach_version += 1;
        self.lost = false;
        citizen
    }

    /// Marks the colony lost when the last citizen is gone.
    pub(super) fn note_death(&mut self) {
        if self.citizens.is_empty() && !self.lost {
            self.lost = true;
            self.events.push(Event::ColonyLost);
        }
    }

    /// Settlers arrive together at the first walkable edge tile from a
    /// random point along the edge.
    pub(super) fn send_settlers(&mut self, count: u16, provisions: &[(MaterialId, u16)]) {
        let (sx, sy, _) = self.map.size();
        let edge: Vec<(i32, i32)> = (0..sx)
            .map(|x| (x, 0))
            .chain((1..sy).map(|y| (sx - 1, y)))
            .chain((0..sx - 1).rev().map(|x| (x, sy - 1)))
            .chain((1..sy - 1).rev().map(|y| (0, y)))
            .collect();
        let start = Rng::mixed(self.tick ^ SETTLE_SALT).range_i32(0, edge.len() as i32) as usize;
        let Some(at) = (0..edge.len())
            .map(|i| edge[(start + i) % edge.len()])
            .find_map(|(x, y)| self.ground(x, y))
        else {
            self.events.push(Event::SettlersTurnedBack);
            return;
        };
        for _ in 0..count {
            let citizen = self.add_citizen(at);
            self.events.push(Event::CitizenSpawned { citizen, at });
        }
        for &(material, amount) in provisions {
            self.drop_goods(at, material, amount);
        }
        self.goods_version += 1;
        self.events.push(Event::SettlersArrived { at, count });
    }
}
