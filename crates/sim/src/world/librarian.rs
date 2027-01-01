//! The librarian: a post that looks after the library.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::guilds::BOOK_LEVEL_CAP;
use super::writing::{WriteKind, WriteOrder};
use super::{CitizenId, World};
use crate::skills::LABORS;
use crate::{Attribute, BookId, Folk, Knowledge, Labors, LifeStage, Medium, Pos, WorkshopKind};

/// Ticks between two looks for a book to copy.
const LOOK_PERIOD: u64 = 50;
/// What a book must be worth on a shelf to be copied.
const WORTH_COPYING: u32 = 20;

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

/// Benches with room and stock for one more book of each medium.
pub(super) struct SpareBenches([(Medium, Option<Pos>); 3]);

impl SpareBenches {
    pub(super) fn for_medium(&self, medium: Medium) -> Option<Pos> {
        let found = self.0.iter().find(|(m, _)| *m == medium);
        found.and_then(|&(_, bench)| bench)
    }
}

/// What the library waits for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LibraryWaits {
    /// Books on no shelf of a library.
    pub loose: usize,
    /// Paper books lying in water.
    pub wet: usize,
    /// The copy or translation the librarian asked for.
    pub order: Option<WriteKind>,
}

impl World {
    pub fn library_waits(&self) -> LibraryWaits {
        let mut waits = LibraryWaits {
            order: self.librarian.order.map(|(_, o)| o.kind),
            ..LibraryWaits::default()
        };
        for (&p, ids) in &self.item_at {
            let books = ids.iter().filter_map(|&i| self.items.get(i)?.book);
            for (n, book) in books.enumerate() {
                if self.soaking(p, book) {
                    waits.wet += 1;
                } else if self.book_moves(p, book, n + 1).0 > 0 {
                    waits.loose += 1;
                }
            }
        }
        waits
    }

    /// The librarian, when nothing keeps them from a round of the books: no
    /// work or need of their own, no alert, no raider near.
    pub(super) fn free_librarian(&self) -> Option<CitizenId> {
        self.librarian.holder.filter(|&cid| self.free_hand(cid))
    }

    /// Whether `cid` has no work and nothing that comes before books.
    pub(super) fn free_hand(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some_and(|c| c.idle()) && self.undisturbed(cid)
    }

    /// Whether no need, alert, post or raider calls `cid` from their books.
    pub(super) fn undisturbed(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some_and(|c| {
            c.body.hands_free()
                && c.needs.pressing().next().is_none()
                && !self.sheltered(cid)
                && !self.due_on_post(cid)
                && !self.raider_near(c.pos)
        })
    }

    /// What a reader learns from a book new to them by the librarian's
    /// help, in ticks of practice: more with their writing and wits.
    pub fn reading_help(&self) -> u32 {
        let librarian = self.librarian.holder.and_then(|cid| self.citizens.get(cid));
        librarian.map_or(0, |c| {
            let wits = c.mind.attribute(Attribute::Wits).max(0) as u32;
            5 + u32::from(c.skills.level(Labors::WRITING)) + wits / 2
        })
    }

    /// A book of a craft helps its reader at that craft, any other at
    /// writing.
    pub(super) fn learn_by_librarian(&mut self, cid: CitizenId, book: BookId) {
        let help = self.reading_help();
        let Some(b) = self.people.lore.books.get(book as usize) else {
            return;
        };
        let craft = b.contents.iter().find_map(|k| match k {
            Knowledge::Lore(slot) => LABORS.get(usize::from(*slot)),
            _ => None,
        });
        let labor = *craft.unwrap_or(&Labors::WRITING);
        let c = self.citizens.get_mut(cid).expect("live");
        c.skills.study(labor, help, BOOK_LEVEL_CAP);
    }

    /// With a librarian in the post, those of `books` no copy of whose text
    /// is here; all of them if there are none such.
    pub(super) fn new_to_the_library(&self, books: Vec<BookId>) -> Vec<BookId> {
        if self.librarian.holder.is_none() {
            return books;
        }
        let here: BTreeSet<BookId> = (self.items.iter())
            .filter_map(|(_, item)| item.book)
            .map(|id| self.first_of(id))
            .collect();
        let new = books.iter().copied();
        let new: Vec<BookId> = new.filter(|&b| !here.contains(&self.first_of(b))).collect();
        if new.is_empty() { books } else { new }
    }

    /// Whether the librarian asks for copies and translations.
    pub fn library_orders(&self) -> bool {
        self.librarian.orders
    }

    /// Keeps the librarian's one order behind everything the player wants
    /// written or made, and looks now and then for the next.
    pub(super) fn run_library_orders(&mut self) {
        let post = &self.librarian;
        let wanted = post.holder.is_some() && post.orders;
        let look = self.tick.is_multiple_of(LOOK_PERIOD);
        if let Some((at, _)) = post.order {
            let stuck = || {
                let shop = self.workshops.get(&at);
                shop.is_none_or(|w| w.worker.is_none() && self.write_blocker(at).is_some())
            };
            if !wanted || self.player_waits() || look && stuck() {
                self.withdraw_library_order();
            }
        } else if wanted
            && look
            && let Some((at, order)) = self.find_library_order()
        {
            self.queue_write(at, order.kind, order.medium);
            self.librarian.order = Some((at, order));
        }
    }

    /// Whether an order of the player's waits at a bench with one of the
    /// librarian's or a wish, or for a scribe at another.
    pub(super) fn player_waits(&self) -> bool {
        let ours = self.librarian.order.map(|o| o.0);
        self.workshops.iter().any(|(&p, w)| {
            if Some(p) == ours || self.is_wish_bench(p) {
                w.writes.len() > 1 || w.orders > 0 || !w.queue.is_empty()
            } else {
                !w.writes.is_empty() && w.worker.is_none()
            }
        })
    }

