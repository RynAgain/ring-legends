use sim::{
    Area, Command, DigKind, Event, Furniture, Map, Pos, Priority, Rng, Shape, Stamp, Tile, World,
    ZoneKind, material,
};

/// A walled-in floor room 5 by 5 at z 5 with one citizen, in solid stone.
fn room() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..5 {
        for x in 0..5 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, 5)]);
    let mut w = World::new(map);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 0, 5),
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 0, 5),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    w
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

fn place(w: &mut World, stamp: &Stamp, at: Pos, blueprint: bool) {
    w.submit(Command::PlaceStamp {
        stamp: stamp.clone(),
        at,
        priority: Priority::DEFAULT,
        blueprint,
        owner: None,
        material: None,
    });
    w.apply_pending();
}

/// A corridor east out of the room into a store room with stockpile.
fn store_room() -> Stamp {
    Stamp::from_text("stamp Store\nlevel 0\nmMMM\n.MMM\n").unwrap()
}

#[test]
fn a_stamp_digs_then_stockpiles_once_each_tile_is_dug() {
    let mut w = room();
    place(&mut w, &store_room(), Pos::new(5, 1, 5), false);
    assert_eq!(w.jobs().len(), 7);
    assert_eq!(w.planned_stockpile().len(), 6);
    assert!(w.stockpile().is_empty());

    run(&mut w, 2_000);
    assert!(w.jobs().is_empty());
    assert!(w.planned_stockpile().is_empty());
    assert_eq!(w.stockpile().len(), 6);
    assert_eq!(
        w.map().get(Pos::new(8, 2, 5)).unwrap().shape(),
        Shape::Floor
    );
    assert_eq!(
        w.loose_goods(),
        0,
        "the dug stone was hauled into the new store"
    );
}

#[test]
fn stockpile_cells_on_open_floor_apply_at_once() {
    let mut w = room();
    let stamp = Stamp::from_text("stamp S\nlevel 0\nss\n").unwrap();
    place(&mut w, &stamp, Pos::new(1, 1, 5), false);
    assert_eq!(w.stockpile().len(), 2);
    assert!(w.jobs().is_empty());
}

#[test]
fn cancelling_a_dig_drops_its_planned_stockpile() {
    let mut w = room();
    place(&mut w, &store_room(), Pos::new(5, 1, 5), true);
    w.submit(Command::CancelDesignation {
        area: Area::new(Pos::new(5, 1, 5), Pos::new(8, 2, 5)),
    });
    w.apply_pending();
    assert!(w.jobs().is_empty());
    assert!(w.planned_stockpile().is_empty());
    w.check_invariants().unwrap();
}

#[test]
fn placed_stamps_respect_priority_and_blueprint() {
    let mut w = room();
    w.submit(Command::PlaceStamp {
        stamp: store_room(),
        at: Pos::new(5, 1, 5),
        priority: Priority::HIGHEST,
        blueprint: true,
        owner: None,
        material: None,
    });
    w.apply_pending();
    assert!(
        w.jobs()
            .iter()
            .all(|(_, j)| j.blueprint && j.priority == Priority::HIGHEST)
    );
    run(&mut w, 200);
    assert_eq!(w.jobs().len(), 7, "blueprints wait");
}

#[test]
fn capture_then_place_repeats_the_plan_elsewhere() {
    let mut w = room();
    place(&mut w, &store_room(), Pos::new(5, 1, 5), true);
    let captured = w
        .capture(Area::new(Pos::new(5, 1, 5), Pos::new(8, 2, 5)), "Copy")
        .unwrap();
    assert_eq!(captured.cells(), store_room().cells());

    let dug = w
        .capture(Area::new(Pos::new(0, 0, 5), Pos::new(4, 4, 5)), "Room")
        .unwrap();
    assert_eq!(dug.size(), (5, 5, 1));
    assert!(dug.cells().iter().all(|c| c.dig == Some(DigKind::Floor)));
    assert_eq!(w.capture(Area::single(Pos::new(20, 20, 2)), "Rock"), None);
}

