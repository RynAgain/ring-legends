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
    w.submit(Command::QueueAdd {
        at,
        recipe,
        count: 1,
    });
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
    w.submit(Command::QueueAdd {
        at: Pos::new(5, 5, Z),
        recipe: 2,
        count: 1,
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
    w.submit(Command::KeepSet {
        at: shop,
        recipe: 0,
        keep: 3,
    });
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
    w.submit(Command::QueueAdd {
        at,
        recipe: 1,
        count: 1,
    });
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
    w.submit(Command::QueueClear { at: shop });
    w.apply_pending();
    assert_eq!(w.workshop_wait(shop), Some(Wait::NoOrders));
    w.submit(Command::QueueAdd {
        at: shop,
        recipe: 0,
        count: 1,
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

fn meals_made(w: &mut World, ticks: u64, at: Pos) -> Vec<u32> {
    let mut seen = Vec::new();
    let mut last = on_ground(w, material::MEAL);
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        let now = on_ground(w, material::MEAL);
        if now > last {
            seen.push(now - last);
        }
        last = now;
        if w.workshops()[&at].queue.is_empty() && w.workshop_wait(at) != Some(Wait::Working) {
            let idle = matches!(w.workshop_wait(at), Some(Wait::Enough | Wait::NoOrders));
            if idle {
                break;
            }
        }
    }
    seen
}

fn kitchen(w: &mut World, at: Pos) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(at),
        furniture: Furniture::Workshop(WorkshopKind::Kitchen),
    });
    w.apply_pending();
}

#[test]
fn two_keep_lines_at_one_kitchen_are_both_served() {
    let mut w = world();
    let at = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 6);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 6);
    kitchen(&mut w, at);
    for (input, keep) in [(material::SUNROOT, 5), (material::MEAT, 5)] {
        w.submit(Command::KeepSet {
            at,
            recipe: find_recipe(WorkshopKind::Kitchen, input),
            keep,
        });
    }
    w.apply_pending();
    assert_eq!(w.workshops()[&at].keeps.len(), 2);
    meals_made(&mut w, 6_000, at);
    assert!(
        on_ground(&w, material::MEAL) >= 10,
        "the lines add up: {}",
        on_ground(&w, material::MEAL)
    );
    assert_eq!(on_ground(&w, material::SUNROOT), 0, "the sunroot line ran");
    assert!(on_ground(&w, material::MEAT) < 6, "the meat line ran");
    assert_eq!(w.workshop_wait(at), Some(Wait::Enough));
}

#[test]
fn the_queue_makes_lines_in_order_and_then_the_keep_lines() {
    let mut w = world();
    let at = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 4);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 2);
    goods(&mut w, Pos::new(2, 4, Z), material::DIMCAP, 4);
    kitchen(&mut w, at);
    let sunroot = find_recipe(WorkshopKind::Kitchen, material::SUNROOT);
    let meat = find_recipe(WorkshopKind::Kitchen, material::MEAT);
    let dimcap = find_recipe(WorkshopKind::Kitchen, material::DIMCAP);
    w.submit(Command::QueueAdd {
        at,
        recipe: sunroot,
        count: 2,
    });
    w.submit(Command::QueueAdd {
        at,
        recipe: meat,
        count: 1,
    });
    w.submit(Command::KeepSet {
        at,
        recipe: dimcap,
        keep: 8,
    });
    w.apply_pending();
    let made = meals_made(&mut w, 8_000, at);
    assert_eq!(made[..3], [2, 2, 3], "A, A, then B: {made:?}");
    assert!(made.len() > 3, "the keep line goes on: {made:?}");
    assert!(made[3..].iter().all(|&n| n == 2), "dimcap meals: {made:?}");
    assert!(on_ground(&w, material::DIMCAP) < 4);
    assert!(w.workshops()[&at].queue.is_empty());
    assert!(on_ground(&w, material::MEAL) >= 8);
}

