//! Gate fame: engraving stone with a record the colony knows.

use sim::{Area, Command, Map, Pos, Shape, Tile, World, material};

const Z: i32 = 5;
const ENGRAVE_TICKS: u32 = 40;

fn room() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.set(Pos::new(6, 1, Z), Tile::new(material::WOOD, Shape::Floor));
    map.set(Pos::new(7, 2, Z), Tile::new(material::AIR, Shape::Open));
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 2, Z),
    });
    for (at, m) in [
        (Pos::new(7, 0, Z), material::FOOD),
        (Pos::new(7, 4, Z), material::DRINK),
    ] {
        w.submit(Command::AddGoods {
            at,
            material: m,
            amount: 200,
        });
    }
    w.step();
    w
}

fn mark(w: &mut World, p: Pos, on: bool) {
    w.submit(Command::MarkEngrave {
        area: Area::new(p, p),
        on,
    });
    w.step();
}

#[test]
fn only_natural_stone_walls_and_floors_can_be_marked_and_a_mark_can_be_lifted() {
    let mut w = room();
    let stone = Pos::new(2, 2, Z);
    let wood = Pos::new(6, 1, Z);
    let air = Pos::new(7, 2, Z);
    for p in [wood, air] {
        mark(&mut w, p, true);
        assert!(!w.engrave_marks().contains(&p), "{p:?}");
    }
    mark(&mut w, stone, true);
    assert!(w.engrave_marks().contains(&stone));
    mark(&mut w, stone, false);
    assert!(w.engrave_marks().is_empty());
}

#[test]
fn a_crafter_cuts_a_short_ascii_record_and_the_tile_takes_no_second_mark() {
    let mut w = room();
    let at = Pos::new(3, 2, Z);
    mark(&mut w, at, true);
    for _ in 0..ENGRAVE_TICKS * 4 + 200 {
        w.step();
        if w.engraving(at).is_some() {
            break;
        }
    }
    let e = w.engraving(at).expect("engraved");
    assert!(!e.subject.is_empty() && e.subject.chars().count() <= 72);
    assert!(e.subject.is_ascii(), "{}", e.subject);
    assert!(w.engrave_marks().is_empty(), "the order is spent");
    mark(&mut w, at, true);
    assert!(w.engrave_marks().is_empty(), "one engraving a tile");
    let before = w.engraving(at).unwrap().subject.clone();
    for _ in 0..200 {
        w.step();
    }
    assert_eq!(w.engraving(at).unwrap().subject, before);
}

#[test]
fn unmarking_drops_the_engraver_and_the_order_goes_unfinished() {
    let mut w = room();
    let at = Pos::new(4, 2, Z);
    mark(&mut w, at, true);
    for _ in 0..10 {
        w.step();
    }
    mark(&mut w, at, false);
    for _ in 0..ENGRAVE_TICKS * 3 {
        w.step();
    }
    assert!(w.engraving(at).is_none());
}

#[test]
fn engravings_and_marks_are_saved_and_hashed() {
    let mut w = room();
    let done = Pos::new(3, 2, Z);
    mark(&mut w, done, true);
    for _ in 0..ENGRAVE_TICKS * 4 + 200 {
        w.step();
        if w.engraving(done).is_some() {
            break;
        }
    }
    let h = w.state_hash();
    let later = Pos::new(5, 3, Z);
    mark(&mut w, later, true);
    assert_ne!(h, w.state_hash(), "a mark is in the hash");
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), w.state_hash());
    assert_eq!(
        loaded.engraving(done).map(|e| e.subject.clone()),
        w.engraving(done).map(|e| e.subject.clone())
    );
    assert!(loaded.engrave_marks().contains(&later));
}
