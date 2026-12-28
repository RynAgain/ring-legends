//! The books of the world's towns, made once the history is told, from
//! that history. A town the history ruined keeps a ruined library: some of
//! its books rotted where they lay. Each book is dated to a year after the
//! town stood and after the newest record it holds, and before the end of
//! the history.

use crate::atlas::{Atlas, hash};
use crate::book::HISTORY_BOOK_ENTRIES;
use crate::history::{Entry, Happened, Subject};
use crate::lore::Library;
use crate::settlement::{FactionId, SettlementId, SettlementKind};
use crate::{Book, Knowledge, Medium, Rng};

const LIBRARY_SALT: u64 = 77;
/// Most books a town keeps.
const MOST_BOOKS: i32 = 3;
/// Odds that a book of a ruined library rotted.
const ROTTED: f32 = 0.4;

#[derive(Clone, Copy)]
enum Kind {
    Annals,
    Realm,
    Map,
}

/// Gives every town its library. Each town's books are the same for the
/// same history and seed.
pub(crate) fn write_libraries(atlas: &mut Atlas) {
    let last = atlas.people.year;
    let mut written = Vec::new();
    for place in 0..atlas.settlements.len() as SettlementId {
        let ruin = atlas.people.lore.ruins.iter().find(|r| r.place == place);
        let ruined = ruin.is_some();
        let realm = ruin.map_or(atlas.settlements[usize::from(place)].faction, |r| r.was);
        let town = atlas.settlements[usize::from(place)].kind == SettlementKind::Town;
        if !town && !ruined {
            continue;
        }
        // A ruin's books were written before it fell; a town still standing
        // (even one rebuilt on a ruin) writes up to the last year.
        let until = if town {
            last
        } else {
            atlas
                .people
                .lore
                .ruins
                .iter()
                .filter(|r| r.place == place)
                .map(|r| r.since)
                .max()
                .unwrap_or(last)
        };
        let mut rng = Rng::mixed(hash(atlas.history_seed, LIBRARY_SALT, i64::from(place), 0));
        let most = rng.range_i32(i32::from(ruined), MOST_BOOKS + 1);
        let mut kinds = [Kind::Annals, Kind::Realm, Kind::Map];
        shuffle(&mut kinds, &mut rng);
        let mut books = Vec::new();
        for &kind in kinds.iter().take(most as usize) {
            if let Some((mut book, earliest)) = book_of(atlas, &mut rng, place, realm, kind, until)
            {
                book.destroyed = ruined && rng.chance(ROTTED);
                let year = rng.range_i32(earliest, until.max(earliest) + 1);
                books.push(add_book(atlas, book));
                written.push(Entry {
                    year,
                    what: Happened::BookWritten {
                        book: *books.last().unwrap(),
                        author: None,
                    },
                });
            }
        }
        if !books.is_empty() {
            atlas.people.lore.libraries.push(Library { place, books });
        }
    }
    written.sort_by_key(|e| e.year);
    let moved = atlas.people.history.insert_dated(written);
    for book in &mut atlas.people.lore.books {
        for k in &mut book.contents {
            if let Knowledge::History(i) = k {
                *i = moved[*i as usize];
            }
        }
    }
}

fn shuffle(kinds: &mut [Kind], rng: &mut Rng) {
    for i in (1..kinds.len()).rev() {
        kinds.swap(i, rng.range_i32(0, i as i32 + 1) as usize);
    }
}

fn add_book(atlas: &mut Atlas, book: Book) -> crate::BookId {
    let books = &mut atlas.people.lore.books;
    books.push(book);
    (books.len() - 1) as crate::BookId
}

fn book_of(
    atlas: &Atlas,
    rng: &mut Rng,
    place: SettlementId,
    realm: FactionId,
    kind: Kind,
    until: i32,
) -> Option<(Book, i32)> {
    let faction = &atlas.factions[usize::from(realm)];
    let name = &atlas.settlements[usize::from(place)].name;
    let mut earliest = stood_since(atlas, place);
    let (title, medium, contents) = match kind {
        Kind::Annals => (
            format!("Annals of {name}"),
            Medium::Slab,
            history_of(
                atlas,
                until,
                |s| matches!(*s, Subject::Place(p) if p == place),
            ),
        ),
        Kind::Realm => (
            format!("A History of {}", faction.name),
            Medium::Codex,
            history_of(atlas, until, |s| realm_subject(atlas, s, realm)),
        ),
        Kind::Map => {
            let others: Vec<SettlementId> = faction
                .towns
                .iter()
                .copied()
                .filter(|&t| t != place && stood_since(atlas, t) <= until)
                .collect();
            if others.is_empty() {
                return None;
            }
            let town = others[rng.range_i32(0, others.len() as i32) as usize];
            let there = &atlas.settlements[usize::from(town)].name;
            earliest = earliest.max(stood_since(atlas, town));
            (
                format!("Map of {there}"),
                Medium::Scroll,
                vec![Knowledge::Map(town)],
            )
        }
    };
    if contents.is_empty() {
        return None;
    }
    let entries = atlas.people.history.entries();
    for k in &contents {
        if let Knowledge::History(i) = *k {
            earliest = earliest.max(entries[i as usize].year);
        }
    }
    let book = Book {
        title,
        author: None,
        medium,
        language: faction.folk,
        contents,
        destroyed: false,
        copy_of: None,
        drift: Vec::new(),
        taught_level: 0,
    };
    Some((book, earliest))
}

