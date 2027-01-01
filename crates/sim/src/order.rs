//! The order of master wizards (see 05). A wizard becomes a master only
//! when a master names them, and only with arcane skill at the top. The
//! order cannot die out: with no master living, the best living wizard
//! founds it anew.

use crate::arcane::has_aptitude;
use crate::skills::{LEARNING_AGE, MAX_LEVEL};
use crate::{Happened, PersonId, Register, Rng};

/// Masters a new order starts with: its founder and those they name.
pub const FIRST_MASTERS: usize = 3;
/// Years of study for a gifted person's arcane level, when they have
/// no colony life to measure it by.
const YEARS_PER_LEVEL: i32 = 3;

/// Who is a master wizard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WizardOrder {
    /// The living masters.
    pub masters: Vec<PersonId>,
    /// Everyone who has kept the First Star untouched, written once each.
    pub keepers: Vec<PersonId>,
}

/// The arcane level of a gifted person from their years alone, for those
/// the colony does not live out.
pub fn derived_arcane(reg: &Register, person: PersonId) -> u8 {
    let p = reg.get(person);
    if !p.alive() || p.demon || !has_aptitude(reg.seed, person) {
        return 0;
    }
    let level = (p.age(reg.year) - LEARNING_AGE) / YEARS_PER_LEVEL;
    level.clamp(0, i32::from(MAX_LEVEL)) as u8
}

impl Register {
    pub fn is_master_wizard(&self, person: PersonId) -> bool {
        self.order.masters.contains(&person)
    }

    pub fn was_keeper(&self, person: PersonId) -> bool {
        self.order.keepers.contains(&person)
    }

    /// Writes down that `person` keeps the First Star untouched, once.
    pub fn note_keeper(&mut self, person: PersonId) {
        if self.was_keeper(person) {
            return;
        }
        self.order.keepers.push(person);
        let year = self.year;
        self.history.push(year, Happened::KeeperNamed { person });
    }

    /// The living with any arcane skill, best first: highest skill, then
    /// the oldest, then the first made.
    fn wizards(&self, arcane: &dyn Fn(&Register, PersonId) -> u8) -> Vec<(PersonId, u8)> {
        let mut found: Vec<(PersonId, u8)> = (0..self.len() as PersonId)
            .filter(|&id| self.get(id).alive())
            .map(|id| (id, arcane(self, id)))
            .filter(|&(_, level)| level > 0)
            .collect();
        found.sort_by_key(|&(id, level)| (std::cmp::Reverse(level), self.get(id).born, id));
        found
    }

    fn name_master(&mut self, by: PersonId, person: PersonId) {
        self.order.masters.push(person);
        let year = self.year;
        self.history
            .push(year, Happened::MasterNamed { by, person });
    }

    /// A look at the order. Dead masters drop out. With none living the
    /// best wizard founds the order anew and names others at the top of
    /// the skill, up to [`FIRST_MASTERS`]. Otherwise each master names a
    /// new master, one time in `one_in`, from the wizards at the top who
    /// are not yet masters.
    pub fn keep_order(
        &mut self,
        rng: &mut Rng,
        one_in: u64,
        arcane: &dyn Fn(&Register, PersonId) -> u8,
    ) {
        let alive: Vec<PersonId> = self
            .order
            .masters
            .iter()
            .copied()
            .filter(|&m| self.get(m).alive())
            .collect();
        self.order.masters = alive.clone();
        if alive.is_empty() {
            self.found_order(arcane);
            return;
        }
        for master in alive {
            if !rng.next_u64().is_multiple_of(one_in) {
                continue;
            }
            let top: Vec<PersonId> = self
                .wizards(arcane)
                .into_iter()
                .filter(|&(id, level)| level >= MAX_LEVEL && !self.is_master_wizard(id))
                .map(|(id, _)| id)
                .collect();
            if top.is_empty() {
                return;
            }
            let pick = top[(rng.next_u64() % top.len() as u64) as usize];
            self.name_master(master, pick);
        }
    }

    fn found_order(&mut self, arcane: &dyn Fn(&Register, PersonId) -> u8) {
        let wizards = self.wizards(arcane);
        let Some(&(first, _)) = wizards.first() else {
            return;
        };
        self.order.masters = vec![first];
        let year = self.year;
        self.history.push(year, Happened::OrderFounded { first });
        let others = wizards
            .iter()
            .skip(1)
            .filter(|&&(_, level)| level >= MAX_LEVEL)
            .take(FIRST_MASTERS - 1);
        for &(id, _) in others {
            self.name_master(first, id);
        }
    }
}
