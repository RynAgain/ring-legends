use sim::{
    Area, Command, Event, Furniture, Map, NEEDS, Need, Pos, Shape, Stage, Tile, World, material,
};

const Z: i32 = 5;

/// Floor from x 0 to `floor_to`, 3 tiles deep, then water from `water_from`
/// to `water_to`, with a citizen at the origin and food to last.
fn bank(floor_to: i32, water_from: i32, water_to: i32) -> World {
    let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..3 {
        for x in 0..=floor_to {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
        for x in water_from..=water_to {
            map.set(Pos::new(x, y, Z), Tile::new(material::WATER, Shape::Liquid));
        }
    }
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    w.submit(Command::AddGoods {
        at: Pos::new(0, 1, Z),
        material: material::FOOD,
        amount: 20,
    });
    w
}

fn run(w: &mut World, ticks: u64) -> Vec<u64> {
    let mut met = Vec::new();
    for _ in 0..ticks {
        w.step();
        for e in w.events() {
            if matches!(
                e,
                Event::NeedMet {
                    need: Need::Thirst,
                    ..
                }
            ) {
                met.push(w.tick());
            }
        }
    }
    w.check_invariants().unwrap();
    met
}

fn drink_at(w: &mut World, at: Pos, amount: u16) {
    w.submit(Command::AddGoods {
        at,
        material: material::DRINK,
        amount,
    });
}

#[test]
fn a_thirsty_citizen_drinks_from_a_river_with_no_goods() {
    let mut w = bank(4, 5, 8);
    let met = run(&mut w, 5_000);
    let seek = u64::from(NEEDS[Need::Thirst as usize].seek);
    assert!(!met.is_empty());
    assert!(met[0] >= seek && met[0] < seek + 40, "drank at {}", met[0]);
    assert_eq!(w.stock(material::DRINK), 0);
    let c = w.citizens().iter().next().unwrap().1;
    assert_eq!(c.pos.x, 4, "stands on the bank");
    assert!(c.needs.get(Need::Thirst) < 3_000);
}

#[test]
fn a_river_alone_keeps_the_colony_alive() {
    let mut w = bank(4, 5, 8);
    let limit = u64::from(NEEDS[Need::Thirst as usize].limit);
    run(&mut w, limit * 2);
    assert_eq!(w.citizens().len(), 1);
    assert!(w.water_in_reach());
}

#[test]
fn water_out_of_reach_does_not_count() {
    let mut w = bank(4, 6, 8);
    w.step();
    assert!(!w.water_in_reach());
    let limit = u64::from(NEEDS[Need::Thirst as usize].limit);
    run(&mut w, limit + 5);
    assert!(w.citizens().is_empty());
}

#[test]
fn the_citizen_takes_whichever_is_nearer() {
    let mut w = bank(12, 13, 14);
    drink_at(&mut w, Pos::new(1, 2, Z), 5);
    run(&mut w, 3_000);
    assert_eq!(w.stock(material::DRINK), 4, "the pile was nearer");

    let mut w = bank(12, 13, 14);
    drink_at(&mut w, Pos::new(0, 2, Z), 5);
    let mut near_water = bank(2, 3, 4);
    drink_at(&mut near_water, Pos::new(0, 2, Z), 5);
    run(&mut near_water, 3_000);
    assert_eq!(near_water.stock(material::DRINK), 5, "the river was nearer");
}

#[test]
fn drink_goods_still_work_without_water() {
    let mut w = bank(4, 20, 21);
    drink_at(&mut w, Pos::new(3, 2, Z), 5);
    run(&mut w, 3_000);
    assert_eq!(w.stock(material::DRINK), 4);
}

/// Walled-off water at x 22 to 24 that no one can stand beside, and floor
/// to x 20.
fn sealed() -> World {
    bank(20, 22, 24)
}

fn well_at(w: &mut World, x: i32) {
    w.submit(Command::PlaceFurniture {
        area: Area::single(Pos::new(x, 1, Z)),
        furniture: Furniture::Well,
    });
    w.step();
}

#[test]
fn a_well_goes_only_where_water_lies_near() {
    let mut w = sealed();
    well_at(&mut w, 13);
    assert!(w.furniture().is_empty(), "9 tiles from the water");
    well_at(&mut w, 14);
    assert_eq!(w.furniture().len(), 1, "8 tiles is the reach");
}

#[test]
fn a_well_can_only_be_planned_near_water() {
    let mut w = sealed();
    for x in [13, 14] {
        w.submit(Command::PlanFurniture {
            area: Area::single(Pos::new(x, 1, Z)),
            furniture: Furniture::Well,
        });
    }
    w.step();
    assert_eq!(w.sites().keys().map(|p| p.x).collect::<Vec<_>>(), [14]);
}

#[test]
fn a_well_gives_water_where_there_was_none() {
    let mut w = sealed();
    w.step();
    assert!(!w.water_in_reach());
    well_at(&mut w, 19);
    run(&mut w, 10);
    assert!(w.water_in_reach());
    let met = run(&mut w, 5_000);
    assert!(!met.is_empty());
    let c = w.citizens().iter().next().unwrap().1;
    assert!(
        (18..=20).contains(&c.pos.x),
        "drank at the well, at {:?}",
        c.pos
    );
    assert!(c.needs.stage(Need::Thirst) < Stage::Seek);
}

#[test]
fn a_citizen_drinks_from_a_bank_a_step_above_the_water() {
    let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..3 {
        for x in 0..=4 {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
        for x in 5..=8 {
            map.set(
                Pos::new(x, y, Z - 1),
                Tile::new(material::WATER, Shape::Liquid),
            );
        }
    }
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, Z),
    });
    let met = run(&mut w, 3_000);
    assert!(!met.is_empty());
    assert!(w.water_in_reach());
}

#[test]
fn drinking_meets_thirst_in_full() {
    let mut w = bank(4, 5, 8);
    let seek = u64::from(NEEDS[Need::Thirst as usize].seek);
    let met = run(&mut w, seek + 200);
    assert_eq!(met.len(), 1);
    let c = w.citizens().iter().next().unwrap().1;
    assert!(
        c.needs.get(Need::Thirst) < 200,
        "{}",
        c.needs.get(Need::Thirst)
    );
}
