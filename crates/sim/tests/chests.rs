//! Chests and wardrobes as pieces: made, set up, worth something, and no
//! store.

use sim::{
    Area, Cell, Command, Furniture, ItemKind, Map, MaterialId, Piece, Pos, Product, Recipe, Shape,
    Stamp, Tile, WorkshopKind, World, ZoneKind, material,
};

const PIECES: [(Furniture, ItemKind); 2] = [
    (Furniture::Chest, ItemKind::Chest),
    (Furniture::Wardrobe, ItemKind::Wardrobe),
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, 5)
}

fn hall(folk: i32) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..8 {
        for x in 0..12 {
            map.set(at(x, y), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([at(0, 0)]);
    let mut w = World::new(map);
    for x in 0..folk {
        w.submit(Command::SpawnCitizen { at: at(x, 0) });
    }
    w.step();
    w
}

#[test]
fn a_chest_and_a_wardrobe_are_made_at_the_three_benches() {
    use WorkshopKind::{Carpenter, Forge, MagmaForge, Stonecutter, TripHammer};
    for (piece, item) in PIECES {
        assert_eq!(Piece::Furniture(piece).item(), Some(item));
        let makes = |r: &Recipe| r.product == Product::Item(item);
        let shops: Vec<_> = WorkshopKind::ALL
            .into_iter()
            .filter(|s| s.recipes().iter().any(makes))
            .collect();
        assert_eq!(
            shops,
            [Stonecutter, Carpenter, Forge, TripHammer, MagmaForge]
        );
        let of = |shop: WorkshopKind| -> Vec<MaterialId> {
            let list = shop.recipes().iter().filter(|r| makes(r));
            list.map(|r| r.input).collect()
        };
        assert_eq!(of(Stonecutter), [material::STONE]);
        assert_eq!(of(Carpenter), [material::WOOD]);
        let metals = of(Forge);
        assert_eq!(metals[0], material::METAL);
        assert_eq!(metals.len(), 6, "any metal, then each of five");
    }
    for shop in [Stonecutter, Carpenter, Forge] {
        let list = shop.recipes();
        let ours = |r: &Recipe| PIECES.iter().any(|p| r.product == Product::Item(p.1));
        let first = list.iter().position(ours).unwrap();
        assert!(list[first..].iter().all(ours), "last, so old orders hold");
    }
    let last = [ItemKind::Chest, ItemKind::Wardrobe, ItemKind::WinterClothes];
    assert!(ItemKind::ALL.ends_with(&last));
}

#[test]
fn one_planned_is_set_up_from_the_item() {
    for (piece, kind) in PIECES {
        let mut w = hall(2);
        w.submit(Command::AddItem {
            at: at(2, 5),
            kind,
            material: material::OAK,
        });
        w.submit(Command::PlanPiece {
            area: Area::single(at(6, 4)),
            piece: Piece::Furniture(piece),
            materials: Default::default(),
        });
        for _ in 0..2000 {
            if w.furniture().get(&at(6, 4)) == Some(&piece) {
                break;
            }
            w.step();
            w.check_invariants().unwrap();
        }
        assert_eq!(w.furniture().get(&at(6, 4)), Some(&piece));
        assert_eq!(w.furniture_material(at(6, 4)), material::OAK);
    }
}

#[test]
fn both_make_a_room_worth_more_and_the_finer_the_more() {
    let worth = |pieces: &[(Furniture, MaterialId)]| {
        let mut w = hall(0);
        w.submit(Command::SetZone {
            area: Area::new(at(4, 2), at(7, 5)),
            zone: Some(ZoneKind::Bedroom),
        });
        w.step();
        for (i, &(f, made)) in pieces.iter().enumerate() {
            w.put_made_for_tests(at(4 + i as i32, 3), f, made);
        }
        w.room_value(w.zone_at(at(5, 5)).unwrap().1)
    };
    let bare = worth(&[]);
    for (piece, _) in PIECES {
        let table = worth(&[(Furniture::Table, material::OAK)]);
        assert_eq!(worth(&[(piece, material::OAK)]), table);
        assert!(table > bare);
        assert!(worth(&[(piece, material::STEEL_BAR)]) > table);
    }
    let both = PIECES.map(|(f, _)| (f, material::OAK));
    assert!(worth(&both) > worth(&both[..1]));
}

#[test]
fn haulers_bring_nothing_to_one() {
    for (piece, _) in PIECES {
        let mut w = hall(4);
        w.put_made_for_tests(at(8, 4), piece, material::OAK);
        w.submit(Command::AddGoods {
            at: at(2, 5),
            material: material::FOOD,
            amount: 40,
        });
        w.submit(Command::AddItem {
            at: at(3, 5),
            kind: ItemKind::Clothes,
            material: material::CLOTH,
        });
        for _ in 0..1500 {
            w.step();
            w.check_invariants().unwrap();
            assert!(!w.piles().contains_key(&at(8, 4)));
            assert!(
                w.items()
                    .iter()
                    .all(|(_, i)| i.at != at(8, 4) || i.kind != ItemKind::Clothes)
            );
        }
        assert!(w.store_bins().is_empty());
        assert!(!w.stockpile().contains(&at(8, 4)));
    }
}

#[test]
fn a_stamp_with_each_piece_set_up_from_an_item_can_be_read_back() {
    let pieces = [
        Furniture::Chest,
        Furniture::Wardrobe,
        Furniture::Coffin,
        Furniture::Statue,
    ];
    let cells = pieces.iter().enumerate().map(|(i, &f)| Cell {
        furniture: Some(f),
        ..Cell::at(i as i32, 0, 0)
    });
    let stamp = Stamp::new("Room", cells).unwrap();
    assert_eq!(Stamp::from_text(&stamp.to_text()), Ok(stamp));
}
