use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, ItemKind, Labors, Map, MaterialId, Piece,
    Pos, Shape, Tile, WorkshopKind, World, material,
};

const BED: Piece = Piece::Furniture(Furniture::Bed);

/// A walled-in 8 by 5 floor room at z 5 with citizens along the bottom
/// row, food and drink in the corners, and `stone` single units of stone
/// along the top row.
fn room(citizens: i32, stone: i32) -> World {
    room_with(citizens, stone, |_| {})
}

fn room_with(citizens: i32, stone: i32, shape: impl FnOnce(&mut Map)) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    shape(&mut map);
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 0, 5),
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 0, 5),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 0, 5),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
    }
    for (at, material) in [
        (Pos::new(7, 0, 5), material::FOOD),
        (Pos::new(7, 1, 5), material::DRINK),
    ] {
        goods(&mut w, at, material, 100);
    }
    for x in 0..stone {
        goods(&mut w, Pos::new(x, 4, 5), material::STONE, 1);
    }
    w
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

/// A finished bed lying at `at`, of `m`.
fn bed_item(w: &mut World, at: Pos, m: MaterialId) {
    w.submit(Command::AddItem {
        at,
        kind: ItemKind::Bed,
        material: m,
    });
}

fn beds_lying(w: &World) -> usize {
    [
        material::STONE,
        material::WOOD,
        material::ORE,
        material::BLOCK,
    ]
    .iter()
    .map(|&m| w.item_count(ItemKind::Bed, m))
    .sum()
}

fn plan_bed(w: &mut World, at: Pos) {
    w.submit(Command::PlanFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
}

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

/// Steps the world until `done` or `ticks` run out, checking invariants
/// every tick.
fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&World) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
        if done(w) {
            break;
        }
    }
    events
}

const SITE: Pos = Pos::new(3, 2, 5);

#[test]
fn a_builder_fetches_the_bed_item_and_sets_it_up() {
    let mut w = room(1, 0);
    bed_item(&mut w, Pos::new(0, 4, 5), material::STONE);
    plan_bed(&mut w, SITE);
    w.apply_pending();
    assert!(w.sites().contains_key(&SITE));
    assert!(w.furniture().is_empty());
    let events = run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
    assert!(w.sites().is_empty());
    assert_eq!(beds_lying(&w), 0, "the item became the bed");
    assert!(events.contains(&Event::Built {
        at: SITE,
        piece: BED
    }));
    let c = w.citizens().iter().next().unwrap().1;
    assert!(c.build.is_none());
    assert_ne!(c.skills, sim::Skills::default());
    assert_eq!(c.skills.level(Labors::FARMING), 0);
}

#[test]
fn food_and_drink_do_not_build_anything() {
    let mut w = room(2, 0);
    plan_bed(&mut w, SITE);
    run(&mut w, 800, |_| false);
    let site = w.sites()[&SITE];
    assert_eq!((site.brought(), site.builder), (0, None));
    assert!(w.furniture().is_empty());
}

#[test]
fn only_citizens_with_the_building_labor_build() {
    let mut w = room(1, 0);
    bed_item(&mut w, Pos::new(5, 4, 5), material::WOOD);
    w.apply_pending();
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING.with(Labors::HAULING),
    });
    plan_bed(&mut w, SITE);
    run(&mut w, 800, |_| false);
    assert!(w.sites()[&SITE].item.is_none());
    assert_eq!(beds_lying(&w), 1);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL,
    });
    run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
}

#[test]
fn cancelling_a_site_leaves_the_bed_item_where_it_lies() {
    let mut w = room(1, 0);
    bed_item(&mut w, Pos::new(7, 4, 5), material::STONE);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| {
        w.citizens().iter().any(|(_, c)| c.build.is_some())
    });
    w.submit(Command::CancelDesignation {
        area: Area::single(SITE),
    });
    run(&mut w, 200, |_| false);
    assert!(w.sites().is_empty());
    assert!(w.furniture().is_empty());
    assert_eq!(beds_lying(&w), 1, "the bed is not lost");
    assert!(w.citizens().iter().all(|(_, c)| c.build.is_none()));
}

#[test]
fn a_bed_site_takes_a_bed_item_of_any_material() {
    for m in [material::STONE, material::WOOD] {
        let mut w = room(1, 0);
        bed_item(&mut w, Pos::new(7, 4, 5), m);
        goods(&mut w, Pos::new(6, 4, 5), material::STONE, 5);
        plan_bed(&mut w, SITE);
        run(&mut w, 3000, |w| !w.furniture().is_empty());
        assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
        assert_eq!(on_ground(&w, material::STONE), 5, "no loose stone used");
    }
}

