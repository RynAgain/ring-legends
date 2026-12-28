//! The kitchen takes base ingredients in any mix and cooks a basic, good,
//! fine or extravagant meal; each tier is eaten for its own good thought.

use sim::{
    Area, Command, Event, Furniture, Map, MaterialId, Need, Pos, Rng, ThoughtKind, Wait,
    WorkshopKind, World, material,
};

const Z: i32 = 10;
const BASIC: u8 = 0;
const GOOD: u8 = 1;
const FINE: u8 = 2;
const EXTRAVAGANT: u8 = 3;
const KITCHEN: Pos = Pos::new(5, 5, Z);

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

fn all_meals(w: &World) -> [u32; 4] {
    material::MEALS.map(|m| on_ground(w, m))
}

fn kitchen(w: &mut World, recipe: u8) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(KITCHEN),
        furniture: Furniture::Workshop(WorkshopKind::Kitchen),
    });
    w.submit(Command::QueueAdd {
        at: KITCHEN,
        recipe,
        count: 1,
    });
    w.apply_pending();
}

fn run(w: &mut World, ticks: u64) -> bool {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        if w.events()
            .iter()
            .any(|e| matches!(e, Event::Crafted { .. }))
        {
            return true;
        }
    }
    false
}

/// Cooks one line of `recipe` from the given `(material, amount)` stacks;
/// returns the meals by tier and what is left of the ingredients.
fn cook(recipe: u8, stacks: &[(MaterialId, u16)]) -> ([u32; 4], u32) {
    let mut w = world();
    for (i, &(m, n)) in stacks.iter().enumerate() {
        goods(&mut w, Pos::new(2, 2 + i as i32, Z), m, n);
    }
    kitchen(&mut w, recipe);
    run(&mut w, 1_500);
    let held: u32 = w.workshops().values().map(|s| u32::from(s.held)).sum();
    let left = held + stacks.iter().map(|&(m, _)| on_ground(&w, m)).sum::<u32>();
    (all_meals(&w), left)
}

#[test]
fn the_recipes_are_the_four_tiers_in_order() {
    let r = WorkshopKind::Kitchen.recipes();
    let tiers: Vec<_> = r[..4].iter().map(|r| (r.cost, r.kinds)).collect();
    assert_eq!(tiers, [(2, 0), (3, 0), (4, 2), (6, 3)]);
    for (i, m) in material::MEALS.iter().enumerate() {
        assert!(matches!(
            r[i].product,
            sim::Product::Bulk { material, makes: 2 } if material == *m
        ));
        assert_eq!(r[i].input, material::BASE_FOOD);
    }
}

#[test]
fn a_basic_meal_takes_two_of_any_mix() {
    let (made, left) = cook(BASIC, &[(material::SUNROOT, 1), (material::BERRIES, 1)]);
    assert_eq!(made, [2, 0, 0, 0]);
    assert_eq!(left, 0);
    let (made, left) = cook(BASIC, &[(material::MEAT, 2)]);
    assert_eq!(made, [2, 0, 0, 0]);
    assert_eq!(left, 0);
    let (made, left) = cook(BASIC, &[(material::MEAT, 1)]);
    assert_eq!(made, [0; 4], "one unit is not enough");
    assert_eq!(left, 1);
}

#[test]
fn a_good_meal_takes_three_of_any_mix() {
    let (made, left) = cook(GOOD, &[(material::APPLES, 2), (material::MILK, 1)]);
    assert_eq!(made, [0, 2, 0, 0]);
    assert_eq!(left, 0);
    let (made, left) = cook(GOOD, &[(material::EGGS, 3), (material::PEARS, 2)]);
    assert_eq!(made, [0, 2, 0, 0]);
    assert_eq!(left, 2, "only three are taken");
    let (made, _) = cook(GOOD, &[(material::EGGS, 2)]);
    assert_eq!(made, [0; 4]);
}

#[test]
fn a_fine_meal_needs_four_and_two_kinds() {
    let (made, left) = cook(FINE, &[(material::SUNROOT, 4)]);
    assert_eq!(made, [0; 4], "four of one kind is not fine");
    assert_eq!(left, 4);
    let (made, left) = cook(FINE, &[(material::SUNROOT, 3), (material::MEAT, 1)]);
    assert_eq!(made, [0, 0, 2, 0]);
    assert_eq!(left, 0);
    let (made, left) = cook(FINE, &[(material::SUNROOT, 6), (material::MEAT, 1)]);
    assert_eq!(made, [0, 0, 2, 0]);
    assert_eq!(left, 3, "four taken, a kind reserved");
    let (made, _) = cook(FINE, &[(material::SUNROOT, 2), (material::MEAT, 1)]);
    assert_eq!(made, [0; 4], "three is too few");
}

