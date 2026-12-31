use sim::{Area, Command, ItemKind, Map, Piece, Pos, Rng, Shape, Tile, World, material};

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
    w.submit(Command::PlanFloor {
        area,
        material: None,
    });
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

/// Whether a lone floor at `spot` is accepted with a wall at (8, 8).
fn lone_floor_held(wall_z: i32, spot: Pos) -> bool {
    let mut map = yard();
    wall(&mut map, at(8, 8, wall_z));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::single(spot));
    w.sites().contains_key(&spot)
}

#[test]
fn a_wall_holds_up_the_floor_directly_over_it_and_no_other_lone_floor() {
    let held: Vec<i32> = (0..=15)
        .filter(|&x| lone_floor_held(GROUND, at(x, 8, ROOF)))
        .collect();
    assert_eq!(held, vec![8]);
}

#[test]
fn a_wall_on_the_same_level_holds_the_floors_beside_it_only() {
    let held: Vec<i32> = (0..=15)
        .filter(|&x| lone_floor_held(ROOF, at(x, 8, ROOF)))
        .collect();
    assert_eq!(held, vec![7, 9]);
}

#[test]
fn a_span_grows_out_from_the_wall_through_touching_floors() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, row(ROOF, 8, 0, 15));
    assert_eq!(site_xs(&w, 8), (0..=15).collect::<Vec<_>>());
}

#[test]
fn a_span_has_no_length_limit() {
    let mut map = Map::layered(4, 1, 1, GROUND, &mut Rng::new(3));
    wall(&mut map, at(0, 8, GROUND));
    let mut w = World::new(map);
    let last = w.map().size().0 - 1;
    assert!(last >= 40);
    plan_floor(&mut w, row(ROOF, 8, 0, last));
    assert_eq!(site_xs(&w, 8), (0..=last).collect::<Vec<_>>());
}

#[test]
fn a_box_far_from_walls_takes_only_what_connects_to_support() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::new(at(0, 0, ROOF), at(15, 15, ROOF)));
    assert_eq!(w.sites().len(), 256, "a solid box grows from the wall");
    let mut split = World::new(w.map().clone());
    plan_floor(&mut split, Area::new(at(0, 0, ROOF), at(3, 3, ROOF)));
    assert!(split.sites().is_empty(), "nothing joins the wall");
    for area in [row(ROOF, 8, 12, 14), row(ROOF, 8, 1, 3)] {
        plan_floor(&mut split, area);
    }
    assert!(split.sites().is_empty(), "islands apart from it stay out");
}

#[test]
fn only_the_four_sides_pass_support_on_not_the_corners() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::single(at(8, 8, ROOF)));
    plan_floor(&mut w, Area::single(at(9, 9, ROOF)));
    assert_eq!(w.sites().len(), 1, "a diagonal neighbour does not hold");
    plan_floor(&mut w, Area::single(at(9, 8, ROOF)));
    plan_floor(&mut w, Area::single(at(9, 9, ROOF)));
    assert_eq!(w.sites().len(), 3);
}

#[test]
fn no_wall_near_means_no_floor_site() {
    let mut w = World::new(yard());
    plan_floor(&mut w, Area::new(at(0, 0, ROOF), at(15, 15, ROOF)));
    assert!(w.sites().is_empty());
}

#[test]
fn floors_go_on_open_air_and_bare_soil_but_not_walls_or_rock() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, Area::new(at(6, 6, GROUND), at(10, 10, GROUND)));
    assert_eq!(w.sites().len(), 24, "every soil floor but the wall");
    assert!(!w.sites().contains_key(&at(8, 8, GROUND)));
    plan_floor(&mut w, Area::new(at(6, 6, 0), at(10, 10, 0)));
    assert_eq!(w.sites().len(), 24, "rock is not open air");
}