#[test]
fn loose_stone_and_ore_never_make_a_bed() {
    let mut w = room(1, 4);
    goods(&mut w, Pos::new(7, 4, 5), material::ORE, 4);
    plan_bed(&mut w, SITE);
    run(&mut w, 1500, |_| false);
    let site = w.sites()[&SITE];
    assert_eq!((site.brought(), site.builder), (0, None));
    assert_eq!(site.wanted_item(), Some(ItemKind::Bed));
    assert!(w.furniture().is_empty());
}

#[test]
fn sites_wait_without_searching_once_the_item_is_spoken_for() {
    // One bed, many sites: the first takes it, the rest wait and nobody
    // is sent anywhere.
    let mut w = room(3, 0);
    bed_item(&mut w, Pos::new(7, 4, 5), material::STONE);
    for x in 0..6 {
        plan_bed(&mut w, Pos::new(x, 2, 5));
    }
    run(&mut w, 10, |_| false);
    let builders = w
        .citizens()
        .iter()
        .filter(|(_, c)| c.build.is_some())
        .count();
    assert_eq!(builders, 1);
    assert_eq!(
        w.sites().values().filter(|s| s.builder.is_some()).count(),
        1
    );
}

#[test]
fn several_builders_finish_several_beds() {
    let mut w = room(4, 0);
    for (x, m) in [
        (5, material::STONE),
        (6, material::WOOD),
        (7, material::STONE),
    ] {
        bed_item(&mut w, Pos::new(x, 4, 5), m);
    }
    for x in 1..4 {
        plan_bed(&mut w, Pos::new(x, 2, 5));
    }
    run(&mut w, 4000, |w| w.sites().is_empty());
    assert_eq!(w.furniture().len(), 3);
    assert_eq!(beds_lying(&w), 0);
}

#[test]
fn digging_out_the_floor_under_a_site_drops_it() {
    let mut w = room(1, 0);
    bed_item(&mut w, Pos::new(7, 4, 5), material::STONE);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| {
        w.citizens().iter().any(|(_, c)| c.build.is_some())
    });
    w.submit(Command::Designate {
        area: Area::single(SITE),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 3000, |w| {
        w.map().get(SITE).unwrap().shape() == Shape::Open
    });
    assert!(w.sites().is_empty());
    assert!(w.furniture().is_empty());
    run(&mut w, 200, |_| false);
    assert_eq!(beds_lying(&w), 1, "the bed is not lost to the dig");
}

#[test]
fn plain_floor_only() {
    let mut w = room(0, 0);
    w.submit(Command::PlaceFurniture {
        area: Area::single(SITE),
        furniture: Furniture::Bed,
    });
    plan_bed(&mut w, SITE);
    plan_bed(&mut w, Pos::new(3, 6, 5));
    plan_bed(&mut w, Pos::new(4, 2, 5));
    plan_bed(&mut w, Pos::new(4, 2, 5));
    w.apply_pending();
    assert_eq!(
        w.sites().keys().copied().collect::<Vec<_>>(),
        [Pos::new(4, 2, 5)]
    );
}

fn plan_wall(w: &mut World, at: Pos) {
    w.submit(Command::PlanWall {
        area: Area::single(at),
        material: None,
    });
}

#[test]
fn a_wall_takes_a_block_and_turns_the_floor_to_wall() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(6, 4, 5), material::BLOCK, 2);
    let wall = Pos::new(3, 3, 5);
    goods(&mut w, wall, material::FOOD, 4);
    plan_wall(&mut w, wall);
    let events = run(&mut w, 3_000, |w| w.sites().is_empty());
    assert!(events.contains(&Event::Built {
        at: wall,
        piece: Piece::Wall
    }));
    let tile = w.map().get(wall).unwrap();
    assert_eq!(
        (tile.shape(), tile.material()),
        (Shape::Wall, material::BLOCK)
    );
    assert_eq!(on_ground(&w, material::BLOCK), 1);
    assert_eq!(
        on_ground(&w, material::FOOD),
        100 + 4,
        "the goods moved off"
    );
    assert!(w.piles().get(&wall).is_none());
    let c = w.citizens().iter().next().unwrap().1;
    assert_ne!(c.pos, wall, "the builder stepped off");
    assert!(c.build.is_none());
}

#[test]
fn a_wall_goes_up_of_any_building_material() {
    for m in [
        material::STONE,
        material::ORE,
        material::WOOD,
        material::METAL,
    ] {
        let mut w = room(1, 0);
        goods(&mut w, Pos::new(6, 4, 5), m, 1);
        let wall = Pos::new(3, 3, 5);
        plan_wall(&mut w, wall);
        run(&mut w, 3_000, |w| w.sites().is_empty());
        let tile = w.map().get(wall).unwrap();
        assert_eq!((tile.shape(), tile.material()), (Shape::Wall, m));
    }
}

