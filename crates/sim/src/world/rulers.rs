//! Rulers: when a faction's ruler dies the heir takes over the same day
//! (see 15, Rulers). The rule itself is in `rule.rs`, shared with worldgen.

use super::World;
use crate::{Event, Happened};

impl World {
    /// Writes down something that happened this year in the world's history.
    pub(super) fn chronicle(&mut self, what: Happened) {
        let year = self.people.year;
        self.people.history.push(year, what);
    }

    /// Looks again at who has the First Star, and tells the news when the
    /// elves lose its blessing or get it back.
    pub(crate) fn weigh_star(&mut self) {
        if self.people.weigh_star(&self.world_map.factions) {
            let entry = self.people.history.entries().len() as u32 - 1;
            self.events.push(Event::WorldNews { entry });
        }
    }

    /// The colony's founding is written the first day it has people and a
    /// world around it.
    pub(super) fn chronicle_founding(&mut self) {
        if self.world_map.settlements.is_empty()
            || self.citizens.is_empty()
            || self.people.history.colony_founded()
        {
            return;
        }
        let (x, y) = self.world_map.site;
        let people = self.citizens.iter().count() as u16;
        self.chronicle(Happened::ColonyFounded { x, y, people });
    }

    pub(super) fn succeed_rulers(&mut self) {
        let factions = &mut self.world_map.factions;
        let done = crate::rule::succeed_at(&mut self.people, factions, self.capital_of);
        self.note_seated(&done);
        let map = &self.world_map;
        crate::rule::scramble_ring(&mut self.people, &map.factions, &map.settlements);
        crate::lesser::keep_lesser_rings(&mut self.people, &map.factions);
        self.weigh_star();
        for s in done {
            self.events.push(Event::RulerSucceeded {
                faction: s.faction,
                old: s.old,
                new: s.new,
            });
        }
    }
}
