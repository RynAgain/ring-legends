//! What a book is worth, by one rule used wherever it counts: in a
//! library, in a room and in what the colony is worth. Its quality comes
//! from the skill of whoever made it.

use std::collections::{BTreeSet, HashMap};

use super::{Item, ItemId, ItemKind, Quality, World};
use crate::{
    BookId, Furniture, Happened, Knowledge, KnowledgeKind, PersonId, Rng, history::Entry,
    shift_roll,
};

/// What a book of each quality is worth, before the rest is added.
const QUALITY_WORTH: [u32; Quality::ALL.len()] = [10, 15, 22, 32, 50];
/// Percent added by what the book tells.
const ARCANE: u32 = 200;
const HISTORY: u32 = 50;
const MAP: u32 = 25;
/// Percent taken off a book that tells nothing.
const EMPTY: u32 = 50;
/// Percent added for a writer whose name is known, and for a famous one.
const NAMED: u32 = 25;
const FAMOUS: u32 = 100;
/// A percent is added for each year of age, up to this.
const MOST_AGE: u32 = 100;
/// Percent added when no other book tells the same.
const ONLY: u32 = 50;
/// Outside a bookcase a book's worth is divided by this.
const LOOSE: u32 = 2;
/// A room's value gains the worth of its books divided by this.
pub(super) const ROOM_SHARE: u32 = 25;
/// Skill at writing of those who wrote the books of the wide world.
pub(super) const WIDE_LEVEL: u8 = 5;
const GRADE_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;

/// What follows from the register about its books, kept so that no page
/// or count has to look through it.
#[derive(Default)]
pub(super) struct BookNotes {
    /// Records of the history read so far.
    records: usize,
    famous: BTreeSet<PersonId>,
    /// The year each book was written or copied, by its id.
    years: HashMap<BookId, i32>,
    /// Books and lost ones when `copied` was last found.
    counted: (usize, usize),
    /// Whether another living book tells the same, by id.
    copied: Vec<bool>,
}

impl BookNotes {
    fn note(&mut self, e: &Entry) {
        match e.what {
            Happened::BookWritten { book, .. } | Happened::BookCopied { book, .. } => {
                self.years.insert(book, e.year);
            }
            Happened::Crowned { person, .. }
            | Happened::KeeperNamed { person }
            | Happened::MasterNamed { person, .. }
            | Happened::Succeeded { new: person, .. }
            | Happened::HeroSlewDemon { hero: person, .. } => {
                self.famous.insert(person);
            }
            _ => {}
        }
    }
}

impl World {
    /// Reads what is new in the register about its books.
    pub(super) fn note_books(&mut self) {
        let notes = &mut self.book_state.notes;
        let entries = self.people.history.entries();
        if notes.records > entries.len() {
            *notes = BookNotes::default();
        }
        for e in &entries[notes.records..] {
            notes.note(e);
        }
        notes.records = entries.len();
        let lore = &self.people.lore;
        let counted = (lore.books.len(), lore.lost.len());
        if notes.counted == counted {
            return;
        }
        notes.counted = counted;
        let mut same: HashMap<_, u32> = HashMap::new();
        for b in lore.books.iter().filter(|b| !b.destroyed) {
            *same.entry((&b.contents, &b.drift)).or_default() += 1;
        }
        notes.copied = lore
            .books
            .iter()
            .map(|b| same.get(&(&b.contents, &b.drift)).is_some_and(|&n| n > 1))
            .collect();
    }

    /// What the book is worth: its quality, and more for what it tells,
    /// for who wrote it, for its age, and when there is no other like it. A
    /// copy with slips tells it differently. In a bookcase it counts in
    /// full, elsewhere for half.
    pub fn book_worth(&self, item: ItemId) -> u32 {
        let Some(i) = self.items.get(item) else {
            return 0;
        };
        let Some(full) = i.book.and_then(|b| self.full_worth(b, i)) else {
            return 0;
        };
        let shelved =
            i.carrier.is_none() && matches!(self.furniture.get(&i.at), Some(Furniture::Bookcase));
        if shelved { full } else { full / LOOSE }
    }

    /// Whether another living book in the world tells the same.
    pub(super) fn book_copied(&self, id: BookId) -> bool {
        let copied = &self.book_state.notes.copied;
        copied.get(id as usize).is_some_and(|&c| c)
    }

    pub(super) fn full_worth(&self, id: BookId, item: &Item) -> Option<u32> {
        let book = self.people.lore.books.get(id as usize)?;
        let notes = &self.book_state.notes;
        let tells = |k| book.contents.iter().any(|c: &Knowledge| c.kind() == k);
        let subject = if tells(KnowledgeKind::Arcane) {
            100 + ARCANE
        } else if tells(KnowledgeKind::History) {
            100 + HISTORY
        } else if tells(KnowledgeKind::Map) {
            100 + MAP
        } else if book.contents.is_empty() {
            100 - EMPTY
        } else {
            100
        };
        let author = match book.author {
            Some(a) if notes.famous.contains(&a) => FAMOUS,
            Some(_) => NAMED,
            None => 0,
        };
        let age = notes
            .years
            .get(&id)
            .map_or(0, |y| self.people.year.saturating_sub(*y).max(0) as u32)
            .min(MOST_AGE);
        let only = if self.book_copied(id) { 0 } else { ONLY };
        let percent = subject + author + age + only;
        Some(QUALITY_WORTH[item.quality as usize] * percent / 100)
    }

    /// Gives a new book the quality its maker's hand had that day: the roll
    /// other made things get, from the world's seed and the book.
    /// A masterwork of `maker` goes into the history.
    pub(super) fn grade_book(&mut self, item: ItemId, level: u8, maker: Option<PersonId>) {
        let seed = self.people.seed ^ GRADE_SALT;
        let Some(i) = self.items.get_mut(item) else {
            return;
        };
        let Some(book) = i.book else {
            return;
        };
        let roll = Rng::mixed(seed ^ u64::from(book) << 20).next_u64() % 100;
        i.quality = Quality::from_roll(shift_roll(roll as u32, level));
        if let (Quality::Masterwork, Some(maker)) = (i.quality, maker) {
            let kind = ItemKind::Book;
            self.chronicle(Happened::MasterworkMade { maker, kind });
        }
    }

    /// Grades a book from the wide world, in worlds where those have a
    /// quality.
    pub(super) fn grade_wide_book(&mut self, item: ItemId) {
        if self.book_state.graded {
            self.grade_book(item, WIDE_LEVEL, None);
        }
    }
}

#[cfg(test)]
#[path = "book_worth_tests.rs"]
mod tests;
