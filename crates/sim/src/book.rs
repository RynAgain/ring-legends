//! Books (see 04, Books). A book is one unique item with a title, an
//! author and a list of what it tells. The registry of every book ever
//! written lives in the lore, so the history can name a book and the
//! people who can read it are asked of one place.

use crate::Folk;
use crate::history::Subject;
use crate::people::PersonId;
use crate::settlement::SettlementId;

/// Entries one history book holds.
pub const HISTORY_BOOK_ENTRIES: usize = 8;

/// A book by its place in the registry.
pub type BookId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Medium {
    Scroll,
    Codex,
    Slab,
}

impl Medium {
    pub fn name(self) -> &'static str {
        match self {
            Medium::Scroll => "scroll",
            Medium::Codex => "codex",
            Medium::Slab => "slab",
        }
    }
}

/// How a book left the colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LossReason {
    Fire,
    Flood,
    Rot,
    /// Carried off by raiders.
    Raid,
    /// Taken by a thief of the colony.
    Theft,
}

impl LossReason {
    /// Ends a sentence that names the book.
    pub fn words(self) -> &'static str {
        match self {
            LossReason::Fire => "burned in a fire.",
            LossReason::Flood => "was ruined by flood water.",
            LossReason::Rot => "rotted away in the open.",
            LossReason::Raid => "was carried off by raiders.",
            LossReason::Theft => "was stolen.",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LossReason::Fire => "fire",
            LossReason::Flood => "flood",
            LossReason::Rot => "rot",
            LossReason::Raid => "raid",
            LossReason::Theft => "theft",
        }
    }

    /// Stolen books still exist somewhere; the rest are gone for good.
    pub fn destroys(self) -> bool {
        !matches!(self, LossReason::Raid | LossReason::Theft)
    }
}

/// One thing a book can teach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Knowledge {
    /// A record, by its place in the history's list.
    History(u32),
    /// A craft or skill, by its place in `LABORS`.
    Lore(u8),
    /// A deity, by its place in the pantheon.
    Belief(u16),
    /// A site, drawn on the reader's map.
    Map(SettlementId),
    /// Placeholder for doc 05; teaches nothing yet.
    Arcane(u16),
    /// What someone tells in a book of their own wish.
    Own(crate::Fact),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnowledgeKind {
    History,
    Lore,
    Belief,
    Map,
    Arcane,
    Own,
}

impl Knowledge {
    pub fn kind(self) -> KnowledgeKind {
        match self {
            Knowledge::History(_) => KnowledgeKind::History,
            Knowledge::Lore(_) => KnowledgeKind::Lore,
            Knowledge::Belief(_) => KnowledgeKind::Belief,
            Knowledge::Map(_) => KnowledgeKind::Map,
            Knowledge::Arcane(_) => KnowledgeKind::Arcane,
            Knowledge::Own(_) => KnowledgeKind::Own,
        }
    }
}

/// One slip a copyist made: in the history entry at `entry` of the book's
/// contents, the book names `shown` where the record names `original`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Drift {
    pub entry: u8,
    pub original: Subject,
    pub shown: Subject,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Book {
    pub title: String,
    pub author: Option<PersonId>,
    pub medium: Medium,
    /// The people whose tongue it is written in. Nothing checks it yet.
    pub language: Folk,
    pub contents: Vec<Knowledge>,
    /// Set when the book is gone; the entry stays so the history can name it.
    pub destroyed: bool,
    /// The book this one was copied from.
    pub copy_of: Option<BookId>,
    /// What copyists got wrong. `contents` stays the true index, so the
    /// legends stay true and only what the book says changes.
    pub drift: Vec<Drift>,
    /// For a book a guild's guest left: the guest's own level at that
    /// labor, which is as high as the book can teach. 0 teaches nothing.
    pub taught_level: u8,
}

impl Book {
    /// The (original, shown) pairs of the contents entry at `entry`.
    pub fn swaps(&self, entry: usize) -> Vec<(Subject, Subject)> {
        self.drift
            .iter()
            .filter(|d| usize::from(d.entry) == entry)
            .map(|d| (d.original, d.shown))
            .collect()
    }

    /// Keeps only as many history entries as one book holds; other kinds
    /// are not capped.
    pub fn capped(mut contents: Vec<Knowledge>) -> Vec<Knowledge> {
        let mut history = 0;
        contents.retain(|k| {
            if k.kind() != KnowledgeKind::History {
                return true;
            }
            history += 1;
            history <= HISTORY_BOOK_ENTRIES
        });
        contents
    }
}
