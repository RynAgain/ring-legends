use sim::{
    Area, Command, Event, Furniture, ITEMS_PER_TILE, ItemKind, Labors, Link, Map, MaterialId, Pos,
    Quality, Shape, Tile, WorkshopKind, World, material,
};

const SHOP: Pos = Pos::new(3, 2, 5);

/// A walled-in 8 by 5 floor room at z 5 with citizens along the bottom
/// row, food and drink in the corners and `wood` units of wood in the
/// top-left corner.
fn room(citizens: i32, wood: u16) -> World {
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
    goods(&mut w, Pos::new(7, 0, 5), material::FOOD, 100);
    goods(&mut w, Pos::new(7, 1, 5), material::DRINK, 100);
    goods(&mut w, Pos::new(0, 4, 5), material::WOOD, wood);
    w
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

/// A manager lifts the cap on standing orders.
fn appoint_manager(w: &mut World) {
    w.step();
    let citizen = w.citizens().iter().next().expect("a citizen").0;
    w.submit(Command::Appoint {
        post: sim::Post::Manager,
        citizen,
    });
}

fn shop(w: &mut World, kind: WorkshopKind) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(SHOP),
        furniture: Furniture::Workshop(kind),
    });
}

fn stockpile(w: &mut World, area: Area) {
    w.submit(Command::SetStockpile { area, on: true });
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

fn wood(w: &World) -> u32 {
    let held: u32 = w.workshops().values().map(|s| u32::from(s.held)).sum();
    let carried: u32 = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.craft.and_then(|c| c.fetch))
        .filter(|f| f.carrying)
        .map(|f| u32::from(f.amount))
        .sum();
    w.stock(material::WOOD) + held + carried
}

#[test]
fn a_carpenter_makes_one_item_per_order_from_wood() {
    let mut w = room(1, 3);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 2,
    });
    let events = run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    let made: Vec<_> = events
        .iter()
        .filter_map(|e| match *e {
            Event::ItemMade { at, kind, .. } => Some((at, kind)),
            _ => None,
        })
        .collect();
    assert_eq!(made, vec![(SHOP, ItemKind::Chair); 2]);
    assert!(!events.iter().any(|e| matches!(e, Event::Crafted { .. })));
    assert_eq!(w.stock(material::WOOD), 1);
    assert_eq!(w.item_count(ItemKind::Chair, material::WOOD), 2);
    assert_eq!(w.items_at(SHOP).len(), 2);
    for &id in w.items_at(SHOP) {
        let item = w.items().get(id).unwrap();
        assert_eq!((item.material, item.carrier), (material::WOOD, None));
    }
}

#[test]
fn haulers_carry_items_to_stockpile_tiles_until_each_is_full() {
    let mut w = room(6, 6);
    appoint_manager(&mut w);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 6,
    });
    run(&mut w, 20_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(w.items_at(SHOP).len(), 6);
    // Every hauler is free at once, so one pass hands out every trip.
    let tile = Pos::new(6, 4, 5);
    stockpile(&mut w, Area::single(tile));
    let events = run(&mut w, 5_000, |w| {
        w.items_at(tile).len() == ITEMS_PER_TILE
            && w.citizens().iter().all(|(_, c)| c.carry.is_none())
    });
    assert_eq!(w.items_at(tile).len(), ITEMS_PER_TILE);
    assert_eq!(w.items().len(), 6);
    let stored = events
        .iter()
        .filter(|e| matches!(e, Event::ItemStored { at, .. } if *at == tile))
        .count();
    assert_eq!(stored, ITEMS_PER_TILE);
    run(&mut w, 500, |_| false);
    assert_eq!(w.items_at(tile).len(), ITEMS_PER_TILE);
    assert!(w.citizens().iter().all(|(_, c)| c.carry.is_none()));
}

