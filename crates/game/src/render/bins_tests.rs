use super::*;
use crate::render::shapes::{UNIT, from_above, from_corner};
use crate::render::{Baked, Decor, Goods, Rgb, draw_chunk, lay_bins};
use sim::{Area, Command, Map, Shape, Tile};
use std::collections::BTreeSet;

const SMALL: [ItemKind; 23] = [
    ItemKind::Pick,
    ItemKind::Axe,
    ItemKind::Mechanism,
    ItemKind::Drum,
    ItemKind::Pipe,
    ItemKind::Book,
    ItemKind::Sword,
    ItemKind::Spear,
    ItemKind::Bow,
    ItemKind::Shield,
    ItemKind::Helm,
    ItemKind::Mail,
    ItemKind::Greaves,
    ItemKind::Arrow,
    ItemKind::Bolt,
    ItemKind::Clothes,
    ItemKind::WinterClothes,
    ItemKind::MagicRing,
    ItemKind::Amulet,
    ItemKind::Hammer,
    ItemKind::PlainRing,
    ItemKind::PlainAmulet,
    ItemKind::Crown,
];

fn goods(bin: StoreBin, m: MaterialId, fill: u8) -> BinLook {
    BinLook {
        bin,
        held: Some(Held::Goods(m)),
        fill,
    }
}

fn items(kind: ItemKind, fill: u8) -> BinLook {
    let m = match kind {
        ItemKind::Clothes | ItemKind::WinterClothes => material::CLOTH,
        ItemKind::Bow => material::WOOD,
        ItemKind::PlainRing | ItemKind::PlainAmulet => material::SILVER,
        ItemKind::Crown => material::GOLD,
        _ => material::METAL,
    };
    BinLook {
        bin: StoreBin::Box,
        held: Some(Held::Item(kind, m)),
        fill,
    }
}

/// From above and from each corner.
fn views(look: BinLook, made: MaterialId) -> Vec<Vec<Option<Rgb>>> {
    let part = look.part();
    let dots = [from_above(part, made).unwrap()]
        .into_iter()
        .chain((0..4).map(|rot| from_corner(part, made, rot, (64, 64), 47).unwrap()));
    dots.map(|d| d.into_iter().map(|d| d.map(|d| d.c)).collect())
        .collect()
}

fn changed(a: &[Option<Rgb>], b: &[Option<Rgb>]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a != b).count()
}

fn all_looks() -> Vec<BinLook> {
    let fills = 1..=FULL;
    let of = |bin, ms: &[MaterialId]| {
        let ms = ms.to_vec();
        fills
            .clone()
            .flat_map(move |f| ms.clone().into_iter().map(move |m| goods(bin, m, f)))
    };
    of(
        StoreBin::Box,
        &[
            material::OAK,
            material::STONE,
            material::IRON_BAR,
            material::CLOTH,
            material::CHARCOAL,
            material::SILVER,
            material::SILVER_COINS,
            material::GOLD_COINS,
            material::BONE,
            material::WYRM_BONE,
            material::BONE_CARVING,
            material::cut_of(material::RUBY, 1),
        ],
    )
    .chain(of(
        StoreBin::Barrel,
        &[material::FOOD, material::DRINK, material::FLAX_SEED],
    ))
    .chain(
        fills
            .clone()
            .flat_map(|f| SMALL.into_iter().map(move |kind| items(kind, f))),
    )
    .chain(StoreBin::ALL.map(BinLook::empty))
    .collect()
}

#[test]
fn how_full_it_is_shows_from_every_side() {
    for look in all_looks().into_iter().filter(|l| l.fill > 0) {
        let less = BinLook {
            fill: look.fill - 1,
            ..look
        };
        let (a, b) = (views(look, material::WOOD), views(less, material::WOOD));
        for (i, (a, b)) in a.iter().zip(&b).enumerate() {
            let n = changed(a, b);
            assert!(n > 12, "{look:?} view {i}: {n}");
        }
    }
}

#[test]
fn what_is_inside_shows_from_every_side() {
    for fill in [1, 2, FULL] {
        let looks: Vec<_> = all_looks().into_iter().filter(|l| l.fill == fill).collect();
        for (i, &a) in looks.iter().enumerate() {
            for &b in &looks[i + 1..] {
                let (x, y) = (views(a, material::WOOD), views(b, material::WOOD));
                for (x, y) in x.iter().zip(&y) {
                    assert!(changed(x, y) > 10, "{a:?} and {b:?}");
                }
            }
        }
    }
}

#[test]
fn each_material_it_is_made_of_shows() {
    for bin in StoreBin::ALL {
        let made = [
            material::WOOD,
            material::OAK,
            material::BIRCH,
            material::METAL,
            material::COPPER_BAR,
            material::IRON_BAR,
            material::STEEL_BAR,
        ];
        let looks: BTreeSet<_> = made.map(|m| views(BinLook::empty(bin), m)).into();
        assert_eq!(looks.len(), made.len(), "{bin:?}");
    }
}

#[test]
fn everything_stays_over_its_tile_and_under_the_next_level() {
    for look in all_looks() {
        for c in look.part().cubes().unwrap() {
            assert!((0..3).all(|k| c.lo[k] < c.hi[k]), "{look:?} {c:?}");
            assert!((0..3).all(|k| c.lo[k] >= 0.0), "{look:?} {c:?}");
            let inside = c.hi[0] <= UNIT && c.hi[1] <= UNIT && c.hi[2] <= 30.0;
            assert!(inside, "{look:?} {c:?}");
        }
    }
}

