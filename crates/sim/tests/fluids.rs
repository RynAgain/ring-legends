use sim::{Area, Command, Map, Pos, Rng, Shape, Tile, World, material};

const Z: i32 = 10;

fn world() -> World {
    shaped(|_| {})
}

fn shaped(f: impl FnOnce(&mut Map)) -> World {
    let mut map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    f(&mut map);
    World::new(map)
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn pour(w: &mut World, at: Pos) {
    w.submit(Command::PourWater {
        area: Area::single(at),
        on: true,
    });
    w.apply_pending();
}

fn total(w: &World) -> u32 {
    w.flowing_water().values().map(|&d| u32::from(d)).sum()
}

fn set(map: &mut Map, p: Pos, shape: Shape, m: u16) {
    map.set(p, Tile::new(m, shape));
}

#[test]
fn poured_water_spreads_level_and_keeps_its_amount() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    pour(&mut w, at);
    assert_eq!(w.water_depth(at), 7);
    run(&mut w, 400);
    assert_eq!(total(&w), 7, "water was made or lost");
    let (lo, hi) = w
        .flowing_water()
        .values()
        .fold((u8::MAX, 0), |(a, b), &d| (a.min(d), b.max(d)));
    assert!(w.flowing_water().len() > 1, "it never spread");
    assert!(hi - lo <= 1, "uneven: {lo}..{hi}");
}

#[test]
fn settled_water_sleeps() {
    let mut w = world();
    pour(&mut w, Pos::new(8, 8, Z));
    run(&mut w, 600);
    assert_eq!(w.water_active(), 0);
    assert!(!w.flowing_water().is_empty());
}

#[test]
fn water_falls_down_a_shaft_and_fills_from_the_bottom() {
    let top = Pos::new(8, 8, Z);
    let bottom = Pos::new(8, 8, Z - 3);
    let mut w = shaped(|m| {
        for z in (Z - 3)..=Z {
            set(m, Pos::new(8, 8, z), Shape::Open, 0);
        }
    });
    pour(&mut w, top);
    run(&mut w, 60);
    assert_eq!(w.water_depth(bottom), 7);
    assert_eq!(w.water_depth(top), 0);
}

#[test]
fn walls_hold_water_back() {
    let at = Pos::new(8, 8, Z);
    let mut w = shaped(|m| {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            set(m, at.offset(dx, dy, 0), Shape::Wall, material::STONE);
        }
    });
    pour(&mut w, at);
    run(&mut w, 200);
    assert_eq!(w.flowing_water().len(), 1);
}

#[test]
fn a_wall_built_over_water_pushes_it_out() {
    let mut w = world();
    let at = Pos::new(8, 8, Z);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 8, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(4, 8, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(5, 8, Z),
        material: material::BLOCK,
        amount: 3,
    });
    w.apply_pending();
    pour(&mut w, at);
    w.submit(Command::PlanWall {
        area: Area::single(at),
        material: None,
    });
    run(&mut w, 1500);
    assert_eq!(
        w.map().get(at).unwrap().shape(),
        Shape::Wall,
        "the wall was not built"
    );
    assert_eq!(w.water_depth(at), 0, "water stayed inside the wall");
}

#[test]
fn a_lake_takes_in_water_and_is_not_a_source() {
    let shore = Pos::new(8, 8, Z);
    let mut w = shaped(|m| set(m, shore.offset(1, 0, 0), Shape::Liquid, material::WATER));
    run(&mut w, 600);
    assert!(w.flowing_water().is_empty(), "a lake made water");
    pour(&mut w, shore);
    run(&mut w, 600);
    assert!(total(&w) < 7, "the lake took none");
}

#[test]
fn taking_water_off_clears_it() {
    let mut w = world();
    let area = Area::new(Pos::new(4, 4, Z), Pos::new(6, 6, Z));
    w.submit(Command::PourWater { area, on: true });
    w.apply_pending();
    w.submit(Command::PourWater { area, on: false });
    run(&mut w, 600);
    assert!(w.flowing_water().is_empty());
}

