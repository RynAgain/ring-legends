//! Books lost. Fire burns a paper book, flood water soaks it and the open
//! air rots it; raiders and thieves carry it off. A stone slab survives
//! fire, water and rot. A book in a bookcase or lying in a library is
//! safe from rot. Each loss is listed in the lore, told in the history
//! and the news, and grieved by those who had read the book.

use super::mood::ThoughtKind;
use super::{Furniture, ItemKind, World, ZoneKind};
use crate::atlas::hash;
use crate::{BookId, DAY_TICKS, Event, Happened, LossReason, Medium, Pos};

/// Ticks between looks for books under water.
const FLOOD_PERIOD: u64 = 100;
/// A soaked book is ruined on one look in this many.
const FLOOD_ODDS: u64 = 3;
/// A book left in the open rots on one day in this many.
const ROT_ODDS: u64 = 5;
const LOSS_SALT: u64 = 0x5bd1_e995_a3c7_91d3;

impl World {
    /// Books lying loose on the map that paper-eaters can ruin.
    fn paper_books(&self) -> Vec<(BookId, Pos)> {
        self.items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Book && i.carrier.is_none())
            .filter_map(|(_, i)| Some((i.book?, i.at)))
            .filter(|&(b, _)| {
                self.people
                    .lore
                    .books
                    .get(b as usize)
                    .is_some_and(|k| !k.destroyed && k.medium != Medium::Slab)
            })
            .collect()
    }

    /// Whether `p` shelters a book from the weather.
    fn shelters_books(&self, p: Pos) -> bool {
        self.furniture.get(&p) == Some(&Furniture::Bookcase)
            || self
                .zone_at(p)
                .is_some_and(|(_, z)| z.kind == ZoneKind::Library)
    }

    /// Flood water and the open air, a look at a time.
    pub(super) fn age_books(&mut self) {
        let flood = self.tick % FLOOD_PERIOD == 17;
        let rot = self.tick % DAY_TICKS == 17;
        if !flood && !rot {
            return;
        }
        for (book, at) in self.paper_books() {
            let roll = hash(self.tick ^ LOSS_SALT, 43, i64::from(book), 0);
            if flood && self.water_depth(at) > 0 && roll.is_multiple_of(FLOOD_ODDS) {
                self.lose_book(book, LossReason::Flood);
            } else if rot && !self.shelters_books(at) && self.open_sky(at) && roll % ROT_ODDS == 1 {
                self.lose_book(book, LossReason::Rot);
            }
        }
    }

    /// Burns the paper books lying on a burning tile.
    pub(super) fn burn_books_at(&mut self, p: Pos) {
        let burnt: Vec<BookId> = self
            .paper_books()
            .into_iter()
            .filter(|&(_, at)| at == p)
            .map(|(b, _)| b)
            .collect();
        for book in burnt {
            self.lose_book(book, LossReason::Fire);
        }
    }

    /// Takes a book off the map for `reason`. A destroyed book is marked
    /// so; a stolen one still exists, elsewhere.
    pub fn lose_book(&mut self, book: BookId, reason: LossReason) {
        let Some(entry) = self.people.lore.books.get_mut(book as usize) else {
            return;
        };
        if entry.destroyed || self.people.lore.lost.iter().any(|&(b, _)| b == book) {
            return;
        }
        entry.destroyed = reason.destroys();
        self.people.lore.lost.push((book, reason));
        self.chronicle(Happened::BookLost { book, reason });
        let found = self
            .items
            .iter()
            .find(|(_, i)| i.book == Some(book))
            .map(|(id, i)| (id, i.at));
        let mut at = Pos::new(0, 0, 0);
        if let Some((item, p)) = found {
            at = p;
            if let Some(cid) = self.items.get(item).and_then(|i| i.carrier) {
                self.drop_carry(cid);
            }
            self.lift_item(item);
            self.items.remove(item);
            self.goods_version += 1;
        }
        self.events.push(Event::BookLost { book, reason, at });
        self.grieve_book(book);
    }

    fn grieve_book(&mut self, book: BookId) {
        let now = self.tick;
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(cid).expect("live");
            if c.had_read.contains(&book) {
                c.feelings.think(ThoughtKind::LostBook, now);
            }
        }
    }
}