#[test]
fn an_extravagant_meal_needs_six_and_three_kinds() {
    let (made, _) = cook(EXTRAVAGANT, &[(material::SUNROOT, 3), (material::MEAT, 3)]);
    assert_eq!(made, [0; 4], "two kinds are not extravagant");
    let (made, left) = cook(
        EXTRAVAGANT,
        &[
            (material::SUNROOT, 2),
            (material::MEAT, 2),
            (material::BERRIES, 2),
        ],
    );
    assert_eq!(made, [0, 0, 0, 2]);
    assert_eq!(left, 0);
    let (made, left) = cook(
        EXTRAVAGANT,
        &[
            (material::SUNROOT, 9),
            (material::MEAT, 1),
            (material::BERRIES, 1),
        ],
    );
    assert_eq!(made, [0, 0, 0, 2], "one of each kind is enough to count");
    assert_eq!(left, 5);
    let (made, _) = cook(
        EXTRAVAGANT,
        &[
            (material::SUNROOT, 2),
            (material::MEAT, 2),
            (material::BERRIES, 1),
        ],
    );
    assert_eq!(made, [0; 4], "five is too few");
}

#[test]
fn only_base_foods_are_ingredients() {
    for m in [
        material::CURED,
        material::FLOUR,
        material::BREW,
        material::FOOD,
        material::DRINK,
        material::SUNROOT_SEED,
        material::HAY,
        material::MEAL,
        material::GOOD_MEAL,
    ] {
        let (made, left) = cook(BASIC, &[(m, 6)]);
        assert_eq!(
            made,
            if m == material::MEAL {
                [6, 0, 0, 0]
            } else if m == material::GOOD_MEAL {
                [0, 6, 0, 0]
            } else {
                [0; 4]
            },
            "{m}"
        );
        assert_eq!(left, 6, "{m} is not cooked");
    }
}

#[test]
fn a_refused_base_food_is_not_cooked() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::MEAT, 4);
    goods(&mut w, Pos::new(2, 3, Z), material::SUNROOT, 2);
    kitchen(&mut w, BASIC);
    w.submit(Command::SetIngredient {
        at: KITCHEN,
        material: material::MEAT,
        allowed: false,
    });
    w.apply_pending();
    assert!(run(&mut w, 1_500));
    assert_eq!(on_ground(&w, material::MEAT), 4);
    assert_eq!(on_ground(&w, material::SUNROOT), 0);
    assert_eq!(all_meals(&w), [2, 0, 0, 0]);
}

#[test]
fn refusing_the_other_kinds_leaves_a_fine_meal_short() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::MEAT, 2);
    goods(&mut w, Pos::new(2, 3, Z), material::SUNROOT, 6);
    kitchen(&mut w, FINE);
    w.submit(Command::SetIngredient {
        at: KITCHEN,
        material: material::MEAT,
        allowed: false,
    });
    w.apply_pending();
    assert!(!run(&mut w, 800));
    assert_eq!(
        w.workshop_wait(KITCHEN),
        Some(Wait::NoInput(material::BASE_FOOD))
    );
}

#[test]
fn a_kind_is_reserved_even_when_the_first_pile_is_big() {
    let (made, _) = cook(FINE, &[(material::SUNROOT, 30), (material::MEAT, 1)]);
    assert_eq!(made, [0, 0, 2, 0]);
}

#[test]
fn medicine_is_still_made_from_its_own_lines() {
    let medicine: Vec<_> = WorkshopKind::Kitchen
        .recipes()
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.product, sim::Product::Bulk { material, .. } if material == material::MEDICINE))
        .map(|(i, r)| (i as u8, r.input))
        .collect();
    assert_eq!(medicine.len(), 2);
    for (i, input) in medicine {
        let mut w = world();
        goods(&mut w, Pos::new(2, 2, Z), input, 6);
        kitchen(&mut w, i);
        assert!(run(&mut w, 1_500));
        assert!(on_ground(&w, material::MEDICINE) > 0);
        assert_eq!(all_meals(&w), [0; 4], "no meal from a medicine line");
    }
}

