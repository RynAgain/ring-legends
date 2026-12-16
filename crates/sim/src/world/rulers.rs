//! Rulers: when a faction's ruler dies the heir takes over the same day
//! (see 15, Rulers).

use super::World;
use crate::{Event, FactionId, SuccessionLaw};

impl World {
    /// Seats the heir of every faction whose ruler is no longer living. A
    /// faction with no heir keeps looking each day.
    pub(super) fn succeed_rulers(&mut self) {
        for f in 0..self.world_map.factions.len() {
            let faction = &self.world_map.factions[f];
            let Some(old) = faction.ruler.filter(|&r| (r as usize) < self.people.len()) else {
                continue;
            };
            let seat = faction.towns[0];
            if !self.people.get(old).alive() {
                let id = f as FactionId;
                let Some(new) = self
                    .people
                    .heir(faction.law, old, id, seat, faction.named_heir)
                else {
                    continue;
                };
                let faction = &mut self.world_map.factions[f];
                faction.ruler = Some(new);
                faction.named_heir = None;
                self.events.push(Event::RulerSucceeded {
                    faction: id,
                    old,
                    new,
                });
            }
            self.name_heir(f);
        }
    }

    /// A named-heir ruler names an heir on taking power, and another the
    /// same day if the heir dies.
    fn name_heir(&mut self, f: usize) {
        let faction = &self.world_map.factions[f];
        let Some(ruler) = faction.ruler else { return };
        if faction.law != SuccessionLaw::NamedHeir
            || faction
                .named_heir
                .is_some_and(|h| self.people.get(h).alive())
        {
            return;
        }
        let heir = self.people.most_skilled(faction.towns[0], ruler);
        self.world_map.factions[f].named_heir = heir;
    }
}