#[test]
fn a_site_takes_any_building_material() {
    let cost = Piece::Floor.cost();
    assert_eq!(Piece::Floor.units(), 1);
    assert_eq!(cost.len(), 1);
    assert_eq!(cost[0].materials, sim::BUILD_MATERIALS);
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
    assert_eq!(site_xs(&w, 3), vec![10, 11, 12]);
    run(&mut w, 3000);
    assert_eq!(shape(&w, at(10, 3, ROOF)), Shape::Floor);
    assert_eq!(shape(&w, at(12, 3, ROOF)), Shape::Floor);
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
    wall(&mut map, at(3, 4, GROUND));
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
    w.submit(Command::AddItem {
        at: at(2, 1, GROUND),
        kind: ItemKind::Axe,
        material: material::METAL,
    });
    w.apply_pending();
    assert_eq!(w.trees().len(), 1);
    assert_eq!(w.crop_for(at(3, 5, GROUND)), Some(sim::CropKind::Sunroot));
    w.submit(Command::PlanFloor {
        area: Area::new(at(3, 3, ROOF), at(3, 5, ROOF)),
        material: None,
    });
    w.apply_pending();
    assert_eq!(w.sites().len(), 2);
    assert!(w.planned_roofs().contains(&at(3, 3, ROOF)));
    run(&mut w, 4000);
    assert!(w.sites().is_empty() && w.planned_roofs().is_empty());
    assert_eq!(shape(&w, at(3, 3, ROOF)), Shape::Floor);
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

const POND_Y: i32 = 3;

fn river(across: std::ops::RangeInclusive<i32>) -> World {
    let mut map = yard();
    for x in across {
        map.set(
            at(x, POND_Y, GROUND),
            Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
        );
    }
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: at(0, 0, GROUND),
    });
    w.submit(Command::AddGoods {
        at: at(1, 0, GROUND),
        material: material::BLOCK,
        amount: 5,
    });
    w
}

#[test]
fn a_bridge_of_floors_goes_out_over_a_river_from_the_bank() {
    let mut w = river(6..=8);
    plan_floor(&mut w, row(GROUND, POND_Y, 6, 8));
    assert_eq!(site_xs(&w, POND_Y), vec![6, 7, 8]);
    run(&mut w, 3000);
    for x in 6..=8 {
        assert_eq!(shape(&w, at(x, POND_Y, GROUND)), Shape::Floor, "x {x}");
    }
    assert!(w.map().walkable(at(8, POND_Y, GROUND)));
    assert!(w.sites().is_empty());
}

fn lake() -> World {
    let mut map = yard();
    for y in 0..16 {
        for x in 3..=12 {
            map.set(
                at(x, y, GROUND),
                Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
            );
        }
    }
    World::new(map)
}

#[test]
fn a_floor_in_the_middle_of_a_lake_is_refused() {
    let mut w = lake();
    plan_floor(&mut w, row(GROUND, 8, 6, 9));
    assert!(w.sites().is_empty(), "the lake bed holds nothing");
}

#[test]
fn a_span_from_the_shore_reaches_across_a_lake() {
    let mut w = lake();
    plan_floor(&mut w, row(GROUND, 8, 3, 12));
    assert_eq!(site_xs(&w, 8), (3..=12).collect::<Vec<_>>());
    let mut cut = lake();
    plan_floor(&mut cut, row(GROUND, 8, 4, 11));
    assert!(
        cut.sites().is_empty(),
        "a gap from the shore breaks the chain"
    );
}

#[test]
fn a_wall_standing_in_a_lake_holds_a_floor_but_its_lake_bed_does_not() {
    let mut w = lake();
    let mut map = w.map().clone();
    wall(&mut map, at(7, 8, GROUND));
    w = World::new(map);
    plan_floor(&mut w, row(GROUND, 8, 4, 5));
    assert!(w.sites().is_empty());
    plan_floor(&mut w, row(GROUND, 8, 8, 9));
    assert_eq!(site_xs(&w, 8), vec![8, 9]);
}

#[test]
fn a_floored_only_pond_is_no_longer_water_in_reach() {
    let mut w = river(6..=6);
    run(&mut w, 2);
    assert!(w.water_in_reach());
    plan_floor(&mut w, Area::single(at(6, POND_Y, GROUND)));
    run(&mut w, 2000);
    assert_eq!(shape(&w, at(6, POND_Y, GROUND)), Shape::Floor);
    assert!(!w.water_in_reach());
}

