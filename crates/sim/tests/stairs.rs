use sim::{
    Area, Command, DigKind, DigOrder, Event, ItemKind, Map, MaterialId, Piece, Pos, Shape, Tile,
    World, material,
};

const FLOOR: i32 = 5;
const FOOT: Pos = Pos::new(4, 2, FLOOR);
const TOP: Pos = Pos::new(4, 2, FLOOR + 1);
const LEDGE: Pos = Pos::new(5, 2, FLOOR + 1);
const POCKET: Pos = Pos::new(6, 2, FLOOR + 1);

fn open() -> Tile {
    Tile::new(material::AIR, Shape::Open)
}

fn hall() -> World {
    hall_with(Tile::new(material::STONE, Shape::Floor))
}

fn hall_with(foot: Tile) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(
                Pos::new(x, y, FLOOR),
                Tile::new(material::STONE, Shape::Floor),
            );
            if y < 4 {
                map.set(Pos::new(x, y, FLOOR + 1), open());
            }
        }
    }
    map.set(FOOT, foot);
    map.set(LEDGE, Tile::new(material::STONE, Shape::Floor));
    map.set(POCKET, Tile::new(material::STONE, Shape::Wall));
    map.reveal_from([Pos::new(0, 0, FLOOR)]);
    let mut w = World::new(map);
    for (at, m) in [
        (Pos::new(7, 0, FLOOR), material::FOOD),
        (Pos::new(7, 1, FLOOR), material::DRINK),
    ] {
        goods(&mut w, at, m, 100);
    }
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, FLOOR),
    });
    w
}

fn goods(w: &mut World, at: Pos, m: MaterialId, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material: m,
        amount,
    });
}

fn run(w: &mut World, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
    }
    events
}

fn tile(w: &World, p: Pos) -> Tile {
    w.map().get(p).unwrap()
}

fn plan_stair(w: &mut World, p: Pos) {
    w.submit(Command::PlanStair {
        area: Area::single(p),
    });
    w.step();
}

fn plan_ramp(w: &mut World, p: Pos) {
    w.submit(Command::PlanRamp {
        area: Area::single(p),
    });
    w.step();
}

fn dig_pocket(w: &mut World) {
    w.submit(Command::Designate {
        area: Area::single(POCKET),
        order: DigOrder::new(DigKind::Floor),
    });
}

fn blocks(w: &mut World, n: u16) {
    goods(w, Pos::new(0, 4, FLOOR), material::BLOCK, n);
}

#[test]
fn a_stair_is_built_from_blocks_on_a_floor() {
    let mut w = hall();
    blocks(&mut w, 2);
    plan_stair(&mut w, FOOT);
    assert_eq!(w.sites().len(), 1);
    let events = run(&mut w, 600);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Stair);
    assert_eq!(tile(&w, FOOT).material(), material::BLOCK);
    assert!(w.sites().is_empty());
    assert!(events.contains(&Event::Built {
        at: FOOT,
        piece: Piece::Stair
    }));
}

#[test]
fn a_stair_costs_two_units_and_waits_for_them() {
    let mut w = hall();
    blocks(&mut w, 1);
    plan_stair(&mut w, FOOT);
    run(&mut w, 400);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Floor);
    assert_eq!(w.sites().len(), 1);
    assert_eq!(Piece::Stair.units(), 2);
    assert_eq!(Piece::Ramp.units(), 2);
}

#[test]
fn a_stair_takes_planks_too_and_is_made_of_them() {
    let mut w = hall();
    goods(&mut w, Pos::new(0, 4, FLOOR), material::WOOD, 2);
    plan_stair(&mut w, FOOT);
    run(&mut w, 600);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Stair);
    assert_eq!(tile(&w, FOOT).material(), material::WOOD);
}

#[test]
fn a_mix_is_made_of_whichever_there_is_more_of_and_blocks_on_a_tie() {
    let mut w = hall();
    goods(&mut w, Pos::new(0, 4, FLOOR), material::WOOD, 1);
    goods(&mut w, Pos::new(1, 4, FLOOR), material::BLOCK, 1);
    plan_stair(&mut w, FOOT);
    run(&mut w, 800);
    assert_eq!(tile(&w, FOOT).material(), material::BLOCK);

    let mut w = hall();
    goods(&mut w, Pos::new(0, 4, FLOOR), material::WOOD, 2);
    goods(&mut w, Pos::new(1, 4, FLOOR), material::BLOCK, 1);
    plan_ramp(&mut w, FOOT);
    run(&mut w, 800);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Ramp);
    assert_ne!(tile(&w, FOOT).material(), material::STONE);
}

