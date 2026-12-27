use sim::{
    Area, CARRY, Command, HAUL_TRIPS_PER_PASS, Map, Pos, Rng, STOCKPILE_CAPACITY, TIDY_REACH,
    TIDY_TRIPS_PER_PASS, World, material,
};

const SURFACE: i32 = 10;
const ROW: i32 = 12;

fn world(haulers: i32) -> World {
    let mut w = World::new(Map::layered(2, 2, 1, SURFACE, &mut Rng::new(4)));
    for x in 0..haulers {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 1, SURFACE),
        });
    }
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

/// Steps until a citizen starts a haul.
fn first_haul(w: &mut World) -> sim::Haul {
    for _ in 0..=sim::ASSIGN_PERIOD {
        run(w, 1);
        if let Some(h) = w.citizens().iter().find_map(|(_, c)| c.haul) {
            return h;
        }
    }
    panic!("nobody hauls");
}

fn row(w: &mut World, first: i32, last: i32) {
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(first, ROW, SURFACE), Pos::new(last, ROW, SURFACE)),
        on: true,
    });
}

fn goods(w: &mut World, x: i32, y: i32, material: sim::MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at: Pos::new(x, y, SURFACE),
        material,
        amount,
    });
}

/// Units of `material` per stockpile tile that holds any, fullest first.
fn stacks(w: &World, material: sim::MaterialId) -> Vec<u16> {
    let mut out: Vec<u16> = w
        .piles()
        .iter()
        .filter(|(p, q)| w.stockpile().contains(p) && q.material == material && q.amount > 0)
        .map(|(_, q)| q.amount)
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out
}

#[test]
fn a_load_tops_up_a_part_filled_tile_before_a_nearer_empty_one() {
    let mut w = world(1);
    row(&mut w, 0, 4);
    goods(&mut w, 4, ROW, material::STONE, 10);
    goods(&mut w, 0, ROW - 3, material::STONE, CARRY);
    run(&mut w, 1);
    let haul = w.citizens().iter().find_map(|(_, c)| c.haul).unwrap();
    assert_eq!(
        haul.to,
        Pos::new(4, ROW, SURFACE),
        "not the nearer empty tile"
    );
    run(&mut w, 400);
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(stacks(&w, material::STONE), [20]);
    assert_eq!(w.piles()[&Pos::new(4, ROW, SURFACE)].amount, 20);
}

#[test]
fn loads_from_both_ends_fill_one_tile_to_the_brim_before_a_second() {
    let mut w = world(2);
    row(&mut w, 0, 4);
    for load in 0..5 {
        let x = if load % 2 == 0 { 0 } else { 4 };
        goods(&mut w, x, ROW - 3, material::STONE, CARRY);
        let to = first_haul(&mut w).to;
        let first = Pos::new(0, ROW, SURFACE);
        assert!(
            load == 0 || load == 4 || to == first,
            "load {load} went to {to:?}"
        );
        run(&mut w, 300);
    }
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(stacks(&w, material::STONE), [STOCKPILE_CAPACITY, 10]);
}

#[test]
fn idle_haulers_merge_two_part_filled_stacks_and_a_tile_empties() {
    let mut w = world(2);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::STONE, 15);
    goods(&mut w, 4, ROW, material::STONE, 10);
    run(&mut w, 600);
    assert_eq!(stacks(&w, material::STONE), [25]);
    assert_eq!(
        w.piles()[&Pos::new(0, ROW, SURFACE)].amount,
        25,
        "onto the larger"
    );
    assert!(!w.piles().contains_key(&Pos::new(4, ROW, SURFACE)));
}

#[test]
fn many_small_stacks_merge_down_and_a_long_move_takes_several_trips() {
    let mut w = world(3);
    row(&mut w, 0, 4);
    for x in 0..5 {
        goods(&mut w, x, ROW, material::STONE, 8);
    }
    run(&mut w, 2_000);
    assert_eq!(stacks(&w, material::STONE), [40]);
    let mut w = world(2);
    row(&mut w, 0, 1);
    goods(&mut w, 0, ROW, material::STONE, 25);
    goods(&mut w, 1, ROW, material::STONE, 15);
    run(&mut w, 1_500);
    assert_eq!(stacks(&w, material::STONE), [40]);
}

