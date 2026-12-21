//! M4 gate: replacing walls and floors with new material.

use sim::{
    Area, Command, DigKind, DigOrder, Event, Map, MaterialId, Pos, Shape, Tile, World, material,
};

const Z: i32 = 5;

/// An 8 by 5 room of stone floor, a stone wall column at x 4 with a gap,
/// one citizen, food and drink, and blocks to build with.
fn room(blocks: u16) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..8 {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
    }
    for y in [0, 1, 3, 4] {
        map.set(Pos::new(4, y, Z), Tile::new(material::STONE, Shape::Wall));
    }
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(1, 2, Z),
    });
    for (at, m, n) in [
        (Pos::new(7, 0, Z), material::FOOD, 200),
        (Pos::new(7, 1, Z), material::DRINK, 200),
        (Pos::new(2, 4, Z), material::BLOCK, blocks),
    ] {
        w.submit(Command::AddGoods {
            at,
            material: m,
            amount: n,
        });
    }
    w.step();
    w
}

fn area(p: Pos) -> Area {
    Area::new(p, p)
}

fn tile(w: &World, p: Pos) -> Tile {
    w.map().get(p).unwrap()
}

fn stock(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn run_until_built(w: &mut World, p: Pos) -> bool {
    for _ in 0..3000 {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
        if w.events()
            .iter()
            .any(|e| matches!(e, Event::Built { at, .. } if *at == p))
        {
            return true;
        }
    }
    false
}

#[test]
fn a_wall_replaced_with_blocks_becomes_block_and_drops_the_old_stone() {
    let mut w = room(20);
    let p = Pos::new(4, 1, Z);
    let stone = stock(&w, material::STONE);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    w.step();
    assert!(w.replacing().contains(&p));
    assert!(run_until_built(&mut w, p));
    let t = tile(&w, p);
    assert_eq!(t.shape(), Shape::Wall);
    assert_eq!(t.material(), material::BLOCK);
    assert!(!w.replacing().contains(&p));
    assert!(
        stock(&w, material::STONE) > stone,
        "old wall dropped as goods"
    );
}

#[test]
fn a_wall_is_never_a_gap_while_it_is_replaced() {
    let mut w = room(20);
    let p = Pos::new(4, 1, Z);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    for _ in 0..3000 {
        w.step();
        assert_eq!(
            tile(&w, p).shape(),
            Shape::Wall,
            "a gap opened at {}",
            w.tick()
        );
        if w.replacing().is_empty() && !w.sites().contains_key(&p) {
            break;
        }
    }
    assert_eq!(tile(&w, p).material(), material::BLOCK);
}

#[test]
fn a_floor_replaced_lays_the_new_material() {
    let mut w = room(20);
    let p = Pos::new(6, 3, Z);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    w.step();
    assert!(w.replacing().contains(&p));
    assert!(run_until_built(&mut w, p));
    assert_eq!(tile(&w, p).shape(), Shape::Floor);
    assert_eq!(tile(&w, p).material(), material::BLOCK);
}

#[test]
fn open_air_dig_jobs_and_unrevealed_tiles_are_skipped() {
    let mut w = room(20);
    w.submit(Command::PlanReplace {
        area: area(Pos::new(2, 2, Z + 3)),
        material: None,
    });
    let dug = Pos::new(4, 3, Z);
    w.submit(Command::Designate {
        area: area(dug),
        order: DigOrder::new(DigKind::Floor),
    });
    w.step();
    w.submit(Command::PlanReplace {
        area: area(dug),
        material: None,
    });
    w.submit(Command::PlanReplace {
        area: area(Pos::new(7, 4, Z - 1)),
        material: None,
    });
    w.step();
    assert!(w.replacing().is_empty());
}

#[test]
fn cancelling_clears_the_plan_and_the_old_wall_stays() {
    let mut w = room(20);
    let p = Pos::new(4, 1, Z);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    w.step();
    assert!(w.replacing().contains(&p));
    w.submit(Command::CancelDesignation { area: area(p) });
    for _ in 0..40 {
        w.step();
        assert_eq!(w.check_invariants(), Ok(()));
    }
    assert!(w.replacing().is_empty());
    assert_eq!(tile(&w, p).material(), material::STONE);
    assert_eq!(tile(&w, p).shape(), Shape::Wall);
}

#[test]
fn a_replacing_tile_cannot_be_dug() {
    let mut w = room(20);
    let p = Pos::new(4, 1, Z);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    w.step();
    w.submit(Command::Designate {
        area: area(p),
        order: DigOrder::new(DigKind::Floor),
    });
    w.step();
    assert!(w.replacing().contains(&p));
    assert!(run_until_built(&mut w, p));
    assert_eq!(tile(&w, p).material(), material::BLOCK);
}

#[test]
fn a_plan_pending_is_in_the_hash_and_the_save() {
    let mut w = room(20);
    let h = w.state_hash();
    let p = Pos::new(4, 1, Z);
    w.submit(Command::PlanReplace {
        area: area(p),
        material: None,
    });
    w.step();
    let mut twin = room(20);
    twin.step();
    assert_ne!(w.state_hash(), twin.state_hash());
    assert_ne!(h, 0);
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.replacing(), w.replacing());
    assert_eq!(loaded.state_hash(), w.state_hash());
    let mut a = loaded;
    for _ in 0..200 {
        a.step();
        w.step();
    }
    assert_eq!(a.state_hash(), w.state_hash());
}