#[test]
fn stone_is_not_taken_for_a_stair() {
    let mut w = hall();
    goods(&mut w, Pos::new(0, 4, FLOOR), material::STONE, 4);
    plan_stair(&mut w, FOOT);
    run(&mut w, 400);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Floor);
}

#[test]
fn a_flight_of_two_stairs_lets_the_colony_dig_a_ledge_level_up() {
    let mut w = hall();
    blocks(&mut w, 4);
    plan_stair(&mut w, FOOT);
    run(&mut w, 600);
    plan_stair(&mut w, TOP);
    assert_eq!(w.sites().len(), 1);
    run(&mut w, 600);
    assert_eq!(tile(&w, TOP).shape(), Shape::Stair);
    dig_pocket(&mut w);
    run(&mut w, 600);
    assert_eq!(tile(&w, POCKET).shape(), Shape::Floor);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Stair);
}

#[test]
fn without_the_flight_the_pocket_above_is_out_of_reach() {
    let mut w = hall();
    dig_pocket(&mut w);
    run(&mut w, 400);
    assert_eq!(tile(&w, POCKET).shape(), Shape::Wall);
}

#[test]
fn a_ramp_up_to_the_ledge_lets_the_colony_dig_there() {
    let mut w = hall();
    blocks(&mut w, 2);
    plan_ramp(&mut w, FOOT);
    run(&mut w, 600);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Ramp);
    dig_pocket(&mut w);
    run(&mut w, 600);
    assert_eq!(tile(&w, POCKET).shape(), Shape::Floor);
}

#[test]
fn a_ramp_needs_open_space_above_it() {
    let mut w = hall();
    plan_ramp(&mut w, Pos::new(2, 4, FLOOR));
    assert!(w.sites().is_empty());
    plan_ramp(&mut w, Pos::new(2, 3, FLOOR));
    assert_eq!(w.sites().len(), 1);
}

#[test]
fn stairs_and_ramps_go_only_on_floors_or_above_a_stair() {
    let mut w = hall();
    plan_stair(&mut w, Pos::new(9, 9, FLOOR));
    plan_stair(&mut w, Pos::new(2, 3, FLOOR + 1));
    plan_stair(&mut w, Pos::new(2, 3, FLOOR - 1));
    plan_ramp(&mut w, Pos::new(2, 3, FLOOR + 1));
    plan_stair(&mut w, POCKET);
    assert!(w.sites().is_empty());
    plan_stair(&mut w, Pos::new(2, 3, FLOOR));
    plan_stair(&mut w, Pos::new(2, 3, FLOOR));
    assert_eq!(w.sites().len(), 1);
}

#[test]
fn a_stair_is_not_planned_over_a_bare_floor_or_a_ramp() {
    let mut w = hall_with(Tile::new(material::BLOCK, Shape::Ramp));
    plan_stair(&mut w, TOP);
    assert!(w.sites().is_empty());
}

#[test]
fn a_planned_stair_above_is_dropped_when_the_stair_below_is_levelled() {
    let mut w = hall_with(Tile::new(material::BLOCK, Shape::Stair));
    plan_stair(&mut w, TOP);
    assert_eq!(w.sites().len(), 1);
    w.submit(Command::Designate {
        area: Area::single(FOOT),
        order: DigOrder::new(DigKind::Remove),
    });
    run(&mut w, 400);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Floor);
    assert!(w.sites().is_empty());
}

#[test]
fn cancelling_a_stair_site_gives_the_goods_back() {
    let mut w = hall();
    blocks(&mut w, 2);
    plan_stair(&mut w, FOOT);
    for _ in 0..40 {
        w.step();
    }
    w.submit(Command::CancelDesignation {
        area: Area::single(FOOT),
    });
    run(&mut w, 5);
    assert!(w.sites().is_empty());
    let total: u32 = w
        .piles()
        .values()
        .filter(|p| p.material == material::BLOCK)
        .map(|p| u32::from(p.amount))
        .sum();
    assert_eq!(total, 2);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Floor);
}

