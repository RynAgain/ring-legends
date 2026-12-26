use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, Labors, Link, Map, MaterialId, Piece, Pos,
    Shape, Tile, WorkshopKind, World, material,
};

/// A walled-in 8 by 5 floor room at z 5 with citizens along the bottom
/// row, food and drink in the corners, and `stone` single units of stone
/// along the top row.
fn room(citizens: i32, stone: i32) -> World {
    room_with(citizens, stone, &[])
}

/// [`room`] with soil floor on the tiles `soil`.
fn room_with(citizens: i32, stone: i32, soil: &[Pos]) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    for &p in soil {
        map.set(p, Tile::new(material::SOIL, Shape::Floor));
    }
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

fn place_shop(w: &mut World, kind: WorkshopKind) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(SHOP),
        furniture: Furniture::Workshop(kind),
    });
}

fn orders(w: &mut World, orders: u16) {
    if orders == 0 {
        w.submit(Command::QueueClear { at: SHOP });
    } else {
        w.submit(Command::QueueAdd {
            at: SHOP,
            recipe: 0,
            count: orders,
        });
    }
}

/// Stone on the ground, held at workshops and carried by crafters.
fn stone(w: &World) -> u32 {
    let held: u32 = w.workshops().values().map(|s| u32::from(s.held)).sum();
    let carried: u32 = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.craft.and_then(|c| c.fetch))
        .filter(|f| f.carrying)
        .map(|f| u32::from(f.amount))
        .sum();
    on_ground(w, material::STONE) + held + carried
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

const SHOP: Pos = Pos::new(3, 2, 5);

fn crafted(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Crafted { .. }))
        .count()
}

#[test]
fn a_crafter_fetches_input_and_makes_each_order() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 2);
    let events = run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 2);
    assert!(events.contains(&Event::Crafted {
        at: SHOP,
        material: material::BLOCK,
        amount: 2
    }));
    assert_eq!(on_ground(&w, material::STONE), 1);
    assert_eq!(on_ground(&w, material::BLOCK), 4);
    let shop = &w.workshops()[&SHOP];
    assert_eq!((shop.held, shop.worker, shop.progress), (0, None, 0));
    let c = w.citizens().iter().next().unwrap().1;
    assert!(c.idle());
}

#[test]
fn products_are_hauled_to_a_stockpile() {
    let mut w = room(2, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::ORE, 4);
    place_shop(&mut w, WorkshopKind::Smelter);
    orders(&mut w, 2);
    // Room for the food and drink too.
    let stockpile = Area::new(Pos::new(0, 3, 5), Pos::new(7, 4, 5));
    w.submit(Command::SetStockpile {
        area: stockpile,
        on: true,
    });
    let stocked = |w: &World| -> u32 {
        w.piles()
            .iter()
            .filter(|(p, pile)| stockpile.contains(**p) && pile.material == material::METAL)
            .map(|(_, pile)| u32::from(pile.amount))
            .sum()
    };
    run(&mut w, 5_000, |w| stocked(w) == 2);
    assert_eq!(stocked(&w), 2);
    assert_eq!(on_ground(&w, material::METAL), 2);
    assert_eq!(on_ground(&w, material::ORE), 0);
}

#[test]
fn a_planned_workshop_is_built_like_a_bed() {
    let mut w = room(1, 5);
    let furniture = Furniture::Workshop(WorkshopKind::Smelter);
    w.submit(Command::PlanFurniture {
        area: Area::single(SHOP),
        furniture,
    });
    let events = run(&mut w, 3_000, |w| !w.workshops().is_empty());
    let piece = Piece::Furniture(furniture);
    assert!(events.contains(&Event::Built { at: SHOP, piece }));
    assert_eq!(w.workshops()[&SHOP].kind, WorkshopKind::Smelter);
    assert_eq!(w.workshops()[&SHOP].orders, 0);
    assert_eq!(on_ground(&w, material::STONE), 5 - u32::from(piece.units()));
}

