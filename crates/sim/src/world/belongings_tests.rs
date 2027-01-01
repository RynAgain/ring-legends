use super::super::clothes::{ARRIVAL_SPARES, CLOTHES_DAYS, REPLACE_AT, TATTERED_AT};
use super::super::testkit::{Z, folk, hall};
use super::*;
use crate::{Area, Event, Need, ZoneKind, material as m};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A bedroom from (x, 10) to (x + 3, 12) of the first of `who`, shared by
/// the rest, with a bed at (x, 10) and `pieces` in the row below.
fn bedroom(w: &mut World, x: i32, who: &[CitizenId], pieces: &[Furniture]) -> ZoneId {
    w.set_zone(Area::new(at(x, 10), at(x + 3, 12)), Some(ZoneKind::Bedroom));
    let (id, _) = w.zone_at(at(x, 10)).unwrap();
    let z = w.zones.get_mut(id).unwrap();
    z.owner = who.first().copied();
    z.shared = who.iter().skip(1).copied().collect();
    w.place_furniture(Area::single(at(x, 10)), Furniture::Bed);
    for (i, &f) in pieces.iter().enumerate() {
        w.put_made_for_tests(at(x + i as i32, 11), f, m::WOOD);
    }
    id
}

fn wakes(w: &mut World, cid: CitizenId, p: Pos) {
    w.citizens.get_mut(cid).unwrap().pos = p;
    w.events.clear();
    w.events.push(Event::NeedMet {
        citizen: cid,
        need: Need::Sleep,
    });
    w.update_mood();
    w.events.clear();
}

#[test]
fn each_in_a_shared_room_has_their_own_chest_and_fewer_are_shared() {
    use Furniture::{Chest, Wardrobe};
    let mut w = hall();
    let who = folk(&mut w, 4);
    let [a, b, c, d] = [who[0].0, who[1].0, who[2].0, who[3].0];
    bedroom(&mut w, 10, &[a, b, c], &[Chest, Chest, Wardrobe]);
    assert_eq!(w.own_piece(a, Chest), Some(at(10, 11)));
    assert_eq!(w.own_piece(b, Chest), Some(at(11, 11)));
    assert_eq!(w.own_piece(c, Chest), Some(at(10, 11)));
    assert_eq!(w.own_piece(d, Chest), None);
    assert_eq!(w.piece_owners(at(10, 11)), [a, c]);
    assert_eq!(w.piece_owners(at(11, 11)), [b]);
    assert_eq!(w.piece_owners(at(12, 11)), [a, b, c]);
    assert!(w.piece_owners(at(10, 10)).is_empty(), "a bed is no chest");
    w.put_made_for_tests(at(30, 3), Chest, m::STONE);
    assert!(w.piece_owners(at(30, 3)).is_empty(), "in no room");
}

#[test]
fn with_a_wardrobe_they_change_on_waking_at_home() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    for c in [a, b] {
        w.dress_for_site(c);
        w.citizens.get_mut(c).unwrap().clothes = REPLACE_AT + 1;
    }
    bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    assert!(w.hangs_clothes(a) && !w.hangs_clothes(b));
    w.wear_clothes();
    assert_eq!(w.clothes_left(b), CLOTHES_DAYS, "from the pack, as ever");
    assert_eq!(w.clothes_left(a), REPLACE_AT, "not until they are home");
    wakes(&mut w, a, at(30, 3));
    assert_eq!(w.clothes_left(a), REPLACE_AT, "not where they slept rough");
    wakes(&mut w, a, at(10, 10));
    assert_eq!(w.clothes_left(a), CLOTHES_DAYS);
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1);
    wakes(&mut w, a, at(10, 10));
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1, "no need yet");
}

#[test]
fn nobody_goes_ragged_for_being_kept_from_their_wardrobe() {
    let mut w = hall();
    let a = folk(&mut w, 1)[0].0;
    w.dress_for_site(a);
    w.citizens.get_mut(a).unwrap().clothes = REPLACE_AT;
    bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    for _ in 0..REPLACE_AT {
        w.wear_clothes();
        assert!(w.clothes_left(a) > TATTERED_AT);
    }
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1);
}

#[test]
fn spare_clothes_survive_the_wardrobe_and_the_room() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    w.dress_for_site(a);
    let room = bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    assert!(w.hangs_clothes(a));
    w.zones.get_mut(room).unwrap().owner = Some(b);
    assert!(!w.hangs_clothes(a));
    assert_eq!((w.pack_sets(a), w.pack_sets(b)), (ARRIVAL_SPARES, 0));
    w.zones.get_mut(room).unwrap().owner = Some(a);
    w.drop_furniture(at(10, 11));
    assert!(!w.hangs_clothes(a));
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES);
}
