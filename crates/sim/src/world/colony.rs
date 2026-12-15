//! The colony as a whole. It is lost once no citizen is left alive; the
//! map, buildings and goods stay. Settlers sent to reclaim it walk in at
//! a random edge of the map with the provisions they carry.

use super::{Citizen, CitizenId, World};
use crate::{
    DAYS_PER_YEAR, Death, Event, Labors, MaterialId, Needs, PersonId, Pos, Register, Rng,
    YEAR_TICKS,
};

const SETTLE_SALT: u64 = 0x6a09_e667_f3bc_c909;
const YEAR_SALT: u64 = 0xbb67_ae85_84ca_a73b;
const AGE_SALT: u64 = 0x3c6e_f372_fe94_f82b;

impl World {
    /// No citizen is left alive.
    pub fn lost(&self) -> bool {
        self.lost
    }

    pub(super) fn add_citizen(&mut self, at: Pos, person: Option<PersonId>) -> CitizenId {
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
            person,
        });
        self.spawned += 1;
        self.reach_version += 1;
        self.lost = false;
        citizen
    }

    /// A living person from the register who is not yet a citizen.
    pub(super) fn spawn_person(&mut self, at: Pos, person: PersonId) {
        let free = (person as usize) < self.people.len()
            && self.people.get(person).alive()
            && !self.citizens.iter().any(|(_, c)| c.person == Some(person));
        if self.map.walkable(at) && free {
            let citizen = self.add_citizen(at, Some(person));
            self.events.push(Event::CitizenSpawned { citizen, at });
        } else {
            self.events.push(Event::SpawnRejected { at });
        }
    }

    /// The world's daily step. Elders may die of age on any day, at the
    /// yearly odds spread over the year. At the turn of the year the rest
    /// of the register lives a year off the map.
    pub(super) fn pass_day(&mut self) {
        let year = self.people.year;
        let mut rng = Rng::mixed(self.tick ^ AGE_SALT);
        let mut dying = Vec::new();
        for (id, c) in self.citizens.iter() {
            let Some(person) = c.person else { continue };
            let odds = Register::age_death_odds(self.people.get(person).age(year));
            if odds > 0.0 && rng.chance(odds / DAYS_PER_YEAR as f32) {
                dying.push(id);
            }
        }
        for id in dying {
            self.kill(id, Death::OldAge);
        }
        if self.tick.is_multiple_of(YEAR_TICKS) {
            let kept: Vec<PersonId> = self.citizens.iter().filter_map(|(_, c)| c.person).collect();
            self.people
                .pass_year(&mut Rng::mixed(self.tick ^ YEAR_SALT), &kept);
        }
    }

    /// Marks the colony lost when the last citizen is gone.
    pub(super) fn note_death(&mut self) {
        if self.citizens.is_empty() && !self.lost {
            self.lost = true;
            self.events.push(Event::ColonyLost);
        }
    }

    /// Settlers arrive together at the first walkable edge tile from a
    /// random point along the edge. They are people from the register
    /// not already in the colony, as many as it has.
    pub(super) fn send_settlers(&mut self, count: u16, provisions: &[(MaterialId, u16)]) {
        let (sx, sy, _) = self.map.size();
        let edge: Vec<(i32, i32)> = (0..sx)
            .map(|x| (x, 0))
            .chain((1..sy).map(|y| (sx - 1, y)))
            .chain((0..sx - 1).rev().map(|x| (x, sy - 1)))
            .chain((1..sy - 1).rev().map(|y| (0, y)))
            .collect();
        let mut rng = Rng::mixed(self.tick ^ SETTLE_SALT);
        let start = rng.range_i32(0, edge.len() as i32) as usize;
        let Some(at) = (0..edge.len())
            .map(|i| edge[(start + i) % edge.len()])
            .find_map(|(x, y)| self.ground(x, y))
        else {
            self.events.push(Event::SettlersTurnedBack);
            return;
        };
        let taken: Vec<PersonId> = self.citizens.iter().filter_map(|(_, c)| c.person).collect();
        let party = self.people.party(usize::from(count), &mut rng, &taken);
        for i in 0..usize::from(count) {
            let citizen = self.add_citizen(at, party.get(i).copied());
            self.events.push(Event::CitizenSpawned { citizen, at });
        }
        for &(material, amount) in provisions {
            self.drop_goods(at, material, amount);
        }
        self.goods_version += 1;
        self.events.push(Event::SettlersArrived { at, count });
    }
}
