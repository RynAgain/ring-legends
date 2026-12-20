use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, GROW_PERIOD, GROWN_AT, Labors, Map,
    MaterialId, Piece, Pos, Rng, SEED_RANGE, Shape, TREE_WOOD, Tile, World, material,
};

const Z: i32 = 10;

/// A 16 by 16 soil surface at z 10 with `citizens` along the bottom row.
fn surface(citizens: i32) -> World {
    let map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    let mut w = World::new(map);
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 0, Z),
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 0, Z),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(x, 0, Z),
            kind: sim::ItemKind::Axe,
            material: sim::material::STONE,
        });
    }
    w.apply_pending();
    w
}

fn plant(w: &mut World, at: Pos, grown: bool) {
    w.submit(Command::PlantTree { at, grown });
    w.apply_pending();
}

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&World) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        w.check_invariants().unwrap();
        if done(w) {
            break;
        }
    }
    events
}

/// No tree spreads on its own while a test looks at one tree.
fn no_spread(w: &mut World, at: Pos) {
    let area = Area::new(Pos::new(0, 0, Z), Pos::new(15, 15, Z));
    w.submit(Command::SetStockpile { area, on: true });
    w.submit(Command::SetStockpile {
        area: Area::single(at),
        on: false,
    });
    w.apply_pending();
}

#[test]
fn a_woodcutter_fells_a_marked_tree_for_wood() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    run(&mut w, 300, |_| false);
    assert!(w.trees().contains_key(&at), "unmarked trees stand");
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    let events = run(&mut w, 2_000, |w| w.trees().is_empty());
    assert!(events.contains(&Event::TreeFelled {
        at,
        wood: TREE_WOOD
    }));
    assert_eq!(on_ground(&w, material::WOOD), u32::from(TREE_WOOD));
    assert!(w.citizens().iter().all(|(_, c)| c.idle()));
    let skills = w.citizens().iter().next().unwrap().1.skills;
    assert_ne!(skills, sim::Skills::default());
    assert_eq!(skills.level(Labors::MINING), 0);
}

#[test]
fn unmarking_or_dropping_the_labor_stops_the_woodcutter() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL.toggle(Labors::WOODCUTTING),
    });
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    run(&mut w, 500, |_| false);
    assert!(w.trees()[&at].feller.is_none());
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: Labors::ALL,
    });
    run(&mut w, 500, |w| {
        w.citizens()
            .iter()
            .any(|(_, c)| c.fell.is_some_and(|f| f.progress > 0))
    });
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: false,
    });
    run(&mut w, 300, |_| false);
    assert!(w.trees().contains_key(&at));
    assert!(w.citizens().get(cid).unwrap().fell.is_none());
    assert_eq!(on_ground(&w, material::WOOD), 0);
}

#[test]
fn grown_trees_seed_saplings_with_room_around_them_that_grow_up() {
    let mut w = surface(0);
    let first = Pos::new(8, 8, Z);
    plant(&mut w, first, true);
    let kept = Area::new(Pos::new(0, 0, Z), Pos::new(3, 15, Z));
    w.submit(Command::SetStockpile {
        area: kept,
        on: true,
    });
    run(&mut w, GROW_PERIOD * 200, |_| false);
    let trees = w.trees();
    assert!(trees.len() > 3, "{} trees", trees.len());
    for &p in trees.keys() {
        assert!(!kept.contains(p), "sapling on a stockpile at {p:?}");
        for &q in trees.range(..p).map(|(q, _)| q) {
            let apart = (p.x - q.x).abs().max((p.y - q.y).abs());
            assert!(apart > 1, "{p:?} and {q:?} touch");
        }
    }
    assert!(
        trees
            .iter()
            .any(|(&p, t)| p != first && t.growth == GROWN_AT)
    );
    assert!(trees.keys().any(|&p| {
        p != first && (p.x - first.x).abs().max((p.y - first.y).abs()) <= SEED_RANGE
    }));
}

#[test]
fn a_bare_surface_slowly_gets_wind_blown_saplings() {
    let mut w = surface(0);
    run(&mut w, GROW_PERIOD * 40, |_| false);
    assert!(!w.trees().is_empty());
    assert!(w.trees().values().all(|t| !t.grown()));
}

#[test]
fn trees_need_bare_soil_under_the_sky() {
    let mut map = Map::new(1, 1, 1, Tile::new(material::AIR, Shape::Open));
    let (open, roofed, rock) = (Pos::new(1, 1, 5), Pos::new(4, 1, 5), Pos::new(7, 1, 5));
    for p in [open, roofed] {
        map.set(p, Tile::new(material::SOIL, Shape::Floor));
    }
    map.set(rock, Tile::new(material::STONE, Shape::Floor));
    map.set(
        roofed.offset(0, 0, 3),
        Tile::new(material::STONE, Shape::Wall),
    );
    map.reveal_from([Pos::new(0, 0, 15)]);
    map.reveal_from([open, roofed, rock]);
    let mut w = World::new(map);
    for p in [open, roofed, rock] {
        plant(&mut w, p, false);
    }
    assert_eq!(w.trees().keys().copied().collect::<Vec<_>>(), vec![open]);
    plant(&mut w, open, true);
    assert!(
        !w.trees()[&open].grown(),
        "a planted tile takes no second tree"
    );
}

#[test]
fn nothing_is_built_on_a_tree_and_digging_under_it_removes_it() {
    let mut w = surface(1);
    let (a, b) = (Pos::new(8, 8, Z), Pos::new(10, 8, Z));
    plant(&mut w, a, true);
    plant(&mut w, b, true);
    w.submit(Command::PlaceFurniture {
        area: Area::single(a),
        furniture: Furniture::Bed,
    });
    w.submit(Command::PlanFurniture {
        area: Area::single(b),
        furniture: Furniture::Bed,
    });
    w.apply_pending();
    assert!(w.furniture().is_empty() && w.sites().is_empty());
    w.submit(Command::Designate {
        area: Area::single(a),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 2_000, |w| !w.trees().contains_key(&a));
    assert!(!w.trees().contains_key(&a));
    assert!(w.trees().contains_key(&b));
    assert_eq!(on_ground(&w, material::WOOD), 0);
}

#[test]
fn a_bed_is_set_up_from_a_wooden_bed_item() {
    let mut w = surface(1);
    let at = Pos::new(6, 6, Z);
    w.submit(Command::AddItem {
        at: Pos::new(3, 3, Z),
        kind: sim::ItemKind::Bed,
        material: material::WOOD,
    });
    w.submit(Command::PlanFurniture {
        area: Area::single(at),
        furniture: Furniture::Bed,
    });
    let events = run(&mut w, 3_000, |w| !w.furniture().is_empty());
    assert!(events.contains(&Event::Built {
        at,
        piece: Piece::Furniture(Furniture::Bed)
    }));
    assert_eq!(w.item_count(sim::ItemKind::Bed, material::WOOD), 0);
}