#[test]
fn stamps_off_the_map_edge_place_what_fits() {
    let mut w = room();
    let edge = w.map().size().0 - 2;
    place(&mut w, &store_room(), Pos::new(edge, 0, 5), false);
    assert_eq!(
        w.jobs().len(),
        3,
        "two columns of the top row, one of the next"
    );
    assert_eq!(w.planned_stockpile().len(), 2);
    w.check_invariants().unwrap();
}

#[test]
fn stamps_stack_down_through_levels() {
    let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(3)));
    let well = Stamp::from_text("stamp Well\nlevel 0\nu\nlevel -1\nu\nlevel -2\nu\n").unwrap();
    place(&mut w, &well, Pos::new(4, 4, 10), false);
    let targets: Vec<i32> = w.jobs().iter().map(|(_, j)| j.target.z).collect();
    assert_eq!(targets.len(), 3);
    assert!(targets.iter().all(|z| (8..=10).contains(z)));
}

/// A 3 by 2 bedroom east of the room, its bed in the top-left corner.
fn bedroom() -> Stamp {
    Stamp::from_text("stamp Bed\nlevel 0\nmmm\nmmm\nrooms 0\nBbb\nbbb\n").unwrap()
}

#[test]
fn a_bedroom_stamp_zones_at_once_and_builds_its_bed_once_dug() {
    let mut w = room();
    w.submit(Command::AddItem {
        at: Pos::new(2, 2, 5),
        kind: sim::ItemKind::Bed,
        material: material::STONE,
    });
    place(&mut w, &bedroom(), Pos::new(5, 1, 5), false);
    let bed = Pos::new(5, 1, 5);
    assert_eq!(w.jobs().len(), 6);
    assert_eq!(
        w.planned_sites().get(&bed),
        Some(&vec![sim::Piece::Furniture(Furniture::Bed)])
    );
    assert!(w.sites().is_empty());
    let zones: Vec<_> = w.zones().iter().map(|(_, z)| (z.kind, z.area)).collect();
    assert_eq!(
        zones,
        [(
            ZoneKind::Bedroom,
            Area::new(Pos::new(5, 1, 5), Pos::new(7, 2, 5))
        )]
    );

    let events = run(&mut w, 4_000);
    assert!(w.jobs().is_empty());
    assert!(w.planned_sites().is_empty());
    assert_eq!(w.furniture().get(&bed), Some(&Furniture::Bed));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Built { at, .. } if *at == bed))
    );
}

#[test]
fn cancelling_the_dig_drops_the_planned_bed() {
    let mut w = room();
    place(&mut w, &bedroom(), Pos::new(5, 1, 5), true);
    w.submit(Command::CancelDesignation {
        area: Area::single(Pos::new(5, 1, 5)),
    });
    run(&mut w, 1);
    assert!(w.planned_sites().is_empty());
    assert!(w.sites().is_empty());
}

#[test]
fn capture_keeps_beds_sites_and_zones() {
    let mut w = room();
    for (at, plan) in [(Pos::new(0, 0, 5), false), (Pos::new(1, 0, 5), true)] {
        let furniture = Furniture::Bed;
        let area = Area::single(at);
        w.submit(if plan {
            Command::PlanFurniture { area, furniture }
        } else {
            Command::PlaceFurniture { area, furniture }
        });
    }
    w.submit(Command::SetZone {
        area: Area::new(Pos::new(0, 0, 5), Pos::new(2, 1, 5)),
        zone: Some(ZoneKind::Dormitory),
    });
    w.apply_pending();
    let stamp = w
        .capture(Area::new(Pos::new(0, 0, 5), Pos::new(2, 1, 5)), "Dorm")
        .unwrap();
    assert_eq!(
        stamp.to_text(),
        "stamp Dorm\nlevel 0\nmmm\nmmm\nrooms 0\nDDd\nddd\n"
    );
}
