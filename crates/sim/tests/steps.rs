use sim::{
    Area, Command, DigKind, DigOrder, Event, ItemKind, Labors, Map, Pos, Shape, Tile, World,
    material,
};

const FLOOR: i32 = 5;

/// An 8 by 5 floor room at z 5 inside solid stone, so everything above it
/// is wall to dig.
fn room() -> World {
    room_with(None)
}

/// The room, with a floor tile of `ledge` standing in the stone above it.
fn room_with(ledge: Option<Pos>) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(
                Pos::new(x, y, FLOOR),
                Tile::new(material::STONE, Shape::Floor),
            );
        }
    }
    if let Some(at) = ledge {
        map.set(
            at,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
    }
    map.reveal_from([Pos::new(0, 0, FLOOR)]);
    let mut w = World::new(map);
    w.submit(Command::AddGoods {
        at: Pos::new(7, 0, FLOOR),
        material: material::FOOD,
        amount: 100,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(7, 1, FLOOR),
        material: material::DRINK,
        amount: 100,
    });
    w
}

fn spawn(w: &mut World, x: i32, y: i32) {
    w.submit(Command::SpawnCitizen {
        at: Pos::new(x, y, FLOOR),
    });
    w.submit(Command::AddItem {
        at: Pos::new(x, y, FLOOR),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(x, y, FLOOR),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
}

fn item(w: &mut World, kind: ItemKind, x: i32, y: i32) {
    w.submit(Command::AddItem {
        at: Pos::new(x, y, FLOOR),
        kind,
        material: material::WOOD,
    });
}

fn dig(w: &mut World, at: Pos) {
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Floor),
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

fn shape(w: &World, p: Pos) -> Shape {
    w.map().get(p).unwrap().shape()
}

fn step_item(w: &World, kind: ItemKind) -> (sim::ItemId, sim::Item) {
    w.items()
        .iter()
        .map(|(id, i)| (id, *i))
        .find(|(_, i)| i.kind == kind)
        .expect("step exists")
}

const ONE_UP: Pos = Pos::new(4, 2, FLOOR + 1);
const TWO_UP: Pos = Pos::new(4, 2, FLOOR + 2);

#[test]
fn a_stool_lets_a_citizen_dig_one_level_up() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    run(&mut w, 600);
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
}

#[test]
fn a_stool_is_not_enough_for_two_levels_but_a_ladder_is() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, TWO_UP);
    run(&mut w, 600);
    assert_eq!(shape(&w, TWO_UP), Shape::Wall);
    assert_eq!(
        w.step_needed(w.jobs().iter().next().unwrap().0),
        Some((ItemKind::Ladder, false))
    );

    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Ladder, 6, 4);
    dig(&mut w, TWO_UP);
    run(&mut w, 800);
    assert_eq!(shape(&w, TWO_UP), Shape::Floor);
}

#[test]
fn a_ladder_serves_a_one_level_job_when_no_stool_is_free() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Ladder, 6, 4);
    dig(&mut w, ONE_UP);
    run(&mut w, 600);
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
}

#[test]
fn a_job_without_a_step_waits_and_says_so() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    dig(&mut w, ONE_UP);
    run(&mut w, 300);
    let (id, job) = w.jobs().iter().next().unwrap();
    assert!(job.worker.is_none());
    assert_eq!(w.step_needed(id), Some((ItemKind::Stool, false)));
    assert!(!w.unreachable_jobs().contains(&id));
    item(&mut w, ItemKind::Stool, 6, 4);
    run(&mut w, 600);
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
}

#[test]
fn a_job_from_the_ground_needs_no_step() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    dig(&mut w, Pos::new(8, 2, FLOOR));
    run(&mut w, 1);
    assert_eq!(w.step_needed(w.jobs().iter().next().unwrap().0), None);
}

