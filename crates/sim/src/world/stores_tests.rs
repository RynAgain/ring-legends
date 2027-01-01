use super::stores::{BOXED_GOODS, BOXED_ITEMS, StoreBin, Stored, tile_holds};
use super::testkit::{Z, citizen, hall};
use super::{ITEMS_PER_TILE, Piece, STOCKPILE_CAPACITY, World};
use crate::{
    Area, Command, Furniture, ItemId, ItemKind, MaterialId, Pos, WorkshopKind, ZoneKind, material,
};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Stockpile on row 8 from `x0` to `x1`.
fn store(w: &mut World, x0: i32, x1: i32) {
    w.submit(Command::SetStockpile {
        area: Area::new(at(x0, 8), at(x1, 8)),
        on: true,
    });
    w.apply_pending();
}

fn want(w: &mut World, x: i32, bin: StoreBin, count: u16) {
    w.submit(Command::SetStoreBins {
        at: at(x, 8),
        bin,
        count,
    });
    w.apply_pending();
}

fn make(w: &mut World, p: Pos, kind: ItemKind) -> ItemId {
    w.make_item(p, kind, material::WOOD, 0, None)
}

fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

/// Steps until `done`, and fails when that never comes.
fn until(w: &mut World, done: impl Fn(&World) -> bool) {
    for _ in 0..6000 {
        if done(w) {
            return;
        }
        run(w, 1);
    }
    panic!("it never came");
}

/// A one-tile store at (10, 8) with a `bin` on it, and haulers about.
fn boxed(bin: StoreBin, haulers: i32) -> World {
    let mut w = hall();
    for x in 0..haulers {
        citizen(&mut w, x, 1);
    }
    store(&mut w, 10, 10);
    want(&mut w, 10, bin, 1);
    let item = make(&mut w, at(10, 8), bin.item());
    w.lift_item(item);
    assert!(w.stand_bin(item, at(10, 8)));
    w
}

fn total(w: &World, m: MaterialId) -> u32 {
    let piles = w.piles().values().filter(|p| p.material == m);
    let carried = w.citizens().iter().filter_map(|(_, c)| c.haul);
    piles.map(|p| u32::from(p.amount)).sum::<u32>()
        + carried
            .filter(|h| h.carrying && h.material == m)
            .map(|h| u32::from(h.amount))
            .sum::<u32>()
}

#[test]
fn a_tile_holds_three_times_as_much_of_what_goes_in_its_box() {
    let (wood, food) = (Stored::Goods(material::WOOD), Stored::Goods(material::FOOD));
    let (ring, chair) = (Stored::Item(ItemKind::Ring), Stored::Item(ItemKind::Chair));
    let (goods, items) = (usize::from(BOXED_GOODS), BOXED_ITEMS);
    assert_eq!(goods, 3 * usize::from(STOCKPILE_CAPACITY));
    assert_eq!(items, 3 * ITEMS_PER_TILE);
    for (bin, what, holds) in [
        (None, wood, usize::from(STOCKPILE_CAPACITY)),
        (None, food, usize::from(STOCKPILE_CAPACITY)),
        (None, ring, ITEMS_PER_TILE),
        (None, chair, ITEMS_PER_TILE),
        (Some(StoreBin::Box), wood, goods),
        (Some(StoreBin::Box), food, 0),
        (Some(StoreBin::Box), ring, items),
        (Some(StoreBin::Box), chair, 0),
        (Some(StoreBin::Barrel), food, goods),
        (Some(StoreBin::Barrel), wood, 0),
        (Some(StoreBin::Barrel), ring, 0),
    ] {
        assert_eq!(tile_holds(bin, what), holds, "{bin:?} {what:?}");
    }
    for m in [
        material::DRINK,
        material::FLOUR,
        material::SUNROOT_SEED,
        material::DIMCAP,
        material::MEAL,
    ] {
        assert_eq!(StoreBin::for_goods(m), StoreBin::Barrel, "{m:?}");
    }
    for m in [material::STONE, material::IRON_BAR, material::CLOTH] {
        assert_eq!(StoreBin::for_goods(m), StoreBin::Box, "{m:?}");
    }
}

#[test]
fn haulers_fill_a_boxed_tile_to_the_larger_amount_and_leave_the_rest() {
    for (bin, m) in [
        (StoreBin::Box, material::STONE),
        (StoreBin::Barrel, material::FOOD),
    ] {
        let mut w = boxed(bin, 4);
        for x in 20..25 {
            w.add_goods(at(x, 8), m, 30);
        }
        until(&mut w, |w| {
            w.piles()
                .get(&at(10, 8))
                .is_some_and(|p| p.amount == BOXED_GOODS)
        });
        run(&mut w, 200);
        assert_eq!(w.piles()[&at(10, 8)].amount, BOXED_GOODS);
        assert_eq!(total(&w, m), 150, "the other 30 wait");
        assert_eq!(w.store_fill([&at(10, 8)]), (120, 120));
    }
}

