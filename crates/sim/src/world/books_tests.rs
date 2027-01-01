use super::*;
use crate::world::testkit::{Z, citizen, hall};
use crate::{Area, Command, Folk, Furniture, Knowledge, Labors, WorkshopKind, WriteKind, ZoneKind};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn book(w: &mut World, p: Pos, medium: Medium, quality: Quality) -> (BookId, ItemId) {
    let item = w.write_book(
        p,
        "Notes".into(),
        None,
        medium,
        Folk::Men,
        vec![Knowledge::Lore(0)],
    );
    let i = w.items.get_mut(item).expect("live");
    i.quality = quality;
    (i.book.expect("a book"), item)
}

/// `n` ticks with water of `depth` standing on `p` and nowhere else.
fn under(w: &mut World, p: Pos, depth: u8, n: u64) {
    for _ in 0..n {
        w.fluid.depth.clear();
        w.fluid.depth.insert(p, depth);
        w.step();
    }
    w.fluid.depth.clear();
}

fn quality(w: &World, item: ItemId) -> Quality {
    w.items.get(item).expect("still there").quality
}

/// Ticks until the book is dry, lying where it is.
fn dries(w: &mut World, book: BookId) -> u64 {
    let from = w.tick;
    while w.book_wet(book) {
        w.step();
        assert!(w.tick - from < RUIN_TICKS, "never dries");
    }
    w.tick - from
}

#[test]
fn a_soaked_book_dries_in_some_days_and_comes_to_no_harm() {
    let mut w = hall();
    let p = at(10, 5);
    let (b, item) = book(&mut w, p, Medium::Scroll, Quality::Fine);
    under(&mut w, p, 3, HARM_TICKS / 2);
    assert!(w.book_wet(b));
    w.fluid.depth.insert(p, 3);
    assert_eq!(w.wetness(b), Some(Wetness::Wet));
    w.fluid.depth.clear();
    assert_eq!(w.wetness(b), Some(Wetness::Drying));
    let took = dries(&mut w, b);
    assert!(took.abs_diff(DRY_TICKS) <= 2 * SOAK_PERIOD, "{took}");
    assert_eq!(w.wetness(b), None);
    assert_eq!(quality(&w, item), Quality::Fine);
}

#[test]
fn a_book_is_drawn_anew_when_it_gets_wet_and_when_it_is_dry() {
    let mut w = hall();
    let p = at(10, 5);
    let (b, _) = book(&mut w, p, Medium::Scroll, Quality::Fine);
    let dry = w.goods_version();
    under(&mut w, p, 3, 2 * SOAK_PERIOD);
    assert!(w.book_wet(b));
    assert_eq!(w.goods_version(), dry + 1, "once, not at each look");
    dries(&mut w, b);
    assert_eq!(w.goods_version(), dry + 2);
}

#[test]
fn a_long_soaking_costs_one_step_and_never_below_plain() {
    let mut w = hall();
    let p = at(10, 5);
    let (b, fine) = book(&mut w, p, Medium::Scroll, Quality::Fine);
    let (_, plain) = book(&mut w, p, Medium::Codex, Quality::Plain);
    under(&mut w, p, 3, HARM_TICKS * 3);
    assert_eq!(quality(&w, fine), Quality::Good, "one step for one soaking");
    dries(&mut w, b);
    under(&mut w, p, 3, HARM_TICKS * 3);
    assert_eq!(quality(&w, fine), Quality::Plain, "and one for the next");
    assert_eq!(quality(&w, plain), Quality::Plain);
}

#[test]
fn ten_days_under_ruin_paper_and_leave_stone() {
    let mut w = hall();
    let p = at(10, 5);
    let (paper, _) = book(&mut w, p, Medium::Scroll, Quality::Fine);
    let (slab, stone) = book(&mut w, p, Medium::Slab, Quality::Fine);
    // In two soakings: the days count together.
    under(&mut w, p, 7, RUIN_TICKS / 2);
    dries(&mut w, paper);
    under(&mut w, p, 7, RUIN_TICKS / 2 - 2 * SOAK_PERIOD);
    assert!(!w.people.lore.books[paper as usize].destroyed);
    under(&mut w, p, 7, 4 * SOAK_PERIOD);
    assert!(w.people.lore.books[paper as usize].destroyed);
    assert_eq!(w.people.lore.lost, vec![(paper, LossReason::Flood)]);
    assert!(!w.book_wet(slab));
    assert_eq!(quality(&w, stone), Quality::Fine);
    assert!(w.book_state.soaked.is_empty());
}

