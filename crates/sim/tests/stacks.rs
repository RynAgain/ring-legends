use sim::{Area, CARRY, Command, Map, Pos, Rng, STOCKPILE_CAPACITY, World, material};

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