#[test]
fn stacks_that_do_not_fit_whole_or_differ_in_material_stay() {
    let mut w = world(2);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::STONE, 30);
    goods(&mut w, 1, ROW, material::STONE, 30);
    goods(&mut w, 2, ROW, material::WOOD, 5);
    goods(&mut w, 3, ROW, material::FOOD, 5);
    run(&mut w, 800);
    assert_eq!(stacks(&w, material::STONE), [30, 30]);
    assert_eq!(stacks(&w, material::WOOD), [5]);
    assert_eq!(stacks(&w, material::FOOD), [5]);
}

#[test]
fn a_tidy_stockpile_is_left_alone() {
    let mut w = world(2);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::STONE, 20);
    goods(&mut w, 1, ROW, material::STONE, 40);
    run(&mut w, 50);
    let version = w.goods_version();
    run(&mut w, 600);
    assert_eq!(w.goods_version(), version, "no haul was begun");
    assert!(w.citizens().iter().all(|(_, c)| c.haul.is_none()));
}

#[test]
fn a_lot_of_dug_stone_still_leaves_a_tile_for_food_and_wood() {
    let mut w = world(8);
    row(&mut w, 0, 5);
    for load in 0..6 {
        let x = if load % 2 == 0 { 0 } else { 5 };
        goods(&mut w, x, ROW - 4, material::STONE, CARRY);
        run(&mut w, 300);
    }
    assert_eq!(stacks(&w, material::STONE), [40, 20]);
    goods(&mut w, 2, ROW - 3, material::FOOD, CARRY);
    goods(&mut w, 3, ROW - 3, material::WOOD, CARRY);
    run(&mut w, 600);
    assert_eq!(w.loose_goods(), 0);
    assert_eq!(stacks(&w, material::FOOD).len(), 1);
    assert_eq!(stacks(&w, material::WOOD), [CARRY]);
}

#[test]
fn the_smallest_stack_goes_onto_the_largest_that_takes_it() {
    let mut w = world(1);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::STONE, 10);
    goods(&mut w, 2, ROW, material::STONE, 5);
    goods(&mut w, 4, ROW, material::STONE, 30);
    run(&mut w, 1);
    let haul = w.citizens().iter().find_map(|(_, c)| c.haul).unwrap();
    assert_eq!(haul.from, Pos::new(2, ROW, SURFACE));
    assert_eq!(haul.to, Pos::new(4, ROW, SURFACE));
    assert_eq!(haul.amount, 5);
}

/// Hauls begun in the first pass that start on a stockpile tile.
fn tidy_hauls(w: &World) -> Vec<sim::Haul> {
    w.citizens()
        .iter()
        .filter_map(|(_, c)| c.haul)
        .filter(|h| w.stockpile().contains(&h.from))
        .collect()
}

#[test]
fn a_stack_with_a_haul_on_its_way_is_not_tidied() {
    for (near, far) in [(10, 5), (5, 10)] {
        let mut w = world(2);
        row(&mut w, 0, 4);
        goods(&mut w, 0, ROW, material::STONE, near);
        goods(&mut w, 4, ROW, material::STONE, far);
        goods(&mut w, 0, ROW - 3, material::STONE, CARRY);
        let first = first_haul(&mut w);
        assert_eq!(first.to, Pos::new(0, ROW, SURFACE), "topped up");
        assert!(
            tidy_hauls(&w).is_empty(),
            "the stack with goods coming is neither source nor target"
        );
    }
}

#[test]
fn a_stack_being_emptied_is_not_tidied_again_in_the_next_pass() {
    let mut w = world(3);
    row(&mut w, 0, 8);
    goods(&mut w, 0, ROW, material::STONE, 5);
    goods(&mut w, 4, ROW, material::STONE, 10);
    goods(&mut w, 8, ROW, material::STONE, 20);
    first_haul(&mut w);
    run(&mut w, sim::ASSIGN_PERIOD);
    assert_eq!(tidy_hauls(&w).len(), 1, "one trip at a time from the stack");
    run(&mut w, 1_500);
    assert_eq!(stacks(&w, material::STONE), [35]);
}

