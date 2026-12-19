//! What a reader may be told of the history (see 02, "How history reaches
//! the player"): the history viewer and the engravings both draw only on
//! this.

use crate::history::{Entry, Names, Subject};
use crate::people::Home;
use crate::people::PersonId;
use crate::settlement::{FactionId, SettlementId};

/// What the reader may be told. A world read from the title screen is all
/// known. In play only what the colony's people lived or heard is: its own
/// people and their kin (parents, partners, children, siblings), the
/// places those kin live in and the places the colony has dealt with
/// (raids, treaties), the realms of those places, and the rulers and seats
/// of those realms. Books and rumours will widen this (see 04).
pub struct Known {
    pub all: bool,
    pub colony: bool,
    people: Vec<bool>,
    places: Vec<bool>,
    realms: Vec<bool>,
    artifacts: Vec<bool>,
    beasts: Vec<bool>,
}

impl Known {
    pub fn of(names: &Names, colony: bool) -> Known {
        let mut known = Known {
            all: !colony,
            colony,
            people: vec![false; names.people.len()],
            places: vec![false; names.settlements.len()],
            realms: vec![false; names.factions.len()],
            artifacts: vec![false; names.people.lore.artifacts.len()],
            beasts: vec![false; names.people.lore.beasts.len()],
        };
        if colony {
            known.learn_people(names);
            known.learn_places(names);
            known.learn_taught(names);
            known.learn_artifacts(names);
        }
        known
    }

    fn learn_people(&mut self, names: &Names) {
        let register = names.people;
        let mut parents = vec![false; self.people.len()];
        let ids = 0..register.len() as PersonId;
        for id in ids.clone() {
            let p = register.get(id);
            if p.home != Home::Colony {
                continue;
            }
            self.people[id as usize] = true;
            for kin in [p.mother, p.father, p.partner].into_iter().flatten() {
                self.people[kin as usize] = true;
            }
            for parent in [p.mother, p.father].into_iter().flatten() {
                parents[parent as usize] = true;
            }
        }
        for id in ids {
            let p = register.get(id);
            for parent in [p.mother, p.father].into_iter().flatten() {
                let mine = register.get(parent).home == Home::Colony;
                if mine || parents[parent as usize] {
                    self.people[id as usize] = true;
                }
            }
        }
    }

    fn learn_places(&mut self, names: &Names) {
        for (id, p) in (0..).zip(&self.people.clone()) {
            if let (true, Home::Town(t)) = (*p, names.people.get(id).home) {
                self.places[usize::from(t)] = true;
            }
        }
        for entry in names.people.history.entries() {
            let about = entry.what.subjects();
            if !about.contains(&Subject::Colony) {
                continue;
            }
            for subject in about {
                match subject {
                    Subject::Place(p) => self.places[usize::from(p)] = true,
                    Subject::Realm(f) => self.realms[usize::from(f)] = true,
                    _ => {}
                }
            }
        }
        for (p, _) in self.places.clone().iter().enumerate().filter(|(_, k)| **k) {
            self.realms[usize::from(names.settlements[p].faction)] = true;
        }
        for (f, faction) in names.factions.iter().enumerate() {
            if !self.realms[f] {
                continue;
            }
            if let Some(&seat) = faction.towns.first() {
                self.places[usize::from(seat)] = true;
            }
            if let Some(ruler) = faction.ruler {
                self.people[ruler as usize] = true;
            }
        }
    }

    /// Home realms of visiting scholars: the town, its realm, the realm's
    /// seat and ruler.
    fn learn_taught(&mut self, names: &Names) {
        for &town in &names.people.lore.taught {
            let realm = names.settlements[usize::from(town)].faction;
            self.places[usize::from(town)] = true;
            self.realms[usize::from(realm)] = true;
            let faction = &names.factions[usize::from(realm)];
            if let Some(&seat) = faction.towns.first() {
                self.places[usize::from(seat)] = true;
            }
            if let Some(ruler) = faction.ruler {
                self.people[ruler as usize] = true;
            }
        }
    }

    fn learn_artifacts(&mut self, names: &Names) {
        for entry in names.people.history.entries() {
            if !self.sees(entry) {
                continue;
            }
            for subject in entry.what.subjects() {
                match subject {
                    Subject::Artifact(a) => self.artifacts[usize::from(a)] = true,
                    Subject::Beast(b) => self.beasts[usize::from(b)] = true,
                    _ => {}
                }
            }
        }
    }

    pub fn person(&self, id: PersonId) -> bool {
        self.all || self.people[id as usize]
    }

    pub fn place(&self, id: SettlementId) -> bool {
        self.all || self.places[usize::from(id)]
    }

    pub fn realm(&self, id: FactionId) -> bool {
        self.all || self.realms[usize::from(id)]
    }

    pub fn artifact(&self, id: u16) -> bool {
        self.all || self.artifacts[usize::from(id)]
    }

    pub fn beast(&self, id: u16) -> bool {
        self.all || self.beasts[usize::from(id)]
    }

    /// A record is told when it is about the colony, someone or somewhere
    /// known, or (a war, a peace) only about realms that are all known.
    pub fn sees(&self, entry: &Entry) -> bool {
        if self.all {
            return true;
        }
        let about = entry.what.subjects();
        let direct = about.iter().any(|s| match *s {
            Subject::Colony => true,
            Subject::Person(p) => self.person(p),
            Subject::Place(p) => self.place(p),
            _ => false,
        });
        direct
            || about
                .iter()
                .all(|s| matches!(*s, Subject::Realm(f) if self.realm(f)))
    }
}
