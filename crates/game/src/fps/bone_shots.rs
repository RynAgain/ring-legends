//! Pictures of bones and what is made of them beside wood, stone and food,
//! in the three views, for looking at by hand: `cargo test -p game --bin
//! ring-legends -- --ignored fps::bone_shots`. Pictures go to `$BONES_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{Area, Command, ItemKind, MaterialId, Pos, Shape, Tile, World, material};

const Z: i32 = SURFACE - 3;
const HAULED: [MaterialId; 3] = [material::BONE, material::WYRM_BONE, material::WOOD];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Piles from a few to a full tile at the top, then the beasts' bones and
/// the carvings, then other goods, then arms; below them three haulers on
/// their way with bones, a wyrm's bones and wood.
fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(47, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(46, 24)).positions() {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(p, floor);
    }
    let mut world = World::new(map);
    world.set_migration(false);
    let pile = |world: &mut World, x, y, material, amount| {
        world.submit(Command::AddGoods {
            at: at(x, y),
            material,
            amount,
        });
    };
    for (i, m) in HAULED.into_iter().enumerate() {
        let x = 31 + i as i32;
        world.submit(Command::SpawnCitizen { at: at(x, 20) });
        pile(&mut world, x, 21, m, 8);
        world.submit(Command::SetStockpile {
            area: Area::single(at(44, 20 + i as i32)),
            on: true,
        });
    }
    let hauling = |world: &World| {
        let all = world.citizens().iter();
        all.filter(|(_, c)| c.haul.is_some_and(|h| h.carrying))
            .count()
    };
    for _ in 0..600 {
        if hauling(&world) == HAULED.len() {
            break;
        }
        world.step();
    }
    assert!(hauling(&world) > 1, "somebody carries");
    for _ in 0..6 {
        world.step();
    }
    for (i, amount) in [5, 15, 25, 100].into_iter().enumerate() {
        let x = 32 + 2 * i as i32;
        pile(&mut world, x, 12, material::BONE, amount);
        pile(&mut world, x + 1, 12, material::STONE, amount);
    }
    for (x, m) in (32..).zip(material::BEAST_BONES) {
        pile(&mut world, x, 14, m, 12);
    }
    for (x, m, amount) in [
        (39, material::BONE_CARVING, 5),
        (40, material::BONE_CARVING, 100),
        (41, material::BEAST_CARVING, 5),
        (42, material::BEAST_CARVING, 100),
        (43, material::WYRM_BONE, 100),
    ] {
        pile(&mut world, x, 14, m, amount);
    }
    for (x, m) in (32..).zip([
        material::BONE,
        material::WOOD,
        material::PLANKS,
        material::STONE,
        material::BLOCK,
        material::FOOD,
        material::MEAL,
        material::CARCASS,
        material::HIDE,
        material::FLOUR,
        material::EGGS,
        material::IRON_BAR,
    ]) {
        pile(&mut world, x, 16, m, 25);
    }
    let arms = [
        ItemKind::Arrow,
        ItemKind::Bolt,
        ItemKind::Helm,
        ItemKind::Mail,
        ItemKind::Greaves,
    ];
    for (i, kind) in arms.into_iter().enumerate() {
        let x = 32 + 3 * i as i32;
        let other = [material::WOOD, material::IRON_BAR][i.min(1)];
        let all = if i < 2 { 2 } else { 3 };
        for (x, material) in (x..)
            .zip([material::BONE, other, material::WYRM_BONE])
            .take(all)
        {
            world.submit(Command::AddItem {
                at: at(x, 18),
                kind,
                material,
            });
        }
    }
    world.apply_pending();
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $BONES_OUT"]
fn pictures_of_bones() {
    let dir = std::env::var("BONES_OUT").expect("BONES_OUT is a folder");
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
    for (name, iso, rot, p, zoom) in [
        ("flat-close", false, 0, at(38, 15), 0.45),
        ("flat-normal", false, 0, at(38, 16), 1.0),
        ("flat-carried", false, 0, at(35, 20), 0.3),
        ("iso-close", true, 0, at(38, 15), 0.5),
        ("iso-normal", true, 0, at(38, 16), 1.0),
        ("iso-carried", true, 0, at(35, 20), 0.35),
    ] {
        let mut view = walk.app.world_mut().resource_mut::<View>();
        (view.z, view.iso, view.rot) = (Z, iso, rot);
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
        ("fp-fills", at(35, 13), (35.9, 12.0), -0.75),
        ("fp-beasts", at(35, 15), (35.1, 14.0), -0.75),
        ("fp-carvings", at(41, 15), (41.5, 14.0), -0.75),
        ("fp-others", at(35, 17), (35.5, 16.0), -0.75),
        ("fp-arms", at(34, 19), (34.5, 18.0), -0.75),
        ("fp-armour", at(41, 19), (41.5, 18.0), -0.75),
        ("fp-across", at(38, 20), (37.0, 12.0), -0.3),
        ("fp-carried", at(36, 23), (33.5, 20.5), -0.15),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
