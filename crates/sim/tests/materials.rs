//! Walls, floors and stamps built of one chosen material, and floors laid
//! over bare soil.

use sim::{
    Area, Command, Furniture, ItemKind, Map, MaterialId, Picks, Piece, Pos, Priority, Rng, Shape,
    Stamp, Tile, WorkshopKind, World, material,
};

const GROUND: i32 = 5;

fn at(x: i32, y: i32, z: i32) -> Pos {
    Pos::new(x, y, z)
}

/// A walled-in stone floor at z 5 with a builder, stone nearest and wood
/// further along the row.
fn room() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..12 {
            map.set(at(x, y, GROUND), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([at(0, 0, GROUND)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: at(0, 0, GROUND),
    });
    goods(&mut w, at(2, 0, GROUND), material::STONE, 4);
    goods(&mut w, at(9, 0, GROUND), material::WOOD, 4);
    w
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn plan_wall(w: &mut World, p: Pos, material: Option<MaterialId>) {
    w.submit(Command::PlanWall {
        area: Area::single(p),
        material,
    });
    w.apply_pending();
}

fn plan_floor(w: &mut World, p: Pos, material: Option<MaterialId>) {
    w.submit(Command::PlanFloor {
        area: Area::single(p),
        material,
    });
    w.apply_pending();
}

fn tile(w: &World, p: Pos) -> (Shape, MaterialId) {
    let t = w.map().get(p).unwrap();
    (t.shape(), t.material())
}

#[test]
fn builders_bring_only_the_chosen_material_though_another_is_nearer() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, Some(material::WOOD));
    assert_eq!(w.sites()[&p].material, Picks::One(material::WOOD));
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::WOOD));
    assert!(w.sites().is_empty());
    let stone: u32 = w
        .piles()
        .values()
        .filter(|pile| pile.material == material::STONE)
        .map(|pile| u32::from(pile.amount))
        .sum();
    assert_eq!(stone, 4, "no stone was taken");
}

#[test]
fn any_material_takes_the_nearest() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, None);
    assert_eq!(w.sites()[&p].material, Picks::Any);
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::STONE));
}

#[test]
fn a_site_with_none_of_its_material_says_so_until_some_comes() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, Some(material::BLOCK));
    run(&mut w, 600);
    assert_eq!(tile(&w, p).0, Shape::Floor, "nothing else was used");
    assert_eq!(w.sites()[&p].brought(), 0);
    assert_eq!(w.site_short_of(p), Some(material::BLOCK));
    goods(&mut w, at(3, 0, GROUND), material::BLOCK, 1);
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::BLOCK));
    assert_eq!(w.site_short_of(p), None);
}

#[test]
fn a_site_with_any_material_is_never_short_of_one() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, None);
    assert_eq!(w.site_short_of(p), None);
    assert_eq!(w.site_short_of(at(1, 1, GROUND)), None, "no site there");
}

#[test]
fn replacing_a_wall_brings_the_chosen_material() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, None);
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::STONE));
    w.submit(Command::PlanReplace {
        area: Area::single(p),
        material: Some(material::WOOD),
    });
    w.apply_pending();
    assert_eq!(w.sites()[&p].material, Picks::One(material::WOOD));
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::WOOD));
}

#[test]
fn a_chosen_material_is_part_of_the_state_hash() {
    let mut a = room();
    let mut b = room();
    let p = at(5, 3, GROUND);
    plan_wall(&mut a, p, Some(material::WOOD));
    plan_wall(&mut b, p, Some(material::STONE));
    assert_ne!(a.state_hash(), b.state_hash());
    let mut c = room();
    plan_wall(&mut c, p, None);
    assert_ne!(a.state_hash(), c.state_hash());
}