#[test]
fn items_lying_on_a_workshop_go_only_to_its_linked_stockpile() {
    let mut w = room(2, 2);
    shop(&mut w, WorkshopKind::Carpenter);
    let (near, far) = (Pos::new(4, 2, 5), Pos::new(7, 4, 5));
    stockpile(&mut w, Area::single(near));
    stockpile(&mut w, Area::single(far));
    w.submit(Command::LinkStockpile {
        at: SHOP,
        tile: far,
        link: Link::GiveTo,
        on: true,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 2,
    });
    run(&mut w, 10_000, |w| w.items_at(far).len() == 2);
    assert_eq!(w.items_at(far).len(), 2);
    assert!(w.items_at(near).is_empty());
}

#[test]
fn a_standing_order_keeps_a_count_of_items() {
    let mut w = room(1, 10);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetKeep { at: SHOP, keep: 3 });
    run(&mut w, 15_000, |w| {
        w.items().len() == 3 && w.workshops()[&SHOP].orders == 0
    });
    run(&mut w, 2_000, |_| false);
    assert_eq!(w.item_count(ItemKind::Chair, material::WOOD), 3);
    assert_eq!(w.workshops()[&SHOP].orders, 0);
    assert_eq!(w.stock(material::WOOD), 7);
}

#[test]
fn switching_recipe_ends_orders_and_puts_held_input_back() {
    let mut w = room(1, 4);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 1,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 3,
    });
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].held > 0);
    assert!(w.workshops()[&SHOP].held > 0);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 3,
    });
    run(&mut w, 1, |_| false);
    let s = &w.workshops()[&SHOP];
    assert_eq!((s.recipe, s.orders, s.held, s.worker), (3, 0, 0, None));
    assert_eq!(wood(&w), 4);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 99,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(w.workshops()[&SHOP].recipe, 3);
    assert_eq!(w.item_count(ItemKind::Barrel, material::WOOD), 1);
    assert_eq!(wood(&w), 2);
}

#[test]
fn a_forge_and_a_stonecutter_make_items_of_their_input() {
    let mut w = room(1, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::METAL, 1);
    shop(&mut w, WorkshopKind::Forge);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 1,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(w.item_count(ItemKind::Axe, material::METAL), 1);

    let mut w = room(1, 0);
    goods(&mut w, Pos::new(0, 4, 5), material::STONE, 2);
    shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 2,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    run(&mut w, 5_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(w.item_count(ItemKind::Table, material::STONE), 1);
    assert_eq!(w.stock(material::STONE), 0);
}

#[test]
fn a_hauler_taken_off_hauling_puts_the_item_down() {
    let mut w = room(1, 1);
    shop(&mut w, WorkshopKind::Carpenter);
    let tile = Pos::new(7, 4, 5);
    stockpile(&mut w, Area::single(tile));
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    run(&mut w, 10_000, |w| {
        w.citizens()
            .iter()
            .any(|(_, c)| c.carry.is_some_and(|k| k.carrying) && c.pos != SHOP)
    });
    let (cid, c) = w.citizens().iter().next().unwrap();
    let at = c.pos;
    assert!(c.carry.is_some());
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::CRAFTING,
    });
    run(&mut w, 1, |_| false);
    assert!(w.citizens().get(cid).unwrap().carry.is_none());
    assert_eq!(w.items_at(at).len(), 1);
    let item = w.items().get(w.items_at(at)[0]).unwrap();
    assert_eq!((item.at, item.carrier), (at, None));
}

#[test]
fn quality_rolls_follow_the_table_and_vary_between_items() {
    let mut counts = [0; 5];
    for roll in 0..100 {
        counts[Quality::from_roll(roll) as usize] += 1;
    }
    assert_eq!(counts, [50, 25, 14, 8, 3]);
    assert_eq!(Quality::from_roll(250), Quality::Masterwork);

    let mut w = room(2, 30);
    appoint_manager(&mut w);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 30,
    });
    run(&mut w, 60_000, |w| w.workshops()[&SHOP].orders == 0);
    assert_eq!(w.items().len(), 30);
    let first = w.items().iter().next().unwrap().1.quality;
    assert!(w.items().iter().any(|(_, i)| i.quality != first));
}

