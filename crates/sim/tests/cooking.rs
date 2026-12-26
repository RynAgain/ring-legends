use sim::{
    Area, Command, Event, Furniture, ItemKind, Map, MaterialId, Need, Pos, Rng, Wait, WorkshopKind,
    World, material,
};

const Z: i32 = 10;

fn world() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    w.apply_pending();
    w
}

fn goods(w: &mut World, at: Pos, material: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
    w.apply_pending();
}

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn run(w: &mut World, ticks: u64, done: impl Fn(&Event) -> bool) -> bool {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        if w.events().iter().any(&done) {
            return true;
        }
    }
    false
}

fn workshop(w: &mut World, at: Pos, kind: WorkshopKind, recipe: u8) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Workshop(kind),
    });
    w.submit(Command::SetRecipe { at, recipe });
    w.submit(Command::SetOrders { at, orders: 1 });
    w.apply_pending();
}

/// An empty barrel lying at `at`, which a brewery fills.
fn barrel(w: &mut World, at: Pos) {
    w.submit(Command::AddItem {
        at,
        kind: ItemKind::Barrel,
        material: material::WOOD,
    });
    w.apply_pending();
}

fn crafted(e: &Event) -> bool {
    matches!(e, Event::Crafted { .. })
}

#[test]
fn a_kitchen_cooks_crops_and_meat_into_meals() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::DIMCAP, 2);
    workshop(&mut w, Pos::new(5, 5, Z), WorkshopKind::Kitchen, 1);
    assert!(run(&mut w, 1_000, crafted));
    assert_eq!(on_ground(&w, material::MEAL), 2);
    assert_eq!(on_ground(&w, material::DIMCAP), 0);

    goods(&mut w, Pos::new(2, 2, Z), material::MEAT, 2);
    w.submit(Command::SetRecipe {
        at: Pos::new(5, 5, Z),
        recipe: 2,
    });
    w.submit(Command::SetOrders {
        at: Pos::new(5, 5, Z),
        orders: 1,
    });
    assert!(run(&mut w, 1_000, crafted));
    assert_eq!(on_ground(&w, material::MEAL), 5);
}

#[test]
fn a_brewery_brews_sunroot() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    barrel(&mut w, Pos::new(3, 2, Z));
    workshop(&mut w, Pos::new(5, 5, Z), WorkshopKind::Brewery, 0);
    assert!(run(&mut w, 1_000, crafted));
    let brew: u32 = w.items().iter().map(|(_, i)| u32::from(i.brew)).sum();
    assert_eq!(brew, 3, "a sunroot batch fills a barrel with three");
    assert_eq!(on_ground(&w, material::SUNROOT), 0);
}

#[test]
fn a_brewery_without_a_barrel_brews_nothing_and_dimcap_fills_a_barrel_with_two() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    workshop(&mut w, Pos::new(5, 5, Z), WorkshopKind::Brewery, 0);
    assert!(!run(&mut w, 1_000, crafted), "no barrel, no brew");
    let held: u32 = w.workshops().values().map(|s| u32::from(s.held)).sum();
    assert_eq!(
        on_ground(&w, material::SUNROOT) + held,
        2,
        "nothing used up"
    );

    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::DIMCAP, 2);
    barrel(&mut w, Pos::new(3, 2, Z));
    workshop(&mut w, Pos::new(5, 5, Z), WorkshopKind::Brewery, 1);
    assert!(run(&mut w, 1_000, crafted));
    let brew: u32 = w.items().iter().map(|(_, i)| u32::from(i.brew)).sum();
    assert_eq!(brew, 2);
}

#[test]
fn a_standing_order_counts_the_brew_in_barrels_as_stock() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    barrel(&mut w, Pos::new(3, 2, Z));
    let shop = Pos::new(5, 5, Z);
    workshop(&mut w, shop, WorkshopKind::Brewery, 0);
    w.submit(Command::SetKeep { at: shop, keep: 3 });
    assert!(run(&mut w, 1_000, crafted));
    run(&mut w, 200, |_| false);
    assert_eq!(w.workshops()[&shop].orders, 0, "three brew is kept");
}

/// Hunger right after the citizen's first meal of `food`.
fn hunger_after(food: MaterialId) -> u16 {
    let mut w = world();
    goods(&mut w, Pos::new(6, 6, Z), food, 5);
    goods(&mut w, Pos::new(6, 0, Z), material::DRINK, 20);
    let ate = |e: &Event| {
        matches!(
            e,
            Event::NeedMet {
                need: Need::Hunger,
                ..
            }
        )
    };
    assert!(run(&mut w, 8_000, ate));
    assert_eq!(on_ground(&w, food), 4);
    let (_, c) = w.citizens().iter().next().unwrap();
    c.needs.get(Need::Hunger)
}

#[test]
fn a_meal_fills_a_citizen_for_longer_than_raw_food() {
    assert_eq!(hunger_after(material::MEAL), 0);
    let raw = hunger_after(material::SUNROOT);
    assert_eq!(raw, Need::Hunger.left_after(material::SUNROOT));
    assert!(raw > 0);
}

#[test]
fn thirsty_citizens_drink_brew() {
    let mut w = world();
    goods(&mut w, Pos::new(6, 6, Z), material::BREW, 5);
    let drank = |e: &Event| {
        matches!(
            e,
            Event::NeedMet {
                need: Need::Thirst,
                ..
            }
        )
    };
    assert!(run(&mut w, 6_000, drank));
    assert_eq!(on_ground(&w, material::BREW), 4);
}