#[test]
fn nobody_crafts_without_orders_or_the_labor() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    run(&mut w, 300, |_| false);
    assert_eq!(stone(&w), 5);
    assert!(w.workshops()[&SHOP].worker.is_none());

    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL.toggle(Labors::CRAFTING),
    });
    orders(&mut w, 1);
    run(&mut w, 300, |_| false);
    assert!(w.workshops()[&SHOP].worker.is_none());
    assert_eq!(w.workshops()[&SHOP].held, 0);

    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL,
    });
    let events = run(&mut w, 3_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 1);
}

#[test]
fn clearing_orders_mid_craft_frees_the_crafter_and_keeps_every_unit() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 3);
    run(&mut w, 3_000, |w| {
        w.citizens()
            .iter()
            .any(|(_, c)| c.craft.and_then(|c| c.fetch).is_some_and(|f| f.carrying))
    });
    orders(&mut w, 0);
    run(&mut w, 1, |_| false);
    let c = w.citizens().iter().next().unwrap().1;
    assert!(c.craft.is_none());
    assert!(w.workshops()[&SHOP].worker.is_none());
    assert_eq!(stone(&w), 5);
    run(&mut w, 300, |_| false);
    assert_eq!(stone(&w), 5);
}

#[test]
fn digging_out_a_workshop_puts_its_input_back_down() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 1);
    run(&mut w, 3_000, |w| w.workshops()[&SHOP].held > 0);
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING,
    });
    w.submit(Command::Designate {
        area: Area::single(SHOP),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 3_000, |w| w.workshops().is_empty());
    assert!(w.furniture().is_empty());
    assert_eq!(stone(&w), 5);
}

fn citizen(w: &World, x: i32) -> sim::CitizenId {
    w.citizens()
        .iter()
        .find(|(_, c)| c.pos == Pos::new(x, 0, 5))
        .unwrap()
        .0
}

fn allow(w: &mut World, citizen: sim::CitizenId, allowed: bool) {
    w.submit(Command::SetAllowed {
        at: SHOP,
        citizen,
        allowed,
    });
}

#[test]
fn only_citizens_on_the_profile_work_the_shop() {
    let mut w = room(2, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    let (near, far) = (citizen(&w, 1), citizen(&w, 0));
    allow(&mut w, far, true);
    orders(&mut w, 2);
    let mut workers = Vec::new();
    let events = run(&mut w, 5_000, |w| {
        workers.extend(w.workshops()[&SHOP].worker);
        w.workshops()[&SHOP].orders == 0
    });
    assert_eq!(crafted(&events), 2);
    assert!(!workers.is_empty());
    assert!(workers.iter().all(|&c| c == far), "{workers:?} vs {near:?}");
}

#[test]
fn taking_the_crafter_off_the_profile_stops_them_and_keeps_every_unit() {
    let mut w = room(2, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    let (a, b) = (citizen(&w, 0), citizen(&w, 1));
    allow(&mut w, a, true);
    orders(&mut w, 2);
    run(&mut w, 3_000, |w| w.workshops()[&SHOP].worker == Some(a));
    allow(&mut w, b, true);
    allow(&mut w, a, false);
    run(&mut w, 1, |_| false);
    let held = w.citizens().get(a).unwrap();
    assert!(held.craft.is_none());
    assert_ne!(w.workshops()[&SHOP].worker, Some(a));
    assert_eq!(stone(&w), 5);
    let mut workers = Vec::new();
    let events = run(&mut w, 5_000, |w| {
        workers.extend(w.workshops()[&SHOP].worker);
        w.workshops()[&SHOP].orders == 0
    });
    assert_eq!(crafted(&events), 2);
    assert!(workers.iter().all(|&c| c == b));
}

#[test]
fn a_profile_of_nobody_waiting_leaves_the_shop_idle_and_emptying_it_reopens() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    let cid = citizen(&w, 0);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::MINING,
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 0, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 0, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 0, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.apply_pending();
    allow(&mut w, cid, true);
    orders(&mut w, 1);
    run(&mut w, 500, |_| false);
    assert!(w.workshops()[&SHOP].worker.is_none());
    assert_eq!(w.workshops()[&SHOP].held, 0);
    allow(&mut w, cid, false);
    let events = run(&mut w, 3_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 1);
}

#[test]
fn the_dead_leave_every_profile() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..3 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(Pos::new(3, 1, 5)),
        furniture: Furniture::Workshop(WorkshopKind::Smelter),
    });
    w.apply_pending();
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetAllowed {
        at: Pos::new(3, 1, 5),
        citizen: cid,
        allowed: true,
    });
    w.apply_pending();
    assert_eq!(w.workshops()[&Pos::new(3, 1, 5)].allowed.len(), 1);
    let events = run(&mut w, 200_000, |w| w.citizens().is_empty());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::CitizenDied { citizen, .. } if *citizen == cid))
    );
    assert!(w.workshops()[&Pos::new(3, 1, 5)].allowed.is_empty());
    w.submit(Command::SetAllowed {
        at: Pos::new(3, 1, 5),
        citizen: cid,
        allowed: true,
    });
    w.apply_pending();
    assert!(w.workshops()[&Pos::new(3, 1, 5)].allowed.is_empty());
}