#[test]
fn stacks_far_apart_stay_and_stacks_within_reach_merge() {
    let stand = |a: Pos, b: Pos| {
        let mut w = world(1);
        for p in [a, b] {
            w.submit(Command::SetStockpile {
                area: Area::single(p),
                on: true,
            });
            w.submit(Command::AddGoods {
                at: p,
                material: material::STONE,
                amount: 5,
            });
        }
        run(&mut w, 1_200);
        stacks(&w, material::STONE).len()
    };
    let at = |x, y| Pos::new(x, y, SURFACE);
    assert_eq!(stand(at(2, ROW), at(2 + TIDY_REACH, ROW)), 1, "along x");
    assert_eq!(stand(at(3, 4), at(3, 4 + TIDY_REACH)), 1, "along y");
    assert_eq!(stand(at(2, ROW), at(3 + TIDY_REACH, ROW)), 2, "one too far");
    assert_eq!(
        stand(at(3, 4), at(3, 5 + TIDY_REACH)),
        2,
        "one too far in y"
    );
}

#[test]
fn only_a_few_tidying_trips_are_handed_out_a_pass() {
    let mats = [
        material::STONE,
        material::WOOD,
        material::FOOD,
        material::DRINK,
        material::METAL,
    ];
    let stand = |haulers| {
        let mut w = world(haulers);
        row(&mut w, 0, 9);
        for (k, m) in mats.into_iter().enumerate() {
            goods(&mut w, 2 * k as i32, ROW, m, 5);
            goods(&mut w, 2 * k as i32 + 1, ROW, m, 6);
        }
        first_haul(&mut w);
        tidy_hauls(&w).len()
    };
    assert_eq!(stand(8), TIDY_TRIPS_PER_PASS);
    assert_eq!(stand(2), 2, "no more trips than idle haulers");
}

#[test]
fn stacks_in_stores_of_different_priority_are_not_merged() {
    let mut w = world(2);
    for (x, priority) in [(0, 2), (8, 0)] {
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(x, ROW, SURFACE), Pos::new(x + 3, ROW, SURFACE)),
            zone: Some(sim::ZoneKind::Warehouse),
        });
        w.submit(Command::SetWarehouse {
            at: Pos::new(x, ROW, SURFACE),
            filter: None,
            priority,
        });
    }
    goods(&mut w, 0, ROW, material::STONE, 5);
    goods(&mut w, 8, ROW, material::STONE, 6);
    run(&mut w, 800);
    assert_eq!(stacks(&w, material::STONE), [6, 5]);
}

#[test]
fn two_loads_in_one_pass_go_to_the_same_new_tile() {
    let mut w = world(2);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW - 3, material::STONE, CARRY);
    goods(&mut w, 4, ROW - 3, material::STONE, CARRY);
    first_haul(&mut w);
    let tiles: Vec<Pos> = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.haul)
        .map(|h| h.to)
        .collect();
    assert_eq!(tiles.len(), 2);
    assert_eq!(tiles[0], tiles[1], "the second tops up the first's tile");
}

#[test]
fn a_tidying_trip_carries_no_more_than_a_load() {
    let mut w = world(1);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::STONE, 18);
    goods(&mut w, 4, ROW, material::STONE, 20);
    first_haul(&mut w);
    let haul = tidy_hauls(&w)[0];
    assert_eq!((haul.amount, haul.take), (CARRY, CARRY));
    run(&mut w, 1_500);
    assert_eq!(stacks(&w, material::STONE), [38]);
}

#[test]
fn tidying_waits_while_the_trip_budget_is_spent_on_loose_goods() {
    let mut w = world(HAUL_TRIPS_PER_PASS as i32 + 2);
    row(&mut w, 0, 4);
    goods(&mut w, 0, ROW, material::WOOD, 5);
    goods(&mut w, 4, ROW, material::WOOD, 6);
    for k in 0..HAUL_TRIPS_PER_PASS as i32 {
        goods(&mut w, 5 * (k % 6), 3 + 5 * (k / 6), material::STONE, CARRY);
    }
    let first = first_haul(&mut w);
    assert_eq!(first.material, material::STONE);
    let hauls = w
        .citizens()
        .iter()
        .filter(|(_, c)| c.haul.is_some())
        .count();
    assert_eq!(hauls, HAUL_TRIPS_PER_PASS);
    assert!(tidy_hauls(&w).is_empty());
}

#[test]
fn what_a_part_filled_tile_cannot_take_goes_to_empty_tiles_in_the_same_pass() {
    let mut w = world(3);
    row(&mut w, 0, 4);
    goods(&mut w, 4, ROW, material::STONE, 30);
    goods(&mut w, 0, ROW - 3, material::STONE, 30);
    first_haul(&mut w);
    let mut to: Vec<(Pos, u16)> = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.haul)
        .map(|h| (h.to, h.amount))
        .collect();
    to.sort();
    let full = Pos::new(4, ROW, SURFACE);
    assert_eq!(to.iter().filter(|t| t.0 == full).count(), 1);
    assert_eq!(to.len(), 3, "the rest is planned at once: {to:?}");
}

