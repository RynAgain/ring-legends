use sim::{Area, Command, ItemKind, Map, MaterialId, Pos, Rng, Shape, Tile, World, material};

const Z: i32 = 10;

fn at(x: i32, y: i32, z: i32) -> Pos {
    Pos::new(x, y, z)
}

fn put(map: &mut Map, p: Pos, m: MaterialId, shape: Shape) {
    map.set(p, Tile::new(m, shape).with_revealed(true));
}

/// Rock `height` levels tall from the ground up, with soil on top, over
/// the columns of `x` and `y`.
fn hill(map: &mut Map, x: (i32, i32), y: (i32, i32), height: i32, rock: MaterialId) {
    for py in y.0..=y.1 {
        for px in x.0..=x.1 {
            for z in Z..Z + height {
                put(map, at(px, py, z), rock, Shape::Wall);
            }
            put(map, at(px, py, Z + height), material::SOIL, Shape::Floor);
        }
    }
}

/// A stair from the ground up to level `top`.
fn stairs(map: &mut Map, x: i32, y: i32, top: i32) {
    for z in Z..=top {
        put(map, at(x, y, z), material::STONE, Shape::Stair);
    }
}

fn land() -> Map {
    Map::layered(2, 2, 1, Z, &mut Rng::new(3))
}

fn colony(map: Map, citizens: i32, steps: i32) -> World {
    let mut w = World::new(map);
    for i in 0..citizens {
        let spot = at(2 + i, 2, Z);
        w.submit(Command::SpawnCitizen { at: spot });
        for kind in [ItemKind::Pick, ItemKind::Axe] {
            w.submit(Command::AddItem {
                at: spot,
                kind,
                material: material::STONE,
            });
        }
    }
    for i in 0..steps {
        w.submit(Command::AddItem {
            at: at(2 + i, 3, Z),
            kind: ItemKind::Stool,
            material: material::WOOD,
        });
    }
    w.apply_pending();
    w
}

fn shape(w: &World, p: Pos) -> Shape {
    w.map().get(p).expect("on the map").shape()
}

fn flatten(w: &mut World, area: Area) {
    w.submit(Command::Flatten { area });
    w.apply_pending();
}

/// Steps until `done`, checking after every tick that nobody stands on
/// open air and no digger works a tile from on or under it.
fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&World) -> bool) -> u64 {
    let mut seen: std::collections::BTreeMap<Pos, u32> = Default::default();
    for n in 0..ticks {
        if done(w) {
            return n;
        }
        w.step();
        w.check_invariants().unwrap();
        for (_, c) in w.citizens().iter() {
            let tile = w.map().get(c.pos).expect("on the map");
            let below = w.map().get(c.pos.down());
            assert!(
                tile.shape() != Shape::Floor || below.is_none_or(|t| t.shape() != Shape::Open),
                "open air under {:?} at tick {n}",
                c.pos
            );
        }
        for (_, job) in w.jobs().iter() {
            let Some(worker) = job.worker.and_then(|id| w.citizens().get(id)) else {
                continue;
            };
            let before = seen.insert(job.target, job.progress);
            if !worker.path.is_empty() || before.is_none_or(|b| job.progress <= b) {
                continue;
            }
            let (at, t) = (worker.pos, job.target);
            assert!(
                at != t && at != t.up() && at != t.down(),
                "{at:?} works {t:?} ({:?}) from on or under it at tick {n}: {:?}",
                job.kind,
                (Z - 1..Z + 4)
                    .map(|z| shape(w, Pos::new(t.x, t.y, z)))
                    .collect::<Vec<_>>()
            );
        }
    }
    ticks
}

fn dump(w: &World) -> String {
    let mut s = format!("{} columns left", w.flattens().len());
    for p in w.flattens().iter().take(8) {
        s += &format!("\n {p:?}: {:?}", w.flatten_note(*p));
        for z in Z - 2..Z + 6 {
            s += &format!(" {:?}", shape(w, Pos::new(p.x, p.y, z)));
        }
    }
    s += &format!(
        "\n jobs {} sites {} trees {}",
        w.jobs().len(),
        w.sites().len(),
        w.trees().len()
    );
    for (p, site) in w.sites().iter() {
        s += &format!("\n site {p:?} {:?} {:?}", site.piece, site.delivered);
    }
    s += &format!(
        "\n piles {:?}",
        w.piles()
            .iter()
            .map(|(p, q)| (*p, q.amount, q.reserved))
            .collect::<Vec<_>>()
    );
    for (_, c) in w.citizens().iter() {
        s += &format!("\n citizen {:?} job {:?} idle {}", c.pos, c.job, c.idle());
    }
    for (_, j) in w.jobs().iter().take(8) {
        s += &format!(
            "\n job {:?} {:?} worker {:?} prog {}",
            j.target, j.kind, j.worker, j.progress
        );
    }
    s
}