#[test]
fn digging_out_a_built_wall_gives_the_block_back() {
    let mut w = room(1, 0);
    let wall = Pos::new(3, 3, 5);
    goods(&mut w, Pos::new(6, 4, 5), material::BLOCK, 1);
    plan_wall(&mut w, wall);
    run(&mut w, 3_000, |w| w.sites().is_empty());
    assert_eq!(on_ground(&w, material::BLOCK), 0);
    w.submit(Command::Designate {
        area: Area::single(wall),
        order: DigOrder::new(DigKind::Floor),
    });
    run(&mut w, 2_000, |w| on_ground(w, material::BLOCK) == 1);
    assert_eq!(w.map().get(wall).unwrap().shape(), Shape::Floor);
    assert_eq!(on_ground(&w, material::BLOCK), 1);
}

#[test]
fn a_wall_that_would_shut_its_builder_in_is_not_raised() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let at = Pos::new(2, 2, 5);
    map.set(at, Tile::new(material::STONE, Shape::Floor));
    map.reveal_from([at]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen { at });
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at,
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    goods(&mut w, at, material::BLOCK, 1);
    plan_wall(&mut w, at);
    let events = run(&mut w, 1_000, |w| w.sites().is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::Built { .. })));
    assert_eq!(w.map().get(at).unwrap().shape(), Shape::Floor);
    assert_eq!(on_ground(&w, material::BLOCK), 1);
}

#[test]
fn a_wall_that_would_shut_a_digger_in_a_pocket_is_not_raised() {
    let (alcove, mouth) = (Pos::new(3, 5, 5), Pos::new(3, 4, 5));
    let mut w = room_with(0, 0, |map| {
        map.set(alcove, Tile::new(material::STONE, Shape::Floor));
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    w.submit(Command::SpawnCitizen { at: alcove });
    w.submit(Command::AddItem {
        at: alcove,
        kind: ItemKind::Pick,
        material: material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::new(Pos::new(3, 6, 5), Pos::new(3, 12, 5)),
        order: DigOrder::new(DigKind::Floor),
    });
    goods(&mut w, Pos::new(1, 0, 5), material::BLOCK, 1);
    plan_wall(&mut w, mouth);
    let events = run(&mut w, 600, |w| w.sites().is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::Built { .. })));
    assert_eq!(w.map().get(mouth).unwrap().shape(), Shape::Floor);
}

#[test]
fn a_stonecutter_waits_for_metal() {
    let mut w = room(1, 4);
    let piece = Furniture::Workshop(WorkshopKind::Stonecutter);
    w.submit(Command::PlanFurniture {
        area: Area::single(SITE),
        furniture: piece,
    });
    run(&mut w, 2_000, |_| false);
    let site = w.sites()[&SITE];
    assert_eq!(site.brought(), 2, "the stone part only");
    assert!(!site.supplied());
    assert_eq!(site.wanted(material::METAL), 1);
    assert_eq!(site.wanted(material::STONE), 0);
    goods(&mut w, Pos::new(6, 4, 5), material::METAL, 3);
    run(&mut w, 2_000, |w| w.sites().is_empty());
    assert!(w.workshops().contains_key(&SITE));
    assert_eq!(on_ground(&w, material::METAL), 2);
    assert_eq!(on_ground(&w, material::STONE), 2);
}

#[test]
fn loose_blocks_and_metal_do_not_make_a_bed() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(6, 4, 5), material::BLOCK, 3);
    goods(&mut w, Pos::new(5, 4, 5), material::METAL, 3);
    plan_bed(&mut w, SITE);
    run(&mut w, 1_000, |_| false);
    assert!(w.furniture().is_empty());
    assert_eq!(w.sites()[&SITE].brought(), 0);
    assert_eq!(on_ground(&w, material::BLOCK), 3);
    assert_eq!(on_ground(&w, material::METAL), 3);
}

fn deconstruct(w: &mut World, at: Pos) {
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Deconstruct),
    });
    w.apply_pending();
}

#[test]
fn a_built_wall_comes_down_to_floor_and_drops_its_block() {
    let mut w = room_with(1, 0, |m| {
        m.set(
            SITE,
            Tile::new(material::BLOCK, Shape::Wall).with_built(true),
        )
    });
    deconstruct(&mut w, SITE);
    assert!(w.map().get(SITE).unwrap().designated());
    run(&mut w, 3000, |w| {
        w.map().get(SITE).unwrap().shape() == Shape::Floor
    });
    assert_eq!(w.map().get(SITE).unwrap().shape(), Shape::Floor);
    assert_eq!(on_ground(&w, material::BLOCK), 1);
    assert_eq!(
        on_ground(&w, material::STONE),
        0,
        "it was dug, not taken down"
    );
}