#[test]
fn a_queued_line_without_input_is_skipped_and_resumes_when_input_arrives() {
    let mut w = world();
    let at = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 2);
    kitchen(&mut w, at);
    let sunroot = find_recipe(WorkshopKind::Kitchen, material::SUNROOT);
    let meat = find_recipe(WorkshopKind::Kitchen, material::MEAT);
    for recipe in [sunroot, meat] {
        w.submit(Command::QueueAdd {
            at,
            recipe,
            count: 1,
        });
    }
    w.apply_pending();
    let made = meals_made(&mut w, 2_000, at);
    assert_eq!(made, [3], "the meat line is made past the starved one");
    let queue = &w.workshops()[&at].queue;
    assert_eq!(queue.len(), 1);
    assert_eq!((queue[0].recipe, queue[0].made), (sunroot, 0));
    assert_eq!(
        w.workshop_wait(at),
        Some(Wait::NoInput(material::SUNROOT)),
        "the panel says what the line waits for"
    );
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 2);
    let made = meals_made(&mut w, 2_000, at);
    assert_eq!(made, [2], "the line resumes with its input");
    assert!(w.workshops()[&at].queue.is_empty());
}

#[test]
fn removing_or_moving_a_line_leaves_the_others_as_they_were() {
    let mut w = world();
    let at = Pos::new(5, 5, Z);
    kitchen(&mut w, at);
    let line = |recipe, count| (recipe, count);
    for (recipe, count) in [(0, 1), (1, 2), (2, 3)] {
        w.submit(Command::QueueAdd { at, recipe, count });
    }
    for (recipe, keep) in [(0, 5), (1, 6), (2, 7)] {
        w.submit(Command::KeepSet { at, recipe, keep });
    }
    w.apply_pending();
    let queue = |w: &World| -> Vec<(u8, u16)> {
        w.workshops()[&at]
            .queue
            .iter()
            .map(|l| line(l.recipe, l.count))
            .collect()
    };
    let keeps = |w: &World| -> Vec<(u8, u16)> {
        w.workshops()[&at]
            .keeps
            .iter()
            .map(|k| (k.recipe, k.keep))
            .collect()
    };
    assert_eq!(queue(&w), [(0, 1), (1, 2), (2, 3)]);
    w.submit(Command::QueueMove {
        at,
        index: 2,
        to: 0,
    });
    w.apply_pending();
    assert_eq!(queue(&w), [(2, 3), (0, 1), (1, 2)]);
    w.submit(Command::QueueRemove { at, index: 1 });
    w.apply_pending();
    assert_eq!(queue(&w), [(2, 3), (1, 2)]);
    w.submit(Command::QueueSetCount {
        at,
        index: 1,
        count: 4,
    });
    w.apply_pending();
    assert_eq!(queue(&w), [(2, 3), (1, 4)]);
    assert_eq!(
        keeps(&w),
        [(0, 5), (1, 6), (2, 7)],
        "keeps were not touched"
    );
    w.submit(Command::KeepSet {
        at,
        recipe: 1,
        keep: 0,
    });
    w.apply_pending();
    assert_eq!(keeps(&w), [(0, 5), (2, 7)]);
    assert_eq!(queue(&w), [(2, 3), (1, 4)], "the queue was not touched");
}

#[test]
fn a_bench_says_it_is_being_worked_while_a_crafter_is_at_it() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::DIMCAP, 2);
    workshop(&mut w, shop, WorkshopKind::Kitchen, 1);
    assert_ne!(w.workshop_wait(shop), Some(Wait::Working));
    let mut worked = false;
    for _ in 0..1_000 {
        w.step();
        if w.workshops()[&shop].worker.is_some() {
            worked = true;
            assert_eq!(w.workshop_wait(shop), Some(Wait::Working));
            break;
        }
    }
    assert!(worked, "someone took the job");
}

#[test]
fn a_bench_asking_more_skill_than_anyone_has_says_nobody_qualifies() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::DIMCAP, 2);
    workshop(&mut w, shop, WorkshopKind::Kitchen, 1);
    w.submit(Command::SetSkillRange {
        at: shop,
        min: 15,
        max: 20,
    });
    w.apply_pending();
    assert_eq!(w.workshop_wait(shop), Some(Wait::Nobody));
    w.submit(Command::SetSkillRange {
        at: shop,
        min: 0,
        max: 20,
    });
    w.apply_pending();
    assert_eq!(w.workshop_wait(shop), Some(Wait::Crafter));
}