fn stockpile(w: &mut World, area: Area, on: bool) {
    w.submit(Command::SetStockpile { area, on });
}

fn link(w: &mut World, tile: Pos, link: Link, on: bool) {
    w.submit(Command::LinkStockpile {
        at: SHOP,
        tile,
        link,
        on,
    });
}

fn amount_at(w: &World, p: Pos) -> u16 {
    w.piles().get(&p).map_or(0, |pile| pile.amount)
}

#[test]
fn a_take_from_link_keeps_the_crafter_to_linked_input() {
    let mut w = room(1, 0);
    w.apply_pending();
    let cid = citizen(&w, 0);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::CRAFTING,
    });
    let (near, far) = (Pos::new(3, 3, 5), Pos::new(0, 4, 5));
    goods(&mut w, near, material::STONE, 5);
    goods(&mut w, far, material::STONE, 2);
    stockpile(&mut w, Area::new(far, far.offset(1, 0, 0)), true);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    link(&mut w, far.offset(1, 0, 0), Link::TakeFrom, true);
    w.apply_pending();
    assert_eq!(w.workshops()[&SHOP].take_from.len(), 2);
    orders(&mut w, 2);
    let events = run(&mut w, 5_000, |_| false);
    assert_eq!(crafted(&events), 1);
    assert_eq!(amount_at(&w, near), 5);
    assert_eq!(amount_at(&w, far), 0);
    assert_eq!(w.workshops()[&SHOP].orders, 1);
}

#[test]
fn relinking_mid_fetch_sends_the_crafter_to_the_new_stockpile() {
    let mut w = room(1, 0);
    w.apply_pending();
    let cid = citizen(&w, 0);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::CRAFTING,
    });
    let (a, b) = (Pos::new(7, 4, 5), Pos::new(0, 4, 5));
    goods(&mut w, a, material::STONE, 2);
    goods(&mut w, b, material::STONE, 2);
    stockpile(&mut w, Area::single(a), true);
    stockpile(&mut w, Area::single(b), true);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    link(&mut w, a, Link::TakeFrom, true);
    orders(&mut w, 1);
    run(&mut w, 3_000, |w| {
        w.citizens()
            .iter()
            .any(|(_, c)| c.craft.and_then(|c| c.fetch).is_some_and(|f| f.from == a))
    });
    link(&mut w, b, Link::TakeFrom, true);
    link(&mut w, a, Link::TakeFrom, false);
    run(&mut w, 1, |_| false);
    assert!(
        w.citizens()
            .iter()
            .all(|(_, c)| c.craft.and_then(|c| c.fetch).is_none_or(|f| f.from != a))
    );
    let events = run(&mut w, 3_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 1);
    assert_eq!((amount_at(&w, a), amount_at(&w, b)), (2, 0));

    stockpile(&mut w, Area::single(b), false);
    run(&mut w, 1, |_| false);
    assert!(w.workshops()[&SHOP].take_from.is_empty());
}

