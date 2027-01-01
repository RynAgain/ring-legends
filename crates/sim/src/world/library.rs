//! Libraries. A library zone is where a colony keeps its books: a book
//! lying on a library tile, in a bookcase there or not, is part of the
//! library. Crafters feel the want to read; a free one walks to the
//! library, reads one book and comes away knowing what it told. Reading
//! does not use the book up.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::mood::ThoughtKind;
use super::{CitizenId, ItemId, ItemKind, World, ZoneId, ZoneKind};
use crate::atlas::hash;
use crate::{
    BookId, DAY_TICKS, Folk, Happened, Known, Labors, LifeStage, Names, Pos, Subject, YEAR_TICKS,
};

/// Ticks between one reading and the wish for another.
pub const READ_EVERY: u64 = 2 * DAY_TICKS;
/// Ticks in the colony before a citizen learns another folk's tongue.
pub const LEARN_AFTER: u64 = 2 * YEAR_TICKS;
/// Citizens of another folk needed to learn from.
pub const LEARN_BESIDE: usize = 3;
/// Ticks spent reading one book.
pub const READ_TICKS: u16 = 600;
/// A library's value stops growing here.
pub const LIBRARY_CAP: u32 = 20_000;
/// Library values from which reading there cheers by a step more. Each is
/// two to four times the last, so a great library never runs away with
/// the mood.
const READ_STEPS: [u32; 4] = [150, 600, 1800, 4500];
/// Mixed into the tick to pick who is sent and what is read.
const READ_SALT: u64 = 0x3c6e_f372_fe94_f82b;

/// A trip to a library, and the time left over the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Reading {
    pub at: Pos,
    pub book: BookId,
    pub left: u16,
}

/// How many regions from a ruined town its books still lie on a site.
const RUIN_REACH: u32 = 1;
/// Most books a ruin gives the embark.
const RUIN_BOOKS: usize = 3;
/// Where the loose books of a ruin lie, from the start.
const RUIN_SPOT: (i32, i32) = (9, -7);

/// How much a book read in a library of this value cheers.
pub(super) fn read_cheer(value: u32) -> i8 {
    1 + READ_STEPS.iter().filter(|&&s| value >= s).count() as i8
}