    /// The order at `at` is written or gone, if it was the librarian's.
    pub(super) fn library_order_done(&mut self, at: Pos) {
        self.librarian.order.take_if(|(p, _)| *p == at);
    }

    /// Takes the librarian's order, always the first at its bench, off it.
    /// What was written of it is lost; no paper was spent yet.
    pub(super) fn withdraw_library_order(&mut self) {
        if let Some((at, _)) = self.librarian.order.take() {
            self.take_first_order(at);
        }
    }

    pub(super) fn take_first_order(&mut self, at: Pos) {
        let Some(shop) = self.workshops.get_mut(&at).filter(|w| !w.writes.is_empty()) else {
            return;
        };
        shop.writes.remove(0);
        shop.write_progress = 0;
        let worker = shop.worker;
        self.rooms_version += 1;
        if let Some(cid) = worker.filter(|&c| self.is_scribe(c)) {
            self.drop_craft(cid);
        }
    }

    /// For each medium a scriptorium with no order where what a book is
    /// made of is there twice over, and once more for each other bench with
    /// a book in work.
    pub(super) fn spare_benches(&self) -> Option<SpareBenches> {
        let mut benches = Vec::new();
        let mut spare = 2;
        for (&p, w) in &self.workshops {
            if w.kind != WorkshopKind::Scriptorium {
                continue;
            }
            if !w.writes.is_empty() {
                spare += 1;
            } else if w.worker.is_none() && w.orders == 0 && w.queue.is_empty() {
                benches.push(p);
            }
        }
        if benches.is_empty() {
            return None;
        }
        let ready = [Medium::Scroll, Medium::Codex, Medium::Slab].map(|medium| {
            let stocked = |p: &Pos| self.plan_inputs(*p, medium, spare).is_some();
            (medium, benches.iter().copied().find(stocked))
        });
        let any = ready.iter().any(|(_, bench)| bench.is_some());
        any.then_some(SpareBenches(ready))
    }

    /// The worthiest book with no other of its kind to copy, else the
    /// worthiest to translate, at a spare bench where somebody can write
    /// it.
    fn find_library_order(&self) -> Option<(Pos, WriteOrder)> {
        if self.player_waits() {
            return None;
        }
        let benches = self.spare_benches()?;
        // The tongues each text is here in, by the first book of it.
        let mut texts: BTreeMap<BookId, Vec<Folk>> = BTreeMap::new();
        let mut books: Vec<(Reverse<u32>, BookId)> = Vec::new();
        for (_, item) in self.items.iter() {
            let Some(id) = item.book else {
                continue;
            };
            let text = texts.entry(self.first_of(id)).or_default();
            text.push(self.people.lore.books[id as usize].language);
            let worth = self.full_worth(id, item).unwrap_or(0);
            if item.carrier.is_none() && !self.book_wet(id) {
                books.push((Reverse(worth), id));
            }
        }
        books.sort_unstable();
        let here = |id: BookId| &texts[&self.first_of(id)];
        let only = |&(_, id): &(_, BookId)| !self.book_copied(id) && here(id).len() == 1;
        let dear = |b: &&(Reverse<u32>, BookId)| b.0.0 >= WORTH_COPYING;
        let copies = books.iter().filter(dear).filter(|b| only(b));
        let tongue = self.widest_tongue();
        let foreign = books.iter().filter_map(|&(_, id)| {
            let (to, known) = tongue.as_ref()?;
            let book = &self.people.lore.books[id as usize];
            let few = !known.contains(&book.language) && !here(id).contains(to);
            let few = few && !book.contents.is_empty();
            few.then_some((id, WriteKind::Translate(id, *to)))
        });
        let known = self.colony_known();
        copies
            .map(|&(_, id)| (id, WriteKind::Copy(id)))
            .chain(foreign)
            .find_map(|(id, kind)| {
                let medium = self.people.lore.books[id as usize].medium;
                let at = benches.for_medium(medium)?;
                let scribe = self.citizens.iter().any(|(cid, _)| {
                    self.can_write(cid, at)
                        && self.can_write_arcane(cid, kind)
                        && self.book_for(&known, cid, kind).is_some()
                });
                scribe.then_some((at, WriteOrder { kind, medium }))
            })
    }

    /// The book that `id` is a copy of a copy of.
    fn first_of(&self, mut id: BookId) -> BookId {
        while let Some(from) = self.people.lore.books[id as usize].copy_of {
            id = from;
        }
        id
    }

    /// The tongue most adults read, and those half of them or more do.
    fn widest_tongue(&self) -> Option<(Folk, Vec<Folk>)> {
        let adults: Vec<CitizenId> = (self.citizens.iter())
            .map(|(id, _)| id)
            .filter(|&id| self.stage_of(id) >= LifeStage::Adult)
            .collect();
        let readers = |f: Folk| adults.iter().filter(|&&id| self.reads(id, f)).count();
        let tongues: Vec<(Folk, usize)> = (self.tongues().into_iter())
            .map(|f| (f, readers(f)))
            .collect();
        let most = tongues.iter().map(|t| t.1).max()?;
        let widest = tongues.iter().find(|t| t.1 == most)?.0;
        let known = tongues.iter().filter(|t| t.1 * 2 >= adults.len());
        let mut known: Vec<Folk> = known.map(|t| t.0).collect();
        known.push(widest);
        Some((widest, known))
    }
}

#[cfg(test)]
#[path = "librarian_tests.rs"]
mod tests;