fn level_ground(w: &World, x: (i32, i32), y: (i32, i32), top: i32) {
    for py in y.0..=y.1 {
        for px in x.0..=x.1 {
            assert_eq!(shape(w, at(px, py, Z)), Shape::Floor, "{px},{py} is floor");
            for z in Z + 1..=top {
                assert_eq!(shape(w, at(px, py, z)), Shape::Open, "{px},{py},{z} is air");
            }
        }
    }
}

#[test]
fn a_hill_with_trees_ends_as_one_flat_floor() {
    let mut map = land();
    hill(&mut map, (12, 17), (12, 17), 2, material::STONE);
    stairs(&mut map, 11, 14, Z + 2);
    let mut w = colony(map, 3, 3);
    for p in [at(13, 13, Z + 2), at(16, 16, Z + 2)] {
        w.submit(Command::PlantTree { at: p, grown: true });
    }
    w.apply_pending();
    assert_eq!(w.trees().len(), 2);
    let area = Area::new(at(12, 12, Z), at(17, 17, Z));
    flatten(&mut w, area);
    let ticks = run(&mut w, 20_000, |w| w.flattens().is_empty());
    assert!(ticks < 20_000, "the plan finishes: {}", dump(&w));
    level_ground(&w, (12, 17), (12, 17), Z + 3);
    assert!(
        w.trees()
            .keys()
            .all(|p| !(12..=17).contains(&p.x) || !(12..=17).contains(&p.y)),
        "no trees left in the box"
    );
    assert!(w.jobs().is_empty());
}

#[test]
fn a_pit_is_filled_with_stone_cut_from_the_hill() {
    let mut map = land();
    hill(&mut map, (12, 19), (12, 17), 2, material::STONE);
    for py in 12..=17 {
        for px in 20..=21 {
            put(&mut map, at(px, py, Z), material::AIR, Shape::Open);
            put(&mut map, at(px, py, Z - 1), material::SOIL, Shape::Floor);
        }
    }
    put(&mut map, at(22, 14, Z), material::AIR, Shape::Open);
    put(&mut map, at(22, 14, Z - 1), material::STONE, Shape::Ramp);
    stairs(&mut map, 11, 14, Z + 2);
    let mut w = colony(map, 3, 3);
    flatten(&mut w, Area::new(at(12, 12, Z), at(21, 17, Z)));
    let ticks = run(&mut w, 40_000, |w| w.flattens().is_empty());
    assert!(ticks < 40_000, "the plan finishes: {}", dump(&w));
    level_ground(&w, (12, 21), (12, 17), Z + 3);
    let walker = w.citizens().iter().next().map(|(id, _)| id).unwrap();
    let _ = walker;
    assert!(w.map().walkable(at(20, 14, Z)));
}

#[test]
fn nobody_stands_under_a_dig_or_on_open_air() {
    let mut map = land();
    hill(&mut map, (12, 15), (12, 15), 3, material::STONE);
    stairs(&mut map, 11, 13, Z + 3);
    let mut w = colony(map, 4, 4);
    flatten(&mut w, Area::new(at(12, 12, Z), at(15, 15, Z)));
    let ticks = run(&mut w, 20_000, |w| w.flattens().is_empty());
    assert!(ticks < 20_000, "the plan finishes: {}", dump(&w));
}

#[test]
fn a_river_is_left_and_the_rest_is_flattened() {
    let mut map = land();
    hill(&mut map, (12, 13), (12, 17), 2, material::STONE);
    for py in 12..=17 {
        put(&mut map, at(16, py, Z), material::WATER, Shape::Liquid);
    }
    stairs(&mut map, 11, 14, Z + 2);
    let mut w = colony(map, 3, 3);
    flatten(&mut w, Area::new(at(12, 12, Z), at(18, 17, Z)));
    run(&mut w, 20_000, |w| w.flattens().len() == 6);
    run(&mut w, 200, |_| false);
    level_ground(&w, (12, 15), (12, 17), Z + 3);
    assert_eq!(shape(&w, at(16, 14, Z)), Shape::Liquid);
    assert_eq!(w.flattens().len(), 6, "only the river columns are left");
    let note = w.flatten_note(at(16, 14, Z)).unwrap();
    assert!(note.contains("water"), "{note}");
}