#[test]
fn warmth_dries_a_book_faster_and_damp_slower() {
    let mut w = hall();
    let p = at(10, 5);
    w.run_heat();
    w.heat.chunks.fill(WARM as i16 - 1);
    assert_eq!(w.drying_speed(p), USUAL);
    w.fluid.depth.insert(at(11, 5), 1);
    assert_eq!(w.drying_speed(p), SLOW);
    w.heat.chunks.fill(WARM as i16);
    assert_eq!(w.drying_speed(p), USUAL);
    w.fluid.depth.clear();
    assert_eq!(w.drying_speed(p), FAST);
    w.heat.chunks.fill(0);
    let open = Pos::new(10, 5, w.map.size().2 - 1);
    assert_eq!(w.drying_speed(open), FAST, "in the sun");
}

#[test]
fn a_wet_book_is_neither_read_nor_copied_until_it_is_dry() {
    let mut w = hall();
    let shelf = at(10, 5);
    w.apply(Command::SetZone {
        area: Area::new(at(9, 4), at(12, 7)),
        zone: Some(ZoneKind::Library),
    });
    w.furniture.insert(shelf, Furniture::Bookcase);
    let (b, _) = book(&mut w, shelf, Medium::Scroll, Quality::Plain);
    let cid = citizen(&mut w, 20, 5);
    let c = w.citizens.get_mut(cid).expect("live");
    c.skills
        .set_level(crate::skills::labor_index(Labors::CRAFTING), 3);
    w.tick = crate::READ_EVERY;
    w.book_state.soaked.insert(
        b,
        Soak {
            left: u32::MAX,
            under: 0,
            total: 0,
        },
    );
    let begins = |w: &mut World| {
        (0..40).any(|_| {
            w.tick += 1;
            w.assign_readings();
            w.citizens.get(cid).expect("live").reading.is_some()
        })
    };
    assert!(!begins(&mut w), "nobody reads a wet book");
    let known = w.colony_known();
    for kind in [WriteKind::Copy(b), WriteKind::Translate(b, Folk::Men)] {
        assert!(w.book_for(&known, cid, kind).is_none());
    }
    let bench = at(25, 5);
    w.add_workshop(bench, Furniture::Workshop(WorkshopKind::Scriptorium));
    w.queue_write(bench, WriteKind::Copy(b), Medium::Scroll);
    assert_eq!(w.write_blocker(bench), Some("The book is wet"));
    w.book_state.soaked.clear();
    assert!(begins(&mut w), "dry, it is read");
    assert!(w.book_for(&known, cid, WriteKind::Copy(b)).is_some());
    assert_ne!(w.write_blocker(bench), Some("The book is wet"));
    let reading = w.citizens.get(cid).expect("live").reading.expect("began");
    w.citizens.get_mut(cid).expect("live").pos = reading.at;
    w.book_state.soaked.insert(
        b,
        Soak {
            left: 1,
            under: 0,
            total: 0,
        },
    );
    w.work_reading(cid);
    let c = w.citizens.get(cid).expect("live");
    assert!(c.reading.is_none() && !c.had_read.contains(&b));
}

#[test]
fn haulers_bring_a_book_out_of_water_they_can_wade() {
    for (depth, comes) in [(WADE, true), (WADE + 1, false)] {
        let mut w = hall();
        let (p, dry) = (at(10, 5), at(20, 5));
        w.apply(Command::SetStockpile {
            area: Area::new(p, p),
            on: true,
        });
        w.apply(Command::SetStockpile {
            area: Area::new(dry, dry),
            on: true,
        });
        let (b, item) = book(&mut w, p, Medium::Scroll, Quality::Plain);
        citizen(&mut w, 15, 5);
        under(&mut w, p, depth, DAY_TICKS / 2);
        let lies = w.items.get(item).expect("live").at;
        assert_eq!(lies, if comes { dry } else { p }, "depth {depth}");
        assert_eq!(w.wetness(b).is_some(), !comes, "out before it soaked");
        assert_eq!(w.items_consistent(), Ok(()));
    }
}

#[test]
fn a_wet_book_keeps_its_state_through_a_save() {
    let mut w = hall();
    let p = at(10, 5);
    let (b, _) = book(&mut w, p, Medium::Scroll, Quality::Fine);
    under(&mut w, p, 3, HARM_TICKS * 2);
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.book_state.soaked, w.book_state.soaked);
    assert!(back.book_state.graded);
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(dries(&mut back, b), dries(&mut w, b));
    assert_eq!(back.state_hash(), w.state_hash());
}
