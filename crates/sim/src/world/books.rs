//! Books that got wet. Water soaks a paper book instead of ruining it at
//! once: nobody can read or copy it until it has dried, which it does by
//! itself out of the water. A long soaking costs it a step of quality, and
//! one left under for very long is lost. Haulers bring books out of water
//! they can wade through. A stone slab minds none of it.

use std::collections::BTreeMap;

use super::{ItemId, ItemKind, Quality, Weather, World};
use crate::{BookId, DAY_TICKS, LossReason, Medium, Pos};

/// Ticks between looks at the wet books.
pub(super) const SOAK_PERIOD: u64 = 50;
/// Ticks a soaked book takes to dry in a room neither warm nor damp.
const DRY_TICKS: u64 = 3 * DAY_TICKS;
/// A book under for longer than this in one soaking loses a step of quality.
const HARM_TICKS: u64 = DAY_TICKS;
/// A book under for this long in all is ruined.
const RUIN_TICKS: u64 = 10 * DAY_TICKS;
/// Degrees from which a book dries fast.
const WARM: i32 = 16;
/// The deepest water anyone wades into for a book, of
/// [`MAX_DEPTH`](super::MAX_DEPTH).
const WADE: u8 = 4;
/// How fast a book dries where it is damp, as usual, and in the warm.
const SLOW: u32 = 1;
const USUAL: u32 = 2;
const FAST: u32 = 4;

/// What water has done to one book.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Soak {
    /// Ticks of drying left at the speed of 1; a dry book has none.
    left: u32,
    /// Ticks under since it was last dry.
    under: u32,
    /// Ticks under in all.
    total: u32,
}

/// How wet a book is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wetness {
    /// In the water.
    Wet,
    /// Out of it and not dry yet.
    Drying,
}

impl Wetness {
    pub fn word(self) -> &'static str {
        match self {
            Wetness::Wet => "wet",
            Wetness::Drying => "drying",
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct BookState {
    pub(super) soaked: BTreeMap<BookId, Soak>,
    /// Whether the books of the wide world have a quality of their own. A
    /// world from before they did keeps them plain.
    pub(super) graded: bool,
    #[serde(skip)]
    pub(super) notes: super::book_worth::BookNotes,
}

impl BookState {
    pub(super) fn new() -> BookState {
        BookState {
            graded: true,
            ..BookState::default()
        }
    }

    /// `graded` is left out: it never changes in one world.
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        for (&b, s) in &self.soaked {
            h.write(u64::from(b));
            h.write(u64::from(s.left) << 32 | u64::from(s.under));
            h.write(u64::from(s.total));
        }
    }
}

impl World {
    /// Whether the book is too wet to read or copy.
    pub fn book_wet(&self, book: BookId) -> bool {
        self.book_state
            .soaked
            .get(&book)
            .is_some_and(|s| s.left > 0)
    }

    /// How wet the book is, if it is. One in somebody's hands is drying.
    pub fn wetness(&self, book: BookId) -> Option<Wetness> {
        self.book_wet(book).then(|| {
            let under = self.items.iter().any(|(id, i)| {
                i.book == Some(book)
                    && self.water_depth(i.at) > 0
                    && self.items_at(i.at).contains(&id)
            });
            if under { Wetness::Wet } else { Wetness::Drying }
        })
    }

    /// Whether water can harm the book.
    pub(super) fn paper(&self, book: BookId) -> bool {
        let books = &self.people.lore.books;
        books
            .get(book as usize)
            .is_some_and(|b| !b.destroyed && b.medium != Medium::Slab)
    }

    /// Whether a paper book lies in water on `p` and wants carrying out.
    pub(super) fn soaking(&self, p: Pos, book: BookId) -> bool {
        self.water_depth(p) > 0 && self.paper(book)
    }

    /// Whether the way is shallow enough to fetch a book by.
    pub(super) fn wadeable(&self, path: &[Pos]) -> bool {
        path.iter()
            .all(|&p| self.water_depth(p) <= WADE && self.magma_depth(p) == 0)
    }

    fn drying_speed(&self, p: Pos) -> u32 {
        let beside = || {
            (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| p.offset(dx, dy, 0)))
                .any(|q| self.water_depth(q) > 0)
        };
        let damp = self.exposed(p) || beside();
        let sun = || self.weather() == Weather::Clear && self.open_sky(p);
        let warm = self.temperature_at(p) >= WARM || sun();
        match (warm, damp) {
            (true, false) => FAST,
            (false, true) => SLOW,
            _ => USUAL,
        }
    }

    /// Soaks the paper books in water and dries the wet ones out of it.
    /// Carried ones are held clear of the water.
    pub(super) fn soak_books(&mut self) {
        if self.fluid.depth.is_empty() && self.book_state.soaked.is_empty() {
            return;
        }
        let paper: Vec<(BookId, ItemId, Pos, bool)> = self
            .items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Book)
            .filter_map(|(id, i)| {
                let book = i.book.filter(|&b| self.paper(b))?;
                let lies = self.items_at(i.at).contains(&id);
                let holder = i.carrier.and_then(|c| self.citizens.get(c));
                let at = holder.filter(|_| !lies).map_or(i.at, |c| c.pos);
                Some((book, id, at, lies))
            })
            .collect();
        let step = SOAK_PERIOD as u32;
        let mut looks_changed = false;
        for (book, item, at, lies) in paper {
            if self.water_depth(at) > 0 {
                if !lies {
                    continue;
                }
                let s = self.book_state.soaked.entry(book).or_default();
                let harmed = u64::from(s.under) > HARM_TICKS;
                looks_changed |= s.left == 0;
                s.left = DRY_TICKS as u32 * USUAL;
                s.under += step;
                s.total += step;
                let (under, total) = (u64::from(s.under), u64::from(s.total));
                if total >= RUIN_TICKS {
                    self.lose_book(book, LossReason::Flood);
                } else if !harmed && under > HARM_TICKS {
                    let i = self.items.get_mut(item).expect("listed");
                    i.quality = Quality::ALL[(i.quality as usize).saturating_sub(1)];
                    looks_changed = true;
                }
            } else if self.book_wet(book) {
                let dried = step * self.drying_speed(at);
                let s = self.book_state.soaked.get_mut(&book).expect("wet");
                s.left = s.left.saturating_sub(dried);
                if s.left == 0 {
                    s.under = 0;
                    looks_changed = true;
                }
            }
        }
        self.goods_version += u64::from(looks_changed);
    }
}

#[cfg(test)]
#[path = "books_tests.rs"]
mod tests;
