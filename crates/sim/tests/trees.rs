use sim::{
    Area, Command, DigKind, DigOrder, Event, Furniture, GROW_PERIOD, GROWN_AT, Labors, Map,
    MaterialId, Piece, Pos, Rng, SEED_RANGE, Shape, TREE_HEIGHT, TREE_WOOD, Tile, TreePart, World,
    material,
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
fn nothing_is_built_on_a_tree_and_digging_under_it_fells_it() {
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
    assert_eq!(on_ground(&w, material::WOOD), u32::from(TREE_WOOD));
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

fn standing_levels(w: &World, base: Pos) -> Vec<Pos> {
    (0..8)
        .map(|k| base.offset(0, 0, k))
        .filter(|&p| w.tree_base_at(p).is_some())
        .collect()
}

#[test]
fn a_fully_grown_tree_stands_on_more_than_one_level() {
    let mut w = surface(0);
    let (grown, young) = (Pos::new(8, 8, Z), Pos::new(11, 8, Z));
    plant(&mut w, grown, true);
    plant(&mut w, young, false);
    assert_eq!(w.tree_levels(grown), TREE_HEIGHT);
    assert_eq!(standing_levels(&w, grown).len(), usize::from(TREE_HEIGHT));
    for p in standing_levels(&w, grown) {
        assert_eq!(w.tree_base_at(p), Some(grown));
    }
    assert_eq!(w.tree_levels(young), 1);
    assert_eq!(standing_levels(&w, young), vec![young]);
    let parts: Vec<_> = w
        .tree_parts()
        .filter(|(p, ..)| p.x == grown.x)
        .map(|(_, part, _)| part)
        .collect();
    assert_eq!(
        parts,
        [
            TreePart::Base,
            TreePart::Trunk,
            TreePart::Branch,
            TreePart::Crown
        ]
    );
}

#[test]
fn felling_at_the_base_takes_down_every_level_and_drops_a_log_each() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    let events = run(&mut w, 2_000, |w| w.trees().is_empty());
    assert!(w.trees().is_empty());
    assert!(standing_levels(&w, at).is_empty(), "nothing above stands");
    assert_eq!(w.tree_parts().count(), 0);
    let wood = TREE_HEIGHT;
    assert!(events.contains(&Event::TreeFelled { at, wood }));
    assert_eq!(on_ground(&w, material::WOOD), u32::from(wood));
}

#[test]
fn a_citizen_up_the_tree_is_on_the_ground_when_it_falls() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    let mut was_up = false;
    run(&mut w, 2_000, |w| {
        was_up |= w.citizens().iter().any(|(_, c)| c.perch.is_some());
        w.trees().is_empty()
    });
    assert!(was_up, "the woodcutter climbed to chop from above");
    for (_, c) in w.citizens().iter() {
        assert!(c.perch.is_none(), "no one is left up a felled tree");
        let ground = w.map().get(c.pos).expect("on the map");
        assert_eq!(ground.shape(), Shape::Floor, "standing on solid ground");
    }
}

/// A stair or channel on a tree waits for the woodcutter, then digs (#104).
#[test]
fn a_dig_on_a_tree_fells_it_for_wood_and_then_goes_ahead() {
    for (kind, left) in [
        (DigKind::Channel, Shape::Open),
        (DigKind::Stair, Shape::Stair),
    ] {
        let mut w = surface(1);
        let at = Pos::new(8, 8, Z);
        plant(&mut w, at, true);
        no_spread(&mut w, at);
        w.submit(Command::Designate {
            area: Area::single(at),
            order: DigOrder::new(kind),
        });
        let events = run(&mut w, 2_000, |w| w.jobs().is_empty());
        let felled = events
            .iter()
            .position(|e| matches!(e, Event::TreeFelled { .. }))
            .expect("the tree is felled");
        let dug = events
            .iter()
            .position(|e| matches!(e, Event::TileDug { .. }))
            .expect("the dig finishes");
        assert!(felled < dug, "{kind:?}: felled first");
        assert_eq!(w.map().get(at).unwrap().shape(), left);
        assert_eq!(on_ground(&w, material::WOOD), u32::from(TREE_WOOD));
    }
}

#[test]
fn a_ladder_set_against_a_tree_is_no_footing_when_it_falls() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    let cid = w.citizens().iter().next().unwrap().0;
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    w.submit(Command::AddItem {
        at: Pos::new(7, 8, Z),
        kind: sim::ItemKind::Ladder,
        material: material::WOOD,
    });
    run(&mut w, 2_000, |w| w.trees().is_empty());
    let c = w.citizens().get(cid).expect("alive");
    assert!(c.climb.is_none() && c.perch.is_none());
    assert!(w.tree_base_at(at.up()).is_none());
}

