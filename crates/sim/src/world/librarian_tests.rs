use super::super::World;
use super::super::testkit::{citizen, folk, hall};
use crate::{Command, Event, Pos, Post};

const LIBRARIAN: Post = Post::Librarian;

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
