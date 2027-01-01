//! Keepers and master wizards in the colony (see 05). A Keeper is a
//! wearer of the First Star whose every skill is at the top: the ring has no
//! hold on them, they never fight first, and they write books, often.
//! A master wizard is named by the order; the ring lifts their skill but
//! has no hold on their mind.

use super::{CitizenId, World};
use crate::arcane::cast_blocks;
use crate::book::{Knowledge, Medium};
use crate::{DAY_TICKS, DAYS_PER_YEAR, PersonId, Rng, Subject};
use std::collections::BTreeMap;

/// Ticks between looks at the order of master wizards.
pub(super) const ORDER_PERIOD: u64 = DAY_TICKS;
pub(super) const ORDER_BEAT: u64 = 61;
/// A master names a new master one day in this many.
const NAMING_ONE_IN: u64 = 8 * DAYS_PER_YEAR;
/// Ticks between a Keeper's books.
pub(super) const KEEPER_PERIOD: u64 = 4 * DAY_TICKS;
pub(super) const KEEPER_BEAT: u64 = 43;
const ORDER_SALT: u64 = 0x2545_f491_4f6c_dd1d;
const KEEPER_SALT: u64 = 0x9fb2_1c65_1e98_df25;
/// Weight of a banal book, and the most a Keeper's recent history adds.
const BANAL_WEIGHT: u64 = 3;
const MOST_RECENT_WEIGHT: u64 = 6;
/// Years back that still count as recent.
const RECENT_YEARS: i32 = 2;

/// Titles every kind of Keeper book shares, so a title gives nothing away.
const TITLES: [&str; 12] = [
    "On the Stacking of Firewood",
    "Birds Seen From the Porch",
    "Songs for a Quiet Evening",
    "A Treatise on Kettles",
    "The Weather of Many Mornings",
    "Notes on the Mending of Boots",
    "A List of Every Stair",
    "Small Hours and Long Tables",
    "The Keeping of Candles",
    "On Walking and Returning",
    "A Year of Gardens",
    "Letters Never Sent",
];

#[derive(Clone, Copy)]
enum KeeperBook {
    Arcane,
    History,
    Banal,
}

impl World {
    /// The citizen is a named master wizard.
    pub fn is_master(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .is_some_and(|p| self.people.is_master_wizard(p))
    }

    /// The citizen wears the First Star with every skill at the top, so it has
    /// no hold on them.
    pub fn is_keeper(&self, cid: CitizenId) -> bool {
        self.first_star.wearer == Some(cid)
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.skills.all_maxed(self.has_aptitude(cid)))
    }

    /// Looks at the order: colonists' own arcane skill counts, everyone
    /// else's comes from their years.
    pub(super) fn run_order(&mut self) {
        let levels: BTreeMap<PersonId, u8> = self
            .citizens
            .iter()
            .filter(|&(id, _)| self.has_aptitude(id))
            .filter_map(|(_, c)| Some((c.person?, c.skills.arcane())))
            .collect();
        let mut rng = Rng::mixed(self.tick ^ ORDER_SALT);
        self.people.keep_order(&mut rng, NAMING_ONE_IN, &|reg, id| {
            levels
                .get(&id)
                .copied()
                .unwrap_or_else(|| crate::derived_arcane(reg, id))
        });
    }

    /// The Keeper writes a book: rare arcane, a history of what they
    /// saw, or a banal one, weighted by their skill and the recent
    /// events. The title is the same kind for all three.
    pub(super) fn run_keepers(&mut self) {
        let Some(cid) = self.first_star.wearer.filter(|&c| self.is_keeper(c)) else {
            return;
        };
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        self.people.note_keeper(person);
        let spells = self.mastered_spells(cid, person);
        let recent = self.recent_history(person);
        let arcane_skill = u64::from(self.citizens.get(cid).map_or(0, |c| c.skills.arcane()));
        let mut rng = Rng::mixed(self.tick ^ KEEPER_SALT ^ u64::from(cid.index()));
        let weights = [
            (
                KeeperBook::Arcane,
                if spells.is_empty() {
                    0
                } else {
                    1 + arcane_skill / 4
                },
            ),
            (
                KeeperBook::History,
                if recent.is_empty() {
                    0
                } else {
                    (recent.len() as u64).min(MOST_RECENT_WEIGHT)
                },
            ),
            (KeeperBook::Banal, BANAL_WEIGHT),
        ];
        let total: u64 = weights.iter().map(|&(_, w)| w).sum();
        let mut roll = rng.next_u64() % total;
        let mut kind = KeeperBook::Banal;
        for (k, w) in weights {
            if roll < w {
                kind = k;
                break;
            }
            roll -= w;
        }
        let (contents, medium) = match kind {
            KeeperBook::Arcane => (spells, Medium::Codex),
            KeeperBook::History => (recent, Medium::Codex),
            KeeperBook::Banal => (Vec::new(), Medium::Scroll),
        };
        let title = TITLES[(rng.next_u64() % TITLES.len() as u64) as usize].to_string();
        let at = self.citizens.get(cid).expect("checked").pos;
        let language = self.people.get(person).folk.speech();
        let shelf = self.shelf_for(at);
        let skill = self
            .citizens
            .get(cid)
            .map_or(0, |c| c.skills.level(crate::Labors::WRITING));
        let item = self.write_book(shelf, title, Some(person), medium, language, contents);
        self.grade_book(item, skill, Some(person));
    }

    /// The spells the Keeper knows of one school they have mastered.
    fn mastered_spells(&self, cid: CitizenId, person: PersonId) -> Vec<Knowledge> {
        let Some(c) = self.citizens.get(cid) else {
            return Vec::new();
        };
        let gifted = crate::has_aptitude(self.people.seed, person);
        let mastered: Vec<_> = c
            .spells
            .list()
            .into_iter()
            .filter(|s| cast_blocks(&c.skills, gifted, s.school()).is_empty())
            .collect();
        let Some(first) = mastered.first() else {
            return Vec::new();
        };
        mastered
            .iter()
            .filter(|s| s.school() == first.school())
            .map(|s| Knowledge::Arcane(u16::from(s.0)))
            .collect()
    }

    /// What the Keeper saw lately: the latest records of the ring, the
    /// colony or themselves, as a history book holds.
    fn recent_history(&self, person: PersonId) -> Vec<Knowledge> {
        let year = self.people.year;
        let mine = |subject: Subject| {
            matches!(subject, Subject::Ring | Subject::Colony) || subject == Subject::Person(person)
        };
        let seen: Vec<u32> = self
            .people
            .history
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.year + RECENT_YEARS >= year && e.what.subjects().into_iter().any(mine)
            })
            .map(|(i, _)| i as u32)
            .collect();
        let from = seen.len().saturating_sub(crate::HISTORY_BOOK_ENTRIES);
        seen[from..]
            .iter()
            .map(|&i| Knowledge::History(i))
            .collect()
    }
}
