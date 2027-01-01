//! What a reader may be told of the history (see 02, "How history reaches
//! the player"): the history viewer and the engravings both draw only on
//! this.

use crate::book::{Book, BookId, Knowledge};
use crate::history::{ArtifactAct, Entry, Happened, Names, Subject};
use crate::people::Home;
use crate::people::PersonId;
use crate::settlement::{FactionId, SettlementId};

/// What the reader may be told. A world read from the title screen is all
/// known. In play only what the colony's people lived or heard is: its own
/// people and their kin (parents, partners, children, siblings), the
/// places those kin live in and the places the colony has dealt with
/// (raids, treaties), the realms of those places, and the rulers and seats
/// of those realms. Books widen it through `learn_from_book`; rumours will
/// too (see 04).
#[derive(Clone)]
pub struct Known {
    pub all: bool,
    pub colony: bool,
    people: Vec<bool>,
    places: Vec<bool>,
    realms: Vec<bool>,
    artifacts: Vec<bool>,
    ring: bool,
    beasts: Vec<bool>,
    /// What each book taught, so a reader can tell where a thing was
    /// learned. Kept in the order it was learned.
    pub learned_from_books: Vec<(BookId, Knowledge)>,
}

impl Known {
    pub fn of(names: &Names, colony: bool) -> Known {
        Known::build(names, colony, true)
    }

    /// What the colony knows without reading a single book, to tell what
    /// the books added.
    pub fn of_unread(names: &Names) -> Known {
        Known::build(names, true, false)
    }

    fn build(names: &Names, colony: bool, books: bool) -> Known {
        let mut known = Known {
            all: !colony,
            colony,
            people: vec![false; names.people.len()],
            places: vec![false; names.settlements.len()],
            realms: vec![false; names.factions.len()],
            artifacts: vec![false; names.people.lore.artifacts.len()],
            ring: false,
            beasts: vec![false; names.people.lore.beasts.len()],
            learned_from_books: Vec::new(),
        };
        if colony {
            known.learn_people(names);
            known.learn_places(names);
            known.learn_taught(names);
            known.learn_artifacts(names);
            if books {
                known.learn_read(names);
            }
        }
        known
    }

    /// Reads a whole book: every history entry it holds is told as the book
    /// says it (a copyist's slip teaches the shown name, not the true
    /// one), with the people, places, realms, works and beasts it names, and a map entry
    /// opens its site. Lore, belief and arcane entries are only noted for
    /// now; nothing reads books yet.
    pub fn learn_from_book(&mut self, names: &Names, id: BookId, book: &Book) {
        for (at, &what) in book.contents.iter().enumerate() {
            if !self.learned_from_books.contains(&(id, what)) {
                self.learned_from_books.push((id, what));
            }
            match what {
                Knowledge::History(i) => self.learn_entry(names, i as usize, &book.swaps(at)),
                Knowledge::Map(town) => self.learn_town(names, town),
                Knowledge::Own(fact) => {
                    self.learn_subjects(names, fact.subjects(), &book.swaps(at));
                }
                Knowledge::Lore(_) | Knowledge::Belief(_) | Knowledge::Arcane(_) => {}
            }
        }
    }

    /// Everything in the books the colony has read.
    fn learn_read(&mut self, names: &Names) {
        for &id in &names.people.lore.read {
            if let Some(book) = names.people.lore.books.get(id as usize) {
                self.learn_from_book(names, id, book);
            }
        }
    }

    /// Every subject of the same kind as `like` that is known, lowest id
    /// first. Only people, places and realms have any.
    pub fn known_like(&self, like: Subject) -> Vec<Subject> {
        let ids =
            |known: &[bool]| -> Vec<usize> { (0..known.len()).filter(|&i| known[i]).collect() };
        match like {
            Subject::Person(_) => ids(&self.people)
                .into_iter()
                .map(|i| Subject::Person(i as PersonId))
                .collect(),
            Subject::Place(_) => ids(&self.places)
                .into_iter()
                .map(|i| Subject::Place(i as SettlementId))
                .collect(),
            Subject::Realm(_) => ids(&self.realms)
                .into_iter()
                .map(|i| Subject::Realm(i as FactionId))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn learn_entry(&mut self, names: &Names, index: usize, swaps: &[(Subject, Subject)]) {
        let Some(entry) = names.people.history.entries().get(index) else {
            return;
        };
        self.learn_subjects(names, entry.what.subjects(), swaps);
    }

    fn learn_subjects(
        &mut self,
        names: &Names,
        subjects: Vec<Subject>,
        swaps: &[(Subject, Subject)],
    ) {
        for subject in subjects {
            let told = swaps
                .iter()
                .find(|(was, _)| *was == subject)
                .map_or(subject, |&(_, shown)| shown);
            match told {
                Subject::Person(p) => self.people[p as usize] = true,
                Subject::Place(p) => self.learn_town(names, p),
                Subject::Realm(f) => self.realms[usize::from(f)] = true,
                Subject::Artifact(a) => self.learn_artifact(a),
                Subject::Ring => self.ring = true,
                Subject::Beast(b) => self.beasts[usize::from(b)] = true,
                // A ring's page is known by who it was made for or who has it.
                Subject::Book(_) | Subject::Colony | Subject::LesserRing(_) => {}
            }
        }
    }

    fn learn_town(&mut self, names: &Names, town: crate::settlement::SettlementId) {
        self.places[usize::from(town)] = true;
        self.realms[usize::from(names.settlements[usize::from(town)].faction)] = true;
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
                    Subject::Artifact(a) => self.learn_artifact(a),
                    Subject::Ring => self.ring = true,
                    Subject::Beast(b) => self.beasts[usize::from(b)] = true,
                    _ => {}
                }
            }
        }
        self.learn_identified(names);
    }

    /// A work grows past the list `Known` was built with when a colonist
    /// makes one.
    fn learn_artifact(&mut self, a: u16) {
        let at = usize::from(a);
        if self.artifacts.len() <= at {
            self.artifacts.resize(at + 1, false);
        }
        self.artifacts[at] = true;
    }

    /// Once a scholar has studied an artifact, everything its history
    /// says is told.
    fn learn_identified(&mut self, names: &Names) {
        let studied: Vec<u16> = names
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::ArtifactColony {
                    artifact,
                    act: ArtifactAct::Studied(_),
                } => Some(artifact),
                _ => None,
            })
            .collect();
        for (i, entry) in names.people.history.entries().iter().enumerate() {
            let about = entry.what.subjects();
            if studied
                .iter()
                .any(|&a| about.contains(&Subject::Artifact(a)))
            {
                self.learn_entry(names, i, &[]);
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
        self.all
            || self
                .artifacts
                .get(usize::from(id))
                .copied()
                .unwrap_or(false)
    }

    pub fn ring(&self) -> bool {
        self.all || self.ring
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