#[test]
fn a_box_takes_a_dozen_small_things_of_one_kind() {
    let mut w = boxed(StoreBin::Box, 4);
    for n in 0..14 {
        make(&mut w, at(20 + n % 7, 10), ItemKind::Ring);
    }
    until(&mut w, |w| !w.items_at(at(10, 8)).is_empty());
    make(&mut w, at(12, 8), ItemKind::Amulet);
    until(&mut w, |w| w.items_at(at(10, 8)).len() == BOXED_ITEMS);
    run(&mut w, 400);
    assert_eq!(w.items_at(at(10, 8)).len(), BOXED_ITEMS);
    let kinds: Vec<ItemKind> = w
        .items_at(at(10, 8))
        .iter()
        .map(|&i| w.items().get(i).unwrap().kind)
        .collect();
    assert!(kinds.iter().all(|k| *k == kinds[0]), "{kinds:?}");
}

#[test]
fn a_box_keeps_one_kind_of_goods_and_no_items_beside_them() {
    let mut w = boxed(StoreBin::Box, 2);
    w.add_goods(at(10, 8), material::STONE, 10);
    w.add_goods(at(20, 8), material::CLOTH, 10);
    w.add_goods(at(20, 9), material::FOOD, 10);
    make(&mut w, at(20, 10), ItemKind::Ring);
    run(&mut w, 400);
    assert_eq!(w.piles()[&at(10, 8)].material, material::STONE);
    assert!(w.items_at(at(10, 8)).is_empty());
    assert_eq!(w.loose_goods(), 20);
}

#[test]
fn haulers_bring_a_box_only_to_a_store_that_wants_one() {
    let mut w = hall();
    for x in 0..3 {
        citizen(&mut w, x, 1);
    }
    store(&mut w, 10, 14);
    for x in 0..3 {
        make(&mut w, at(20 + x, 4), ItemKind::Box);
    }
    run(&mut w, 600);
    assert!(w.store_bins().is_empty(), "no store asks by default");
    assert_eq!(w.store_wants(at(10, 8), StoreBin::Box), 0);

    want(&mut w, 12, StoreBin::Box, 2);
    assert_eq!(w.store_wants(at(10, 8), StoreBin::Box), 2);
    until(&mut w, |w| w.store_bins().len() == 2);
    run(&mut w, 600);
    assert_eq!(w.store_bins().len(), 2, "and no more than it asks");
    assert_eq!(w.store_wants(at(14, 8), StoreBin::Box), 2);
}

#[test]
fn the_boxed_tiles_are_filled_before_the_open_floor() {
    let mut w = hall();
    for x in 0..3 {
        citizen(&mut w, 15 + x, 1);
    }
    store(&mut w, 10, 20);
    want(&mut w, 10, StoreBin::Box, 1);
    let item = make(&mut w, at(10, 8), ItemKind::Box);
    w.lift_item(item);
    w.place_item(item, at(10, 8));
    w.lift_item(item);
    assert!(w.stand_bin(item, at(10, 8)));
    // The open tiles are nearer, and one of them is begun.
    w.add_goods(at(18, 8), material::STONE, 5);
    for x in 18..22 {
        w.add_goods(at(x, 12), material::STONE, 10);
    }
    until(&mut w, |w| w.loose_goods() == 0);
    run(&mut w, 400);
    assert_eq!(w.piles()[&at(10, 8)].amount, 45);
}

#[test]
fn no_more_boxes_are_wanted_than_the_store_has_tiles() {
    let mut w = hall();
    store(&mut w, 10, 12);
    want(&mut w, 10, StoreBin::Box, 2);
    want(&mut w, 10, StoreBin::Barrel, 9);
    assert_eq!(w.store_wants(at(11, 8), StoreBin::Box), 2);
    assert_eq!(w.store_wants(at(11, 8), StoreBin::Barrel), 1);
    want(&mut w, 11, StoreBin::Box, 0);
    assert_eq!(w.store_wants(at(11, 8), StoreBin::Box), 0);
    assert_eq!(w.store_wants(at(11, 8), StoreBin::Barrel), 1);
    w.check_invariants().unwrap();
}

