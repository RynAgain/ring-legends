//! A tower: the tower level stamp stacked, built by citizens from the
//! ground up.

use std::collections::BTreeSet;

use sim::{CHUNK, Command, ItemKind, Map, Pos, Priority, Rng, Shape, Stamp, World, material};

const S: i32 = 10;

fn yard() -> World {
    let mut map = Map::layered(2, 2, 1, S, &mut Rng::new(3));
    map.reveal_from([spot(0, 0, S)]);
    let mut w = World::new(map);
    w.set_migration(false);
    for i in 0..4 {
        w.submit(Command::SpawnCitizen { at: spot(i, 0, S) });
    }
    for x in 0..6 {
        w.submit(Command::AddGoods {
            at: spot(x, -3, S),
            material: material::BLOCK,
            amount: 100,
        });
        w.submit(Command::AddGoods {
            at: spot(x, -4, S),
            material: material::FOOD,
            amount: 100,
        });
        w.submit(Command::AddGoods {
            at: spot(x, -5, S),
            material: material::DRINK,
            amount: 100,
        });
    }
    for i in 0..2 {
        // Picks, to dig the ground stair.
        w.submit(Command::AddItem {
            at: spot(i, -6, S),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
    }
    w.step();
    w
}

fn spot(dx: i32, dy: i32, z: i32) -> Pos {
    Pos::new(CHUNK / 2 + dx, CHUNK / 2 + dy, z)
}

fn tower() -> Stamp {
    Stamp::from_text(include_str!("../../../assets/stamps/tower-level.txt")).unwrap()
}

fn place(w: &mut World, stamp: &Stamp, at: Pos) {
    w.submit(Command::PlaceStamp {
        stamp: stamp.clone(),
        at,
        priority: Priority::DEFAULT,
        blueprint: false,
        owner: None,
        material: None,
    });
    w.apply_pending();
}

fn shape(w: &World, p: Pos) -> Shape {
    w.map().get(p).unwrap().shape()
}

/// The lowest level of the tower at `at` with a tile not yet built.
fn missing(w: &World, at: Pos, levels: i32) -> Vec<Pos> {
    let mut out = Vec::new();
    for level in 0..levels {
        for dy in 0..5 {
            for dx in 0..5 {
                let p = at.offset(dx, dy, level);
                let edge = dx == 0 || dy == 0 || dx == 4 || dy == 4;
                let door = (dx, dy) == (2, 4);
                let want = if (dx, dy) == (1, 1) {
                    Shape::Stair
                } else if edge && !(door && level == 0) {
                    Shape::Wall
                } else {
                    Shape::Floor
                };
                if shape(w, p) != want {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Runs until the tower stands, checking the order it goes up in.
fn build(w: &mut World, at: Pos, levels: i32) {
    for tick in 0..60_000 {
        w.step();
        if tick % 50 == 0 {
            w.check_invariants().unwrap();
            for level in 1..levels {
                // No wall of a level stands before the one under it is done.
                let up = at.offset(0, 0, level);
                let started = (0..5).any(|x| shape(w, up.offset(x, 0, 0)) == Shape::Wall);
                assert!(
                    !started || missing(w, at, level).is_empty(),
                    "level {level} walls before the one under it: {:?}",
                    missing(w, at, level)
                );
            }
        }
        if missing(w, at, levels).is_empty() {
            return;
        }
    }
    panic!("not built: {:?}", missing(w, at, levels));
}

/// Every level's floor can be walked to from the ground outside: flat
/// steps, and up or down from stair to stair.
fn assert_reachable(w: &World, at: Pos, levels: i32) {
    let map = w.map();
    let mut seen = BTreeSet::from([spot(0, 0, S)]);
    let mut todo = vec![spot(0, 0, S)];
    while let Some(p) = todo.pop() {
        let mut next = vec![
            p.offset(1, 0, 0),
            p.offset(-1, 0, 0),
            p.offset(0, 1, 0),
            p.offset(0, -1, 0),
        ];
        if shape(w, p) == Shape::Stair {
            for n in [p.offset(0, 0, 1), p.offset(0, 0, -1)] {
                if shape(w, n) == Shape::Stair {
                    next.push(n);
                }
            }
        }
        for n in next {
            if map.walkable(n) && seen.insert(n) {
                todo.push(n);
            }
        }
    }
    for level in 0..levels {
        for dy in 1..4 {
            for dx in 1..4 {
                let p = at.offset(dx, dy, level);
                assert!(seen.contains(&p), "level {level}: {p:?} cannot be reached");
            }
        }
    }
}

#[test]
fn one_order_builds_a_three_level_tower() {
    let mut w = yard();
    let at = spot(4, 4, S);
    let stamp = tower().stacked(3);
    assert_eq!(stamp.size(), (5, 5, 3));
    let plan = w.plan_stamp(&stamp, at.offset(0, 0, 2));
    assert!(plan.refused().is_empty(), "{:?}", plan.refused());
    place(&mut w, &stamp, at.offset(0, 0, 2));
    build(&mut w, at, 3);
    assert_reachable(&w, at, 3);
    assert_eq!(missing(&w, at, 3), []);
}

#[test]
fn a_level_goes_on_top_of_a_finished_one() {
    let mut w = yard();
    let at = spot(4, 4, S);
    for level in 0..3 {
        let up = at.offset(0, 0, level);
        let plan = w.plan_stamp(&tower(), up);
        assert!(plan.refused().is_empty(), "{level}: {:?}", plan.refused());
        place(&mut w, &tower(), up);
        build(&mut w, at, level + 1);
    }
    assert_reachable(&w, at, 3);
}

#[test]
fn a_level_put_on_a_half_built_one_waits_for_it() {
    let mut w = yard();
    let at = spot(4, 4, S);
    place(&mut w, &tower(), at);
    // Two whole walls up, enough to hold floors over them.
    let held = |w: &World| {
        (0..5).all(|i| {
            shape(w, at.offset(i, 0, 0)) == Shape::Wall
                && shape(w, at.offset(0, i, 0)) == Shape::Wall
        })
    };
    for _ in 0..60_000 {
        if held(&w) {
            break;
        }
        w.step();
    }
    assert!(held(&w) && !missing(&w, at, 1).is_empty());
    place(&mut w, &tower(), at.offset(0, 0, 1));
    // Only the stair may go on ahead.
    let early: Vec<_> = w
        .sites()
        .iter()
        .filter(|(p, s)| p.z > S && s.piece != sim::Piece::Stair)
        .collect();
    assert!(early.is_empty(), "{early:?}");
    build(&mut w, at, 2);
    assert_reachable(&w, at, 2);
}

#[test]
fn only_a_stair_with_its_own_walls_stacks() {
    let stair = Stamp::from_text("stamp S\nlevel 0\n.u.\n").unwrap();
    let walls = Stamp::from_text("stamp W\nfloors 0\nff\nwalls 0\nww\n").unwrap();
    assert!(tower().stacks());
    assert!(!stair.stacks());
    assert!(!walls.stacks());
}

#[test]
fn a_level_over_nothing_is_refused() {
    let w = yard();
    let plan = w.plan_stamp(&tower(), spot(4, 4, S + 3));
    let why: Vec<&str> = plan.refused().iter().map(|&(_, why)| why).collect();
    assert!(why.contains(&"Nothing to hold a stair"), "{why:?}");
    assert!(why.contains(&"Nothing to hold a floor"), "{why:?}");
    assert_eq!(plan.counts.stairs, 0);
    assert_eq!(plan.counts.floors, 0);
}

#[test]
fn cancelling_a_tower_leaves_nothing_waiting() {
    let mut w = yard();
    let at = spot(4, 4, S);
    place(&mut w, &tower().stacked(3), at.offset(0, 0, 2));
    w.submit(Command::CancelDesignation {
        area: sim::Area::new(at, at.offset(4, 4, 2)),
    });
    w.apply_pending();
    assert!(w.planned_roofs().is_empty());
    assert!(w.planned_sites().is_empty());
    assert!(w.stairwells().is_empty());
    assert!(w.sites().is_empty());
    for _ in 0..200 {
        w.step();
        w.check_invariants().unwrap();
    }
}