#[test]
fn a_give_to_link_sends_products_past_nearer_stockpiles() {
    let mut w = room(2, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::ORE, 4);
    let near = Area::new(Pos::new(2, 3, 5), Pos::new(3, 3, 5));
    let far = Area::new(Pos::new(5, 4, 5), Pos::new(6, 4, 5));
    // Food and drink stay put, so they fill neither.
    stockpile(
        &mut w,
        Area::new(Pos::new(7, 0, 5), Pos::new(7, 1, 5)),
        true,
    );
    stockpile(&mut w, near, true);
    stockpile(&mut w, far, true);
    place_shop(&mut w, WorkshopKind::Smelter);
    w.apply_pending();
    link(&mut w, Pos::new(5, 4, 5), Link::GiveTo, true);
    orders(&mut w, 2);
    let metal_in = |w: &World, area: Area| -> u32 {
        w.piles()
            .iter()
            .filter(|(p, pile)| area.contains(**p) && pile.material == material::METAL)
            .map(|(_, pile)| u32::from(pile.amount))
            .sum()
    };
    run(&mut w, 8_000, |w| metal_in(w, far) == 2);
    assert_eq!(metal_in(&w, far), 2);
    assert_eq!(metal_in(&w, near), 0);
}

fn keep(w: &mut World, keep: u16) {
    w.submit(Command::KeepSet {
        at: SHOP,
        recipe: 0,
        keep,
    });
}

#[test]
fn a_standing_order_makes_up_the_stock_and_stops() {
    let mut w = room(1, 8);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    keep(&mut w, 3);
    let events = run(&mut w, 5_000, |w| on_ground(w, material::BLOCK) >= 3);
    assert_eq!(crafted(&events), 2);
    let events = run(&mut w, 1_000, |_| false);
    assert_eq!(crafted(&events), 0);
    assert_eq!(on_ground(&w, material::BLOCK), 4);
    assert_eq!(w.workshops()[&SHOP].orders, 0);
}

#[test]
fn a_standing_order_replaces_what_builders_use() {
    let mut w = room(1, 2);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    keep(&mut w, 2);
    run(&mut w, 5_000, |w| on_ground(w, material::BLOCK) == 2);
    w.submit(Command::PlanWall {
        area: Area::new(Pos::new(5, 2, 5), Pos::new(6, 2, 5)),
        material: None,
    });
    run(&mut w, 8_000, |w| {
        w.sites().is_empty() && on_ground(w, material::BLOCK) == 0
    });
    assert!(w.sites().is_empty());
    goods(&mut w, Pos::new(0, 4, 5), material::STONE, 2);
    let events = run(&mut w, 8_000, |w| on_ground(w, material::BLOCK) == 2);
    assert_eq!(crafted(&events), 1);
    assert_eq!(on_ground(&w, material::BLOCK), 2);
}

#[test]
fn ending_a_standing_order_keeps_its_orders_and_manual_orders_stay() {
    let mut w = room(1, 0);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 4);
    keep(&mut w, 2);
    run(&mut w, 20, |_| false);
    assert_eq!(w.workshops()[&SHOP].orders, 4);
    orders(&mut w, 0);
    run(&mut w, 20, |_| false);
    assert_eq!(w.workshops()[&SHOP].orders, 1);
    keep(&mut w, 0);
    orders(&mut w, 0);
    run(&mut w, 20, |_| false);
    assert_eq!(w.workshops()[&SHOP].orders, 0);
}

#[test]
fn crafting_teaches_the_crafter_a_point_for_each_tick_of_work() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 2);
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    let c = w.citizens().iter().next().unwrap().1;
    assert_ne!(c.skills, sim::Skills::default());
    assert_eq!(c.skills.level(Labors::MINING), 0);
}

fn bench_tiles(w: &World) -> usize {
    w.furniture()
        .values()
        .filter(|f| matches!(f, Furniture::Workshop(_) | Furniture::Annex))
        .count()
}

fn place_at(w: &mut World, kind: WorkshopKind, at: Pos) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Workshop(kind),
    });
    w.apply_pending();
}