/// A name, a way to lose a box, and the boxes left after it.
type Parting = (&'static str, fn(&mut World), usize);

/// The ways a full box at (10, 8) can go, each with what is left of it.
fn partings() -> [Parting; 5] {
    [
        ("told to hold none", |w| want(w, 10, StoreBin::Box, 0), 1),
        (
            "the store is given up",
            |w| {
                w.submit(Command::SetStockpile {
                    area: Area::single(at(10, 8)),
                    on: false,
                });
            },
            1,
        ),
        ("smashed", |w| w.break_bin(at(10, 8)), 0),
        (
            "dug out from under",
            |w| w.displace_goods(at(10, 8), at(11, 8)),
            1,
        ),
        (
            "burnt",
            |w| {
                w.fires.left.insert(at(10, 8), 1);
                w.burn();
            },
            0,
        ),
    ]
}

#[test]
fn what_no_longer_fits_lies_loose_and_is_hauled_again() {
    for (how, part, boxes) in partings() {
        let mut w = boxed(StoreBin::Box, 3);
        w.add_goods(at(10, 8), material::STONE, 110);
        run(&mut w, 1);
        part(&mut w);
        w.apply_pending();
        w.check_invariants().unwrap();
        assert_eq!(total(&w, material::STONE), 110, "{how}");
        assert!(w.store_bins().is_empty(), "{how}");
        assert!(w.loose_goods() >= 70, "{how}");
        let left = w.items().iter().filter(|(_, i)| i.kind == ItemKind::Box);
        assert_eq!(left.count(), boxes, "{how}");
        store(&mut w, 20, 24);
        until(&mut w, |w| w.loose_goods() == 0);
        assert_eq!(total(&w, material::STONE), 110, "{how}");
        for (p, pile) in w.piles() {
            assert!(pile.amount <= STOCKPILE_CAPACITY, "{how}: {p:?}");
        }
    }
}

#[test]
fn items_that_no_longer_fit_lie_loose_and_are_hauled_again() {
    for (how, part, _) in partings() {
        let mut w = boxed(StoreBin::Box, 3);
        for _ in 0..BOXED_ITEMS {
            make(&mut w, at(10, 8), ItemKind::Ring);
        }
        assert_eq!(w.items_at(at(10, 8)).len(), BOXED_ITEMS);
        part(&mut w);
        w.apply_pending();
        w.check_invariants().unwrap();
        let rings = |w: &World| {
            let rings = w.items().iter().filter(|(_, i)| i.kind == ItemKind::Ring);
            rings.count()
        };
        assert_eq!(rings(&w), BOXED_ITEMS, "{how}");
        store(&mut w, 20, 24);
        until(&mut w, |w| {
            let mut all = w.items().iter();
            all.all(|(_, i)| w.stockpile().contains(&i.at) && i.carrier.is_none())
        });
        assert_eq!(rings(&w), BOXED_ITEMS, "{how}");
    }
}

#[test]
fn a_tantrum_with_no_furniture_near_smashes_a_box() {
    let mut w = boxed(StoreBin::Box, 0);
    let c = citizen(&mut w, 8, 8);
    w.add_goods(at(10, 8), material::STONE, 100);
    w.tantrum(c, 1);
    assert!(w.store_bins().is_empty());
    assert_eq!(total(&w, material::STONE), 100);
    assert_eq!(w.store_wants(at(10, 8), StoreBin::Box), 1, "one is fetched");
    w.check_invariants().unwrap();
}

#[test]
fn furniture_put_on_a_boxed_tile_sets_the_box_aside() {
    let mut w = boxed(StoreBin::Box, 0);
    w.add_goods(at(10, 8), material::STONE, 100);
    w.add_site(at(10, 8), Piece::Furniture(Furniture::Bookcase));
    w.finish_site(at(10, 8));
    assert!(w.furniture.contains_key(&at(10, 8)));
    w.check_invariants().unwrap();
    assert!(!w.store_bins().contains_key(&at(10, 8)));
    assert_eq!(total(&w, material::STONE), 100);
}

/// A hall with a brewery told to brew twice and a store that wants three
/// barrels.
fn brewing(barrels: i32) -> World {
    let mut w = hall();
    for x in 0..3 {
        citizen(&mut w, x, 1);
    }
    let shop = at(30, 4);
    let piece = Furniture::Workshop(WorkshopKind::Brewery);
    w.furniture.insert(shop, piece);
    w.add_workshop(shop, piece);
    w.queue_add(shop, 0, 2);
    store(&mut w, 10, 14);
    want(&mut w, 10, StoreBin::Barrel, 3);
    for x in 0..barrels {
        make(&mut w, at(20 + x, 12), ItemKind::Barrel);
    }
    w
}

#[test]
fn barrels_the_breweries_are_to_fill_are_kept_back() {
    for (barrels, stored) in [(1, 0), (2, 0), (3, 1), (5, 3), (7, 3)] {
        let mut w = brewing(barrels);
        run(&mut w, 1500);
        assert_eq!(w.store_bins().len(), stored, "of {barrels}");
    }
}

#[test]
fn a_brewery_that_lacks_a_barrel_gets_one_back_from_a_store() {
    let mut w = brewing(5);
    until(&mut w, |w| {
        w.store_bins().len() == 3 && w.items().iter().all(|(_, i)| i.carrier.is_none())
    });
    let out: Vec<ItemId> = w
        .items()
        .iter()
        .filter(|(id, _)| !w.items_in_use().contains(id))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(out.len(), 2);
    for id in out {
        w.lift_item(id);
        w.items.remove(id);
    }
    let input = WorkshopKind::Brewery.recipes()[0].input;
    w.add_goods(at(32, 8), input, 20);
    until(&mut w, |w| w.items().iter().any(|(_, i)| i.brew > 0));
    assert!(w.store_bins().len() < 3);
}

#[test]
fn the_full_mark_and_the_reports_count_the_room_in_boxes() {
    let mut w = boxed(StoreBin::Box, 0);
    w.add_goods(at(10, 8), material::STONE, 60);
    assert_eq!(w.store_fill([&at(10, 8)]), (60, 120));
    store(&mut w, 11, 11);
    assert_eq!(w.store_fill([&at(10, 8), &at(11, 8)]), (60, 160));
}

#[test]
fn a_store_keeps_its_wish_when_it_is_cut_in_two_and_loses_what_is_cut_off() {
    let mut w = hall();
    store(&mut w, 10, 14);
    want(&mut w, 10, StoreBin::Box, 5);
    w.submit(Command::SetStockpile {
        area: Area::single(at(12, 8)),
        on: false,
    });
    w.apply_pending();
    assert_eq!(w.store_wants(at(10, 8), StoreBin::Box), 2);
    assert_eq!(w.store_wants(at(14, 8), StoreBin::Box), 2);
    assert_eq!(w.store_wants(at(12, 8), StoreBin::Box), 0);
}

#[test]
fn a_world_with_stores_saved_by_89_loads_unchanged() {
    let mut w = hall();
    citizen(&mut w, 1, 1);
    store(&mut w, 10, 14);
    w.add_goods(at(10, 8), material::STONE, 30);
    w.add_goods(at(20, 8), material::FOOD, 30);
    make(&mut w, at(11, 8), ItemKind::Barrel);
    run(&mut w, 50);
    let (before, piles) = (w.state_hash(), w.piles().clone());
    let saves = [89, 90, 91, 92, 93].map(|version| w.save_bytes_as(version));
    for _ in 0..300 {
        w.step();
    }
    for bytes in saves {
        let mut old = World::load_bytes(&bytes).expect("an old save loads");
        assert_eq!(old.state_hash(), before);
        assert_eq!(old.stockpile(), w.stockpile());
        assert_eq!(old.piles(), &piles);
        assert_eq!(old.store_wants(at(10, 8), StoreBin::Box), 0);
        for _ in 0..300 {
            old.step();
        }
        assert_eq!(old.state_hash(), w.state_hash());
    }
}

#[test]
fn coins_lie_in_a_box_but_a_vault_comes_before_it() {
    let mut w = boxed(StoreBin::Box, 3);
    store(&mut w, 20, 21);
    w.set_zone(Area::new(at(20, 8), at(21, 8)), Some(ZoneKind::Vault));
    let coins = w.strike(material::SILVER_COINS);
    let held = |w: &World, x| w.piles().get(&at(x, 8)).map_or(0, |p| p.amount);
    w.add_goods(at(9, 6), coins, 40);
    until(&mut w, |w| held(w, 20) + held(w, 21) == 40);
    assert_eq!(held(&w, 10), 0);

    w.add_goods(at(9, 6), coins, 120);
    until(&mut w, |w| held(w, 10) + held(w, 20) + held(w, 21) == 160);
    assert_eq!((held(&w, 10), held(&w, 20), held(&w, 21)), (80, 40, 40));

    want(&mut w, 20, StoreBin::Box, 1);
    make(&mut w, at(22, 6), ItemKind::Box);
    until(&mut w, |w| held(w, 20) + held(w, 21) == 160);
    assert_eq!(held(&w, 10), 0, "they move into the vault's box");
}

#[test]
fn boxes_and_wishes_are_saved() {
    let mut w = boxed(StoreBin::Barrel, 2);
    store(&mut w, 11, 13);
    want(&mut w, 10, StoreBin::Box, 2);
    w.add_goods(at(10, 8), material::FOOD, 90);
    make(&mut w, at(20, 8), ItemKind::Box);
    run(&mut w, 30);
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.store_bins(), w.store_bins());
    assert_eq!(back.store_wants(at(10, 8), StoreBin::Box), 2);
    for _ in 0..300 {
        back.step();
        w.step();
    }
    assert_eq!(back.state_hash(), w.state_hash());
}

#[test]
fn the_auto_fort_makes_no_boxes_and_counts_no_barrel_in_a_store() {
    let w = boxed(StoreBin::Barrel, 0);
    assert_eq!(w.barrels_about(), 0);
    assert!(w.free_items_by_region().is_empty());
}