#[test]
fn a_floor_over_a_river_keeps_the_rest_of_the_river_to_drink_from() {
    let mut w = river(6..=8);
    plan_floor(&mut w, Area::single(at(6, POND_Y, GROUND)));
    run(&mut w, 2000);
    assert_eq!(shape(&w, at(6, POND_Y, GROUND)), Shape::Floor);
    assert!(w.water_in_reach());
    assert_eq!(shape(&w, at(7, POND_Y, GROUND)), Shape::Liquid);
}

#[test]
fn a_span_over_water_survives_a_save_and_hashes() {
    let mut w = river(6..=8);
    let before = w.state_hash();
    plan_floor(&mut w, row(GROUND, POND_Y, 6, 8));
    assert_ne!(w.state_hash(), before);
    for _ in 0..3000 {
        w.step();
        if shape(&w, at(6, POND_Y, GROUND)) == Shape::Floor && !w.sites().is_empty() {
            let mut c = World::load_bytes(&w.save_bytes()).expect("loads");
            assert_eq!(c.state_hash(), w.state_hash());
            for _ in 0..300 {
                c.step();
                w.step();
                assert_eq!(c.state_hash(), w.state_hash());
            }
            assert_eq!(c.check_invariants(), Ok(()));
            return;
        }
    }
    panic!("never had a floor and a site at once");
}

#[test]
fn a_stamp_carries_its_floor_plan() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, row(ROOF, 8, 8, 10));
    let stamp = w
        .capture(Area::new(at(8, 8, ROOF), at(10, 8, ROOF)), "Deck")
        .expect("floor plans are stamped");
    assert_eq!(stamp.cells().iter().filter(|c| c.floor).count(), 3);
    assert_eq!(sim::Stamp::from_text(&stamp.to_text()), Ok(stamp.clone()));
    w.submit(Command::PlaceStamp {
        stamp: stamp.clone(),
        at: at(8, 9, ROOF),
        priority: sim::Priority::DEFAULT,
        blueprint: false,
        owner: None,
        material: None,
    });
    w.apply_pending();
    assert_eq!(site_xs(&w, 9), vec![8, 9, 10]);
    assert_eq!(w.sites().len(), 6);
}

#[test]
fn a_stamped_floor_plan_far_from_support_places_nothing() {
    let mut map = yard();
    wall(&mut map, at(8, 8, GROUND));
    let mut w = World::new(map);
    plan_floor(&mut w, row(ROOF, 8, 8, 10));
    let stamp = w
        .capture(Area::new(at(8, 8, ROOF), at(10, 8, ROOF)), "Deck")
        .expect("stamped");
    w.submit(Command::PlaceStamp {
        stamp,
        at: at(0, 0, ROOF),
        priority: sim::Priority::DEFAULT,
        blueprint: false,
        owner: None,
        material: None,
    });
    w.apply_pending();
    assert_eq!(w.sites().len(), 3, "only the original plan");
}

#[test]
fn a_stair_or_ramp_holds_a_floor_over_it_and_beside_it_on_dry_land() {
    for shape in [Shape::Stair, Shape::Ramp] {
        let mut under = yard();
        under.set(
            at(8, 8, GROUND),
            Tile::new(material::BLOCK, shape).with_revealed(true),
        );
        let mut w = World::new(under);
        plan_floor(&mut w, Area::single(at(8, 8, ROOF)));
        assert_eq!(w.sites().len(), 1, "{shape:?} under");
        let mut beside = yard();
        beside.set(
            at(8, 8, ROOF),
            Tile::new(material::BLOCK, shape).with_revealed(true),
        );
        let mut w = World::new(beside);
        plan_floor(&mut w, Area::single(at(9, 8, ROOF)));
        assert_eq!(w.sites().len(), 1, "{shape:?} beside");
    }
}