impl World {
    /// If the site lies on or beside the ground of a ruined town, some of
    /// that town's library lies loose on the map: the books that did not
    /// rot. Nothing is laid when no ruin is near.
    pub fn lay_ruined_library(&mut self, start: Pos) {
        let site = self.world_map.site;
        let near = self
            .world_map
            .settlements
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                self.people.lore.is_ruin(*i as crate::SettlementId)
                    && s.x.abs_diff(site.0) <= RUIN_REACH
                    && s.y.abs_diff(site.1) <= RUIN_REACH
            })
            .map(|(i, s)| (s.x.abs_diff(site.0) + s.y.abs_diff(site.1), i))
            .min();
        let Some((_, place)) = near else {
            return;
        };
        let books: Vec<crate::BookId> = self
            .people
            .lore
            .library_of(place as crate::SettlementId)
            .iter()
            .copied()
            .filter(|&b| !self.people.lore.books[b as usize].destroyed)
            .take(RUIN_BOOKS)
            .collect();
        for (i, book) in books.into_iter().enumerate() {
            let (x, y) = (start.x + RUIN_SPOT.0 + i as i32, start.y + RUIN_SPOT.1);
            if let Some(at) = self.map.top(x, y) {
                let item = self.book_item(at, book);
                self.grade_wide_book(item);
            }
        }
    }

    /// Where readers go: the libraries and the guildhalls, where guests
    /// leave their guild's books.
    pub(super) fn reading_spots(&self) -> BTreeSet<Pos> {
        self.zones
            .iter()
            .filter(|(_, z)| matches!(z.kind, ZoneKind::Library | ZoneKind::Guildhall))
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p))
            .collect()
    }

    pub(super) fn library_spots(&self) -> BTreeSet<Pos> {
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Library)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p))
            .collect()
    }

    /// Dry bookcases with room for more books and how many, counting books on
    /// their way: those in a library first, then the others.
    pub(super) fn open_shelves(&self) -> [BTreeMap<Pos, usize>; 2] {
        let mut out = [BTreeMap::new(), BTreeMap::new()];
        for (&p, f) in &self.furniture {
            if f.book_capacity() == 0 || self.water_depth(p) > 0 {
                continue;
            }
            let room = usize::from(f.book_capacity()).saturating_sub(self.books_for(p));
            if room > 0 {
                let library = self
                    .zone_at(p)
                    .is_some_and(|(_, z)| z.kind == ZoneKind::Library);
                out[usize::from(!library)].insert(p, room);
            }
        }
        out
    }

    /// Books lying on `p` and items on their way to it.
    pub(super) fn books_for(&self, p: Pos) -> usize {
        let lying = self
            .items_at(p)
            .iter()
            .filter(|&&i| self.items.get(i).is_some_and(|i| i.kind == ItemKind::Book))
            .count();
        lying + self.items_bound.get(&p).copied().unwrap_or(0)
    }

    /// Where a hauler may take the `nth` book on `p`: how many ranks of
    /// [`World::open_shelves`], and whether a stockpile will do. A shelved
    /// book never goes to a stockpile, nor does one lying in a library, and
    /// a guild's book stays in its hall. Out of water any place will do.
    pub(super) fn book_moves(&self, p: Pos, book: BookId, nth: usize) -> (usize, bool) {
        if self.soaking(p, book) {
            return (2, true);
        }
        let zone = self.zone_at(p).map(|(_, z)| z.kind);
        let guild = || {
            let books = &self.people.lore.books;
            books.get(book as usize).is_some_and(|b| b.taught_level > 0)
        };
        if zone == Some(ZoneKind::Guildhall) && guild() {
            return (0, false);
        }
        let held = self
            .furniture
            .get(&p)
            .map_or(0, |f| usize::from(f.book_capacity()));
        let library = zone == Some(ZoneKind::Library);
        if nth <= held {
            (usize::from(!library), false)
        } else if library {
            (1, false)
        } else {
            (2, !self.stockpile.contains(&p))
        }
    }

    /// The books lying on the tiles of one zone.
    pub(super) fn zone_books(&self, zone: ZoneId) -> Vec<(ItemId, BookId)> {
        let Some(z) = self.zones.get(zone) else {
            return Vec::new();
        };
        z.area
            .positions()
            .flat_map(|p| self.items_at(p).iter().copied())
            .filter_map(|id| Some((id, self.items.get(id)?.book?)))
            .collect()
    }

    /// The books of a library with what each adds to it, the one worth most
    /// first.
    pub fn library_books(&self, zone: ZoneId) -> Vec<(ItemId, u32)> {
        let mut books: Vec<(ItemId, u32)> = self
            .zone_books(zone)
            .into_iter()
            .map(|(id, _)| (id, self.book_worth(id)))
            .collect();
        books.sort_by_key(|&(id, worth)| (Reverse(worth), id));
        books
    }

    /// How much a library is worth: what its books are, up to a limit.
    pub fn library_value(&self, zone: ZoneId) -> u32 {
        let books = self.zone_books(zone);
        let sum: u32 = books.iter().map(|&(id, _)| self.book_worth(id)).sum();
        sum.min(LIBRARY_CAP)
    }

    /// The books the colony has read, in the order they were read.
    pub fn read_books(&self) -> &[BookId] {
        &self.people.lore.read
    }

    /// Every living book lying in some library or guildhall, lowest id
    /// first.
    pub(super) fn library_book_ids(&self) -> Vec<BookId> {
        let mut ids: Vec<BookId> = self
            .zones
            .iter()
            .filter(|(_, z)| matches!(z.kind, ZoneKind::Library | ZoneKind::Guildhall))
            .flat_map(|(id, _)| self.zone_books(id))
            .map(|(_, b)| b)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub(super) fn drop_reading(&mut self, cid: CitizenId) {
        self.citizens.get_mut(cid).expect("live").reading = None;
    }

    /// Whether the citizen can read a book in `language`: their own
    /// folk's tongue. Learned tongues would be added here.
    pub fn reads(&self, cid: CitizenId, language: Folk) -> bool {
        let Some(c) = self.citizens.get(cid) else {
            return false;
        };
        let own = c.person.map_or(Folk::Men, |p| self.people.get(p).folk);
        own.speech() == language || c.languages.contains(&language)
    }

    /// Once a day an adult of two years in the colony learns the tongue
    /// of any other folk with `LEARN_BESIDE` citizens in it.
    pub(super) fn learn_tongues(&mut self) {
        if self.tick % DAY_TICKS != 29 {
            return;
        }
        let mut count = [0usize; Folk::ALL.len()];
        for (_, c) in self.citizens.iter() {
            if let Some(p) = c.person {
                let folk = self.people.get(p).folk.speech();
                if let Some(i) = Folk::ALL.iter().position(|&f| f == folk) {
                    count[i] += 1;
                }
            }
        }
        let ids: Vec<CitizenId> = self.citizens.iter().map(|(id, _)| id).collect();
        for cid in ids {
            let c = self.citizens.get(cid).expect("live");
            let Some(person) = c.person else {
                continue;
            };
            if self.stage_of(cid) < LifeStage::Adult
                || self.tick.saturating_sub(c.joined) < LEARN_AFTER
            {
                continue;
            }
            let own = self.people.get(person).folk.speech();
            let next = Folk::ALL
                .iter()
                .enumerate()
                .find(|&(i, &f)| f != own && count[i] >= LEARN_BESIDE && !c.languages.contains(&f));
            if let Some((_, &folk)) = next {
                self.citizens
                    .get_mut(cid)
                    .expect("live")
                    .languages
                    .push(folk);
                self.chronicle(Happened::TongueLearned { who: person, folk });
            }
        }
    }

    /// Whether any citizen can read `language`.
    pub fn anyone_reads(&self, language: Folk) -> bool {
        self.citizens.iter().any(|(id, _)| self.reads(id, language))
    }

    /// The tongues the colony's citizens read, in folk order.
    pub fn tongues(&self) -> Vec<Folk> {
        Folk::ALL
            .iter()
            .copied()
            .filter(|&f| self.anyone_reads(f))
            .collect()
    }

    /// Crafters are the ones who want to read.
    fn wants_to_read(&self, cid: CitizenId) -> bool {
        self.stage_of(cid) >= LifeStage::Adult
            && self.allowed_labors(cid).contains(Labors::CRAFTING)
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.skills.level(Labors::CRAFTING) > 0)
    }

    /// Sends some idle readers who are due to the nearest library, and
    /// weighs on those who are overdue and have nothing to read.
    pub(super) fn assign_readings(&mut self) {
        let spots = self.reading_spots();
        if spots.is_empty() {
            return;
        }
        let mut books = self.library_book_ids();
        books.retain(|&b| !self.book_wet(b));
        let mut claims = self.visit_claims();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            let (waited, idle) = (self.tick.saturating_sub(c.read_last), c.idle());
            if waited < READ_EVERY || !self.wants_to_read(cid) {
                continue;
            }
            let books: Vec<BookId> = books
                .iter()
                .copied()
                .filter(|&b| {
                    self.people
                        .lore
                        .books
                        .get(b as usize)
                        .is_some_and(|b| self.reads(cid, b.language))
                })
                .collect();
            if waited >= 2 * READ_EVERY && books.is_empty() {
                let now = self.tick;
                let c = self.citizens.get_mut(cid).expect("live");
                c.feelings.think(ThoughtKind::NothingToRead, now);
            }
            if books.is_empty() || !idle || self.due_on_post(cid) {
                continue;
            }
            let roll = hash(self.tick ^ READ_SALT, 41, i64::from(cid.index()), 0);
            if !roll.is_multiple_of(3) {
                continue;
            }
            let book = self.pick_book(&books, roll);
            let found = self.walk_to_place(cid, &spots, &mut claims);
            let c = self.citizens.get_mut(cid).expect("live");
            if let Some(at) = found {
                c.reading = Some(Reading {
                    at,
                    book,
                    left: READ_TICKS,
                });
            } else {
                c.read_last = self.tick.saturating_sub(READ_EVERY - DAY_TICKS / 4);
            }
        }
    }

    /// A book the colony has not read yet if there is one, else any.
    fn pick_book(&self, books: &[BookId], roll: u64) -> BookId {
        let unread: Vec<BookId> = books
            .iter()
            .copied()
            .filter(|b| !self.people.lore.read.contains(b))
            .collect();
        let from = if unread.is_empty() { books } else { &unread };
        from[(roll / 3) as usize % from.len()]
    }

    /// One tick of reading for a citizen at the end of their path.
    pub(super) fn work_reading(&mut self, cid: CitizenId) {
        let now = self.tick;
        let c = self.citizens.get_mut(cid).expect("live");
        let mut reading = c.reading.expect("called for reading");
        let gone = self
            .people
            .lore
            .books
            .get(reading.book as usize)
            .is_none_or(|b| b.destroyed)
            || self.book_wet(reading.book);
        let c = self.citizens.get_mut(cid).expect("live");
        if c.pos != reading.at || gone {
            c.reading = None;
            return;
        }
        reading.left -= 1;
        if reading.left > 0 {
            c.reading = Some(reading);
            return;
        }
        c.reading = None;
        c.read_last = now;
        let value = self.value_at(reading.at);
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.think(ThoughtKind::Read(read_cheer(value)), now);
        let c = self.citizens.get_mut(cid).expect("live");
        let first = !c.had_read.contains(&reading.book);
        if first {
            c.had_read.push(reading.book);
        }
        self.mark_read(reading.book);
        self.learn_from_arcane_book(cid, reading.book);
        self.learn_from_guild_book(cid, reading.book);
        if first {
            self.learn_by_librarian(cid, reading.book);
            let moved = self.moved_by(cid, reading.book);
            if moved > 0 {
                let c = self.citizens.get_mut(cid).expect("live");
                c.feelings.think(ThoughtKind::Moved(moved), now);
            }
        }
    }

    fn value_at(&self, p: Pos) -> u32 {
        self.zone_at(p)
            .filter(|(_, z)| z.kind == ZoneKind::Library)
            .map_or(0, |(id, _)| self.library_value(id))
    }

    /// The colony knows what the book tells from now on. `Known` is
    /// rebuilt from this list wherever it is needed.
    fn mark_read(&mut self, book: BookId) {
        if self.people.lore.read.contains(&book) {
            return;
        }
        let before = self.colony_known().known_like(Subject::Place(0));
        self.people.lore.read.push(book);
        let after = self.colony_known().known_like(Subject::Place(0));
        for place in after.into_iter().filter(|p| !before.contains(p)) {
            if let Subject::Place(place) = place {
                self.chronicle(Happened::PlaceLearned { place, book });
            }
        }
    }

    /// The people, places and realms the colony knows only because of the
    /// books it read, each with the first book that told of it, in the
    /// order they were learned.
    pub fn learned_from_books(&self) -> Vec<(Subject, BookId)> {
        let map = &self.world_map;
        let names = Names {
            people: &self.people,
            settlements: &map.settlements,
            factions: &map.factions,
            first_king: map.first_elven_king,
            length: map.history_years,
            history_seed: map.history_seed,
        };
        let mut known = Known::of_unread(&names);
        let mut out = Vec::new();
        for &id in &self.people.lore.read {
            let Some(book) = self.people.lore.books.get(id as usize) else {
                continue;
            };
            let mut next = known.clone();
            next.learn_from_book(&names, id, book);
            for like in [Subject::Place(0), Subject::Realm(0), Subject::Person(0)] {
                let had = known.known_like(like);
                out.extend(
                    next.known_like(like)
                        .into_iter()
                        .filter(|s| !had.contains(s))
                        .map(|s| (s, id)),
                );
            }
            known = next;
        }
        out
    }
}