#[test]
fn natural_rock_cannot_be_deconstructed() {
    let rock = Pos::new(8, 2, 5);
    let mut w = room(1, 0);
    deconstruct(&mut w, rock);
    assert!(!w.map().get(rock).unwrap().designated());
    run(&mut w, 500, |_| false);
    assert_eq!(w.map().get(rock).unwrap().shape(), Shape::Wall);
}

#[test]
fn a_bed_is_taken_down_and_leaves_the_floor() {
    let mut w = room(1, 0);
    bed_item(&mut w, Pos::new(0, 4, 5), material::STONE);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
    deconstruct(&mut w, SITE);
    run(&mut w, 3000, |w| w.furniture().is_empty());
    assert!(w.furniture().is_empty(), "the bed is still up");
    assert_eq!(w.map().get(SITE).unwrap().shape(), Shape::Floor);
    assert_eq!(beds_lying(&w), 1, "the bed item came back");
    assert_eq!(
        on_ground(&w, material::STONE),
        0,
        "the bed was duplicated as stone"
    );
}

#[test]
fn a_workshop_made_of_parts_gives_its_parts_back() {
    let mut w = room(1, 4);
    goods(&mut w, Pos::new(6, 4, 5), material::METAL, 3);
    w.submit(Command::PlanFurniture {
        area: Area::single(SITE),
        furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
    });
    run(&mut w, 4_000, |w| w.workshops().contains_key(&SITE));
    assert!(w.workshops().contains_key(&SITE));
    assert_eq!(on_ground(&w, material::METAL), 2);
    assert_eq!(on_ground(&w, material::STONE), 2);
    deconstruct(&mut w, SITE);
    run(&mut w, 3000, |w| w.workshops().is_empty());
    assert!(w.workshops().is_empty(), "the workshop is still up");
    assert_eq!(on_ground(&w, material::METAL), 3);
    assert_eq!(on_ground(&w, material::STONE), 4);
}

#[test]
fn a_ballista_is_built_over_three_by_three_and_comes_down_from_any_tile() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(6, 4, 5), material::WOOD, 6);
    goods(&mut w, Pos::new(7, 4, 5), material::METAL, 2);
    w.submit(Command::PlanFurniture {
        area: Area::single(SITE),
        furniture: Furniture::Ballista,
    });
    run(&mut w, 4_000, |w| w.engines().contains_key(&SITE));
    assert!(w.engines().contains_key(&SITE), "the ballista is built");
    let tiles = Furniture::Ballista.footprint(SITE);
    assert_eq!(tiles.len(), 9);
    for t in &tiles {
        assert_eq!(w.engine_at(*t), Some(SITE), "{t:?}");
        assert!(w.furniture().contains_key(t), "{t:?}");
    }
    assert_eq!(w.furniture()[&SITE], Furniture::Ballista);
    assert_eq!(w.furniture().len(), 9);
    assert_eq!(on_ground(&w, material::WOOD), 0);
    assert_eq!(on_ground(&w, material::METAL), 0);

    let corner = SITE.offset(1, 1, 0);
    deconstruct(&mut w, corner);
    run(&mut w, 3_000, |w| w.engines().is_empty());
    assert!(w.engines().is_empty(), "the ballista is still up");
    assert!(w.furniture().is_empty(), "annex tiles are left behind");
    assert_eq!(on_ground(&w, material::WOOD), 6);
    assert_eq!(on_ground(&w, material::METAL), 2);
    w.check_invariants().unwrap();
}

#[test]
fn a_ballista_is_not_planned_where_its_footprint_does_not_fit() {
    let mut w = room(1, 0);
    let edge = Pos::new(0, 2, 5);
    assert!(w.piece_misfit(edge, Furniture::Ballista).is_some());
    assert!(w.piece_misfit(SITE, Furniture::Ballista).is_none());
    w.submit(Command::PlanFurniture {
        area: Area::single(edge),
        furniture: Furniture::Ballista,
    });
    w.step();
    assert!(w.sites().is_empty(), "wall in the way of a corner");
}

#[test]
fn a_built_floor_comes_up_to_open_air_and_drops_its_block() {
    let mut w = room_with(1, 0, |m| {
        m.set(
            SITE,
            Tile::new(material::BLOCK, Shape::Floor).with_built(true),
        )
    });
    deconstruct(&mut w, SITE);
    run(&mut w, 3000, |w| {
        w.map().get(SITE).unwrap().shape() != Shape::Floor
    });
    assert_eq!(w.map().get(SITE).unwrap().shape(), Shape::Open);
    assert_eq!(on_ground(&w, material::BLOCK), 1);
}