#[test]
fn a_bench_covers_its_footprint_and_every_tile_leads_to_it() {
    let mut w = room(0, 0);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    assert_eq!(bench_tiles(&w), 9);
    assert_eq!(w.furniture()[&Pos::new(2, 1, 5)], Furniture::Annex);
    assert_eq!(w.furniture()[&Pos::new(4, 3, 5)], Furniture::Annex);
    assert_eq!(w.workshop_at(Pos::new(2, 1, 5)), Some(SHOP));
    assert_eq!(w.workshop_at(SHOP), Some(SHOP));
    assert_eq!(w.workshop_at(Pos::new(5, 2, 5)), None);

    let mut w = room(0, 0);
    place_shop(&mut w, WorkshopKind::Mechanic);
    w.apply_pending();
    assert_eq!(bench_tiles(&w), 3, "a mechanic's bench is three by one");
    assert_eq!(w.workshop_at(Pos::new(4, 2, 5)), Some(SHOP));
    assert_eq!(w.workshop_at(Pos::new(3, 3, 5)), None);
}

#[test]
fn a_bench_needs_all_its_tiles_free_floor() {
    let edge = Pos::new(0, 2, 5);
    let mut w = room(0, 0);
    place_at(&mut w, WorkshopKind::Stonecutter, edge);
    assert!(w.workshops().is_empty(), "a wall is in the footprint");
    assert_eq!(bench_tiles(&w), 0, "no partial annex");

    for blocker in ["bed", "lever", "plot", "bench"] {
        let tile = Pos::new(4, 3, 5);
        let mut w = room_with(0, 0, &[tile]);
        match blocker {
            "bed" => {
                w.submit(Command::PlaceFurniture {
                    area: Area::single(tile),
                    furniture: Furniture::Bed,
                });
            }
            "lever" => {
                w.submit(Command::PlaceMechanism {
                    area: Area::single(tile),
                    kind: sim::MechKind::Lever,
                });
            }
            "plot" => {
                w.submit(Command::SetFarm {
                    area: Area::single(tile),
                    on: true,
                });
            }
            _ => {
                w.submit(Command::PlaceFurniture {
                    area: Area::single(Pos::new(5, 3, 5)),
                    furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
                });
            }
        }
        w.apply_pending();
        let before = bench_tiles(&w);
        place_shop(&mut w, WorkshopKind::Stonecutter);
        w.apply_pending();
        assert!(!w.workshops().contains_key(&SHOP), "{blocker}");
        assert_eq!(bench_tiles(&w), before, "{blocker}");
    }
}

#[test]
fn a_planned_bench_blocks_an_overlapping_one() {
    let mut w = room(0, 0);
    w.submit(Command::PlanFurniture {
        area: Area::single(SHOP),
        furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
    });
    w.apply_pending();
    assert_eq!(w.sites().len(), 1);
    w.submit(Command::PlanFurniture {
        area: Area::single(Pos::new(4, 2, 5)),
        furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
    });
    place_at(&mut w, WorkshopKind::Smelter, Pos::new(5, 2, 5));
    assert_eq!(w.sites().len(), 1, "the overlapping plan is refused");
    assert!(w.workshops().is_empty());
}

#[test]
fn a_drag_places_benches_that_do_not_overlap() {
    let mut w = room(0, 0);
    w.submit(Command::PlaceFurniture {
        area: Area::new(Pos::new(0, 1, 5), Pos::new(7, 3, 5)),
        furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
    });
    w.apply_pending();
    let n = w.workshops().len();
    assert!((1..=2).contains(&n), "{n}");
    assert_eq!(bench_tiles(&w), 9 * n);
    for a in w.workshops().keys() {
        for b in w.workshops().keys().filter(|b| b != &a) {
            assert!((a.x - b.x).abs() > 2 || (a.y - b.y).abs() > 2);
        }
    }
    w.check_invariants().unwrap();
}

#[test]
fn digging_any_tile_of_a_bench_removes_the_whole_bench_and_returns_its_input() {
    for dig in [
        Pos::new(2, 1, 5),
        Pos::new(4, 3, 5),
        SHOP,
        Pos::new(3, 1, 5),
    ] {
        let mut w = room(1, 5);
        place_shop(&mut w, WorkshopKind::Stonecutter);
        orders(&mut w, 1);
        run(&mut w, 3_000, |w| w.workshops()[&SHOP].held > 0);
        let cid = w.citizens().iter().next().unwrap().0;
        w.submit(Command::SetLabors {
            citizen: cid,
            labors: Labors::MINING,
        });
        w.submit(Command::Designate {
            area: Area::single(dig),
            order: DigOrder::new(DigKind::Channel),
        });
        run(&mut w, 3_000, |w| w.workshops().is_empty());
        assert!(w.workshops().is_empty(), "{dig:?}");
        assert!(w.furniture().is_empty(), "{dig:?}: {:?}", w.furniture());
        assert_eq!(stone(&w), 5, "{dig:?}");
    }
}

