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