fn plan(w: &mut World, at: Pos, furniture: Furniture) {
    w.submit(Command::PlanFurniture {
        area: Area::single(at),
        furniture,
    });
}

#[test]
fn a_builder_sets_up_a_chair_from_a_chair_item_which_stays_with_it() {
    let mut w = room(2, 1);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    let seat = Pos::new(6, 3, 5);
    plan(&mut w, seat, Furniture::Chair);
    let events = run(&mut w, 10_000, |w| w.furniture().get(&seat).is_some());
    assert_eq!(w.furniture().get(&seat), Some(&Furniture::Chair));
    assert!(events.contains(&Event::Built {
        at: seat,
        piece: sim::Piece::Furniture(Furniture::Chair)
    }));
    let id = w.placed_items()[&seat];
    let item = w.items().get(id).unwrap();
    assert_eq!(
        (item.kind, item.at, item.carrier),
        (ItemKind::Chair, seat, None)
    );
    assert!(w.items_at(seat).is_empty());
    assert_eq!(w.item_count(ItemKind::Chair, material::WOOD), 0);

    // Digging the floor out gives the chair back.
    let at = w.citizens().iter().next().unwrap().1.pos;
    w.submit(Command::AddItem {
        at,
        kind: ItemKind::Pick,
        material: material::STONE,
    });
    w.submit(Command::Designate {
        area: Area::single(seat),
        order: sim::DigOrder::new(sim::DigKind::Channel),
    });
    run(&mut w, 5_000, |w| !w.furniture().contains_key(&seat));
    assert!(w.placed_items().is_empty());
    let others = w.items().iter().filter(|(_, i)| i.kind != ItemKind::Pick);
    assert_eq!(others.count(), 1);
    assert_eq!(w.item_count(ItemKind::Chair, material::WOOD), 1);
}

#[test]
fn a_table_site_waits_for_a_table_and_cancelling_gives_it_back() {
    let mut w = room(2, 0);
    let spot = Pos::new(6, 3, 5);
    plan(&mut w, spot, Furniture::Table);
    plan(&mut w, Pos::new(5, 3, 5), Furniture::Chair);
    run(&mut w, 2_000, |_| false);
    assert!(w.furniture().is_empty());
    assert_eq!(w.sites().len(), 2);

    goods(&mut w, Pos::new(0, 4, 5), material::STONE, 2);
    shop(&mut w, WorkshopKind::Stonecutter);
    w.submit(Command::SetRecipe {
        at: SHOP,
        recipe: 2,
    });
    w.submit(Command::SetOrders {
        at: SHOP,
        orders: 1,
    });
    run(&mut w, 10_000, |w| w.sites()[&spot].item.is_some());
    assert!(!w.furniture().contains_key(&spot));
    // The chair site never got the table.
    assert!(w.sites()[&Pos::new(5, 3, 5)].item.is_none());
    w.submit(Command::CancelDesignation {
        area: Area::single(spot),
    });
    run(&mut w, 1, |_| false);
    assert!(!w.sites().contains_key(&spot));
    assert_eq!(w.items_at(spot).len(), 1);
    assert_eq!(w.item_count(ItemKind::Table, material::STONE), 1);
}

#[test]
fn a_standing_order_does_not_count_chairs_set_up_as_furniture() {
    let mut w = room(2, 10);
    shop(&mut w, WorkshopKind::Carpenter);
    w.submit(Command::SetKeep { at: SHOP, keep: 1 });
    let seat = Pos::new(6, 3, 5);
    plan(&mut w, seat, Furniture::Chair);
    run(&mut w, 20_000, |w| {
        w.furniture().contains_key(&seat) && w.item_count(ItemKind::Chair, material::WOOD) == 1
    });
    assert_eq!(w.items().len(), 2);
    assert_eq!(w.item_count(ItemKind::Chair, material::WOOD), 1);
}