fn yard() -> World {
    let mut map = Map::layered(1, 1, 1, GROUND, &mut Rng::new(3));
    map.reveal_from([at(8, 8, GROUND)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::SpawnCitizen {
        at: at(8, 8, GROUND),
    });
    w
}

#[test]
fn a_floor_goes_over_bare_soil_and_is_made_of_the_material() {
    let mut w = yard();
    let p = at(9, 8, GROUND);
    assert_eq!(tile(&w, p), (Shape::Floor, material::SOIL));
    goods(&mut w, at(8, 9, GROUND), material::BLOCK, 2);
    goods(&mut w, at(8, 10, GROUND), material::WOOD, 2);
    plan_floor(&mut w, p, Some(material::WOOD));
    assert!(w.sites().contains_key(&p));
    run(&mut w, 1_500);
    assert_eq!(tile(&w, p), (Shape::Floor, material::WOOD));
    assert!(w.sites().is_empty());
}

#[test]
fn a_built_floor_is_not_floored_again_without_replace() {
    let mut w = yard();
    let p = at(9, 8, GROUND);
    goods(&mut w, at(8, 9, GROUND), material::BLOCK, 4);
    plan_floor(&mut w, p, None);
    run(&mut w, 1_500);
    assert_eq!(tile(&w, p), (Shape::Floor, material::BLOCK));
    plan_floor(&mut w, p, None);
    assert!(w.sites().is_empty(), "a built floor stays for Replace");
    w.submit(Command::PlanReplace {
        area: Area::single(p),
        material: None,
    });
    w.apply_pending();
    assert!(w.sites().contains_key(&p));
}

#[test]
fn a_dug_rock_floor_takes_no_floor_plan() {
    let mut w = room();
    plan_floor(&mut w, at(5, 3, GROUND), None);
    assert!(w.sites().is_empty());
}

#[test]
fn flooring_soil_clears_the_plant_on_it() {
    let mut w = yard();
    let p = at(9, 8, GROUND);
    w.submit(Command::PlantWild {
        at: p,
        kind: sim::PlantKind::Berrybush,
        grown: true,
    });
    w.apply_pending();
    assert!(w.plants().contains_key(&p));
    let before = w.plants_version();
    goods(&mut w, at(8, 9, GROUND), material::BLOCK, 2);
    plan_floor(&mut w, p, None);
    run(&mut w, 1_500);
    assert_eq!(tile(&w, p), (Shape::Floor, material::BLOCK));
    assert!(!w.plants().contains_key(&p));
    assert_ne!(w.plants_version(), before);
}

#[test]
fn soil_with_a_dig_order_is_not_floored() {
    let mut w = yard();
    let p = at(9, 8, GROUND);
    w.submit(Command::Designate {
        area: Area::single(p),
        order: sim::DigOrder::new(sim::DigKind::Channel),
    });
    w.apply_pending();
    assert_eq!(w.jobs().len(), 1);
    plan_floor(&mut w, p, None);
    assert!(!w.sites().contains_key(&p));
}

const SURFACE: i32 = 10;

fn spot(dx: i32, dy: i32) -> Pos {
    Pos::new(sim::CHUNK / 2 + dx, sim::CHUNK / 2 + dy, SURFACE)
}

fn surface() -> World {
    let mut map = Map::layered(2, 2, 1, SURFACE, &mut Rng::new(3));
    map.reveal_from([spot(0, 0)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::SpawnCitizen { at: spot(0, 0) });
    w.step();
    w
}

fn hut() -> Stamp {
    Stamp::from_text("stamp Room\nlevel 0\nmmm\nmmm\nmmm\nrooms 0\nbbb\nbBb\nbbb\n").unwrap()
}

fn place(w: &mut World, stamp: &Stamp, at: Pos, material: Option<MaterialId>) {
    w.submit(Command::PlaceStamp {
        stamp: stamp.clone(),
        at,
        priority: Priority::DEFAULT,
        blueprint: false,
        owner: None,
        material,
    });
    w.apply_pending();
}

#[test]
fn a_stamp_builds_its_walls_and_roof_of_the_chosen_material() {
    let mut w = surface();
    for m in [material::STONE, material::BLOCK, material::WOOD] {
        goods(&mut w, spot(0, 2), m, 200);
    }
    place(&mut w, &hut(), spot(4, 4), Some(material::WOOD));
    assert!(!w.planned_roofs().is_empty(), "roofs wait for walls");
    for site in w.sites().values().filter(|s| s.piece == Piece::Wall) {
        assert_eq!(site.material, Picks::One(material::WOOD));
    }
    run(&mut w, 6_000);
    assert_eq!(tile(&w, spot(3, 3)), (Shape::Wall, material::WOOD));
    assert!(w.planned_roofs().is_empty());
    let roofs: Vec<_> = w
        .sites()
        .values()
        .filter(|s| s.piece == Piece::Floor)
        .collect();
    assert!(!roofs.is_empty(), "the roof is on order");
    assert!(
        roofs
            .iter()
            .all(|s| s.material == Picks::One(material::WOOD))
    );
    let walls = w
        .map()
        .tiles()
        .iter()
        .filter(|t| t.shape() == Shape::Wall && t.material() == material::WOOD)
        .count();
    assert!(walls > 0);
    assert!(
        w.map()
            .tiles()
            .iter()
            .all(|t| !(t.shape() == Shape::Wall && t.material() == material::BLOCK)),
        "no block wall went up"
    );
}

#[test]
fn a_stamp_without_a_choice_leaves_its_sites_open() {
    let mut w = surface();
    place(&mut w, &hut(), spot(4, 4), None);
    assert!(w.sites().values().all(|s| s.material == Picks::Any));
}

#[test]
fn a_stamps_furniture_ignores_the_chosen_material() {
    let stamp = Stamp::from_text("stamp Bed\nlevel 0\nm\nrooms 0\nB\n").unwrap();
    let mut w = surface();
    place(&mut w, &stamp, spot(4, 4), Some(material::WOOD));
    let furniture: Vec<_> = w
        .sites()
        .values()
        .filter(|s| matches!(s.piece, Piece::Furniture(_)))
        .collect();
    assert!(!furniture.is_empty());
    assert!(furniture.iter().all(|s| s.material == Picks::Any));
}

#[test]
fn a_stamps_door_stays_wood_whatever_is_chosen() {
    let stamp = Stamp::from_text("stamp Door\nlevel 0\nm\nwalls 0\nd\n").unwrap();
    let mut w = surface();
    place(&mut w, &stamp, spot(4, 4), Some(material::STONE));
    let door = w
        .sites()
        .values()
        .find(|s| s.piece == Piece::Mechanism(sim::MechKind::Door))
        .expect("the door is on order");
    assert_eq!(door.material, Picks::Any);
}

#[test]
fn granite_blocks_build_a_granite_block_wall() {
    let mut w = room();
    let granite = material::block_of(material::GRANITE);
    let marble = material::block_of(material::MARBLE);
    goods(&mut w, at(3, 0, GROUND), marble, 2);
    goods(&mut w, at(4, 0, GROUND), granite, 2);
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, Some(granite));
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, granite));
    let left: u32 = w
        .piles()
        .values()
        .filter(|pile| pile.material == marble)
        .map(|pile| u32::from(pile.amount))
        .sum();
    assert_eq!(left, 2, "no marble was taken");
}