#[test]
fn water_is_in_the_hash_and_the_save_and_reloads_asleep_then_wakes() {
    let mut a = world();
    let before = a.state_hash();
    pour(&mut a, Pos::new(8, 8, Z));
    assert_ne!(a.state_hash(), before);
    run(&mut a, 40);
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(b.state_hash(), a.state_hash());
    run(&mut a, 400);
    run(&mut b, 400);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn a_full_tile_below_stops_more_falling_in() {
    let (top, bottom) = (Pos::new(8, 8, Z), Pos::new(8, 8, Z - 1));
    let mut w = shaped(|m| {
        set(m, top, Shape::Open, 0);
        set(m, bottom, Shape::Open, 0);
    });
    pour(&mut w, bottom);
    pour(&mut w, top);
    run(&mut w, 300);
    assert_eq!(total(&w), 14, "water was made or lost");
    assert!(w.flowing_water().values().all(|&d| d <= 7));
    assert_eq!(w.water_depth(bottom), 7);
}

#[test]
fn a_floor_holds_water_up() {
    let (top, below) = (Pos::new(8, 8, Z), Pos::new(8, 8, Z - 1));
    let mut w = shaped(|m| {
        set(m, top, Shape::Floor, material::STONE);
        set(m, below, Shape::Open, 0);
    });
    pour(&mut w, top);
    run(&mut w, 200);
    assert_eq!(w.water_depth(below), 0);
}

#[test]
fn water_cannot_be_poured_onto_a_lake() {
    let lake = Pos::new(8, 8, Z);
    let mut w = shaped(|m| set(m, lake, Shape::Liquid, material::WATER));
    pour(&mut w, lake);
    assert!(w.flowing_water().is_empty());
}

#[test]
fn sleeping_water_finds_a_tile_dug_open_beside_it() {
    let at = Pos::new(8, 8, Z);
    let door = Pos::new(9, 8, Z);
    let mut w = shaped(|m| {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            set(m, at.offset(dx, dy, 0), Shape::Wall, material::STONE);
        }
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(12, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(12, 8, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(12, 8, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w.apply_pending();
    pour(&mut w, at);
    run(&mut w, 100);
    assert_eq!(w.water_active(), 0, "it should be asleep");
    w.submit(Command::Designate {
        area: Area::single(door),
        order: sim::DigOrder::new(sim::DigKind::Stair),
    });
    run(&mut w, 1500);
    assert_eq!(w.map().get(door).unwrap().shape(), Shape::Stair);
    assert!(w.water_depth(door) > 0, "the sleeping water never woke");
}

#[test]
fn water_on_bare_rock_silts_to_mud_every_five_hundred_ticks_and_leaves_soil_alone() {
    let (rock, late, soil) = (Pos::new(3, 3, Z), Pos::new(9, 3, Z), Pos::new(6, 3, Z));
    let mut w = shaped(|m| {
        set(m, rock, Shape::Floor, material::GRANITE);
        set(m, late, Shape::Floor, material::GRANITE);
        set(m, soil, Shape::Floor, material::SOIL);
    });
    let floor = |w: &World, p: Pos| w.map().get(p).unwrap().material();
    pour(&mut w, rock);
    pour(&mut w, soil);
    assert_eq!(floor(&w, rock), material::GRANITE, "not at once");
    run(&mut w, 10);
    assert_eq!(floor(&w, rock), material::MUD, "at the first wake tick");
    pour(&mut w, late);
    run(&mut w, 400);
    assert_eq!(
        floor(&w, late),
        material::GRANITE,
        "waits for the next wake"
    );
    run(&mut w, 200);
    assert_eq!(floor(&w, late), material::MUD);
    assert_eq!(floor(&w, soil), material::SOIL);
    assert_eq!(w.map().get(rock).unwrap().shape(), Shape::Floor);
}

#[test]
fn a_channel_dug_beside_a_lake_fills_from_it_and_keeps_filling() {
    let lake = Pos::new(9, 8, Z);
    let channel = Pos::new(8, 8, Z);
    let mut w = shaped(|m| set(m, lake, Shape::Liquid, material::WATER));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(5, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(5, 8, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.apply_pending();
    w.submit(Command::Designate {
        area: Area::single(channel),
        order: sim::DigOrder::new(sim::DigKind::Channel),
    });
    run(&mut w, 1500);
    assert_eq!(w.map().get(channel).unwrap().shape(), Shape::Open);
    assert!(w.water_depth(channel.down()) > 0, "the channel stayed dry");
    let first = total(&w);
    assert!(first > 7, "the lake gave only {first} units");
    let mut b = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(b.state_hash(), w.state_hash());
    run(&mut w, 600);
    run(&mut b, 600);
    assert_eq!(
        w.state_hash(),
        b.state_hash(),
        "the intake was lost in the save"
    );
    assert!(total(&w) >= first, "the lake stopped feeding the channel");
}

#[test]
fn a_channel_beside_a_lake_does_not_flood_the_ground_around_it() {
    let lake = Pos::new(9, 8, Z);
    let channel = Pos::new(8, 8, Z);
    let mut w = shaped(|m| set(m, lake, Shape::Liquid, material::WATER));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(5, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(5, 8, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.apply_pending();
    w.submit(Command::Designate {
        area: Area::single(channel),
        order: sim::DigOrder::new(sim::DigKind::Channel),
    });
    run(&mut w, 3000);
    assert_eq!(w.map().get(channel).unwrap().shape(), Shape::Open);
    assert!(w.water_depth(channel.down()) > 0, "the channel stayed dry");
    let strays: Vec<_> = w
        .flowing_water()
        .keys()
        .filter(|p| p.z == Z && **p != channel)
        .collect();
    assert!(strays.is_empty(), "water on the ground: {strays:?}");
}