fn brew_in_barrels(w: &World) -> u32 {
    w.items().iter().map(|(_, i)| u32::from(i.brew)).sum()
}

#[test]
fn a_refused_ingredient_is_skipped_for_the_next_recipe_and_seeds_are_not_ingredients() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    goods(&mut w, Pos::new(2, 3, Z), material::DIMCAP, 2);
    barrel(&mut w, Pos::new(3, 2, Z));
    let at = Pos::new(5, 5, Z);
    workshop(&mut w, at, WorkshopKind::Brewery, 0);
    w.submit(Command::SetIngredient {
        at,
        material: material::SUNROOT_SEED,
        allowed: false,
    });
    w.apply_pending();
    assert!(
        w.workshops()[&at].refused.is_empty(),
        "a seed is no ingredient"
    );
    w.submit(Command::SetIngredient {
        at,
        material: material::SUNROOT,
        allowed: false,
    });
    w.apply_pending();
    assert_eq!(w.workshops()[&at].refused.len(), 1);
    assert!(run(&mut w, 1_000, crafted));
    assert_eq!(brew_in_barrels(&w), 2, "dimcap was brewed instead");
    assert_eq!(on_ground(&w, material::SUNROOT), 2, "sunroot was left");
    w.submit(Command::SetIngredient {
        at,
        material: material::SUNROOT,
        allowed: true,
    });
    w.apply_pending();
    assert!(w.workshops()[&at].refused.is_empty());
}

#[test]
fn a_brewed_barrel_counts_as_stock_and_each_drink_takes_one_from_it() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    barrel(&mut w, Pos::new(3, 2, Z));
    workshop(&mut w, Pos::new(5, 5, Z), WorkshopKind::Brewery, 0);
    assert!(run(&mut w, 1_000, crafted));
    assert_eq!(w.stock(material::BREW), 3);
    assert_eq!(
        on_ground(&w, material::BREW),
        0,
        "the brew is in the barrel"
    );
    let drank = |e: &Event| {
        matches!(
            e,
            Event::NeedMet {
                need: Need::Thirst,
                ..
            }
        )
    };
    assert!(run(&mut w, 8_000, drank));
    assert_eq!(brew_in_barrels(&w), 2, "one brew a drink");
    assert_eq!(w.stock(material::BREW), 2);
    assert_eq!(w.item_count(ItemKind::Barrel, material::WOOD), 1);
}

fn find_recipe(kind: WorkshopKind, input: MaterialId) -> u8 {
    kind.recipes()
        .iter()
        .position(|r| r.input == input)
        .expect("the bench takes it") as u8
}

#[test]
fn a_kitchen_cooks_berries_apples_and_pears_into_meals() {
    for fruit in [material::BERRIES, material::APPLES, material::PEARS] {
        let mut w = world();
        goods(&mut w, Pos::new(2, 2, Z), fruit, 3);
        workshop(
            &mut w,
            Pos::new(5, 5, Z),
            WorkshopKind::Kitchen,
            find_recipe(WorkshopKind::Kitchen, fruit),
        );
        assert!(run(&mut w, 1_000, crafted), "{fruit} is cooked");
        assert_eq!(on_ground(&w, material::MEAL), 2);
        assert_eq!(on_ground(&w, fruit), 0);
    }
}

#[test]
fn a_brewery_brews_berries_apples_and_pears_into_barrels() {
    for fruit in [material::BERRIES, material::APPLES, material::PEARS] {
        let mut w = world();
        goods(&mut w, Pos::new(2, 2, Z), fruit, 3);
        barrel(&mut w, Pos::new(3, 2, Z));
        workshop(
            &mut w,
            Pos::new(5, 5, Z),
            WorkshopKind::Brewery,
            find_recipe(WorkshopKind::Brewery, fruit),
        );
        assert!(run(&mut w, 1_000, crafted), "{fruit} is brewed");
        let brew: u32 = w.items().iter().map(|(_, i)| u32::from(i.brew)).sum();
        assert!(brew >= 2, "a batch fills the barrel");
        assert_eq!(on_ground(&w, fruit), 0);
    }
}

#[test]
fn a_brewery_with_input_says_it_waits_for_a_barrel_and_starts_when_one_is_made() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::BERRIES, 3);
    workshop(
        &mut w,
        shop,
        WorkshopKind::Brewery,
        find_recipe(WorkshopKind::Brewery, material::BERRIES),
    );
    assert!(!run(&mut w, 600, crafted));
    assert_eq!(w.workshop_wait(shop), Some(Wait::NoBarrel));
    barrel(&mut w, Pos::new(3, 2, Z));
    assert!(run(&mut w, 1_000, crafted), "the barrel lets it start");
}

#[test]
fn a_workshop_says_why_it_idles() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    workshop(&mut w, shop, WorkshopKind::Brewery, 0);
    assert_eq!(
        w.workshop_wait(shop),
        Some(Wait::NoInput(material::SUNROOT)),
        "orders but nothing to brew"
    );
    w.submit(Command::SetOrders {
        at: shop,
        orders: 0,
    });
    w.apply_pending();
    assert_eq!(w.workshop_wait(shop), Some(Wait::NoOrders));
    w.submit(Command::SetOrders {
        at: shop,
        orders: 1,
    });
    for m in [
        material::SUNROOT,
        material::DIMCAP,
        material::BERRIES,
        material::APPLES,
        material::PEARS,
    ] {
        w.submit(Command::SetIngredient {
            at: shop,
            material: m,
            allowed: false,
        });
    }
    w.apply_pending();
    assert!(matches!(w.workshop_wait(shop), Some(Wait::Refused(_))));
}
