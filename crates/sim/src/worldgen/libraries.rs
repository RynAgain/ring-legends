//! The books of the world's towns, written once the history is told, from
//! that history. A town the history ruined keeps a ruined library: some of
//! its books rotted where they lay.

use crate::atlas::{Atlas, hash};
use crate::book::HISTORY_BOOK_ENTRIES;
use crate::history::{Happened, Subject};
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
    for place in 0..atlas.settlements.len() as SettlementId {
        let ruin = atlas.people.lore.ruins.iter().find(|r| r.place == place);
        let ruined = ruin.is_some();
        let realm = ruin.map_or(atlas.settlements[usize::from(place)].faction, |r| r.was);
        let town = atlas.settlements[usize::from(place)].kind == SettlementKind::Town;
        if !town && !ruined {
            continue;
        }
        let mut rng = Rng::mixed(hash(atlas.history_seed, LIBRARY_SALT, i64::from(place), 0));
        let most = rng.range_i32(i32::from(ruined), MOST_BOOKS + 1);
        let mut kinds = [Kind::Annals, Kind::Realm, Kind::Map];
        shuffle(&mut kinds, &mut rng);
        let mut books = Vec::new();
        for &kind in kinds.iter().take(most as usize) {
            if let Some(mut book) = book_of(atlas, &mut rng, place, realm, kind) {
                book.destroyed = ruined && rng.chance(ROTTED);
                books.push(add_book(atlas, book));
            }
        }
        if !books.is_empty() {
            atlas.people.lore.libraries.push(Library { place, books });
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
    let id = (books.len() - 1) as crate::BookId;
    let year = atlas.people.year;
    let what = Happened::BookWritten {
        book: id,
        author: None,
    };
    atlas.people.history.push(year, what);
    id
}

fn book_of(
    atlas: &Atlas,
    rng: &mut Rng,
    place: SettlementId,
    realm: FactionId,
    kind: Kind,
) -> Option<Book> {
    let faction = &atlas.factions[usize::from(realm)];
    let name = &atlas.settlements[usize::from(place)].name;
    let (title, medium, contents) = match kind {
        Kind::Annals => (
            format!("Annals of {name}"),
            Medium::Slab,
            history_of(atlas, |s| matches!(*s, Subject::Place(p) if p == place)),
        ),
        Kind::Realm => (
            format!("A History of {}", faction.name),
            Medium::Codex,
            history_of(atlas, |s| realm_subject(atlas, s, realm)),
        ),
        Kind::Map => {
            let others: Vec<SettlementId> = faction
                .towns
                .iter()
                .copied()
                .filter(|&t| t != place)
                .collect();
            if others.is_empty() {
                return None;
            }
            let town = others[rng.range_i32(0, others.len() as i32) as usize];
            let there = &atlas.settlements[usize::from(town)].name;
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
    Some(Book {
        title,
        author: None,
        medium,
        language: faction.folk,
        contents,
        destroyed: false,
        copy_of: None,
        drift: Vec::new(),
    })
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
fn history_of(atlas: &Atlas, wanted: impl Fn(&Subject) -> bool) -> Vec<Knowledge> {
    let all: Vec<u32> = atlas
        .people
        .history
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| e.what.subjects().iter().any(&wanted))
        .map(|(i, _)| i as u32)
        .collect();
    let from = all.len().saturating_sub(HISTORY_BOOK_ENTRIES);
    all[from..].iter().map(|&i| Knowledge::History(i)).collect()
}
