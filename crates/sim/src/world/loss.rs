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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, DAY_TICKS, Folk, Knowledge, Labors, Map, Rng};

    const AT: Pos = Pos::new(5, 5, 10);

    fn world() -> World {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        for m in [crate::material::FOOD, crate::material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(3, 3, 10),
                material: m,
                amount: 3000,
            });
        }
        w.submit(Command::PauseThreats { on: true });
        w.apply_pending();
        w
    }

    fn book(w: &mut World, at: Pos, medium: Medium) -> BookId {
        w.write_book(
            at,
            "Notes".into(),
            None,
            medium,
            Folk::Men,
            vec![Knowledge::Lore(0)],
        );
        (w.people.lore.books.len() - 1) as BookId
    }

    fn on_map(w: &World, id: BookId) -> bool {
        w.items.iter().any(|(_, i)| i.book == Some(id))
    }

    #[test]
    fn fire_destroys_a_book_and_a_raid_only_carries_it_off() {
        let mut w = world();
        let (a, b) = (
            book(&mut w, AT, Medium::Scroll),
            book(&mut w, AT, Medium::Codex),
        );
        w.lose_book(a, LossReason::Fire);
        w.lose_book(b, LossReason::Raid);
        assert!(w.people.lore.books[a as usize].destroyed);
        assert!(!w.people.lore.books[b as usize].destroyed);
        assert!(!on_map(&w, a) && !on_map(&w, b));
        assert_eq!(
            w.people.lore.lost,
            vec![(a, LossReason::Fire), (b, LossReason::Raid)]
        );
        w.lose_book(a, LossReason::Rot);
        assert_eq!(w.people.lore.lost.len(), 2, "a book is lost once");
    }

    #[test]
    fn a_scroll_in_the_open_rots_but_a_slab_or_a_shelved_one_does_not() {
        let mut w = world();
        let open = book(&mut w, AT, Medium::Scroll);
        let slab = book(&mut w, AT.offset(1, 0, 0), Medium::Slab);
        let shelf = AT.offset(0, 1, 0);
        w.furniture.insert(shelf, Furniture::Bookcase);
        // A hauler would shelve the scroll before it rots.
        for i in 0..w.citizens.slot_count() {
            let id = w.citizens.id_at(i).expect("live");
            w.citizens.get_mut(id).expect("live").labors = Labors::MINING;
        }
        let shelved = book(&mut w, shelf, Medium::Scroll);
        for _ in 0..40 * DAY_TICKS {
            w.step();
        }
        assert!(w.people.lore.books[open as usize].destroyed, "rotted");
        assert!(!w.people.lore.books[slab as usize].destroyed);
        assert!(!w.people.lore.books[shelved as usize].destroyed);
    }
}