#[test]
fn commands_at_an_annex_tile_act_on_the_bench() {
    let mut w = room(0, 0);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.apply_pending();
    let annex = Pos::new(2, 1, 5);
    w.submit(Command::QueueAdd {
        at: annex,
        recipe: 1,
        count: 3,
    });
    w.submit(Command::KeepSet {
        at: annex,
        recipe: 0,
        keep: 5,
    });
    w.submit(Command::SetSkillRange {
        at: annex,
        min: 1,
        max: 9,
    });
    w.submit(Command::SetBurrowInput {
        at: annex,
        on: true,
    });
    w.apply_pending();
    let shop = &w.workshops()[&SHOP];
    assert_eq!(shop.keep_of(0), 5);
    assert_eq!(shop.queue.len(), 1);
    assert_eq!((shop.queue[0].recipe, shop.queue[0].count), (1, 3));
    assert_eq!((shop.min_skill, shop.max_skill), (1, 9));
    assert!(shop.burrow_input);
    assert_eq!(w.workshops().len(), 1);
    assert_eq!(w.workshops().len(), 1);
}

#[test]
fn a_skill_range_keeps_out_those_below_the_minimum() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 1,
        max: 20,
    });
    orders(&mut w, 1);
    let events = run(&mut w, 1_500, |_| false);
    assert_eq!(
        crafted(&events),
        0,
        "a level 0 crafter is below the minimum"
    );
    assert_eq!(w.workshops()[&SHOP].worker, None);
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 0,
        max: 20,
    });
    let events = run(&mut w, 3_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 1);
}

#[test]
fn a_skill_range_keeps_out_those_above_the_maximum_and_drops_a_worker_outside_it() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 0,
        max: 0,
    });
    orders(&mut w, 3);
    run(&mut w, 3_000, |w| w.workshops()[&SHOP].held > 0);
    assert!(w.workshops()[&SHOP].worker.is_some(), "level 0 fits 0 to 0");
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 1,
        max: 20,
    });
    w.step();
    assert_eq!(w.workshops()[&SHOP].worker, None, "outside the new range");
    assert_eq!(stone(&w), 5, "nothing lost");
}

#[test]
fn a_range_with_a_maximum_below_the_minimum_clamps_and_the_profile_also_applies() {
    let mut w = room(2, 5);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 8,
        max: 3,
    });
    w.apply_pending();
    let shop = &w.workshops()[&SHOP];
    assert_eq!((shop.min_skill, shop.max_skill), (3, 3));
    assert!(shop.admits_level(3) && !shop.admits_level(2) && !shop.admits_level(4));
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 0,
        max: 250,
    });
    w.apply_pending();
    assert_eq!(w.workshops()[&SHOP].max_skill, sim::MAX_LEVEL);
    let (a, b) = (citizen(&w, 0), citizen(&w, 1));
    allow(&mut w, a, true);
    orders(&mut w, 1);
    let mut workers = Vec::new();
    run(&mut w, 3_000, |w| {
        workers.extend(w.workshops()[&SHOP].worker);
        w.workshops()[&SHOP].orders == 0
    });
    assert!(
        !workers.is_empty() && workers.iter().all(|&c| c == a),
        "{b:?}"
    );
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: sim::MAX_LEVEL,
        max: sim::MAX_LEVEL,
    });
    orders(&mut w, 1);
    let events = run(&mut w, 1_500, |_| false);
    assert_eq!(
        crafted(&events),
        0,
        "the profile admits them, the range not"
    );
}

fn burrow(w: &mut World, area: Area) {
    w.submit(Command::AddBurrow);
    w.apply_pending();
    let id = *w.burrows().keys().last().unwrap();
    w.submit(Command::PaintBurrow {
        burrow: id,
        area,
        on: true,
    });
    w.apply_pending();
}

