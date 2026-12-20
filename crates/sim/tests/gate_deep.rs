//! M4 gate: magma flow, quenching and aquifer seeps.

use sim::{Aquifer, Area, Command, DigKind, DigOrder, Map, Pos, Shape, Tile, World, material};

const Z: i32 = 5;

/// A stone block with a floor corridor along y 2 from x 0 to `to`.
fn corridor(to: i32) -> Map {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in 0..=to {
        map.set(Pos::new(x, 2, Z), Tile::new(material::STONE, Shape::Floor));
    }
    map.reveal_from([Pos::new(0, 2, Z)]);
    map
}

fn total(w: &World, f: impl Fn(&World, Pos) -> u8) -> u32 {
    let mut n = 0;
    for x in 0..16 {
        n += u32::from(f(w, Pos::new(x, 2, Z)));
    }
    n
}

fn never_both(w: &World) {
    for &p in w.magma().keys() {
        assert_eq!(w.water_depth(p), 0, "water and magma on {p:?}");
    }
}

#[test]
fn magma_flows_out_of_a_breach_in_passes_and_keeps_its_volume() {
    let mut w = World::new(corridor(10));
    w.fill_magma(&[Pos::new(0, 2, Z), Pos::new(1, 2, Z)]);
    let volume = total(&w, World::magma_depth);
    assert_eq!(volume, 14);
    let mut changes = 0;
    let mut last = w.magma().clone();
    for _ in 0..2000 {
        w.step();
        never_both(&w);
        if *w.magma() != last {
            changes += 1;
            last = w.magma().clone();
        }
    }
    assert_eq!(total(&w, World::magma_depth), volume);
    assert!(w.magma().len() > 2, "the magma spread");
    assert!(changes <= 2000 / 20 + 2, "{changes} changes");
    assert!(changes > 0);
    assert_eq!(w.magma_active(), 0, "it settled inside the budget");
}

#[test]
fn magma_stays_put_in_a_sealed_chamber() {
    let mut map = corridor(1);
    map.set(Pos::new(2, 2, Z), Tile::new(material::STONE, Shape::Wall));
    let mut w = World::new(map);
    w.fill_magma(&[Pos::new(0, 2, Z), Pos::new(1, 2, Z)]);
    let before = w.magma().clone();
    for _ in 0..200 {
        w.step();
    }
    assert_eq!(*w.magma(), before);
}

#[test]
fn water_meeting_magma_makes_obsidian_and_loses_both() {
    let mut w = World::new(corridor(10));
    w.fill_magma(&[Pos::new(0, 2, Z)]);
    w.submit(Command::PourWater {
        area: Area::new(Pos::new(6, 2, Z), Pos::new(6, 2, Z)),
        on: true,
    });
    for _ in 0..3000 {
        w.step();
        never_both(&w);
    }
    let obsidian = (0..16)
        .filter(|&x| {
            w.map()
                .get(Pos::new(x, 2, Z))
                .is_some_and(|t| t.material() == material::OBSIDIAN && t.shape() == Shape::Wall)
        })
        .count();
    assert!(obsidian >= 1, "no obsidian formed");
    assert!(total(&w, World::magma_depth) + total(&w, World::water_depth) < 7 + 7);
}

#[test]
fn pouring_water_on_magma_quenches_it() {
    let mut w = World::new(corridor(4));
    w.fill_magma(&[Pos::new(2, 2, Z)]);
    w.step();
    w.submit(Command::PourWater {
        area: Area::new(Pos::new(2, 2, Z), Pos::new(2, 2, Z)),
        on: true,
    });
    w.step();
    assert_eq!(w.magma_depth(Pos::new(2, 2, Z)), 0);
    assert_eq!(w.water_depth(Pos::new(2, 2, Z)), 0);
    assert_eq!(
        w.map().get(Pos::new(2, 2, Z)).unwrap().material(),
        material::OBSIDIAN
    );
}

#[test]
fn magma_survives_a_save_and_wakes_and_replays_the_same() {
    let mut a = World::new(corridor(10));
    a.fill_magma(&[Pos::new(0, 2, Z), Pos::new(1, 2, Z)]);
    for _ in 0..30 {
        a.step();
    }
    let mut b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(b.magma(), a.magma());
    assert_eq!(b.state_hash(), a.state_hash());
    for _ in 0..800 {
        a.step();
        b.step();
    }
    assert_eq!(b.state_hash(), a.state_hash());
    assert_eq!(b.magma(), a.magma());
    let mut c = World::new(corridor(10));
    c.fill_magma(&[Pos::new(0, 2, Z), Pos::new(1, 2, Z)]);
    let empty = World::new(corridor(10));
    assert_ne!(c.state_hash(), empty.state_hash());
}

/// A corridor where the wall at x 4 is `rock` and a citizen digs it out.
fn seeping(rock: Aquifer, ticks: u64) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for x in (0..=3).chain(5..=12) {
        map.set(Pos::new(x, 2, Z), Tile::new(material::STONE, Shape::Floor));
    }
    map.set(
        Pos::new(4, 2, Z),
        Tile::new(material::STONE, Shape::Wall).with_aquifer(rock),
    );
    map.reveal_from([Pos::new(0, 2, Z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 2, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 2, Z),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(1, 2, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    for (at, m) in [
        (Pos::new(0, 2, Z), material::FOOD),
        (Pos::new(0, 2, Z), material::DRINK),
    ] {
        w.submit(Command::AddGoods {
            at,
            material: m,
            amount: 100,
        });
    }
    w.submit(Command::Designate {
        area: Area::new(Pos::new(4, 2, Z), Pos::new(4, 2, Z)),
        order: DigOrder::new(DigKind::Floor),
    });
    for _ in 0..ticks {
        w.step();
    }
    w
}

#[test]
fn a_dug_aquifer_wall_seeps_heavy_faster_than_light_and_dry_rock_never() {
    let wet = |w: &World| total(w, World::water_depth);
    let dry = seeping(Aquifer::None, 1500);
    let light = seeping(Aquifer::Light, 1500);
    let heavy = seeping(Aquifer::Heavy, 1500);
    assert_eq!(wet(&dry), 0);
    assert!(wet(&light) > 0, "light seeps");
    assert!(
        wet(&heavy) > wet(&light),
        "{} vs {}",
        wet(&heavy),
        wet(&light)
    );
    assert_eq!(
        heavy.map().get(Pos::new(4, 2, Z)).unwrap().shape(),
        Shape::Floor
    );
}

#[test]
fn a_seep_is_in_the_hash_and_the_save() {
    let a = seeping(Aquifer::Heavy, 800);
    let b = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(b.state_hash(), a.state_hash());
    let dry = seeping(Aquifer::None, 800);
    assert_ne!(dry.state_hash(), a.state_hash());
    let mut a = a;
    let mut b = b;
    for _ in 0..600 {
        a.step();
        b.step();
    }
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn deep_rock_cannot_be_designated() {
    let mut map = corridor(3);
    map.set(
        Pos::new(2, 3, Z),
        Tile::new(material::DEEP_ROCK, Shape::Wall),
    );
    map.reveal_from([Pos::new(0, 2, Z)]);
    let mut w = World::new(map);
    w.submit(Command::Designate {
        area: Area::new(Pos::new(2, 3, Z), Pos::new(2, 3, Z)),
        order: DigOrder::new(DigKind::Floor),
    });
    w.step();
    assert!(!w.map().get(Pos::new(2, 3, Z)).unwrap().designated());
}