#[test]
fn a_box_in_a_store_is_drawn_with_what_lies_on_its_tile() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Floor));
    map.reveal_from([Pos::new(0, 0, 0)]);
    let mut w = World::new(map);
    let p = Pos::new(5, 5, 0);
    w.submit(Command::SetStockpile {
        area: Area::single(p),
        on: true,
    });
    w.step();
    assert_eq!(BinLook::at(&w, p, StoreBin::Box).fill, 0);
    for (amount, fill) in [(40, 2), (20, 2), (1, 3)] {
        w.submit(Command::AddGoods {
            at: p,
            material: material::STONE,
            amount,
        });
        w.step();
        let look = BinLook::at(&w, p, StoreBin::Box);
        assert_eq!(look.held, Some(Held::Goods(material::STONE)));
        assert_eq!(look.fill, fill, "{amount}");
    }
    w.submit(Command::AddGoods {
        at: p.offset(1, 0, 0),
        material: material::GOLD_COINS,
        amount: 5,
    });
    w.step();
    let look = BinLook::at(&w, p.offset(1, 0, 0), StoreBin::Box);
    let plain = Some(Held::Goods(material::GOLD_COINS));
    assert_eq!(look.held, plain, "every stamp looks the same");
}

/// Boxes and barrels to look at: each thing in them at each fill, beside
/// the same goods on the open floor.
pub(crate) fn shelf() -> (Map, Vec<Vec<Decor>>) {
    let mut map = Map::new(3, 1, 1, Tile::new(material::AIR, Shape::Open));
    let floor = Tile::new(material::STONE, Shape::Floor);
    let all = (0..16).flat_map(|y| (0..48).map(move |x| Pos::new(x, y, 0)));
    all.for_each(|p| map.set(p, floor));
    map.reveal_from([Pos::new(0, 0, 0)]);
    let mut decor = vec![vec![Decor::default(); 48 * 16]; 16];
    let mut stand = Vec::new();
    let mut put = |x: i32, y: i32, look: BinLook, made| {
        stand.push((Pos::new(x, y, 0), look, made));
    };
    let held = [
        (StoreBin::Box, material::OAK, material::WOOD),
        (StoreBin::Box, material::BLOCK, material::BIRCH),
        (StoreBin::Box, material::IRON_BAR, material::METAL),
        (StoreBin::Box, material::CLOTH, material::OAK),
        (StoreBin::Box, material::CHARCOAL, material::COPPER_BAR),
        (StoreBin::Barrel, material::FOOD, material::WOOD),
        (StoreBin::Barrel, material::DRINK, material::OAK),
        (StoreBin::Barrel, material::FLAX_SEED, material::BIRCH),
        (StoreBin::Box, material::GOLD_COINS, material::WOOD),
        (StoreBin::Box, material::BONE, material::WOOD),
        (StoreBin::Box, material::BONE_CARVING, material::OAK),
    ];
    for (i, (bin, m, made)) in held.into_iter().enumerate() {
        for fill in 0..=FULL {
            let look = goods(bin, m, fill);
            put(1 + 2 * i as i32, 1 + 2 * i32::from(fill), look, made);
        }
        let open = &mut decor[0][13 * 48 + 1 + 2 * i];
        open.goods = Goods::new(m, 40);
        open.stockpile = true;
    }
    for (i, kind) in SMALL.into_iter().enumerate() {
        for (row, fill) in [1, 2, FULL].into_iter().enumerate() {
            let (x, y) = if i < 10 { (i, 0) } else { (i - 10, 1) };
            let at = (23 + 2 * x as i32, 1 + 7 * y + 2 * row as i32);
            put(at.0, at.1, items(kind, fill), material::WOOD);
        }
    }
    // A store with a box on every tile.
    for (x, y) in (0..5).flat_map(|x| (0..5).map(move |y| (x, y))) {
        let (bin, m, made) = held[((x * 3 + y) % 8) as usize];
        let look = goods(bin, m, ((x + 2 * y) % 5) as u8);
        put(43 + x, 1 + y, look, made);
    }
    for (p, ..) in &stand {
        decor[0][(p.y * 48 + p.x) as usize].stockpile = true;
    }
    lay_bins(&map, &mut decor[0], stand.into_iter(), 0);
    (map, decor)
}

#[test]
#[ignore = "writes pictures to $BINS_OUT"]
fn dump_the_boxes() {
    use crate::render::iso::dump::{Image, render};
    let out = std::path::PathBuf::from(std::env::var("BINS_OUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let art = Baked::new();
    let (map, decor) = shelf();
    let mut flat = Image::new(48 * 32, 16 * 32);
    let mut chunk = vec![0u8; 512 * 512 * 4];
    for cx in 0..3 {
        draw_chunk(&art, &map, &decor[0], 0, true, (cx, 0), &mut chunk);
        for y in 0..512 {
            let d = (y * flat.w + cx as usize * 512) * 4;
            flat.rgba[d..d + 2048].copy_from_slice(&chunk[y * 2048..(y + 1) * 2048]);
        }
    }
    flat.cut(0, 0, 736, 480)
        .zoomed(2)
        .save(&out.join("flat-goods.png"));
    flat.cut(736, 0, 768, 480)
        .zoomed(2)
        .save(&out.join("flat-items.png"));
    flat.cut(1344, 0, 192, 224)
        .zoomed(4)
        .save(&out.join("flat-store.png"));
    let iso = render(&art, &map, &decor, &[], (0, 1), 0, &[]);
    println!("iso {} by {}", iso.w, iso.h);
    iso.save(&out.join("iso.png"));
}
