//! Pictures of the magma forge and smelter, lit and out, beside ordinary
//! ones, for looking at by hand: `cargo test -p game --bin ring-legends --
//! --ignored fps::magma_shots`. Pictures go to `$MAGMA_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{Area, Command, DebugAction, Furniture, Pos, Shape, Tile, WorkshopKind, World, material};

const Z: i32 = SURFACE - 3;
const KINDS: [WorkshopKind; 2] = [WorkshopKind::MagmaForge, WorkshopKind::MagmaSmelter];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn channel(from: i32, to: i32) -> Area {
    Area::new(at(from, 16).down(), at(to, 16).down())
}

/// A hall with a magma forge and smelter on a full channel, the same two on
/// an empty one further right, and an ordinary forge and smelter below.
fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(53, 27)).positions() {
        for p in [p.down(), p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    let lay = |map: &mut sim::Map, p, shape| {
        map.set(p, Tile::new(material::STONE, shape).with_revealed(true));
    };
    for p in Area::new(at(30, 10), at(52, 26)).positions() {
        lay(&mut map, p, Shape::Floor);
    }
    let (full, empty) = (channel(32, 41), channel(43, 51));
    for p in full.positions().chain(empty.positions()) {
        lay(&mut map, p, Shape::Floor);
        lay(&mut map, p.up(), Shape::Open);
    }
    let mut world = World::new(map);
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(37, 23) });
    let pour = |on, area| Command::Debug(DebugAction::Magma { area, on });
    world.submit(pour(true, full));
    world.submit(pour(true, empty));
    world.apply_pending();
    let ordinary = [WorkshopKind::Forge, WorkshopKind::Smelter];
    for (kinds, x, y) in [(KINDS, 34, 14), (KINDS, 45, 14), (ordinary, 34, 20)] {
        for (i, kind) in kinds.into_iter().enumerate() {
            world.submit(Command::PlaceFurniture {
                area: Area::single(at(x + 5 * i as i32, y)),
                furniture: Furniture::Workshop(kind),
            });
        }
    }
    world.submit(pour(false, empty));
    world.apply_pending();
    assert_eq!(world.workshops().len(), 6);
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $MAGMA_OUT"]
fn pictures_of_magma_shops() {
    let dir = std::env::var("MAGMA_OUT").expect("MAGMA_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    let mut walk = Walk::on(hall(), true);
    let world = walk.app.world_mut();
    let mut camera = world.query_filtered::<Entity, With<crate::shell_spawn::MainCamera>>();
    walk.app.update();
    let camera = camera.single(walk.app.world()).expect("one camera");
    walk.app
        .world_mut()
        .entity_mut(camera)
        .insert(RenderTarget::Image(walk.target.clone().into()))
        .get_mut::<Projection>()
        .expect("a projection")
        .set_changed();
    for (name, iso, p, zoom) in [
        ("flat-normal", false, at(41, 17), 1.0),
        ("flat-lit", false, at(36, 15), 0.3),
        ("flat-out", false, at(47, 15), 0.3),
        ("flat-ordinary", false, at(36, 20), 0.3),
        ("iso-normal", true, at(41, 17), 1.0),
        ("iso-lit", true, at(36, 15), 0.35),
        ("iso-out", true, at(47, 15), 0.35),
        ("iso-ordinary", true, at(36, 20), 0.35),
    ] {
        let mut view = walk.app.world_mut().resource_mut::<View>();
        (view.z, view.iso) = (Z, iso);
        for _ in 0..3 {
            walk.app.update();
        }
        let mut view = walk.app.world_mut().resource_mut::<View>();
        view.look_at = Some(p);
        view.zoom_request = Some(zoom);
        for _ in 0..20 {
            walk.app.update();
        }
        let target = walk.target.clone();
        shoot(&mut walk.app, target, &format!("{dir}/{name}.png"));
    }
    walk.app.world_mut().resource_mut::<View>().iso = false;
    walk.enter();
    for (name, from, to, pitch) in [
        ("fp-forge-lit", at(34, 17), (34.5, 14.0), -0.3),
        ("fp-smelter-lit", at(39, 17), (39.5, 14.0), -0.3),
        ("fp-forge-side", at(37, 15), (34.5, 14.0), -0.45),
        ("fp-smelter-side", at(37, 15), (39.5, 14.0), -0.45),
        ("fp-forge-out", at(45, 17), (45.5, 14.0), -0.3),
        ("fp-smelter-out", at(50, 17), (50.5, 14.0), -0.3),
        ("fp-forge-ordinary", at(34, 23), (34.5, 20.0), -0.5),
        ("fp-smelter-ordinary", at(39, 23), (39.5, 20.0), -0.5),
        ("fp-hall", at(37, 19), (37.5, 14.0), -0.2),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