#[test]
fn with_every_line_blocked_the_wait_is_the_first_lines() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    workshop(
        &mut w,
        shop,
        WorkshopKind::Kitchen,
        find_recipe(WorkshopKind::Kitchen, material::BERRIES),
    );
    w.submit(Command::QueueAdd {
        at: shop,
        recipe: find_recipe(WorkshopKind::Kitchen, material::APPLES),
        count: 1,
    });
    w.apply_pending();
    assert_eq!(
        w.workshop_wait(shop),
        Some(Wait::NoInput(material::BERRIES)),
        "the front line names the wait"
    );
}

#[test]
fn a_bench_mid_batch_is_not_blocked_by_its_own_barrel_or_input() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::BERRIES, 3);
    barrel(&mut w, Pos::new(3, 2, Z));
    let berries = find_recipe(WorkshopKind::Brewery, material::BERRIES);
    workshop(&mut w, shop, WorkshopKind::Brewery, berries);
    let mut working = false;
    for _ in 0..1_500 {
        w.step();
        let s = &w.workshops()[&shop];
        if s.worker.is_some() && s.held > 0 && s.barrel.is_some() {
            working = true;
            break;
        }
    }
    assert!(working, "a batch is under way");
    assert_eq!(w.line_wait(shop, berries), None, "its barrel and input");
    let sunroot = find_recipe(WorkshopKind::Brewery, material::SUNROOT);
    assert_eq!(
        w.line_wait(shop, sunroot),
        Some(Wait::NoInput(material::SUNROOT)),
        "another recipe has no hold on them"
    );
}

#[test]
fn queue_lines_are_capped_while_unmanaged_and_a_zero_line_is_refused() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    workshop(&mut w, shop, WorkshopKind::Kitchen, 0);
    let add = |w: &mut World, count: u16| {
        w.submit(Command::QueueAdd {
            at: shop,
            recipe: 0,
            count,
        });
        w.apply_pending();
    };
    add(&mut w, 0);
    assert_eq!(
        w.workshops()[&shop].queue.len(),
        1,
        "a zero line is refused"
    );
    add(&mut w, 100);
    assert_eq!(w.workshops()[&shop].queue[1].count, sim::UNMANAGED_ORDERS);
    w.submit(Command::QueueSetCount {
        at: shop,
        index: 1,
        count: 100,
    });
    w.apply_pending();
    assert_eq!(w.workshops()[&shop].queue[1].count, sim::UNMANAGED_ORDERS);
}

#[test]
fn a_bench_with_only_a_keep_line_is_not_idle() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    workshop(&mut w, shop, WorkshopKind::Kitchen, 0);
    w.submit(Command::QueueClear { at: shop });
    w.apply_pending();
    assert!(w.workshops()[&shop].is_idle());
    goods(&mut w, Pos::new(2, 2, Z), material::MEAL, 5);
    w.submit(Command::KeepSet {
        at: shop,
        recipe: 0,
        keep: 3,
    });
    w.apply_pending();
    assert_eq!(w.workshop_wait(shop), Some(Wait::Enough), "nothing to make");
    assert!(!w.workshops()[&shop].is_idle());
}

#[test]
fn a_line_queued_during_a_keep_job_is_not_credited_with_its_meal() {
    let mut w = world();
    let shop = Pos::new(5, 5, Z);
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 6);
    workshop(&mut w, shop, WorkshopKind::Kitchen, 0);
    w.submit(Command::QueueClear { at: shop });
    w.submit(Command::KeepSet {
        at: shop,
        recipe: 0,
        keep: 2,
    });
    w.apply_pending();
    for _ in 0..1_000 {
        w.step();
        if w.workshops()[&shop].worker.is_some() {
            break;
        }
    }
    assert!(w.workshops()[&shop].worker.is_some(), "the keep job runs");
    assert!(!w.workshops()[&shop].from_queue);
    w.submit(Command::QueueAdd {
        at: shop,
        recipe: 0,
        count: 1,
    });
    w.apply_pending();
    assert!(run(&mut w, 1_000, crafted));
    let line = &w.workshops()[&shop].queue;
    assert_eq!(line.len(), 1, "the keep job made it, not the line");
    assert_eq!(line[0].made, 0);
}
