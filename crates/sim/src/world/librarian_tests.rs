use super::super::World;
use super::super::testkit::{citizen, folk, hall};
use super::super::{ItemId, ItemKind, Need, ZoneKind};
use crate::{
    Area, Command, Event, Folk, Furniture, Knowledge, Labors, Medium, Pos, Post, WorkshopKind,
    WriteKind,
};

const LIBRARIAN: Post = Post::Librarian;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, 5)
}

fn book(w: &mut World, p: Pos) -> ItemId {
    let words = vec![Knowledge::Lore(0)];
    w.write_book(p, "Notes".into(), None, Medium::Codex, Folk::Men, words)
}

/// A hall with a bookcase in a library at 10, 2, one in no room at 20, 2
/// and a stockpile, and a librarian at 2, 2 who holds no labor.
fn staffed() -> (World, super::CitizenId) {
    let mut w = hall();
    for x in [10, 20] {
        w.furniture.insert(at(x, 2), Furniture::Bookcase);
    }
    w.submit(Command::SetZone {
        area: Area::new(at(9, 1), at(11, 3)),
        zone: Some(ZoneKind::Library),
    });
    w.apply_pending();
    w.stockpile.insert(at(30, 2));
    let cid = citizen(&mut w, 2, 2);
    w.citizens.get_mut(cid).expect("live").labors = Labors::NONE;
    w.appoint(LIBRARIAN, cid);
    (w, cid)
}

fn bound(w: &World, cid: super::CitizenId) -> Option<(ItemId, Pos)> {
    let carry = w.citizens.get(cid).expect("live").carry?;
    Some((carry.item, carry.to))
}

#[test]
fn the_librarian_is_named_and_sent_off_like_the_others() {
    let mut w = hall();
    let a = citizen(&mut w, 2, 2);
    let b = citizen(&mut w, 3, 2);
    assert_eq!(w.holder(LIBRARIAN), None);
    let name = |post, citizen| Command::Appoint { post, citizen };
    w.submit(name(LIBRARIAN, a));
    w.submit(name(Post::Bookkeeper, b));
    w.apply_pending();
    assert_eq!(w.holder(LIBRARIAN), Some(a));
    assert_eq!(w.post_of(a), Some(LIBRARIAN));
    w.submit(name(LIBRARIAN, b));
    w.apply_pending();
    assert_eq!(w.holder(LIBRARIAN), Some(b));
    assert_eq!(w.holder(Post::Bookkeeper), None, "one post each");
    assert_eq!(w.check_invariants(), Ok(()));
    w.submit(Command::Dismiss { post: LIBRARIAN });
    w.apply_pending();
    assert_eq!(w.holder(LIBRARIAN), None);
}

#[test]
fn the_post_falls_empty_when_the_librarian_is_gone() {
    let mut w = hall();
    let a = citizen(&mut w, 2, 2);
    w.appoint(LIBRARIAN, a);
    w.events.clear();
    w.kill(a, crate::Death::OldAge);
    w.clear_lost_posts();
    assert_eq!(w.holder(LIBRARIAN), None);
    let empty = Event::PostEmpty { post: LIBRARIAN };
    assert_eq!(w.events.iter().filter(|e| **e == empty).count(), 1);
}

#[test]
fn a_child_is_not_named() {
    let mut w = hall();
    let (a, person) = folk(&mut w, 1)[0];
    w.people.year = w.people.get(person).born + 8;
    w.appoint(LIBRARIAN, a);
    assert_eq!(w.holder(LIBRARIAN), None);
}

#[test]
fn a_librarian_survives_a_save_and_older_ones_have_none() {
    let mut w = hall();
    let a = citizen(&mut w, 2, 2);
    for version in [89, 96, 97, 98, 99] {
        let old = World::load_bytes(&w.save_bytes_as(version)).expect("an old save loads");
        assert_eq!(old.state_hash(), w.state_hash(), "version {version}");
        assert!(old.librarian.orders);
    }
    w.appoint(LIBRARIAN, a);
    let b = citizen(&mut w, 3, 2);
    w.appoint(Post::Broker, b);
    w.librarian.orders = false;
    let order = super::WriteOrder {
        kind: crate::WriteKind::Copy(3),
        medium: crate::Medium::Codex,
    };
    w.librarian.order = Some((Pos::new(4, 4, 5), order));
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.holder(LIBRARIAN), Some(a));
    assert!(!back.librarian.orders);
    assert_eq!(back.librarian.order, w.librarian.order);
}