#[test]
fn a_dig_under_a_grown_tree_fells_the_whole_tree() {
    let mut w = surface(1);
    let a = Pos::new(8, 8, Z);
    plant(&mut w, a, true);
    no_spread(&mut w, a);
    assert_eq!(standing_levels(&w, a).len(), usize::from(TREE_HEIGHT));
    w.submit(Command::Designate {
        area: Area::single(a),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 2_000, |w| !w.trees().contains_key(&a));
    assert!(standing_levels(&w, a).is_empty(), "no level is left");
    assert_eq!(w.tree_parts().count(), 0);
}

#[test]
fn a_tree_under_a_dig_stays_marked_and_a_dig_on_a_sapling_waits_too() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, false);
    no_spread(&mut w, at);
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Channel),
    });
    w.apply_pending();
    assert!(w.trees()[&at].marked, "ordering the dig marks the tree");
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: false,
    });
    w.apply_pending();
    assert!(w.trees()[&at].marked, "unmarking cannot strand the dig");
    run(&mut w, 2_000, |w| w.jobs().is_empty());
    assert_eq!(on_ground(&w, material::WOOD), 1);
    assert_eq!(w.map().get(at).unwrap().shape(), Shape::Open);
}

#[test]
fn a_dig_beside_a_tree_does_not_touch_it() {
    let mut w = surface(1);
    let (tree, hole) = (Pos::new(8, 8, Z), Pos::new(9, 8, Z));
    plant(&mut w, tree, true);
    no_spread(&mut w, tree);
    w.submit(Command::Designate {
        area: Area::single(hole),
        order: DigOrder::new(DigKind::Channel),
    });
    run(&mut w, 500, |w| w.jobs().is_empty());
    assert_eq!(w.map().get(hole).unwrap().shape(), Shape::Open);
    assert!(!w.trees()[&tree].marked);
}

/// #116: the player marks at the level on screen, which can be a level
/// above the tree's base.
#[test]
fn marking_any_level_of_a_grown_tree_marks_it() {
    for level in 0..TREE_HEIGHT {
        let mut w = surface(1);
        let at = Pos::new(8, 8, Z);
        plant(&mut w, at, true);
        no_spread(&mut w, at);
        assert_eq!(w.tree_levels(at), TREE_HEIGHT);
        let above = at.offset(0, 0, i32::from(level));
        w.submit(Command::MarkTrees {
            area: Area::single(above),
            on: true,
        });
        w.apply_pending();
        assert!(w.trees()[&at].marked, "level {level}");
        w.submit(Command::MarkTrees {
            area: Area::single(above),
            on: false,
        });
        w.apply_pending();
        assert!(!w.trees()[&at].marked, "unmark at level {level}");
    }
}

#[test]
fn marking_above_or_beside_a_tree_marks_nothing() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    for p in [
        at.offset(0, 0, i32::from(TREE_HEIGHT)),
        at.offset(1, 0, 1),
        at.offset(0, 0, -1),
    ] {
        w.submit(Command::MarkTrees {
            area: Area::single(p),
            on: true,
        });
    }
    w.apply_pending();
    assert!(!w.trees()[&at].marked);
}

#[test]
fn a_tree_marked_from_its_crown_is_felled() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, true);
    no_spread(&mut w, at);
    w.submit(Command::MarkTrees {
        area: Area::single(at.offset(0, 0, i32::from(TREE_HEIGHT) - 1)),
        on: true,
    });
    run(&mut w, 2_000, |w| w.trees().is_empty());
    assert!(w.trees().is_empty());
}

#[test]
fn a_marked_sapling_is_felled_within_a_day() {
    let mut w = surface(1);
    let at = Pos::new(8, 8, Z);
    plant(&mut w, at, false);
    no_spread(&mut w, at);
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    run(&mut w, sim::DAY_TICKS, |w| w.trees().is_empty());
    assert!(w.trees().is_empty());
}

#[test]
fn a_woodcutter_fells_a_mushroom_tree_in_a_cavern_for_wood() {
    let mut map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
    let at = Pos::new(8, 8, Z);
    map.set(at, Tile::new(material::CAVERN_UPPER, Shape::Floor));
    map.set(at.offset(0, 0, 3), Tile::new(material::STONE, Shape::Wall));
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(7, 8, Z),
    });
    w.submit(Command::AddItem {
        at: Pos::new(7, 8, Z),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    plant(&mut w, at, true);
    assert_eq!(w.tree_levels(at), 3);
    w.submit(Command::MarkTrees {
        area: Area::single(at),
        on: true,
    });
    let events = run(&mut w, 2_000, |w| w.trees().is_empty());
    assert!(events.contains(&Event::TreeFelled { at, wood: 3 }));
    assert_eq!(on_ground(&w, material::FUNGUS_WOOD), 3);
}