#[test]
fn a_step_in_use_is_owned_and_nobody_hauls_it() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    spawn(&mut w, 1, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    w.submit(Command::SetStockpile {
        area: Area::new(Pos::new(7, 4, FLOOR), Pos::new(7, 4, FLOOR)),
        on: true,
    });
    dig(&mut w, ONE_UP);
    let mut up = false;
    for _ in 0..600 {
        w.step();
        w.check_invariants().unwrap();
        let (_, stool) = step_item(&w, ItemKind::Stool);
        let climber = w
            .citizens()
            .iter()
            .find(|(_, c)| c.climb.is_some_and(|k| k.up))
            .map(|(id, _)| id);
        if let Some(id) = climber {
            up = true;
            assert_eq!(stool.carrier, Some(id));
            assert_eq!(w.citizens().get(id).unwrap().pos, stool.at);
        }
    }
    assert!(up, "someone stood on the step");
}

#[test]
fn a_step_goes_back_to_a_stockpile_when_no_job_is_left() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Ladder, 1, 4);
    let pile = Pos::new(7, 4, FLOOR);
    w.submit(Command::SetStockpile {
        area: Area::single(pile),
        on: true,
    });
    dig(&mut w, ONE_UP);
    run(&mut w, 900);
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
    let (_, ladder) = step_item(&w, ItemKind::Ladder);
    assert_eq!(ladder.at, pile);
    assert_eq!(ladder.carrier, None);
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
}

#[test]
fn a_step_is_left_where_it_stands_with_no_stockpile() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    run(&mut w, 600);
    let (_, stool) = step_item(&w, ItemKind::Stool);
    assert_eq!(stool.carrier, None);
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
}

#[test]
fn the_step_is_reused_for_the_next_job_before_it_is_stored() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 1, 4);
    let pile = Pos::new(7, 4, FLOOR);
    w.submit(Command::SetStockpile {
        area: Area::single(pile),
        on: true,
    });
    let second = Pos::new(5, 2, FLOOR + 1);
    dig(&mut w, ONE_UP);
    dig(&mut w, second);
    let mut stored_early = false;
    let mut fetched = 0;
    let mut was_carried = false;
    for _ in 0..1500 {
        w.step();
        w.check_invariants().unwrap();
        let (_, stool) = step_item(&w, ItemKind::Stool);
        let carried = stool.carrier.is_some();
        if carried && !was_carried {
            fetched += 1;
        }
        was_carried = carried;
        if stool.at == pile
            && (shape(&w, ONE_UP) == Shape::Wall || shape(&w, second) == Shape::Wall)
        {
            stored_early = true;
        }
    }
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
    assert_eq!(shape(&w, second), Shape::Floor);
    assert!(!stored_early);
    assert_eq!(step_item(&w, ItemKind::Stool).1.at, pile);
    assert!(fetched >= 1);
}

#[test]
fn goods_dug_from_a_step_land_beside_the_worker() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    run(&mut w, 600);
    let near = |p: Pos| (p.x - ONE_UP.x).abs() <= 1 && (p.y - ONE_UP.y).abs() <= 1;
    let piles: Vec<Pos> = w.piles().keys().copied().filter(|p| p.x < 7).collect();
    assert!(!piles.is_empty());
    assert!(piles.iter().all(|&p| p.z == FLOOR && near(p)), "{piles:?}");
}

#[test]
fn steps_are_not_a_way_through() {
    let mut w = room();
    item(&mut w, ItemKind::Ladder, 4, 2);
    run(&mut w, 2);
    dig(&mut w, ONE_UP);
    assert!(!w.connected(Pos::new(4, 2, FLOOR), ONE_UP));
}

#[test]
fn a_citizen_who_cannot_dig_does_not_fetch_a_step() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    run(&mut w, 1);
    let id = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: id,
        labors: Labors::NONE,
    });
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    run(&mut w, 400);
    assert_eq!(shape(&w, ONE_UP), Shape::Wall);
    assert_eq!(step_item(&w, ItemKind::Stool).1.carrier, None);
}

