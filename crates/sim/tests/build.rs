use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, Labors, Map, MaterialId, Piece, Pos, Shape,
    Tile, WorkshopKind, World, material,
};

const BED: Piece = Piece::Furniture(Furniture::Bed);

/// A walled-in 8 by 5 floor room at z 5 with citizens along the bottom
/// row, food and drink in the corners, and `stone` single units of stone
/// along the top row.
fn room(citizens: i32, stone: i32) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 0, 5),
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
fn a_builder_fetches_stone_load_by_load_and_builds_the_bed() {
    let mut w = room(1, 5);
    plan_bed(&mut w, SITE);
    w.apply_pending();
    assert!(w.sites().contains_key(&SITE));
    assert!(w.furniture().is_empty());
    let events = run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
    assert!(w.sites().is_empty());
    assert_eq!(on_ground(&w, material::STONE), 5 - u32::from(BED.units()));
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
    let mut w = room(1, 5);
    w.apply_pending();
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING.with(Labors::HAULING),
    });
    plan_bed(&mut w, SITE);
    run(&mut w, 800, |_| false);
    assert_eq!(w.sites()[&SITE].brought(), 0);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL,
    });
    run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
}

#[test]
fn cancelling_a_site_gives_back_what_it_was_brought() {
    let mut w = room(1, 5);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| {
        w.sites().get(&SITE).is_some_and(|s| s.brought() >= 2)
    });
    assert!(w.sites()[&SITE].brought() >= 2);
    w.submit(Command::CancelDesignation {
        area: Area::single(SITE),
    });
    run(&mut w, 200, |_| false);
    assert!(w.sites().is_empty());
    assert!(w.furniture().is_empty());
    assert_eq!(on_ground(&w, material::STONE), 5);
    assert!(w.citizens().iter().all(|(_, c)| c.build.is_none()));
}

#[test]
fn a_site_takes_stone_and_ore_in_any_mix() {
    let mut w = room(1, 1);
    goods(&mut w, Pos::new(7, 4, 5), material::ORE, 10);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| !w.furniture().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
    assert_eq!(on_ground(&w, material::STONE), 0);
    assert_eq!(on_ground(&w, material::ORE), 8);
}

#[test]
fn cancelling_a_mixed_site_gives_back_each_material() {
    let mut w = room(1, 1);
    goods(&mut w, Pos::new(7, 4, 5), material::ORE, 1);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| w.sites()[&SITE].brought() == 2);
    assert_eq!(w.sites()[&SITE].delivered, [1, 1, 0, 0, 0]);
    w.submit(Command::CancelDesignation {
        area: Area::single(SITE),
    });
    run(&mut w, 1, |_| false);
    assert_eq!(on_ground(&w, material::STONE), 1);
    assert_eq!(on_ground(&w, material::ORE), 1);
}

#[test]
fn sites_wait_without_searching_once_the_material_is_spoken_for() {
    // One unit of stone, many sites: the first takes it, the rest wait
    // and nobody is sent anywhere.
    let mut w = room(3, 1);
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
    let mut w = room(4, 8);
    goods(&mut w, Pos::new(7, 3, 5), material::STONE, 2);
    for x in 1..4 {
        plan_bed(&mut w, Pos::new(x, 2, 5));
    }
    run(&mut w, 4000, |w| w.sites().is_empty());
    assert_eq!(w.furniture().len(), 3);
    assert_eq!(
        on_ground(&w, material::STONE),
        10 - 3 * u32::from(BED.units())
    );
}

#[test]
fn digging_out_the_floor_under_a_site_drops_it() {
    // Too little stone to finish, so the dig always comes first.
    let mut w = room(1, 2);
    plan_bed(&mut w, SITE);
    run(&mut w, 3000, |w| {
        w.sites().get(&SITE).is_some_and(|s| s.brought() >= 1)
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
    // Channelling a floor yields nothing, so all the stone is what was
    // brought.
    assert_eq!(on_ground(&w, material::STONE), 2);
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
    goods(&mut w, at, material::BLOCK, 1);
    plan_wall(&mut w, at);
    let events = run(&mut w, 1_000, |w| w.sites().is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::Built { .. })));
    assert_eq!(w.map().get(at).unwrap().shape(), Shape::Floor);
    assert_eq!(on_ground(&w, material::BLOCK), 1);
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
fn beds_can_be_built_from_blocks() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(6, 4, 5), material::BLOCK, 3);
    goods(&mut w, Pos::new(5, 4, 5), material::METAL, 3);
    plan_bed(&mut w, SITE);
    run(&mut w, 3_000, |w| w.sites().is_empty());
    assert_eq!(w.furniture().get(&SITE), Some(&Furniture::Bed));
    assert_eq!(on_ground(&w, material::BLOCK), 0);
    assert_eq!(on_ground(&w, material::METAL), 3, "beds take no metal");
}
