use super::*;
use crate::world::testkit::{Z, citizen, hall};
use crate::world::wealth::item_value;
use crate::{
    Area, Command, Folk, LossReason, MAX_LEVEL, Medium, Pos, WealthSource, WorkshopKind, WriteKind,
    YEAR_TICKS, Zone, ZoneKind, material as m,
};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn write(w: &mut World, p: Pos, by: Option<PersonId>, tells: Vec<Knowledge>) -> ItemId {
    w.write_book(p, "Notes".into(), by, Medium::Codex, Folk::Men, tells)
}

fn rate(w: &mut World, item: ItemId, quality: Quality) {
    w.items.get_mut(item).expect("live").quality = quality;
}

/// A hall with a library zone and `n` books of `quality` by a known hand in
/// its bookcases, each telling something of its own.
fn stocked(n: usize, quality: Quality) -> (World, crate::ZoneId) {
    let mut w = hall();
    w.apply(Command::SetZone {
        area: Area::new(at(2, 2), at(22, 6)),
        zone: Some(ZoneKind::Library),
    });
    for i in 0..n {
        let p = at(3 + (i / 10) as i32, 3);
        w.furniture.insert(p, Furniture::Bookcase);
        let item = write(&mut w, p, Some(0), vec![Knowledge::History(i as u32)]);
        rate(&mut w, item, quality);
    }
    let (zone, _) = w.zone_at(at(3, 3)).expect("a library");
    (w, zone)
}

fn room(w: &World, zone: crate::ZoneId) -> &Zone {
    w.zones.get(zone).expect("live")
}

#[test]
fn a_better_hand_writes_better_books() {
    let sum = |level: u8| -> u32 {
        let mut w = hall();
        (0..200)
            .map(|_| {
                let item = write(&mut w, at(5, 5), None, Vec::new());
                w.grade_book(item, level, None);
                w.items.get(item).expect("live").quality as u32
            })
            .sum()
    };
    let (poor, great) = (sum(0), sum(MAX_LEVEL));
    assert_eq!(poor, sum(0), "the same hand in the same world");
    assert!(great > poor * 5 / 4, "{poor} {great}");
}

#[test]
fn each_masterwork_goes_into_the_history() {
    let mut w = hall();
    let mut best = 0;
    for _ in 0..60 {
        let item = write(&mut w, at(5, 5), Some(0), Vec::new());
        w.grade_book(item, MAX_LEVEL, Some(0));
        best += usize::from(w.items.get(item).expect("live").quality == Quality::Masterwork);
    }
    let made = Happened::MasterworkMade {
        maker: 0,
        kind: ItemKind::Book,
    };
    let entries = w.people.history.entries();
    assert!(best > 0);
    assert_eq!(entries.iter().filter(|e| e.what == made).count(), best);
}

#[test]
fn the_wide_worlds_books_stay_plain_in_a_world_from_before() {
    for graded in [true, false] {
        let mut w = hall();
        w.book_state.graded = graded;
        let mut better = 0;
        for _ in 0..40 {
            let item = write(&mut w, at(5, 5), None, Vec::new());
            w.grade_wide_book(item);
            better += usize::from(w.items.get(item).expect("live").quality > Quality::Plain);
        }
        assert_eq!(better > 0, graded);
    }
}

#[test]
fn a_scribes_copies_have_a_quality_of_their_own() {
    let mut w = hall();
    let (medium, tells) = (Medium::Scroll, vec![Knowledge::Lore(0)]);
    let first = w.write_book(at(3, 3), "Notes".into(), None, medium, Folk::Men, tells);
    let book = w.items.get(first).expect("live").book.expect("a book");
    let bench = at(25, 5);
    w.furniture
        .insert(bench, Furniture::Workshop(WorkshopKind::Scriptorium));
    w.add_workshop(bench, Furniture::Workshop(WorkshopKind::Scriptorium));
    let cid = citizen(&mut w, 24, 5);
    let c = w.citizens.get_mut(cid).expect("live");
    for labor in [crate::Labors::WRITING, crate::Labors::CRAFTING] {
        c.skills
            .set_level(crate::skills::labor_index(labor), MAX_LEVEL);
    }
    w.add_goods(at(26, 7), m::PAPER, 30);
    w.add_goods(at(27, 7), m::INK, 30);
    for _ in 0..8 {
        w.queue_write(bench, WriteKind::Copy(book), Medium::Scroll);
    }
    for _ in 0..3 * YEAR_TICKS {
        w.step();
        if w.workshops[&bench].writes.is_empty() {
            break;
        }
    }
    let made: Vec<Quality> = (w.items.iter())
        .filter(|(id, i)| i.book.is_some() && *id != first)
        .map(|(_, i)| i.quality)
        .collect();
    assert_eq!(made.len(), 8);
    assert!(made.iter().any(|&q| q > Quality::Plain), "{made:?}");
}