#[test]
fn a_cancelled_job_sends_the_climber_down_and_stores_the_step() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 3, 2);
    dig(&mut w, ONE_UP);
    let mut cancelled = false;
    for _ in 0..600 {
        w.step();
        w.check_invariants().unwrap();
        if !cancelled
            && w.citizens()
                .iter()
                .any(|(_, c)| c.climb.is_some_and(|k| k.up))
        {
            w.submit(Command::CancelDesignation {
                area: Area::single(ONE_UP),
            });
            cancelled = true;
        }
    }
    assert!(cancelled);
    assert_eq!(shape(&w, ONE_UP), Shape::Wall);
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
    assert_eq!(step_item(&w, ItemKind::Stool).1.carrier, None);
}

#[test]
fn a_save_mid_climb_loads_the_same_and_stays_in_step() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    let mut saved = false;
    for _ in 0..600 {
        w.step();
        if w.citizens()
            .iter()
            .any(|(_, c)| c.climb.is_some_and(|k| k.up))
        {
            saved = true;
            break;
        }
    }
    assert!(saved);
    let mut copy = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(copy.state_hash(), w.state_hash());
    for _ in 0..600 {
        w.step();
        copy.step();
        assert_eq!(copy.state_hash(), w.state_hash());
        w.check_invariants().unwrap();
    }
    assert_eq!(shape(&copy, ONE_UP), Shape::Floor);
}

#[test]
fn climbing_changes_the_state_hash() {
    let mut a = room();
    spawn(&mut a, 0, 0);
    item(&mut a, ItemKind::Stool, 6, 4);
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    dig(&mut a, ONE_UP);
    dig(&mut b, ONE_UP);
    let mut seen = false;
    for _ in 0..600 {
        a.step();
        b.step();
        if a.citizens()
            .iter()
            .any(|(_, c)| c.climb.is_some_and(|k| k.up))
        {
            seen = true;
            break;
        }
    }
    assert!(seen);
    let mut c = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(c.state_hash(), a.state_hash());
    c.step();
    a.step();
    assert_eq!(c.state_hash(), a.state_hash());
}

fn ledge_wall(stool: bool) -> World {
    let mut w = room_with(Some(ONE_UP));
    spawn(&mut w, 0, 0);
    w.submit(Command::AddGoods {
        at: Pos::new(0, 4, FLOOR),
        material: material::BLOCK,
        amount: 1,
    });
    if stool {
        item(&mut w, ItemKind::Stool, 6, 4);
    }
    w.submit(Command::PlanWall {
        area: Area::single(ONE_UP),
        material: None,
    });
    w
}

#[test]
fn a_wall_goes_up_on_the_level_above_from_a_stool() {
    let mut w = ledge_wall(true);
    run(&mut w, 1500);
    assert_eq!(shape(&w, ONE_UP), Shape::Wall);
    assert!(w.citizens().iter().all(|(_, c)| c.climb.is_none()));
}

#[test]
fn a_wall_on_the_level_above_waits_without_a_step() {
    let mut w = ledge_wall(false);
    run(&mut w, 1500);
    assert_eq!(shape(&w, ONE_UP), Shape::Floor);
}

#[test]
fn a_two_level_job_takes_the_ladder_even_with_a_nearer_stool() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Stool, 1, 0);
    item(&mut w, ItemKind::Ladder, 6, 4);
    dig(&mut w, TWO_UP);
    run(&mut w, 900);
    assert_eq!(shape(&w, TWO_UP), Shape::Floor);
}

#[test]
fn a_one_level_job_prefers_the_stool_and_keeps_the_ladder_free() {
    let mut w = room();
    spawn(&mut w, 0, 0);
    item(&mut w, ItemKind::Ladder, 1, 0);
    item(&mut w, ItemKind::Stool, 6, 4);
    dig(&mut w, ONE_UP);
    let mut used = Vec::new();
    for _ in 0..600 {
        w.step();
        for (_, c) in w.citizens().iter() {
            if let Some(k) = c.climb {
                used.push(w.items().get(k.item).unwrap().kind);
            }
        }
    }
    assert!(!used.is_empty());
    assert!(used.iter().all(|&k| k == ItemKind::Stool));
}
