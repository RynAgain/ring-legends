use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, Labors, Link, Map, MaterialId, Piece, Pos,
    Shape, Tile, WorkshopKind, World, material,
};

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

fn place_shop(w: &mut World, kind: WorkshopKind) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(SHOP),
        furniture: Furniture::Workshop(kind),
    });
}

fn orders(w: &mut World, orders: u16) {
    w.submit(Command::SetOrders { at: SHOP, orders });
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
    for x in 0..8 {
        map.set(Pos::new(x, 0, 5), Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(Pos::new(3, 0, 5)),
        furniture: Furniture::Workshop(WorkshopKind::Smelter),
    });
    w.apply_pending();
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetAllowed {
        at: Pos::new(3, 0, 5),
        citizen: cid,
        allowed: true,
    });
    w.apply_pending();
    assert_eq!(w.workshops()[&Pos::new(3, 0, 5)].allowed.len(), 1);
    let events = run(&mut w, 200_000, |w| w.citizens().is_empty());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::CitizenDied { citizen, .. } if *citizen == cid))
    );
    assert!(w.workshops()[&Pos::new(3, 0, 5)].allowed.is_empty());
    w.submit(Command::SetAllowed {
        at: Pos::new(3, 0, 5),
        citizen: cid,
        allowed: true,
    });
    w.apply_pending();
    assert!(w.workshops()[&Pos::new(3, 0, 5)].allowed.is_empty());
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
    w.submit(Command::SetKeep { at: SHOP, keep });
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