#[test]
fn a_save_mid_build_loads_the_same_and_the_pieces_hash_apart() {
    let mut a = hall();
    blocks(&mut a, 2);
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    a.submit(Command::PlanStair {
        area: Area::single(FOOT),
    });
    b.submit(Command::PlanRamp {
        area: Area::single(FOOT),
    });
    a.step();
    b.step();
    assert_ne!(a.state_hash(), b.state_hash());
    run(&mut a, 60);
    let mut copy = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(copy.state_hash(), a.state_hash());
    for _ in 0..600 {
        a.step();
        copy.step();
        assert_eq!(copy.state_hash(), a.state_hash());
    }
    assert_eq!(tile(&copy, FOOT).shape(), Shape::Stair);
    let done = World::load_bytes(&copy.save_bytes()).unwrap();
    assert_eq!(tile(&done, FOOT), tile(&copy, FOOT));
}

fn rock() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(
                Pos::new(x, y, FLOOR),
                Tile::new(material::STONE, Shape::Floor),
            );
        }
    }
    map.set(FOOT, Tile::new(material::STONE, Shape::Stair));
    map.reveal_from([Pos::new(0, 0, FLOOR)]);
    let mut w = World::new(map);
    for (at, m) in [
        (Pos::new(7, 0, FLOOR), material::FOOD),
        (Pos::new(7, 1, FLOOR), material::DRINK),
    ] {
        goods(&mut w, at, m, 100);
    }
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, FLOOR),
    });
    w
}

fn dig_stair(w: &mut World, at: Pos) {
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Stair),
    });
}

#[test]
fn a_stair_is_dug_upward_into_rock_from_a_step() {
    let mut w = rock();
    w.submit(Command::AddItem {
        at: Pos::new(6, 4, FLOOR),
        kind: ItemKind::Stool,
        material: material::WOOD,
    });
    dig_stair(&mut w, TOP);
    run(&mut w, 800);
    assert_eq!(tile(&w, TOP).shape(), Shape::Stair);
}

#[test]
fn digging_up_waits_for_a_step() {
    let mut w = rock();
    dig_stair(&mut w, TOP);
    run(&mut w, 300);
    assert_eq!(tile(&w, TOP).shape(), Shape::Wall);
}

#[test]
fn a_stair_dug_up_goes_on_up_a_second_level_with_a_ladder() {
    let mut w = rock();
    w.submit(Command::AddItem {
        at: Pos::new(6, 4, FLOOR),
        kind: ItemKind::Ladder,
        material: material::WOOD,
    });
    dig_stair(&mut w, TOP);
    dig_stair(&mut w, Pos::new(4, 2, FLOOR + 2));
    run(&mut w, 1500);
    assert_eq!(tile(&w, TOP).shape(), Shape::Stair);
    assert_eq!(tile(&w, Pos::new(4, 2, FLOOR + 2)).shape(), Shape::Stair);
}

#[test]
fn the_plan_commands_make_sites_of_their_own_piece() {
    let mut w = hall();
    plan_stair(&mut w, Pos::new(1, 1, FLOOR));
    plan_ramp(&mut w, Pos::new(2, 1, FLOOR));
    assert_eq!(w.sites()[&Pos::new(1, 1, FLOOR)].piece, Piece::Stair);
    assert_eq!(w.sites()[&Pos::new(2, 1, FLOOR)].piece, Piece::Ramp);
}

#[test]
fn only_a_stair_may_be_planned_in_the_open_above_a_stair() {
    let mut w = hall_with(Tile::new(material::BLOCK, Shape::Stair));
    plan_ramp(&mut w, TOP);
    w.submit(Command::PlanFurniture {
        area: Area::single(TOP),
        furniture: sim::Furniture::Bed,
    });
    w.step();
    assert!(w.sites().is_empty());
    plan_stair(&mut w, TOP);
    assert_eq!(w.sites().len(), 1);
}

#[test]
fn a_dig_planned_on_a_stair_site_is_cancelled_when_the_stair_is_built() {
    let mut w = hall();
    blocks(&mut w, 2);
    plan_stair(&mut w, FOOT);
    w.submit(Command::Designate {
        area: Area::single(FOOT),
        order: DigOrder::new(DigKind::Stair),
    });
    run(&mut w, 800);
    assert_eq!(tile(&w, FOOT).material(), material::BLOCK);
    assert_eq!(tile(&w, FOOT).shape(), Shape::Stair);
    assert!(w.jobs().iter().next().is_none());
}