#[test]
fn a_book_is_worth_more_for_each_thing_that_makes_it_dear() {
    let mut w = hall();
    let p = at(5, 5);
    w.furniture.insert(p, Furniture::Bookcase);
    let tells = [
        Vec::new(),
        vec![Knowledge::Lore(1)],
        vec![Knowledge::Map(0)],
        vec![Knowledge::History(0)],
        vec![Knowledge::Arcane(0)],
    ];
    let by_subject = tells.map(|t| {
        let item = write(&mut w, p, None, t);
        w.book_worth(item)
    });
    assert!(by_subject.is_sorted() && by_subject[0] < by_subject[4]);
    assert_eq!(by_subject, [10, 15, 17, 20, 35]);

    let item = write(&mut w, p, Some(7), vec![Knowledge::Lore(2)]);
    let known = w.book_worth(item);
    assert_eq!(known, 17, "a named writer");
    w.chronicle(Happened::KeeperNamed { person: 7 });
    w.note_books();
    assert_eq!(w.book_worth(item), 25, "a famous one");
    w.people.year += 60;
    assert_eq!(w.book_worth(item), 31, "sixty years on");
    w.people.year += 600;
    assert_eq!(w.book_worth(item), 35, "age counts up to a limit");
    let by_quality = Quality::ALL.map(|q| {
        rate(&mut w, item, q);
        w.book_worth(item)
    });
    assert_eq!(by_quality, [35, 52, 77, 112, 175]);

    let book = w.items.get(item).expect("live").book.expect("a book");
    let copy = w.copy_book(p, book, None, u8::MAX).expect("copied");
    assert_eq!(w.book_worth(item), 150, "no longer the only one");
    let copied = w.items.get(copy).expect("live").book.expect("a book");
    w.lose_book(copied, LossReason::Fire);
    assert_eq!(w.book_worth(item), 175, "the only one again");
    w.furniture.remove(&p);
    assert_eq!(w.book_worth(item), 87, "half out of a bookcase");
}

#[test]
fn a_book_counts_once_in_each_sum() {
    let (w, zone) = stocked(30, Quality::Good);
    let books = w.library_books(zone);
    let sum: u32 = books.iter().map(|b| b.1).sum();
    assert_eq!((books.len(), w.library_value(zone)), (30, sum));
    assert_eq!(w.wealth(), u64::from(sum), "in a room, and still once");
    assert_eq!(w.wealth_sources(), [(WealthSource::Books, u64::from(sum))]);
    let bare = {
        let (mut w, zone) = stocked(0, Quality::Good);
        for x in 3..6 {
            w.furniture.insert(at(x, 3), Furniture::Bookcase);
        }
        w.room_value(room(&w, zone))
    };
    assert_eq!(w.room_value(room(&w, zone)), bare + sum / ROOM_SHARE);
}

#[test]
fn worth_is_the_same_after_a_load() {
    let (mut w, zone) = stocked(12, Quality::Fine);
    w.chronicle(Happened::KeeperNamed { person: 0 });
    w.people.year += 9;
    w.step();
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.library_books(zone), w.library_books(zone));
    assert_eq!(back.wealth(), w.wealth());
}

/// Prints the tables of the design page; the asserts are what they show.
#[test]
fn a_great_library_helps_and_carries_no_rank_alone() {
    const VILLAGE: u64 = 6000;
    println!("books  quality     worth  reading  room");
    for quality in Quality::ALL {
        for (i, n) in [5, 20, 60, 100, 150].into_iter().enumerate() {
            let (w, zone) = stocked(n, quality);
            let value = w.library_value(zone);
            let cheer = crate::world::library::read_cheer(value);
            let room = w.room_value(room(&w, zone));
            println!("{n:5}  {quality:10?}  {value:5}  {cheer:7}  {room:4}");
            if quality == Quality::Good {
                assert_eq!(cheer, [2, 3, 4, 4, 5][i]);
                if n == 100 {
                    let worth = w.wealth();
                    assert!((VILLAGE / 4..VILLAGE * 2 / 3).contains(&worth), "{worth}");
                }
            }
        }
    }
    for (name, material) in [("iron", m::IRON_BAR), ("gold", m::GOLD)] {
        for q in [Quality::Good, Quality::Masterwork] {
            println!("{name} thing, {q:?}: {}", item_value(material, q));
        }
    }
}
