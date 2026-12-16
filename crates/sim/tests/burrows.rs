use sim::{
    Area, Command, DigKind, DigOrder, Furniture, Map, Pos, Rng, Shape, Tile, World, ZoneKind,
    material,
};

const Z: i32 = 10;

fn open_world(citizens: i32) -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 6, Z),
        });
    }
    w.apply_pending();
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn first(w: &World) -> sim::CitizenId {
    w.citizens().iter().next().unwrap().0
}

fn burrow_of(w: &mut World, area: Area) -> u32 {
    w.submit(Command::AddBurrow);
    w.apply_pending();
    let id = *w.burrows().keys().last().unwrap();
    w.submit(Command::PaintBurrow {
        burrow: id,
        area,
        on: true,
    });
    w.apply_pending();
    id
}

fn dug(w: &World, p: Pos) -> bool {
    w.map().get(p).unwrap().shape() == Shape::Stair
}

#[test]
fn a_burrowed_citizen_digs_only_inside_the_burrow() {
    let mut w = open_world(1);
    let (inside, outside) = (Pos::new(6, 6, Z), Pos::new(12, 6, Z));
    let id = burrow_of(&mut w, Area::new(Pos::new(0, 0, Z), Pos::new(8, 15, Z)));
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(id),
    });
    for at in [inside, outside] {
        w.submit(Command::Designate {
            area: Area::single(at),
            order: DigOrder::new(DigKind::Stair),
        });
    }
    run(&mut w, 600);
    assert!(dug(&w, inside), "the dig inside was not done");
    assert!(!dug(&w, outside), "the dig outside was done");
}

#[test]
fn freeing_the_citizen_lets_them_dig_everywhere_again() {
    let mut w = open_world(1);
    let outside = Pos::new(12, 6, Z);
    let id = burrow_of(&mut w, Area::single(Pos::new(0, 0, Z)));
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(id),
    });
    w.submit(Command::Designate {
        area: Area::single(outside),
        order: DigOrder::new(DigKind::Stair),
    });
    run(&mut w, 300);
    assert!(!dug(&w, outside));
    w.submit(Command::RemoveBurrow { burrow: id });
    run(&mut w, 600);
    assert!(dug(&w, outside));
    assert_eq!(w.citizens().get(first(&w)).unwrap().burrow, None);
}

#[test]
fn a_burrowed_hauler_takes_piles_inside_and_leaves_those_outside() {
    let mut w = open_world(1);
    let id = burrow_of(&mut w, Area::new(Pos::new(0, 0, Z), Pos::new(8, 15, Z)));
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(id),
    });
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(2, 2, Z)),
        on: true,
    });
    let (inside, outside) = (Pos::new(4, 6, Z), Pos::new(12, 6, Z));
    for at in [inside, outside] {
        w.submit(Command::AddGoods {
            at,
            material: material::STONE,
            amount: 3,
        });
    }
    run(&mut w, 400);
    assert!(!w.piles().contains_key(&inside), "the inside pile stayed");
    assert!(w.piles().contains_key(&outside), "the outside pile moved");
}

#[test]
fn a_site_outside_every_burrow_waits_without_a_crash() {
    let mut w = open_world(1);
    let id = burrow_of(&mut w, Area::single(Pos::new(0, 0, Z)));
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(id),
    });
    w.submit(Command::AddGoods {
        at: Pos::new(2, 6, Z),
        material: material::STONE,
        amount: 9,
    });
    w.submit(Command::PlanWall {
        area: Area::new(Pos::new(10, 8, Z), Pos::new(12, 8, Z)),
    });
    run(&mut w, 300);
    assert!(
        !w.map()
            .get(Pos::new(10, 8, Z))
            .is_some_and(|t| t.shape() == Shape::Wall)
    );
}

#[test]
fn a_burrowed_citizen_takes_only_a_bedroom_inside_the_burrow() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    for x in [0, 6] {
        let at = Pos::new(x, 4, 5);
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Bed,
        });
        w.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
    }
    w.apply_pending();
    w.submit(Command::AddBurrow);
    w.apply_pending();
    let id = *w.burrows().keys().last().unwrap();
    w.submit(Command::PaintBurrow {
        burrow: id,
        area: Area::new(Pos::new(5, 0, 5), Pos::new(7, 4, 5)),
        on: true,
    });
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(id),
    });
    run(&mut w, 40);
    let home = w.bedroom_of(first(&w)).expect("a bedroom was given");
    assert!(
        w.zones()
            .get(home)
            .unwrap()
            .area
            .contains(Pos::new(6, 4, 5))
    );
}

#[test]
fn burrow_commands_ignore_unknown_burrows_and_painting_clears() {
    let mut w = open_world(1);
    w.submit(Command::AssignBurrow {
        citizen: first(&w),
        burrow: Some(7),
    });
    w.submit(Command::PaintBurrow {
        burrow: 7,
        area: Area::single(Pos::new(1, 1, Z)),
        on: true,
    });
    w.apply_pending();
    assert!(w.burrows().is_empty());
    assert_eq!(w.citizens().get(first(&w)).unwrap().burrow, None);
    let id = burrow_of(&mut w, Area::new(Pos::new(0, 0, Z), Pos::new(2, 2, Z)));
    assert_eq!(w.burrows()[&id].tiles.len(), 9);
    w.submit(Command::PaintBurrow {
        burrow: id,
        area: Area::single(Pos::new(1, 1, Z)),
        on: false,
    });
    w.apply_pending();
    assert_eq!(w.burrows()[&id].tiles.len(), 8);
}

#[test]
fn burrows_are_in_the_hash_and_the_save() {
    let mut a = open_world(1);
    let before = a.state_hash();
    let id = burrow_of(&mut a, Area::single(Pos::new(1, 1, Z)));
    a.submit(Command::AssignBurrow {
        citizen: first(&a),
        burrow: Some(id),
    });
    a.apply_pending();
    assert_ne!(a.state_hash(), before);
    let b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(b.state_hash(), a.state_hash());
    assert_eq!(b.citizens().get(first(&b)).unwrap().burrow, Some(id));
}
