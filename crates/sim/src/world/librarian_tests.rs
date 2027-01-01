use super::super::World;
use super::super::testkit::{citizen, folk, hall};
use super::super::{ItemId, ItemKind, Need, ZoneKind};
use crate::{Area, Command, Event, Folk, Furniture, Knowledge, Labors, Medium, Pos, Post};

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