/// The year the first record of `place` was made: it stood from then on.
fn stood_since(atlas: &Atlas, place: SettlementId) -> i32 {
    let at = Subject::Place(place);
    let mut entries = atlas.people.history.entries().iter();
    entries
        .find(|e| e.what.subjects().contains(&at))
        .map_or(0, |e| e.year)
}

fn realm_subject(atlas: &Atlas, s: &Subject, realm: FactionId) -> bool {
    match *s {
        Subject::Realm(f) => f == realm,
        Subject::Place(p) => atlas.settlements[usize::from(p)].faction == realm,
        _ => false,
    }
}

/// The latest entries of the history that name something `wanted` likes,
/// as many as one book holds.
fn history_of(atlas: &Atlas, until: i32, wanted: impl Fn(&Subject) -> bool) -> Vec<Knowledge> {
    let all: Vec<u32> = atlas
        .people
        .history
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| e.year <= until && e.what.subjects().iter().any(&wanted))
        .map(|(i, _)| i as u32)
        .collect();
    let from = all.len().saturating_sub(HISTORY_BOOK_ENTRIES);
    all[from..].iter().map(|&i| Knowledge::History(i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ATLAS_SIZES;

    fn world(seed: u64) -> Atlas {
        Atlas::generate_with(seed, seed + 9, ATLAS_SIZES[0], 125)
    }

    fn written(atlas: &Atlas, book: crate::BookId) -> i32 {
        let entries = atlas.people.history.entries();
        let mut years = entries.iter().filter_map(|e| match e.what {
            Happened::BookWritten { book: b, .. } if b == book => Some(e.year),
            _ => None,
        });
        let year = years.next().expect("every book is in the history");
        assert!(years.next().is_none(), "book {book} written twice");
        year
    }

    #[test]
    fn books_of_one_world_are_written_across_its_years() {
        for seed in 1..=3 {
            let atlas = world(seed);
            let years: std::collections::BTreeSet<i32> = (0..atlas.people.lore.books.len())
                .map(|b| written(&atlas, b as u32))
                .collect();
            assert!(years.len() >= 5, "seed {seed}: only {years:?}");
            assert!(
                years.iter().any(|&y| y < atlas.people.year - 20),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn no_book_is_older_than_its_town_or_newer_than_the_history() {
        for seed in 1..=3 {
            let atlas = world(seed);
            for lib in &atlas.people.lore.libraries {
                for &id in &lib.books {
                    let year = written(&atlas, id);
                    assert!(year >= stood_since(&atlas, lib.place), "seed {seed}");
                    assert!((0..=atlas.people.year).contains(&year), "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn a_book_is_not_dated_before_what_it_records_or_maps() {
        for seed in 1..=3 {
            let atlas = world(seed);
            let entries = atlas.people.history.entries();
            for (id, book) in atlas.people.lore.books.iter().enumerate() {
                let year = written(&atlas, id as u32);
                for k in &book.contents {
                    match *k {
                        Knowledge::History(i) => {
                            assert!(
                                entries[i as usize].year <= year,
                                "seed {seed} {}",
                                book.title
                            )
                        }
                        Knowledge::Map(t) => assert!(stood_since(&atlas, t) <= year),
                        _ => {}
                    }
                }
            }
        }
    }

    #[test]
    fn a_ruined_library_holds_nothing_written_after_its_town_fell() {
        let mut ruined = 0;
        for seed in 1..=6 {
            let atlas = world(seed);
            let entries = atlas.people.history.entries();
            for lib in &atlas.people.lore.libraries {
                if atlas.settlements[usize::from(lib.place)].kind == SettlementKind::Town {
                    continue;
                }
                let fell = atlas
                    .people
                    .lore
                    .ruins
                    .iter()
                    .filter(|r| r.place == lib.place)
                    .map(|r| r.since)
                    .max()
                    .expect("a library off a town is a ruin's");
                ruined += 1;
                for &id in &lib.books {
                    assert!(written(&atlas, id) <= fell, "seed {seed}");
                    for k in &atlas.people.lore.books[id as usize].contents {
                        match *k {
                            Knowledge::History(i) => {
                                assert!(entries[i as usize].year <= fell, "seed {seed}")
                            }
                            Knowledge::Map(t) => assert!(stood_since(&atlas, t) <= fell),
                            _ => {}
                        }
                    }
                }
            }
        }
        assert!(ruined > 0, "no ruined library to check");
    }

    #[test]
    fn the_history_stays_in_year_order_and_books_keep_their_records() {
        let atlas = world(2);
        let entries = atlas.people.history.entries();
        assert!(entries.windows(2).all(|w| w[0].year <= w[1].year));
        for book in &atlas.people.lore.books {
            for k in &book.contents {
                if let Knowledge::History(i) = *k {
                    let subjects = entries[i as usize].what.subjects();
                    let town = book.title.rsplit(' ').next().unwrap_or("");
                    assert!(
                        subjects.iter().any(|s| match *s {
                            Subject::Place(p) =>
                                atlas.settlements[usize::from(p)].name.ends_with(town)
                                    || book.title.starts_with("A History"),
                            Subject::Realm(_) => true,
                            _ => false,
                        }),
                        "{} points at the wrong record",
                        book.title
                    );
                }
            }
        }
    }

    fn wrote_until(atlas: &Atlas, place: SettlementId) -> i32 {
        if atlas.settlements[usize::from(place)].kind == SettlementKind::Town {
            return atlas.people.year;
        }
        atlas
            .people
            .lore
            .ruins
            .iter()
            .filter(|r| r.place == place)
            .map(|r| r.since)
            .max()
            .expect("a library off a town is a ruin's")
    }

    fn first_record(atlas: &Atlas, place: SettlementId) -> Option<i32> {
        let at = Subject::Place(place);
        let entries = atlas.people.history.entries();
        entries
            .iter()
            .filter(|e| e.what.subjects().contains(&at))
            .map(|e| e.year)
            .min()
    }

    #[test]
    fn a_town_stood_from_the_year_of_its_first_record() {
        let mut seen = 0;
        for seed in 1..=3 {
            let atlas = world(seed);
            for place in 0..atlas.settlements.len() as SettlementId {
                match first_record(&atlas, place) {
                    Some(year) => {
                        seen += 1;
                        assert_eq!(stood_since(&atlas, place), year, "seed {seed}");
                    }
                    None => assert_eq!(stood_since(&atlas, place), 0, "seed {seed}"),
                }
            }
        }
        assert!(seen > 0);
        let atlas = world(1);
        let late = (0..atlas.settlements.len() as SettlementId)
            .filter_map(|p| first_record(&atlas, p))
            .any(|y| y > 1);
        assert!(late, "some town is first recorded after year 1");
    }

    /// The earliest year a book could be dated: the town stood, and every
    /// record and map in it was made.
    fn not_before(atlas: &Atlas, place: SettlementId, book: &Book) -> i32 {
        let entries = atlas.people.history.entries();
        let mut year = first_record(atlas, place).unwrap_or(0);
        for k in &book.contents {
            match *k {
                Knowledge::History(i) => year = year.max(entries[i as usize].year),
                Knowledge::Map(t) => year = year.max(first_record(atlas, t).unwrap_or(0)),
                _ => {}
            }
        }
        year
    }

    #[test]
    fn a_book_is_dated_up_to_its_librarys_last_year_and_no_later() {
        let mut last_year = 0;
        for seed in 1..=3 {
            let atlas = world(seed);
            for lib in &atlas.people.lore.libraries {
                let until = wrote_until(&atlas, lib.place);
                for &id in &lib.books {
                    let book = &atlas.people.lore.books[id as usize];
                    let year = written(&atlas, id);
                    assert!(year <= until, "seed {seed}: {year} after {until}");
                    // Only a book with room before `until` shows it is reachable.
                    if not_before(&atlas, lib.place, book) < until {
                        last_year += usize::from(year == until);
                    }
                }
            }
        }
        assert!(last_year > 0, "no book dated in its library's last year");
    }

    #[test]
    fn a_map_shows_another_town_that_stood_by_its_librarys_last_year() {
        let mut maps = 0;
        let mut ruined_maps = 0;
        for seed in 1..=10 {
            let atlas = world(seed);
            for lib in &atlas.people.lore.libraries {
                let until = wrote_until(&atlas, lib.place);
                for &id in &lib.books {
                    for k in &atlas.people.lore.books[id as usize].contents {
                        let Knowledge::Map(t) = *k else { continue };
                        maps += 1;
                        ruined_maps += usize::from(until < atlas.people.year);
                        assert_ne!(t, lib.place, "seed {seed}: a map of its own town");
                        let first = first_record(&atlas, t).unwrap_or(0);
                        assert!(first <= until, "seed {seed}: {first} after {until}");
                        assert!(first <= written(&atlas, id), "seed {seed}");
                    }
                }
            }
        }
        assert!(
            maps > 0 && ruined_maps > 0,
            "{maps} maps, {ruined_maps} ruined"
        );
    }

    #[test]
    fn worldgen_books_have_no_author_to_outlive() {
        let atlas = world(1);
        assert!(atlas.people.lore.books.iter().all(|b| b.author.is_none()));
    }
}