#[test]
fn a_half_cooked_mixed_batch_survives_a_save() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 3);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 3);
    goods(&mut w, Pos::new(2, 4, Z), material::BERRIES, 3);
    kitchen(&mut w, EXTRAVAGANT);
    for _ in 0..1_500 {
        w.step();
        if w.workshops()[&KITCHEN].held > 0 && !w.workshops()[&KITCHEN].mix.is_empty() {
            break;
        }
    }
    let shop = &w.workshops()[&KITCHEN];
    assert!(shop.held > 0, "a part batch is held");
    assert_eq!(
        shop.mix.iter().map(|&(_, n)| n).sum::<u16>(),
        shop.held,
        "the mix adds up to what is held"
    );
    let mut back = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.workshops()[&KITCHEN].mix, w.workshops()[&KITCHEN].mix);
    back.check_invariants().unwrap();
    for _ in 0..1_500 {
        w.step();
        back.step();
    }
    assert_eq!(back.state_hash(), w.state_hash());
}

/// Hunger and thoughts after the citizen has eaten one `food`.
fn eat(food: MaterialId) -> (u16, Vec<ThoughtKind>) {
    let mut w = world();
    goods(&mut w, Pos::new(6, 6, Z), food, 5);
    goods(&mut w, Pos::new(6, 0, Z), material::DRINK, 20);
    let mut ate = false;
    for _ in 0..8_000 {
        w.step();
        if w.events().iter().any(|e| {
            matches!(
                e,
                Event::NeedMet {
                    need: Need::Hunger,
                    ..
                }
            )
        }) {
            ate = true;
            break;
        }
    }
    assert!(ate, "{food} is eaten");
    assert_eq!(on_ground(&w, food), 4);
    let (_, c) = w.citizens().iter().next().unwrap();
    let thoughts = c.feelings.thoughts.iter().map(|t| t.kind).collect();
    (c.needs.get(Need::Hunger), thoughts)
}

#[test]
fn every_tier_fills_the_same_and_the_better_ones_please() {
    let (basic, thoughts) = eat(material::MEAL);
    assert_eq!(basic, 0);
    assert!(
        !thoughts
            .iter()
            .any(|t| matches!(t, ThoughtKind::AteMeal(_)))
    );
    for (m, tier) in [
        (material::GOOD_MEAL, 2),
        (material::FINE_MEAL, 3),
        (material::EXTRAVAGANT_MEAL, 4),
    ] {
        let (hunger, thoughts) = eat(m);
        assert_eq!(hunger, basic, "{m} fills as a basic meal");
        assert!(thoughts.contains(&ThoughtKind::AteMeal(tier)), "{m}");
        let others = thoughts
            .iter()
            .filter(|t| matches!(t, ThoughtKind::AteMeal(_)))
            .count();
        assert_eq!(others, 1, "{m} gives one meal thought");
    }
}

#[test]
fn a_citizen_walks_past_a_basic_meal_to_a_better_one() {
    let mut w = world();
    goods(&mut w, Pos::new(1, 1, Z), material::MEAL, 5);
    goods(&mut w, Pos::new(9, 9, Z), material::EXTRAVAGANT_MEAL, 5);
    goods(&mut w, Pos::new(6, 0, Z), material::DRINK, 20);
    for _ in 0..8_000 {
        w.step();
        if w.events().iter().any(|e| {
            matches!(
                e,
                Event::NeedMet {
                    need: Need::Hunger,
                    ..
                }
            )
        }) {
            break;
        }
    }
    assert_eq!(on_ground(&w, material::MEAL), 5, "the near basic is left");
    assert_eq!(on_ground(&w, material::EXTRAVAGANT_MEAL), 4);
}

#[test]
fn meals_are_stocked_in_a_warehouse_and_kept_apart() {
    let kinds: Vec<_> = material::MEALS.to_vec();
    assert_eq!(kinds.len(), 4);
    for m in material::MEALS {
        assert!(sim::WAREHOUSE_FILTERS.contains(&m), "{m}");
    }
}

fn refuse(w: &mut World, m: MaterialId, allowed: bool) {
    w.submit(Command::SetIngredient {
        at: KITCHEN,
        material: m,
        allowed,
    });
    w.apply_pending();
}

