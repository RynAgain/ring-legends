//! Placing a stamp works out each tile's steps from what is there.

use sim::{
    CHUNK, Command, Map, Piece, Pos, Preset, Priority, Rng, Shape, Stamp, Tile, World, ZoneKind,
    material,
};

const SURFACE: i32 = 10;

/// A colony on the surface: floor at `SURFACE`, rock below, sky above.
fn yard() -> World {
    yard_with(|_| {})
}

fn yard_with(edit: impl FnOnce(&mut Map)) -> World {
    let mut map = Map::layered(2, 2, 1, SURFACE, &mut Rng::new(3));
    edit(&mut map);
    map.reveal_from([Pos::new(CHUNK / 2, CHUNK / 2, SURFACE)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::SpawnCitizen {
        at: spot(0, 0, SURFACE),
    });
    w.step();
    w
}

fn spot(dx: i32, dy: i32, z: i32) -> Pos {
    Pos::new(CHUNK / 2 + dx, CHUNK / 2 + dy, z)
}

fn room() -> Stamp {
    Stamp::from_text("stamp Room\nlevel 0\nmmm\nmmm\nmmm\nrooms 0\nbbb\nbBb\nbbb\n").unwrap()
}

fn rock(map: &mut Map, p: Pos) {
    map.set(
        p,
        Tile::new(material::STONE, Shape::Wall).with_revealed(true),
    );
}

fn water(map: &mut Map, p: Pos) {
    map.set(
        p,
        Tile::new(material::WATER, Shape::Liquid).with_revealed(true),
    );
}

fn place(w: &mut World, stamp: &Stamp, at: Pos, owner: Option<sim::CitizenId>) {
    w.submit(Command::PlaceStamp {
        stamp: stamp.clone(),
        at,
        priority: Priority::DEFAULT,
        blueprint: false,
        owner,
        material: None,
    });
    w.apply_pending();
}

fn kinds(w: &World) -> Vec<ZoneKind> {
    w.zones().iter().map(|(_, z)| z.kind).collect()
}

#[test]
fn rock_is_dug_and_furnished() {
    let w = yard();
    let plan = w.plan_stamp(&room(), spot(4, 4, SURFACE - 1));
    let n = plan.counts;
    assert_eq!(
        (n.dig, n.walls, n.doors, n.floors, n.roofs),
        (9, 0, 0, 0, 0)
    );
    assert_eq!(n.beds, 1);
    assert!(plan.refused().is_empty(), "{:?}", plan.refused());
    assert_eq!(n.text(), "Dig 9, bed 1");
}

#[test]
fn open_ground_is_walled_with_a_door_and_roofed() {
    let w = yard();
    let plan = w.plan_stamp(&room(), spot(4, 4, SURFACE));
    let n = plan.counts;
    assert_eq!(n.dig, 0, "the floor is kept");
    assert_eq!(n.floors, 0);
    assert_eq!((n.walls, n.doors), (15, 1), "a ring of 16 with one door");
    assert_eq!(n.roofs, 25, "the room and its walls are under sky");
    assert_eq!(n.beds, 1);
    assert!(plan.refused().is_empty(), "{:?}", plan.refused());
    let door = plan.door().expect("a door");
    assert!(
        door.x == spot(3, 0, 0).x
            || door.x == spot(7, 0, 0).x
            || door.y == spot(0, 3, 0).y
            || door.y == spot(0, 7, 0).y,
        "the door is on the outline: {door:?}"
    );
}

#[test]
fn the_door_faces_the_colony() {
    let w = yard();
    let plan = w.plan_stamp(&room(), spot(8, 0, SURFACE));
    let door = plan.door().expect("a door");
    assert_eq!(door.x, spot(7, 0, 0).x, "the west side, toward the citizen");
}

#[test]
fn air_with_nothing_to_hold_a_floor_is_refused() {
    let w = yard();
    let plan = w.plan_stamp(&room(), spot(4, 4, SURFACE + 3));
    assert_eq!(plan.counts.floors, 0);
    assert!(
        plan.refused()
            .iter()
            .any(|(_, why)| *why == "Nothing to hold a floor"),
        "{:?}",
        plan.refused()
    );
}

#[test]
fn air_beside_a_wall_gets_a_floor() {
    let up = SURFACE + 3;
    let w = yard_with(|m| rock(m, spot(3, 4, up)));
    let plan = w.plan_stamp(&room(), spot(4, 4, up));
    assert_eq!(plan.counts.floors, 9, "{:?}", plan.refused());
}

#[test]
fn a_rock_wall_inside_is_dug_and_one_on_the_outline_is_kept() {
    let at = spot(4, 4, SURFACE);
    let w = yard_with(|m| {
        rock(m, spot(5, 5, SURFACE));
        rock(m, spot(3, 3, SURFACE));
    });
    let plan = w.plan_stamp(&room(), at);
    let n = plan.counts;
    assert_eq!(n.dig, 1, "only the wall inside is dug");
    assert_eq!(
        (n.walls, n.doors),
        (14, 1),
        "the wall on the outline stands"
    );
    assert!(plan.steps().iter().all(|(p, _)| *p != spot(3, 3, SURFACE)));
}

#[test]
fn a_room_already_placed_has_nothing_left_to_do() {
    let mut w = yard();
    let at = spot(4, 4, SURFACE);
    place(&mut w, &room(), at, None);
    let again = w.plan_stamp(&room(), at);
    let n = again.counts;
    assert_eq!((n.dig, n.walls, n.doors, n.floors, n.beds), (0, 0, 0, 0, 0));
    assert!(again.refused().is_empty(), "{:?}", again.refused());
}

#[test]
fn a_tile_that_cannot_take_its_step_says_why() {
    let at = spot(4, 4, SURFACE);
    let w = yard_with(|m| water(m, spot(5, 5, SURFACE)));
    let plan = w.plan_stamp(&room(), at);
    assert_eq!(plan.refused_at(spot(5, 5, SURFACE)), Some("Water here"));
    assert!(plan.steps().iter().all(|(p, _)| *p != spot(5, 5, SURFACE)));
}

#[test]
fn digs_keep_two_tiles_from_water() {
    let z = SURFACE - 1;
    let w = yard_with(|m| water(m, spot(8, 5, z)));
    let plan = w.plan_stamp(&room(), spot(4, 4, z));
    let near: Vec<_> = plan
        .refused()
        .iter()
        .filter(|(_, why)| why.contains("water"))
        .collect();
    assert!(!near.is_empty(), "a dig within two tiles of water");
    assert!(plan.counts.dig < 9);
    let far = w.plan_stamp(&room(), spot(0, 4, z));
    assert!(far.refused().is_empty(), "{:?}", far.refused());
}

#[test]
fn the_owner_is_given_the_room_when_it_is_made() {
    let mut w = yard();
    let cid = w.citizens().iter().next().expect("one citizen").0;
    place(&mut w, &room(), spot(4, 4, SURFACE - 1), Some(cid));
    let zone = w.bedroom_of(cid).expect("the citizen has a bedroom");
    assert_eq!(w.zones().get(zone).unwrap().kind, ZoneKind::Bedroom);
}

#[test]
fn a_gone_owner_leaves_the_room_to_housing() {
    let mut w = yard();
    let mut other = yard();
    other.submit(Command::SpawnCitizen {
        at: spot(2, 0, SURFACE),
    });
    other.step();
    let gone = other
        .citizens()
        .iter()
        .map(|(id, _)| id)
        .find(|id| w.citizens().iter().all(|(mine, _)| mine != *id))
        .expect("an id the first world lacks");
    place(&mut w, &room(), spot(4, 4, SURFACE - 1), Some(gone));
    assert_eq!(kinds(&w), vec![ZoneKind::Bedroom]);
    w.check_invariants().unwrap();
}

#[test]
fn planned_roofs_are_in_the_state_hash() {
    let mut a = yard();
    let b = yard();
    assert_eq!(a.state_hash(), b.state_hash());
    place(&mut a, &room(), spot(4, 4, SURFACE), None);
    assert!(!a.planned_roofs().is_empty() || a.sites().values().any(|s| s.piece == Piece::Floor));
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn a_surface_colony_gets_a_walled_bedroom_from_the_auto_fort() {
    let mut w = yard();
    for i in 1..8 {
        w.submit(Command::SpawnCitizen {
            at: spot(i, 0, SURFACE),
        });
    }
    for m in [material::FOOD, material::DRINK, material::STONE] {
        w.submit(Command::AddGoods {
            at: spot(0, 3, SURFACE),
            material: m,
            amount: 400,
        });
    }
    w.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
    for _ in 0..600 {
        w.step();
    }
    let beds = kinds(&w)
        .iter()
        .filter(|k| matches!(k, ZoneKind::Bedroom | ZoneKind::Dormitory))
        .count();
    assert!(beds > 0, "a bedroom was zoned on the surface");
    assert!(
        w.sites().values().any(|s| s.piece == Piece::Wall)
            || w.planned_sites().values().any(|c| c.contains(&Piece::Wall)),
        "its walls are on order"
    );
    w.check_invariants().unwrap();
}

#[test]
fn a_surface_room_is_walled_and_roofed_once_built() {
    let mut w = yard();
    for m in [material::STONE, material::BLOCK, material::WOOD] {
        w.submit(Command::AddGoods {
            at: spot(0, 2, SURFACE),
            material: m,
            amount: 200,
        });
    }
    let at = spot(4, 4, SURFACE);
    place(&mut w, &room(), at, None);
    assert!(!w.planned_roofs().is_empty(), "roofs wait for walls");
    for _ in 0..4_000 {
        w.step();
    }
    w.check_invariants().unwrap();
    let corner = w.map().get(spot(3, 3, SURFACE)).unwrap();
    assert_eq!(corner.shape(), Shape::Wall, "the outline is built");
    assert!(w.planned_roofs().is_empty(), "every roof was sited");
    let roof = spot(5, 5, SURFACE + 1);
    assert!(
        w.sites()
            .get(&roof)
            .is_some_and(|s| s.piece == Piece::Floor)
            || w.map().get(roof).unwrap().shape() == Shape::Floor,
        "the roof is on order or built over the room"
    );
}