#[test]
fn with_no_material_the_fill_waits_and_the_cut_finishes() {
    let mut map = land();
    hill(&mut map, (15, 16), (12, 15), 1, material::SOIL);
    for py in 12..=15 {
        for px in 12..=13 {
            put(&mut map, at(px, py, Z), material::AIR, Shape::Open);
            put(&mut map, at(px, py, Z - 1), material::SOIL, Shape::Floor);
        }
    }
    put(&mut map, at(11, 13, Z), material::AIR, Shape::Open);
    put(&mut map, at(11, 13, Z - 1), material::STONE, Shape::Ramp);
    stairs(&mut map, 17, 13, Z + 1);
    let mut w = colony(map, 3, 3);
    flatten(&mut w, Area::new(at(12, 12, Z), at(16, 15, Z)));
    run(&mut w, 6_000, |_| false);
    level_ground(&w, (15, 16), (12, 15), Z + 3);
    assert_eq!(
        shape(&w, at(12, 12, Z)),
        Shape::Open,
        "the pit is not filled"
    );
    assert!(!w.sites().is_empty(), "the fill is planned");
    let note = w.flatten_note(at(12, 12, Z)).unwrap();
    assert!(note.contains("Waiting for material"), "{note}");
}

#[test]
fn a_steep_cliff_box_finishes() {
    let mut map = land();
    hill(&mut map, (8, 14), (12, 13), 4, material::STONE);
    stairs(&mut map, 10, 12, Z + 4);
    let mut w = colony(map, 3, 4);
    flatten(&mut w, Area::new(at(11, 12, Z), at(14, 13, Z)));
    let ticks = run(&mut w, 40_000, |w| w.flattens().is_empty());
    assert!(ticks < 40_000, "the plan finishes: {}", dump(&w));
    level_ground(&w, (11, 14), (12, 13), Z + 3);
}

#[test]
fn cancel_plans_removes_a_flatten_plan() {
    let mut map = land();
    hill(&mut map, (12, 15), (12, 15), 2, material::STONE);
    let mut w = colony(map, 1, 0);
    let area = Area::new(at(12, 12, Z), at(15, 15, Z));
    flatten(&mut w, area);
    assert_eq!(w.flattens().len(), 16);
    w.submit(Command::CancelDesignation {
        area: Area::new(at(12, 12, Z), at(13, 15, Z)),
    });
    w.apply_pending();
    assert_eq!(w.flattens().len(), 8);
    w.submit(Command::CancelDesignation { area });
    w.apply_pending();
    assert!(w.flattens().is_empty());
    assert!(w.jobs().is_empty());
    assert!(w.sites().is_empty());
}

#[test]
fn only_the_highest_cut_is_ordered_at_a_time() {
    let mut map = land();
    hill(&mut map, (12, 12), (12, 12), 3, material::STONE);
    hill(&mut map, (13, 13), (12, 12), 1, material::STONE);
    let mut w = colony(map, 2, 0);
    flatten(&mut w, Area::new(at(12, 12, Z), at(13, 12, Z)));
    w.step();
    let levels: std::collections::BTreeSet<i32> =
        w.jobs().iter().map(|(_, j)| j.target.z).collect();
    assert_eq!(levels, [Z + 3].into(), "{}", dump(&w));
}

#[test]
fn the_deepest_pit_is_walled_first() {
    let mut map = land();
    for (x, floor) in [(12, Z - 2), (13, Z - 1)] {
        for z in floor + 1..=Z {
            put(&mut map, at(x, 12, z), material::AIR, Shape::Open);
        }
        put(&mut map, at(x, 12, floor), material::SOIL, Shape::Floor);
    }
    let mut w = colony(map, 2, 0);
    flatten(&mut w, Area::new(at(12, 12, Z), at(13, 12, Z)));
    w.step();
    let low: Vec<Pos> = w.sites().keys().copied().collect();
    assert_eq!(low, vec![at(12, 12, Z - 2)], "{}", dump(&w));
}

#[test]
fn a_ramp_taken_down_gives_its_stone_back() {
    let mut map = land();
    put(&mut map, at(12, 12, Z), material::STONE, Shape::Ramp);
    let mut w = colony(map, 2, 0);
    flatten(&mut w, Area::new(at(12, 12, Z), at(12, 12, Z)));
    let ticks = run(&mut w, 5_000, |w| w.flattens().is_empty());
    assert!(ticks < 5_000, "the plan finishes: {}", dump(&w));
    let stone: u32 = w.piles().values().map(|p| u32::from(p.amount)).sum();
    assert_eq!(stone, 1, "{}", dump(&w));
}