fn part_batch(w: &mut World) {
    for _ in 0..1_500 {
        w.step();
        let s = &w.workshops()[&KITCHEN];
        if s.held > 0 && s.held < 6 && !s.mix.is_empty() {
            return;
        }
    }
    panic!("no part batch");
}

#[test]
fn a_part_batch_goes_back_when_the_kinds_it_lacks_are_refused() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 6);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 6);
    goods(&mut w, Pos::new(2, 4, Z), material::BERRIES, 6);
    kitchen(&mut w, EXTRAVAGANT);
    part_batch(&mut w);
    let own: Vec<MaterialId> = w.workshops()[&KITCHEN]
        .mix
        .iter()
        .map(|&(m, _)| m)
        .collect();
    assert_eq!(own.len(), 1);
    let before = w.state_hash();
    for m in [material::SUNROOT, material::MEAT, material::BERRIES] {
        if !own.contains(&m) {
            refuse(&mut w, m, false);
        }
    }
    assert_ne!(w.state_hash(), before);
    for _ in 0..400 {
        w.step();
        w.check_invariants().unwrap();
    }
    let s = &w.workshops()[&KITCHEN];
    assert_eq!((s.held, s.held_as), (0, 0), "the batch left the bench");
    assert!(s.mix.is_empty(), "and its mix with it");
    let back: u32 = [material::SUNROOT, material::MEAT, material::BERRIES]
        .iter()
        .map(|&m| on_ground(&w, m))
        .sum();
    assert_eq!(back, 18, "nothing lost");
    for m in [material::SUNROOT, material::MEAT, material::BERRIES] {
        refuse(&mut w, m, true);
    }
    assert!(run(&mut w, 2_500));
    assert_eq!(all_meals(&w), [0, 0, 0, 2]);
}

#[test]
fn a_part_batch_with_only_some_kinds_left_goes_on_with_them() {
    let mut w = world();
    goods(&mut w, Pos::new(2, 2, Z), material::SUNROOT, 6);
    goods(&mut w, Pos::new(2, 3, Z), material::MEAT, 6);
    kitchen(&mut w, FINE);
    part_batch(&mut w);
    let shop = &w.workshops()[&KITCHEN];
    let kinds = shop.mix.len();
    assert!(kinds >= 1);
    assert!(run(&mut w, 2_500));
    assert_eq!(all_meals(&w)[2], 2);
}

#[test]
fn kinds_are_food_groups_not_materials() {
    let (made, _) = cook(FINE, &[(material::APPLES, 2), (material::PEARS, 2)]);
    assert_eq!(made, [0; 4], "two fruits are one kind");
    let (made, _) = cook(FINE, &[(material::DIMCAP, 2), (material::MIRECAP, 2)]);
    assert_eq!(made, [0; 4], "two mushrooms are one kind");
    let (made, left) = cook(FINE, &[(material::APPLES, 3), (material::MEAT, 1)]);
    assert_eq!(made, [0, 0, 2, 0], "a fruit and a meat are two");
    assert_eq!(left, 0);
    let (made, _) = cook(FINE, &[(material::APPLES, 3), (material::DIMCAP, 1)]);
    assert_eq!(made, [0, 0, 2, 0], "a fruit and a mushroom are two");
    let (made, _) = cook(
        EXTRAVAGANT,
        &[
            (material::APPLES, 2),
            (material::PEARS, 2),
            (material::BERRIES, 2),
        ],
    );
    assert_eq!(made, [0; 4], "three fruits are one kind");
    let (made, _) = cook(
        EXTRAVAGANT,
        &[
            (material::APPLES, 3),
            (material::PEARS, 1),
            (material::DIMCAP, 1),
            (material::MIRECAP, 1),
        ],
    );
    assert_eq!(made, [0; 4], "fruit and mushroom are only two groups");
    let (made, _) = cook(
        EXTRAVAGANT,
        &[
            (material::APPLES, 3),
            (material::PEARS, 1),
            (material::DIMCAP, 1),
            (material::MILK, 1),
        ],
    );
    assert_eq!(made, [0, 0, 0, 2], "fruit, mushroom and dairy");
}

#[test]
fn a_group_is_reserved_even_when_the_first_pile_is_big() {
    let (made, left) = cook(
        FINE,
        &[
            (material::APPLES, 20),
            (material::PEARS, 20),
            (material::EGGS, 1),
        ],
    );
    assert_eq!(made, [0, 0, 2, 0]);
    assert_eq!(left, 37, "four taken, the eggs among them");
}
