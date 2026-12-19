use sim::{
    Area, Command, FLOOR_SUPPORT, ItemKind, Map, Piece, Pos, Rng, Shape, Tile, World, material,
};

const GROUND: i32 = 5;
const ROOF: i32 = GROUND + 1;

fn at(x: i32, y: i32, z: i32) -> Pos {
    Pos::new(x, y, z)
}

fn wall(map: &mut Map, p: Pos) {
    map.set(
        p,
        Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
    );
}

/// Soil under open sky at z 5, stone below.
fn yard() -> Map {
    Map::layered(1, 1, 1, GROUND, &mut Rng::new(3))
}

fn shape(w: &World, p: Pos) -> Shape {
    w.map().get(p).expect("on the map").shape()
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn plan_floor(w: &mut World, area: Area) {
    w.submit(Command::PlanFloor { area });
    w.apply_pending();
}

fn row(z: i32, y: i32, x0: i32, x1: i32) -> Area {
    Area::new(at(x0, y, z), at(x1, y, z))
}

fn site_xs(w: &World, y: i32) -> Vec<i32> {
    w.sites()
        .iter()
        .filter(|(p, s)| p.y == y && s.piece == Piece::Floor)
        .map(|(p, _)| p.x)
        .collect()
}

#[test]
fn a_wall_holds_a_floor_up_within_three_tiles() {
    assert_eq!(FLOOR_SUPPORT, 3);
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, row(ROOF, 8, 0, 15));
    assert_eq!(site_xs(&w, 8), (5..=11).collect::<Vec<_>>());
}

#[test]
fn a_wall_on_the_same_level_holds_a_floor_up_too() {
    let mut map = yard();
    wall(&mut map, at(8, 8, ROOF));
    let mut w = World::new(map);
    plan_floor(&mut w, row(ROOF, 8, 0, 15));
    assert_eq!(site_xs(&w, 8), vec![5, 6, 7, 9, 10, 11]);
}

#[test]
fn the_support_reaches_three_tiles_in_every_direction() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::new(at(0, 0, ROOF), at(15, 15, ROOF)));
    assert_eq!(w.sites().len(), 49);
    let corner = at(8 + FLOOR_SUPPORT, 8 - FLOOR_SUPPORT, ROOF);
    assert!(w.sites().contains_key(&corner));
}

#[test]
fn no_wall_near_means_no_floor_site() {
    let mut w = World::new(yard());
    plan_floor(&mut w, Area::new(at(0, 0, ROOF), at(15, 15, ROOF)));
    assert!(w.sites().is_empty());
}

#[test]
fn floors_go_only_on_open_revealed_tiles() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::new(at(6, 6, GROUND), at(10, 10, GROUND)));
    assert!(w.sites().is_empty(), "soil floor and wall are not open air");
    plan_floor(&mut w, Area::new(at(6, 6, 0), at(10, 10, 0)));
    assert!(w.sites().is_empty(), "rock is not open air");
}

#[test]
fn a_site_takes_a_block_or_a_wood_plank() {
    let cost = Piece::Floor.cost();
    assert_eq!(Piece::Floor.units(), 1);
    assert_eq!(cost.len(), 1);
    assert_eq!(cost[0].materials, [material::BLOCK, material::WOOD]);
}

fn plateau(wood: bool) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..16 {
        for x in 0..16 {
            for z in GROUND + 1..16 {
                map.set(at(x, y, z), Tile::new(material::AIR, Shape::Open));
            }
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            map.set(
                at(x, y, ROOF),
                Tile::new(material::STONE, Shape::Floor).with_revealed(true),
            );
        }
    }
    for y in 0..16 {
        for x in 8..16 {
            for z in 0..=GROUND {
                map.set(at(x, y, z), Tile::new(material::AIR, Shape::Open));
            }
        }
    }
    map.reveal_from([at(0, 0, ROOF)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen { at: at(0, 0, ROOF) });
    w.submit(Command::AddGoods {
        at: at(1, 0, ROOF),
        material: if wood {
            material::WOOD
        } else {
            material::BLOCK
        },
        amount: 5,
    });
    w
}

#[test]
fn a_floor_is_built_over_open_air_from_the_floor_beside_it() {
    let mut w = plateau(false);
    plan_floor(&mut w, row(ROOF, 3, 8, 9));
    assert_eq!(w.sites().len(), 2);
    run(&mut w, 1500);
    for x in [8, 9] {
        let t = w.map().get(at(x, 3, ROOF)).unwrap();
        assert_eq!((t.shape(), t.material()), (Shape::Floor, material::BLOCK));
    }
    assert!(w.sites().is_empty());
    assert!(w.map().walkable(at(9, 3, ROOF)));
}

#[test]
fn a_floor_of_wood_is_wood() {
    let mut w = plateau(true);
    plan_floor(&mut w, Area::single(at(8, 3, ROOF)));
    run(&mut w, 1000);
    let t = w.map().get(at(8, 3, ROOF)).unwrap();
    assert_eq!((t.shape(), t.material()), (Shape::Floor, material::WOOD));
}

#[test]
fn builders_walk_out_over_a_finished_floor() {
    let mut w = plateau(false);
    plan_floor(&mut w, row(ROOF, 3, 8, 9));
    run(&mut w, 1500);
    assert!(w.map().walkable(at(9, 3, ROOF)));
    plan_floor(&mut w, row(ROOF, 3, 10, 12));
    assert_eq!(site_xs(&w, 3), vec![10]);
    run(&mut w, 1500);
    assert_eq!(shape(&w, at(10, 3, ROOF)), Shape::Floor);
    assert_eq!(shape(&w, at(11, 3, ROOF)), Shape::Open);
}

