//! The librarian: a post that looks after the library.

use super::writing::WriteOrder;
use super::{CitizenId, World};
use crate::Pos;

/// The post and what its holder has in hand.
#[derive(Debug, Clone, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct LibraryPost {
    pub(super) holder: Option<CitizenId>,
    /// Whether the librarian may ask for copies and translations.
    pub(super) orders: bool,
    /// The one they asked for, and at which scriptorium.
    pub(super) order: Option<(Pos, WriteOrder)>,
}

impl Default for LibraryPost {
    fn default() -> LibraryPost {
        LibraryPost {
            holder: None,
            orders: true,
            order: None,
        }
    }
}

impl LibraryPost {
    /// Nothing for a fort without a librarian, whose hash stays as it was.
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        if *self != LibraryPost::default() {
            h.write(super::fingerprint(self));
        }
    }
}

impl World {
    /// The librarian, when nothing keeps them from a round of the books: no
    /// work or need of their own, no alert, no raider near.
    pub(super) fn free_librarian(&self) -> Option<CitizenId> {
        let cid = self.librarian.holder?;
        let c = self.citizens.get(cid)?;
        let free = c.idle()
            && c.body.hands_free()
            && c.needs.pressing().next().is_none()
            && !self.sheltered(cid)
            && !self.due_on_post(cid)
            && !self.raider_near(c.pos);
        free.then_some(cid)
    }
}

#[cfg(test)]
#[path = "librarian_tests.rs"]
mod tests;