#[test]
fn a_bench_set_to_its_burrow_fetches_only_from_piles_inside_it() {
    let crafts = |limited: bool| {
        let mut w = room(1, 6);
        place_shop(&mut w, WorkshopKind::Stonecutter);
        burrow(&mut w, Area::new(Pos::new(0, 2, 5), Pos::new(3, 4, 5)));
        w.submit(Command::SetBurrowInput {
            at: SHOP,
            on: limited,
        });
        orders(&mut w, 3);
        let events = run(&mut w, 6_000, |w| w.workshops()[&SHOP].orders == 0);
        (crafted(&events), on_ground(&w, material::STONE))
    };
    assert_eq!(crafts(false), (3, 0));
    assert_eq!(crafts(true), (2, 2), "stone beyond the burrow stays put");
}

#[test]
fn a_burrow_limit_with_no_burrow_is_ignored_and_a_link_meets_it_as_an_intersection() {
    let mut w = room(1, 6);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetBurrowInput { at: SHOP, on: true });
    orders(&mut w, 3);
    let events = run(&mut w, 6_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(crafted(&events), 3, "no burrow, no limit");

    let mut w = room(1, 6);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    burrow(&mut w, Area::new(Pos::new(0, 2, 5), Pos::new(3, 4, 5)));
    stockpile(
        &mut w,
        Area::new(Pos::new(2, 4, 5), Pos::new(7, 4, 5)),
        true,
    );
    link(&mut w, Pos::new(2, 4, 5), Link::TakeFrom, true);
    let cid = citizen(&w, 0);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::CRAFTING,
    });
    w.submit(Command::SetBurrowInput { at: SHOP, on: true });
    orders(&mut w, 3);
    let events = run(&mut w, 6_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(
        crafted(&events),
        1,
        "only x 2 and 3 are both linked and inside"
    );
}

#[test]
fn painting_the_burrow_away_mid_fetch_drops_the_craft_and_keeps_every_unit() {
    let mut w = room(1, 6);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    burrow(&mut w, Area::new(Pos::new(0, 2, 5), Pos::new(7, 4, 5)));
    w.submit(Command::SetBurrowInput { at: SHOP, on: true });
    orders(&mut w, 3);
    run(&mut w, 3_000, |w| {
        w.citizens().iter().any(|(_, c)| c.craft.is_some())
    });
    let id = *w.burrows().keys().last().unwrap();
    w.submit(Command::PaintBurrow {
        burrow: id,
        area: Area::new(Pos::new(0, 2, 5), Pos::new(7, 4, 5)),
        on: false,
    });
    for _ in 0..200 {
        w.step();
        w.check_invariants().unwrap();
    }
    assert_eq!(stone(&w), 6 - 2 * crafted_so_far(&w), "nothing lost");
}

fn crafted_so_far(w: &World) -> u32 {
    on_ground(w, material::BLOCK) / 2
}

fn recipe_of(kind: WorkshopKind, product: sim::ItemKind) -> u8 {
    kind.recipes()
        .iter()
        .position(|r| matches!(r.product, sim::Product::Item(k) if k == product))
        .unwrap() as u8
}

fn items_of(w: &World, kind: sim::ItemKind) -> usize {
    w.items().iter().filter(|(_, i)| i.kind == kind).count()
}

#[test]
fn a_mechanic_makes_mechanisms_from_metal_or_wood_and_a_lever_builds_from_one() {
    for (input, recipe) in [(material::METAL, 0), (material::WOOD, 1)] {
        let mut w = room(1, 0);
        goods(&mut w, Pos::new(0, 4, 5), input, 2);
        place_shop(&mut w, WorkshopKind::Mechanic);
        w.submit(Command::QueueAdd {
            at: SHOP,
            recipe,
            count: 2,
        });
        run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
        assert_eq!(items_of(&w, sim::ItemKind::Mechanism), 2, "{input:?}");
    }
    let mut w = room(1, 0);
    w.submit(Command::PlanMechanism {
        area: Area::single(Pos::new(6, 3, 5)),
        kind: sim::MechKind::Lever,
    });
    run(&mut w, 600, |_| false);
    assert!(w.mechanisms().is_empty(), "no mechanism, no lever");
    w.submit(Command::AddItem {
        at: Pos::new(1, 1, 5),
        kind: sim::ItemKind::Mechanism,
        material: material::METAL,
    });
    run(&mut w, 3_000, |w| !w.mechanisms().is_empty());
    assert_eq!(w.mechanisms().len(), 1);
    assert_eq!(
        items_of(&w, sim::ItemKind::Mechanism),
        0,
        "the item is used"
    );
}