#[test]
fn a_floor_waits_for_material() {
    let mut w = plateau(false);
    w.submit(Command::AddGoods {
        at: at(1, 0, ROOF),
        material: material::BLOCK,
        amount: 0,
    });
    plan_floor(&mut w, Area::single(at(8, 3, ROOF)));
    run(&mut w, 50);
    assert_eq!(w.sites().len(), 1);
}

fn small_room(stool: bool) -> World {
    let mut map = yard();
    for i in 4..=8 {
        for (x, y) in [(i, 4), (i, 8), (4, i), (8, i)] {
            wall(&mut map, at(x, y, GROUND));
        }
    }
    let mut w = World::new(map);
    for i in 4..=8 {
        for (x, y) in [(i, 4), (i, 8), (4, i), (8, i)] {
            assert_eq!(shape(&w, at(x, y, GROUND)), Shape::Wall);
        }
    }
    w.submit(Command::SpawnCitizen {
        at: at(5, 5, GROUND),
    });
    w.submit(Command::AddGoods {
        at: at(6, 6, GROUND),
        material: material::BLOCK,
        amount: 25,
    });
    if stool {
        w.submit(Command::AddItem {
            at: at(7, 7, GROUND),
            kind: ItemKind::Stool,
            material: material::WOOD,
        });
    }
    w
}

#[test]
fn a_roof_goes_over_a_room_from_a_stool() {
    let mut w = small_room(true);
    plan_floor(&mut w, Area::new(at(4, 4, ROOF), at(8, 8, ROOF)));
    assert_eq!(w.sites().len(), 25);
    run(&mut w, 12000);
    for y in 4..=8 {
        for x in 4..=8 {
            assert_eq!(shape(&w, at(x, y, ROOF)), Shape::Floor, "{x} {y}");
        }
    }
    assert!(w.sites().is_empty());
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
}

#[test]
fn a_roof_waits_without_a_step() {
    let mut w = small_room(false);
    plan_floor(&mut w, Area::new(at(4, 4, ROOF), at(8, 8, ROOF)));
    run(&mut w, 2000);
    assert_eq!(w.sites().len(), 25);
    assert_eq!(shape(&w, at(6, 6, ROOF)), Shape::Open);
}

#[test]
fn a_roofed_tile_loses_its_tree_and_farms_dimcap() {
    let mut map = yard();
    wall(&mut map, at(6, 3, GROUND));
    let mut w = World::new(map);
    w.submit(Command::PlantTree {
        at: at(3, 3, GROUND),
        grown: true,
    });
    w.submit(Command::SetFarm {
        area: Area::single(at(3, 5, GROUND)),
        on: true,
    });
    w.submit(Command::SpawnCitizen {
        at: at(0, 0, GROUND),
    });
    w.submit(Command::AddGoods {
        at: at(1, 0, GROUND),
        material: material::BLOCK,
        amount: 3,
    });
    w.submit(Command::AddItem {
        at: at(2, 0, GROUND),
        kind: ItemKind::Stool,
        material: material::WOOD,
    });
    w.apply_pending();
    assert_eq!(w.trees().len(), 1);
    assert_eq!(w.crop_for(at(3, 5, GROUND)), Some(sim::CropKind::Sunroot));
    w.submit(Command::PlanFloor {
        area: Area::new(at(3, 3, ROOF), at(3, 5, ROOF)),
    });
    w.apply_pending();
    assert_eq!(w.sites().len(), 3);
    run(&mut w, 4000);
    assert!(w.sites().is_empty());
    assert!(!w.trees().contains_key(&at(3, 3, GROUND)));
    assert_eq!(w.crop_for(at(3, 5, GROUND)), Some(sim::CropKind::Dimcap));
}

#[test]
fn floors_and_sites_survive_a_save_and_change_the_hash() {
    let mut w = small_room(true);
    let before = w.state_hash();
    plan_floor(&mut w, Area::new(at(4, 4, ROOF), at(8, 8, ROOF)));
    assert_ne!(w.state_hash(), before, "sites are hashed");
    let mut done = 0;
    for _ in 0..12000 {
        w.step();
        let floors = (4..=8)
            .flat_map(|y| (4..=8).map(move |x| at(x, y, ROOF)))
            .filter(|&p| shape(&w, p) == Shape::Floor)
            .count();
        if floors > done && floors >= 3 {
            let mut c = World::load_bytes(&w.save_bytes()).expect("loads");
            assert_eq!(c.state_hash(), w.state_hash());
            for _ in 0..200 {
                c.step();
                w.step();
                assert_eq!(c.state_hash(), w.state_hash());
            }
            return;
        }
        done = floors;
    }
    panic!("no floor was built");
}

#[test]
fn a_built_floor_is_hashed() {
    let mut w = plateau(false);
    let before = w.state_hash();
    plan_floor(&mut w, Area::single(at(8, 3, ROOF)));
    let planned = w.state_hash();
    run(&mut w, 1000);
    assert_eq!(shape(&w, at(8, 3, ROOF)), Shape::Floor);
    assert!(w.state_hash() != before && w.state_hash() != planned);
}