#[test]
fn a_generic_block_site_takes_any_kind_and_keeps_its_exact_material() {
    let mut w = room();
    let granite = material::block_of(material::GRANITE);
    goods(&mut w, at(3, 0, GROUND), granite, 2);
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, Some(material::BLOCK));
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, granite));
}

#[test]
fn stock_counts_every_kind_of_a_class() {
    let mut w = room();
    goods(&mut w, at(3, 1, GROUND), material::GRANITE, 3);
    goods(
        &mut w,
        at(4, 1, GROUND),
        material::block_of(material::MARBLE),
        2,
    );
    w.apply_pending();
    assert_eq!(w.stock(material::STONE), 4 + 3);
    assert_eq!(w.stock(material::GRANITE), 3);
    assert_eq!(w.stock(material::BLOCK), 2);
}

#[test]
fn a_wall_of_granite_takes_granite_and_not_the_nearer_marble() {
    let mut w = room();
    goods(&mut w, at(1, 0, GROUND), material::MARBLE, 4);
    goods(&mut w, at(10, 0, GROUND), material::GRANITE, 4);
    let p = at(5, 3, GROUND);
    plan_wall(&mut w, p, Some(material::GRANITE));
    run(&mut w, 2_500);
    assert_eq!(tile(&w, p), (Shape::Wall, material::GRANITE));
    assert_eq!(w.stock(material::MARBLE), 4);
}

fn plan_door(w: &mut World, p: Pos, material: Option<MaterialId>) {
    w.submit(Command::PlanMechanismOf {
        area: Area::single(p),
        kind: sim::MechKind::Door,
        material,
    });
    w.apply_pending();
}

#[test]
fn a_door_with_metal_picked_is_built_of_metal() {
    let mut w = room();
    goods(&mut w, at(3, 0, GROUND), material::IRON_BAR, 2);
    let p = at(5, 3, GROUND);
    plan_door(&mut w, p, Some(material::IRON_BAR));
    run(&mut w, 2_500);
    assert!(w.sites().is_empty());
    assert_eq!(w.door_material(p), Some(material::IRON_BAR));
}