#[test]
fn the_librarian_takes_loose_books_to_a_library_before_any_hauler() {
    let (mut w, cid) = staffed();
    let loose = book(&mut w, at(3, 10));
    let hauler = citizen(&mut w, 4, 10);
    w.assign_work();
    assert_eq!(bound(&w, cid), Some((loose, at(10, 2))));
    assert_eq!(bound(&w, hauler), None);
    for _ in 0..300 {
        w.step();
    }
    assert!(w.items_at(at(10, 2)).contains(&loose));
    assert_eq!(bound(&w, cid), None, "a shelved book is left alone");
}

#[test]
fn with_the_post_empty_the_hauler_takes_it() {
    let (mut w, cid) = staffed();
    w.dismiss(LIBRARIAN);
    let loose = book(&mut w, at(3, 10));
    let hauler = citizen(&mut w, 4, 10);
    w.assign_work();
    assert_eq!(bound(&w, cid), None);
    assert_eq!(bound(&w, hauler), Some((loose, at(10, 2))));
}

#[test]
fn the_librarian_carries_to_library_shelves_and_nothing_but_books() {
    let (mut w, cid) = staffed();
    w.furniture.remove(&at(10, 2));
    book(&mut w, at(3, 10));
    w.lay_item_for_tests(ItemKind::Chair, crate::material::WOOD, at(5, 10));
    w.assign_librarian();
    assert_eq!(bound(&w, cid), None);
}

#[test]
fn wet_books_come_first_and_only_from_where_one_can_wade() {
    let (mut w, cid) = staffed();
    book(&mut w, at(3, 3));
    let wet = book(&mut w, at(12, 12));
    w.fluid.depth.insert(at(12, 12), 5);
    w.assign_librarian();
    assert_ne!(bound(&w, cid).expect("the loose one").0, wet, "too deep");
    w.drop_carry(cid);
    w.fluid.depth.insert(at(12, 12), 4);
    w.assign_librarian();
    assert_eq!(bound(&w, cid).expect("sent").0, wet);
}

#[test]
fn needs_alerts_and_raiders_come_before_books() {
    let (mut w, cid) = staffed();
    book(&mut w, at(3, 10));
    let needs = |w: &mut World, need, n| w.citizens.get_mut(cid).expect("live").needs.set(need, n);
    for need in [Need::Hunger, Need::Sleep] {
        needs(&mut w, need, need.def().seek);
        assert_eq!(w.free_librarian(), None, "{need:?}");
        needs(&mut w, need, 0);
    }
    assert_eq!(w.free_librarian(), Some(cid));
    let raider = w.raiders.insert(super::super::raid::Raider {
        pos: at(5, 2),
        person: 0,
        band: 77,
        body: crate::Body::default(),
        gear: Vec::new(),
        ammo: 0,
        path: Vec::new(),
        move_cooldown: 0,
        loot: None,
        leaving: false,
    });
    assert_eq!(w.free_librarian(), None, "a raider");
    w.raiders.remove(raider);
    w.submit(Command::AddBurrow);
    w.apply_pending();
    w.raise_alert(0, false);
    assert!(w.sheltered(cid));
    assert_eq!(w.free_librarian(), None, "the alert");
}

#[test]
fn books_come_before_the_librarians_own_work() {
    let (mut w, cid) = staffed();
    let c = w.citizens.get_mut(cid).expect("live");
    c.labors = Labors::MINING;
    w.equip(cid, ItemKind::Pick);
    w.submit(Command::Designate {
        area: Area::single(at(2, 16)),
        order: crate::DigOrder::new(crate::DigKind::Floor),
    });
    w.apply_pending();
    let loose = book(&mut w, at(3, 10));
    w.assign_work();
    assert_eq!(bound(&w, cid).map(|b| b.0), Some(loose));
    assert!(w.citizens.get(cid).expect("live").job.is_none());
    w.drop_carry(cid);
    w.dismiss(LIBRARIAN);
    w.assign_work();
    assert!(w.citizens.get(cid).expect("live").job.is_some());
}

fn skilled(w: &mut World, x: i32, labors: &[Labors]) -> super::CitizenId {
    let cid = citizen(w, x, 9);
    let c = w.citizens.get_mut(cid).expect("live");
    for &labor in labors {
        c.skills.set_level(crate::skills::labor_index(labor), 20);
    }
    cid
}

const BENCH: (i32, i32) = (25, 5);

/// A librarian, a scribe, and a scriptorium with `n` times what a codex
/// takes beside it.
fn scriptorium(n: u16) -> World {
    use crate::material::{BINDING, INK, PAPER};
    let (mut w, _) = staffed();
    let shop = Furniture::Workshop(WorkshopKind::Scriptorium);
    w.furniture.insert(at(BENCH.0, BENCH.1), shop);
    w.add_workshop(at(BENCH.0, BENCH.1), shop);
    skilled(&mut w, 24, &[Labors::WRITING, Labors::CRAFTING]);
    for (y, goods, each) in [(10, PAPER, 2), (11, INK, 1), (12, BINDING, 1)] {
        w.add_goods(at(26, y), goods, n * each);
    }
    w
}