fn zone(w: &mut World, x: i32, y: i32, on: bool) {
    w.submit(Command::SetGather {
        area: Area::single(Pos::new(x, y, SURFACE)),
        on,
    });
}

fn at_tile(w: &World, x: i32, y: i32) -> u16 {
    w.piles()
        .get(&Pos::new(x, y, SURFACE))
        .map_or(0, |p| p.amount)
}

fn stored(w: &World, material: sim::MaterialId) -> u32 {
    w.stockpile()
        .iter()
        .filter_map(|p| w.piles().get(p))
        .filter(|p| p.material == material)
        .map(|p| u32::from(p.amount))
        .sum()
}

#[test]
fn fallen_fruit_is_hauled_only_from_the_gather_zone() {
    for fruit in [material::APPLES, material::PEARS] {
        let mut w = world(2);
        row(&mut w, 2, 5);
        goods(&mut w, 8, 3, fruit, 5);
        goods(&mut w, 9, 3, fruit, 5);
        goods(&mut w, 8, 4, fruit, 5);
        zone(&mut w, 8, 3, true);
        w.apply_pending();
        let haul = first_haul(&mut w);
        assert_eq!(haul.from, Pos::new(8, 3, SURFACE));
        assert_eq!(haul.amount, 5, "no fruit gathered from beside the zone");
        run(&mut w, 300);
        assert_eq!(stored(&w, fruit), 5, "only the zone's fruit is stored");
        assert_eq!(at_tile(&w, 9, 3), 5);
        assert_eq!(at_tile(&w, 8, 4), 5);
    }
}

#[test]
fn with_no_gather_zone_nobody_hauls_fallen_fruit_but_berries_still_go() {
    let mut w = world(2);
    row(&mut w, 2, 5);
    goods(&mut w, 8, 3, material::APPLES, 5);
    goods(&mut w, 9, 3, material::PEARS, 5);
    w.apply_pending();
    run(&mut w, 400);
    assert_eq!(
        stored(&w, material::APPLES) + stored(&w, material::PEARS),
        0
    );
    assert_eq!(at_tile(&w, 8, 3), 5);
    assert_eq!(at_tile(&w, 9, 3), 5);
    goods(&mut w, 10, 3, material::BERRIES, 5);
    w.apply_pending();
    first_haul(&mut w);
}

#[test]
fn fruit_dropped_in_a_zone_that_is_then_removed_stops_being_hauled() {
    let mut w = world(2);
    row(&mut w, 2, 5);
    goods(&mut w, 8, 3, material::APPLES, 5);
    zone(&mut w, 8, 3, true);
    w.apply_pending();
    zone(&mut w, 8, 3, false);
    w.apply_pending();
    run(&mut w, 400);
    assert_eq!(stored(&w, material::APPLES), 0);
    assert_eq!(at_tile(&w, 8, 3), 5);
}

#[test]
fn a_pile_wholly_claimed_by_a_hauler_does_not_shift_where_the_pass_starts() {
    let far = Pos::new(5, 28, SURFACE);
    let mut w = world(1);
    row(&mut w, 0, 10);
    goods(&mut w, far.x, far.y, material::STONE, CARRY);
    run(&mut w, 1);
    let claimed = w
        .citizens()
        .iter()
        .find_map(|(_, c)| c.haul)
        .expect("a haul");
    assert_eq!(claimed.from, far);
    while w.tick() < 15 {
        run(&mut w, 1);
    }
    w.submit(Command::SpawnCitizen {
        at: Pos::new(5, 1, SURFACE),
    });
    goods(&mut w, 2, 3, material::STONE, CARRY);
    goods(&mut w, 8, 3, material::STONE, CARRY);
    while w.tick() <= 2 * sim::ASSIGN_PERIOD {
        run(&mut w, 1);
    }
    let mut from: Vec<Pos> = w
        .citizens()
        .iter()
        .filter_map(|(_, c)| c.haul.map(|h| h.from))
        .collect();
    from.sort();
    assert_eq!(from, [Pos::new(2, 3, SURFACE), far]);
}