#[test]
fn an_any_door_uses_wood_though_metal_is_nearer() {
    let mut w = room();
    goods(&mut w, at(1, 0, GROUND), material::METAL, 2);
    let p = at(5, 3, GROUND);
    plan_door(&mut w, p, None);
    run(&mut w, 2_500);
    assert!(w.sites().is_empty());
    assert_eq!(w.door_material(p), Some(material::WOOD));
    assert_eq!(w.stock(material::METAL), 2);
}

fn plan_piece(w: &mut World, area: Area, piece: Piece, materials: Picks) {
    w.submit(Command::PlanPiece {
        area,
        piece,
        materials,
    });
    w.apply_pending();
}

fn left(w: &World, material: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|pile| pile.material == material)
        .map(|pile| u32::from(pile.amount))
        .sum()
}

#[test]
fn a_workshop_of_two_parts_takes_both_picks() {
    let mut w = room();
    goods(&mut w, at(3, 0, GROUND), material::METAL, 3);
    goods(&mut w, at(10, 0, GROUND), material::OAK, 4);
    goods(&mut w, at(11, 0, GROUND), material::COPPER_BAR, 2);
    let p = at(5, 2, GROUND);
    let bench = Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter));
    let picks = Picks::Two(material::OAK, material::COPPER_BAR);
    plan_piece(&mut w, Area::single(p), bench, picks);
    assert_eq!(w.sites()[&p].material, picks);
    run(&mut w, 6_000);
    assert!(w.sites().is_empty(), "built");
    assert_eq!(left(&w, material::OAK), 2);
    assert_eq!(left(&w, material::COPPER_BAR), 1);
    assert_eq!(left(&w, material::WOOD), 4, "the nearer wood stayed");
    assert_eq!(left(&w, material::METAL), 3, "the nearer metal stayed");
}

#[test]
fn a_ramp_waits_for_its_pick_though_another_is_near() {
    let mut w = surface();
    goods(&mut w, spot(1, 0), material::STONE, 4);
    goods(&mut w, spot(2, 0), material::WOOD, 4);
    let p = spot(4, 4);
    plan_piece(
        &mut w,
        Area::single(p),
        Piece::Ramp,
        Picks::One(material::OAK),
    );
    assert!(w.sites().contains_key(&p));
    run(&mut w, 2_500);
    assert_eq!(w.site_short_of(p), Some(material::OAK));
    assert_eq!(left(&w, material::STONE), 4);
    assert_eq!(left(&w, material::WOOD), 4);
    goods(&mut w, spot(3, 0), material::OAK, 2);
    run(&mut w, 2_500);
    assert!(w.sites().is_empty(), "built");
    assert_eq!(tile(&w, p), (Shape::Ramp, material::OAK));
}

#[test]
fn a_stairwell_builds_its_stairs_of_the_pick() {
    let mut w = room();
    let p = at(5, 3, GROUND);
    let area = Area::new(p, p.up());
    plan_piece(&mut w, area, Piece::Stair, Picks::One(material::WOOD));
    let stairs: Vec<_> = w
        .sites()
        .values()
        .filter(|s| s.piece == Piece::Stair)
        .collect();
    assert!(!stairs.is_empty());
    assert!(
        stairs
            .iter()
            .all(|s| s.material == Picks::One(material::WOOD))
    );
    run(&mut w, 2_500);
    assert_eq!(left(&w, material::STONE), 4, "no stone was taken");
    assert!(left(&w, material::WOOD) < 4);
}

#[test]
fn a_piece_waiting_for_a_tree_keeps_both_picks() {
    let mut w = surface();
    let p = spot(5, 5);
    w.submit(Command::AddItem {
        at: spot(0, 0),
        kind: ItemKind::Axe,
        material: material::STONE,
    });
    w.submit(Command::PlantTree { at: p, grown: true });
    w.apply_pending();
    assert!(w.trees().contains_key(&p));
    let bench = Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge));
    let granite = material::block_of(material::GRANITE);
    let picks = Picks::Two(granite, material::IRON_BAR);
    plan_piece(&mut w, Area::single(p), bench, picks);
    assert!(w.sites().is_empty(), "the tree is in the way");
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), w.state_hash());
    let mut w = loaded;
    for (material, amount) in [(granite, 2), (material::IRON_BAR, 2)] {
        goods(&mut w, spot(1, 1), material, amount);
    }
    for _ in 0..6_000 {
        w.step();
        if let Some(site) = w.sites().get(&p) {
            assert_eq!(site.material, picks);
            return;
        }
    }
    panic!("the site never came");
}