#[test]
fn a_bed_is_made_by_a_carpenter_or_stonecutter_and_a_bed_site_waits_for_it() {
    let bed_at = Pos::new(6, 1, 5);
    let mut w = room(1, 0);
    w.submit(Command::PlanFurniture {
        area: Area::single(bed_at),
        furniture: Furniture::Bed,
    });
    run(&mut w, 800, |_| false);
    assert!(!w.furniture().contains_key(&bed_at), "no Bed item yet");

    for (kind, input, stock) in [
        (WorkshopKind::Carpenter, material::WOOD, 3),
        (WorkshopKind::Stonecutter, material::STONE, 3),
    ] {
        let mut w = room(1, 0);
        goods(&mut w, Pos::new(0, 4, 5), input, stock);
        place_shop(&mut w, kind);
        w.submit(Command::QueueAdd {
            at: SHOP,
            recipe: recipe_of(kind, sim::ItemKind::Bed),
            count: 1,
        });
        run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
        assert_eq!(items_of(&w, sim::ItemKind::Bed), 1, "{kind:?}");
        assert_eq!(on_ground(&w, input), 0, "{kind:?} takes three");
        w.submit(Command::PlanFurniture {
            area: Area::single(bed_at),
            furniture: Furniture::Bed,
        });
        run(&mut w, 5_000, |w| w.furniture().contains_key(&bed_at));
        assert_eq!(w.furniture()[&bed_at], Furniture::Bed, "{kind:?}");
        assert_eq!(w.item_count(sim::ItemKind::Bed, input), 0, "{kind:?}");
        assert!(w.placed_items().contains_key(&bed_at), "{kind:?}");
    }
}

#[test]
fn a_bench_with_annex_tiles_survives_a_save_and_keeps_the_hash() {
    let mut w = room(1, 5);
    place_shop(&mut w, WorkshopKind::Mechanic);
    place_at(&mut w, WorkshopKind::Stonecutter, Pos::new(6, 3, 5));
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 2,
        max: 9,
    });
    w.submit(Command::SetBurrowInput { at: SHOP, on: true });
    w.apply_pending();
    let hash = w.state_hash();
    let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(loaded.state_hash(), hash);
    assert_eq!(loaded.workshops(), w.workshops());
    assert_eq!(loaded.furniture(), w.furniture());
    assert_eq!(bench_tiles(&loaded), 12);
    let shop = &loaded.workshops()[&SHOP];
    assert_eq!(
        (shop.min_skill, shop.max_skill, shop.burrow_input),
        (2, 9, true)
    );
    w.submit(Command::SetSkillRange {
        at: SHOP,
        min: 3,
        max: 9,
    });
    w.apply_pending();
    assert_ne!(w.state_hash(), hash, "the range is in the hash");
}

#[test]
fn granite_cut_at_a_stonecutter_is_granite_blocks() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::GRANITE, 3);
    place_shop(&mut w, WorkshopKind::Stonecutter);
    orders(&mut w, 1);
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    let block = material::block_of(material::GRANITE);
    assert_eq!(on_ground(&w, block), 2);
    assert_eq!(on_ground(&w, material::BLOCK), 0);
    assert_eq!(on_ground(&w, material::GRANITE), 1);
}

#[test]
fn iron_ore_smelts_to_iron_bars() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::IRON_ORE, 2);
    place_shop(&mut w, WorkshopKind::Smelter);
    orders(&mut w, 1);
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(on_ground(&w, material::IRON_BAR), 1);
    assert_eq!(on_ground(&w, material::METAL), 0);
    assert_eq!(w.stock(material::METAL), 1);
}
