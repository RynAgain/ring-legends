use super::super::craft::WorkshopKind;
use super::super::testkit::{Z, citizen, hall};
use super::*;
use crate::{Area, Command, Map, Piece, Shape, Tile, material};

const SHOP: Pos = Pos::new(10, 8, Z);
/// The far corner of what a shop there reaches, one level down.
const PIT: Pos = Pos::new(12, 10, Z - 1);
const PAIRS: [[WorkshopKind; 2]; 2] = [
    [WorkshopKind::MagmaForge, WorkshopKind::Forge],
    [WorkshopKind::MagmaSmelter, WorkshopKind::Smelter],
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A floor with an empty pit at each of `pits`, and nobody on it.
fn floor(pits: &[Pos]) -> World {
    let mut map = Map::new(3, 2, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 1..30 {
        for x in 1..46 {
            map.set(at(x, y), Tile::new(material::STONE, Shape::Floor));
        }
    }
    for &p in pits {
        map.set(p, Tile::new(material::STONE, Shape::Floor));
        map.set(p.up(), Tile::new(material::STONE, Shape::Open));
    }
    map.reveal_from([at(2, 2)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w
}

fn pour(w: &mut World, p: Pos, on: bool) {
    let area = Area::single(p);
    w.submit(Command::Debug(crate::DebugAction::Magma { area, on }));
    w.apply_pending();
}

fn place(w: &mut World, p: Pos, kind: WorkshopKind) -> bool {
    w.place_furniture(Area::single(p), Furniture::Workshop(kind));
    w.workshops.contains_key(&p)
}

/// A lit shop of `kind` with a crafter and plenty of copper, ore and iron.
fn lit(kind: WorkshopKind) -> World {
    let mut w = floor(&[PIT]);
    pour(&mut w, PIT, true);
    assert!(place(&mut w, SHOP, kind));
    for (x, m) in [
        (3, material::IRON_BAR),
        (4, material::IRON_ORE),
        (5, material::MEAL),
    ] {
        w.add_goods(at(x, 2), m, 60);
    }
    w.add_goods(at(6, 2), material::DRINK, 60);
    citizen(&mut w, 8, 2);
    w
}

/// Ticks until an order is done, out of `max`.
fn done_in(w: &mut World, max: u64) -> Option<u64> {
    let made = |e: &crate::Event| {
        matches!(
            e,
            crate::Event::ItemMade { .. } | crate::Event::Crafted { .. }
        )
    };
    (1..=max).find(|_| {
        w.step();
        w.events().iter().any(made)
    })
}

#[test]
fn a_magma_shop_goes_only_where_magma_is_in_reach() {
    for [kind, plain] in PAIRS {
        let mut w = floor(&[PIT]);
        let mut cell = crate::Cell::at(0, 0, 0);
        cell.furniture = Some(Furniture::Workshop(kind));
        let stamp = crate::Stamp::new("one", [cell]).unwrap();
        let why = Some("Needs magma in reach");
        assert_eq!(w.plan_stamp(&stamp, SHOP).refused_at(SHOP), why);
        assert_eq!(floor_lit().plan_stamp(&stamp, SHOP).refused(), []);
        assert_eq!(w.bench_misfit(SHOP, kind), Some("Needs magma in reach"));
        assert_eq!(w.bench_misfit(SHOP, plain), None);
        let bench = Piece::Furniture(Furniture::Workshop(kind));
        w.plan(Area::single(SHOP), bench);
        assert!(w.sites.is_empty(), "no plan without magma");
        assert!(!place(&mut w, SHOP, kind));

        pour(&mut w, PIT, true);
        assert_eq!(w.bench_misfit(SHOP, kind), None);
        let far = SHOP.offset(-1, 0, 0);
        assert_eq!(w.bench_misfit(far, kind), Some("Needs magma in reach"));
        w.plan(Area::single(SHOP), bench);
        assert!(w.sites.contains_key(&SHOP));
        assert!(place(&mut floor_lit(), SHOP, kind));
    }
}

fn floor_lit() -> World {
    let mut w = floor(&[PIT]);
    pour(&mut w, PIT, true);
    w
}

#[test]
fn a_magma_shop_takes_the_very_orders_of_the_ordinary_one() {
    for [kind, plain] in PAIRS {
        assert_eq!(kind.recipes(), plain.recipes());
        assert_eq!(kind.recipes().as_ptr(), plain.recipes().as_ptr());
        assert_eq!(kind.base_recipes(), plain.base_recipes());
        assert_eq!(kind.labor(), plain.labor());
        assert_eq!(kind.footprint(SHOP), plain.footprint(SHOP));
        assert_eq!(kind.order_metals(), plain.order_metals());
    }
}

#[test]
fn a_magma_shop_is_of_stone_and_metal_never_of_wood() {
    for kind in PAIRS.map(|p| p[0]) {
        let parts = Piece::Furniture(Furniture::Workshop(kind)).cost();
        assert!(parts.iter().any(|p| p.materials == [material::METAL]));
        for part in parts {
            let takes = |m| part.materials.iter().any(|&k| material::matches(k, m));
            for m in [material::WOOD, material::OAK, material::PLANKS] {
                assert!(!takes(m), "{kind:?} of {m}");
            }
        }
    }
}

#[test]
fn a_magma_shop_works_as_fast_as_an_ordinary_one_by_magma_and_no_faster() {
    for pair in PAIRS {
        let [magma, plain] = pair.map(|kind| {
            let mut w = lit(kind);
            w.queue_add(SHOP, 0, 1);
            let cid = w.citizens.iter().next().expect("one").0;
            let ticks = w.bench_ticks(cid, SHOP);
            (ticks, done_in(&mut w, 3000).expect("made"))
        });
        assert_eq!(magma, plain, "{pair:?}");
        let mut w = lit(pair[1]);
        let cid = w.citizens.iter().next().expect("one").0;
        let hot = w.bench_ticks(cid, SHOP);
        pour(&mut w, PIT, false);
        assert_eq!(hot, w.bench_ticks(cid, SHOP).div_ceil(2), "twice as fast");
    }
}

#[test]
fn an_older_world_loads_with_every_shop_it_had() {
    let old = WorkshopKind::ALL.len() - 2;
    for (i, kind) in WorkshopKind::ALL.into_iter().enumerate() {
        assert_eq!(kind as usize, i, "{kind:?} keeps its number in a save");
        assert_eq!(kind.needs_magma(), i >= old, "the new ones come last");
    }
    let mut w = hall();
    for (i, kind) in WorkshopKind::ALL[..old].iter().enumerate() {
        let i = i as i32;
        assert!(place(&mut w, at(2 + i % 9 * 4, 2 + i / 9 * 5), *kind));
    }
    assert_eq!(w.workshops.len(), old);
    for version in [89, 96, 97, crate::SAVE_VERSION] {
        let loaded = World::load_bytes(&w.save_bytes_as(version)).expect("loads");
        assert_eq!(loaded.workshops, w.workshops, "save {version}");
        assert_eq!(loaded.state_hash(), w.state_hash());
    }
    for kind in PAIRS.map(|p| p[0]) {
        let mut w = lit(kind);
        w.queue_add(SHOP, 0, 3);
        let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(loaded.workshops, w.workshops);
        assert_eq!(loaded.state_hash(), w.state_hash());
    }
}

/// Chances in 100 of each quality at `level`, from plain to masterwork.
fn shares(level: u8) -> [usize; 5] {
    use crate::Quality::*;
    let rolled: Vec<_> = (0..100)
        .map(|roll| crate::Quality::from_roll(crate::skills::shift_roll(roll, level)))
        .collect();
    [Plain, Good, Fine, Superior, Masterwork].map(|q| rolled.iter().filter(|&&r| r == q).count())
}

#[test]
fn a_magma_forge_lifts_the_work_a_little_and_syluvel_a_little_more() {
    let magma = |level, stuff| shares(level + WorkshopKind::MagmaForge.lift(stuff));
    let (iron, syluvel) = (material::IRON_BAR, material::SYLUVEL);
    println!("skill  ordinary  magma  magma syluvel");
    for level in [0, 10, 20] {
        println!(
            "{level} {:?} {:?} {:?}",
            shares(level),
            magma(level, iron),
            magma(level, syluvel)
        );
    }
    assert_eq!(shares(0), [50, 25, 14, 8, 3]);
    assert_eq!(magma(0, iron), [47, 25, 14, 8, 6]);
    assert_eq!(magma(0, syluvel), [45, 25, 14, 8, 8]);
    assert_eq!(magma(20, iron), [27, 25, 14, 8, 26]);
    assert_eq!(magma(20, syluvel), [25, 25, 14, 8, 28]);
    // No better than a smith a few levels further on.
    assert_eq!(magma(10, iron), shares(13));
    assert_eq!(magma(10, syluvel), shares(15));
    for kind in WorkshopKind::ALL {
        let lifts = kind == WorkshopKind::MagmaForge;
        assert_eq!(kind.lift(iron) > 0, lifts, "{kind:?}");
    }
}

#[test]
fn the_same_roll_comes_out_better_at_a_magma_forge() {
    let made = |kind: WorkshopKind, stuff| -> Vec<crate::Quality> {
        let mut w = lit(kind);
        let recipe = kind.recipes()[0];
        (0..400)
            .map(|tick| {
                w.tick = tick;
                let best = crate::Quality::Masterwork;
                w.deliver_of(SHOP, recipe, stuff, (10, 0), None, best);
                w.items.iter().map(|(_, i)| i.quality).last().expect("one")
            })
            .collect()
    };
    for stuff in [material::IRON_BAR, material::SYLUVEL] {
        let plain = made(WorkshopKind::Forge, stuff);
        let magma = made(WorkshopKind::MagmaForge, stuff);
        assert!(plain.iter().zip(&magma).all(|(p, m)| m >= p));
        let better = plain.iter().zip(&magma).filter(|(p, m)| m > p).count();
        assert!((10..90).contains(&better), "{better} of 400");
    }
}

fn progress(w: &World) -> (u32, u16) {
    let shop = &w.workshops[&SHOP];
    (shop.progress, shop.held)
}

/// Runs until somebody has worked at the shop for a while.
fn half_done(w: &mut World) {
    for _ in 0..2000 {
        w.step();
        if progress(w).0 >= 10 {
            return;
        }
    }
    panic!("nobody set to work");
}

#[test]
fn a_magma_shop_stops_without_magma_and_goes_on_where_it_was() {
    for [kind, _] in PAIRS {
        let mut w = lit(kind);
        w.queue_add(SHOP, 0, 1);
        half_done(&mut w);
        assert_eq!(w.workshop_wait(SHOP), Some(crate::Wait::Working));
        let was = progress(&w);
        pour(&mut w, PIT, false);
        assert!(w.magma_out(SHOP));
        assert_eq!(done_in(&mut w, 600), None, "{kind:?} works cold");
        assert_eq!(w.workshop_wait(SHOP), Some(crate::Wait::NoMagma));
        assert_eq!(progress(&w), was, "the work stays on it");
        assert_eq!(w.workshops[&SHOP].queue[0].left(), 1, "and the order");
        assert!(w.citizens.iter().all(|(_, c)| c.craft.is_none()));
        assert_eq!(w.check_invariants(), Ok(()));

        pour(&mut w, PIT, true);
        assert!(!w.magma_out(SHOP));
        let goods: u32 = w.piles.values().map(|p| u32::from(p.amount)).sum();
        w.step();
        assert!(progress(&w).0 >= was.0);
        assert!(done_in(&mut w, 600).is_some(), "{kind:?} starts again");
        if kind == WorkshopKind::MagmaForge {
            let after: u32 = w.piles.values().map(|p| u32::from(p.amount)).sum();
            assert!(after <= goods, "nothing more was brought than eaten");
        }
    }
}

#[test]
fn magma_turned_to_obsidian_stops_it_and_magma_elsewhere_in_reach_starts_it() {
    let other = Pos::new(8, 10, Z - 1);
    let mut w = floor(&[PIT, other]);
    pour(&mut w, PIT, true);
    assert!(place(&mut w, SHOP, WorkshopKind::MagmaForge));
    w.submit(Command::PourWater {
        area: Area::single(PIT.up()),
        on: true,
    });
    for _ in 0..50 {
        w.step();
    }
    assert_eq!(w.magma_depth(PIT), 0);
    let froze = w.map().get(PIT).expect("inside").material();
    assert_eq!(froze, material::OBSIDIAN);
    assert_eq!(w.workshop_wait(SHOP), Some(crate::Wait::NoMagma));
    pour(&mut w, other, true);
    assert_eq!(w.workshop_wait(SHOP), Some(crate::Wait::NoOrders));
}

#[test]
fn an_ordinary_shop_goes_on_without_magma_at_its_own_speed() {
    for [_, plain] in PAIRS {
        let mut w = lit(plain);
        w.queue_add(SHOP, 0, 1);
        half_done(&mut w);
        pour(&mut w, PIT, false);
        assert!(!w.magma_out(SHOP));
        assert!(done_in(&mut w, 600).is_some(), "{plain:?}");
    }
}

#[test]
fn only_a_lit_magma_shop_warms_what_is_round_it() {
    let degrees = |on: bool| {
        let mut w = lit(WorkshopKind::MagmaForge);
        w.queue_add(SHOP, 0, 1);
        pour(&mut w, PIT, false);
        w.run_heat();
        let cold = w.temperature_at(SHOP);
        if on {
            pour(&mut w, PIT, true);
            w.run_heat();
        }
        (w.temperature_at(SHOP), cold)
    };
    let (still, cold) = degrees(false);
    assert_eq!(still, cold);
    let (lit, cold) = degrees(true);
    assert_eq!(lit, cold + FORGE_WARMTH as i32);
}

#[test]
fn a_citizen_played_cannot_make_anything_at_a_cold_magma_forge() {
    let mut w = lit(WorkshopKind::MagmaForge);
    let cid = citizen(&mut w, 8, 8);
    w.submit(Command::Play { citizen: Some(cid) });
    w.apply_pending();
    let bag = w.bag.as_mut().expect("played");
    bag.slots[0] = Some(super::super::Load::Goods {
        material: material::IRON_BAR,
        amount: 4,
    });
    assert_eq!(w.can_make(SHOP, 0), Ok(()));
    let deed = crate::Deed::Make {
        recipe: 0,
        on: false,
    };
    w.submit(Command::Do { at: SHOP, deed });
    w.apply_pending();
    for _ in 0..10 {
        w.step();
    }
    let was = progress(&w).0;
    assert!(was > 0);
    pour(&mut w, PIT, false);
    assert_eq!(w.can_make(SHOP, 0), Err(crate::Lack::Magma));
    for _ in 0..50 {
        w.step();
    }
    assert!(w.at_work().is_none());
    assert_eq!(progress(&w).0, was);
    assert_eq!(w.check_invariants(), Ok(()));
}