fn old(w: &mut World, language: Folk, tells: u32) -> crate::BookId {
    let words = vec![Knowledge::History(tells)];
    let item = w.write_book(
        at(10, 2),
        "Old".into(),
        None,
        Medium::Codex,
        language,
        words,
    );
    w.items.get(item).expect("live").book.expect("a book")
}

fn writes(w: &World) -> Vec<WriteKind> {
    let shop = &w.workshops[&at(BENCH.0, BENCH.1)];
    shop.writes.iter().map(|o| o.kind).collect()
}

fn lone(w: &World) -> Option<WriteKind> {
    w.find_library_order().map(|(_, o)| o.kind)
}

#[test]
fn the_only_book_of_its_kind_gets_one_copy() {
    let mut w = scriptorium(6);
    let b = old(&mut w, Folk::Men, 0);
    w.run_library_orders();
    assert_eq!(writes(&w), [WriteKind::Copy(b)]);
    w.run_library_orders();
    assert_eq!(writes(&w).len(), 1, "one at a time");
    for _ in 0..3000 {
        w.step();
    }
    let lore = &w.people.lore.books;
    let copies = lore.iter().filter(|c| c.copy_of.is_some()).count();
    assert_eq!(copies, 1);
    assert_eq!((w.librarian.order, writes(&w).len()), (None, 0));
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn a_cheap_book_a_twin_and_one_with_a_copy_here_are_left() {
    let mut w = scriptorium(6);
    book(&mut w, at(10, 2));
    assert_eq!(lone(&w), None, "worth too little");
    let b = old(&mut w, Folk::Men, 0);
    assert_eq!(lone(&w), Some(WriteKind::Copy(b)));
    w.copy_book(at(10, 2), b, None, 20);
    // A slip of the pen makes it tell another tale.
    w.people.lore.books.last_mut().expect("the copy").contents = vec![Knowledge::History(1)];
    w.book_state.notes = Default::default();
    w.note_books();
    assert!(!w.book_copied(b));
    assert_eq!(lone(&w), None, "a copy with slips is one too");
}

#[test]
fn no_order_without_the_post_the_switch_or_enough_to_spare() {
    let mut w = scriptorium(1);
    old(&mut w, Folk::Men, 0);
    assert_eq!(lone(&w), None, "what there is makes one book");
    let mut w = scriptorium(6);
    old(&mut w, Folk::Men, 0);
    w.submit(Command::SetLibraryOrders { on: false });
    w.apply_pending();
    w.run_library_orders();
    assert_eq!(writes(&w), []);
    w.librarian.orders = true;
    let held = w.librarian.holder.take();
    w.run_library_orders();
    assert_eq!(writes(&w), [], "no librarian");
    w.librarian.holder = held;
    w.run_library_orders();
    assert_eq!(writes(&w).len(), 1);
    w.librarian.orders = false;
    w.run_library_orders();
    assert_eq!(writes(&w), [], "turned off");
}

#[test]
fn the_players_orders_go_before_the_librarians() {
    let bench = at(BENCH.0, BENCH.1);
    let mut w = scriptorium(6);
    let b = old(&mut w, Folk::Men, 0);
    w.queue_write(bench, WriteKind::Lore, Medium::Codex);
    w.run_library_orders();
    assert_eq!(writes(&w), [WriteKind::Lore], "the queue is not empty");
    w.clear_writes(bench);
    w.run_library_orders();
    w.assign_writers();
    assert!(w.workshops[&bench].worker.is_some());
    w.queue_write(bench, WriteKind::Lore, Medium::Codex);
    assert_eq!(writes(&w), [WriteKind::Lore], "even one begun gives way");
    assert_eq!(w.workshops[&bench].worker, None);
    w.clear_writes(bench);
    w.run_library_orders();
    assert_eq!(writes(&w), [WriteKind::Copy(b)]);
    w.queue_add(bench, 0, 3);
    w.run_library_orders();
    assert_eq!(writes(&w), [], "and so for paper");
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn an_order_nobody_can_write_any_more_is_dropped() {
    let mut w = scriptorium(6);
    let b = old(&mut w, Folk::Men, 0);
    w.run_library_orders();
    assert_eq!(writes(&w).len(), 1);
    w.lose_book(b, crate::LossReason::Fire);
    w.run_library_orders();
    assert_eq!((writes(&w).len(), w.librarian.order), (0, None));
}

#[test]
fn a_book_few_here_read_is_put_in_the_tongue_most_read() {
    let mut w = scriptorium(6);
    let b = old(&mut w, Folk::Elf, 0);
    w.copy_book(at(10, 2), b, None, 20);
    assert_eq!(lone(&w), None, "nobody reads both tongues");
    let scribe = w.citizens.iter().map(|(id, _)| id).last().expect("one");
    for x in 0..3 {
        citizen(&mut w, x, 14);
    }
    let c = w.citizens.get_mut(scribe).expect("live");
    c.languages.push(Folk::Elf);
    let wanted = WriteKind::Translate(b, Folk::Men);
    assert_eq!(lone(&w), Some(wanted));
    w.translate_book(at(10, 2), b, Folk::Men, "Old (in Men)".into(), None, 20);
    assert_eq!(lone(&w), None, "once is enough");
}

#[test]
fn a_book_half_the_fort_reads_is_not_translated() {
    let mut w = scriptorium(6);
    let b = old(&mut w, Folk::Elf, 0);
    w.copy_book(at(10, 2), b, None, 20);
    let scribe = w.citizens.iter().map(|(id, _)| id).last().expect("one");
    let c = w.citizens.get_mut(scribe).expect("live");
    c.languages.push(Folk::Elf);
    assert_eq!(lone(&w), None);
}

fn skill_of_librarian(w: &mut World, cid: super::CitizenId, writing: u8, wits: u8) {
    let c = w.citizens.get_mut(cid).expect("live");
    c.skills
        .set_level(crate::skills::labor_index(Labors::WRITING), writing);
    c.mind.set_for_tests(crate::Attribute::Wits, wits);
}

/// Reads `book` to the end where they stand.
fn read(w: &mut World, cid: super::CitizenId, book: crate::BookId) {
    let c = w.citizens.get_mut(cid).expect("live");
    let at = c.pos;
    c.reading = Some(crate::Reading { at, book, left: 1 });
    w.work_reading(cid);
}

#[test]
fn readers_learn_more_with_a_better_librarian() {
    let (mut w, cid) = staffed();
    let mut given = Vec::new();
    for (writing, wits) in [(0, 1), (10, 10), (20, 20)] {
        skill_of_librarian(&mut w, cid, writing, wits);
        given.push(w.reading_help());
    }
    assert_eq!(given, [5, 20, 35]);
    let craft = book(&mut w, at(3, 10));
    let craft = w.items.get(craft).expect("live").book.expect("one");
    let tale = old(&mut w, Folk::Men, 0);
    let mining = |w: &World, cid| w.citizens.get(cid).expect("live").skills;
    let reader = citizen(&mut w, 14, 2);
    let start = mining(&w, reader);
    read(&mut w, reader, craft);
    let mut expected = start;
    (0..35).for_each(|_| expected.practice(Labors::MINING));
    assert_eq!(mining(&w, reader), expected, "35 ticks of work");
    read(&mut w, reader, craft);
    assert_eq!(mining(&w, reader), expected, "only the first time");
    read(&mut w, reader, tale);
    (0..35).for_each(|_| expected.practice(Labors::WRITING));
    assert_eq!(
        mining(&w, reader),
        expected,
        "another book helps them write"
    );
    let other = citizen(&mut w, 15, 2);
    w.dismiss(LIBRARIAN);
    let start = mining(&w, other);
    read(&mut w, other, craft);
    assert_eq!(mining(&w, other), start, "nothing without a librarian");
}

#[test]
fn no_librarian_makes_a_master() {
    let mut skills = crate::Skills::default();
    skills.study(Labors::MINING, 35, 12);
    assert!(skills.level(Labors::MINING) <= 2, "one book");
    skills.study(Labors::MINING, 100_000, 12);
    assert_eq!(skills.level(Labors::MINING), 12);
    skills.set_level(0, 15);
    let master = skills;
    skills.study(Labors::MINING, 1000, 12);
    assert_eq!(skills, master);
}

#[test]
fn scholars_are_asked_for_books_not_here() {
    let (mut w, _) = staffed();
    let here = old(&mut w, Folk::Men, 0);
    w.copy_book(at(10, 2), here, None, 20);
    let there = w.people.lore.books.len() as crate::BookId;
    let mut far = w.people.lore.books[here as usize].clone();
    far.copy_of = None;
    w.people.lore.books.push(far);
    let town = vec![here, here + 1, there];
    assert_eq!(w.new_to_the_library(town.clone()), [there]);
    assert_eq!(
        w.new_to_the_library(vec![here + 1]),
        [here + 1],
        "nothing newer"
    );
    w.dismiss(LIBRARIAN);
    assert_eq!(w.new_to_the_library(town.clone()), town);
}
