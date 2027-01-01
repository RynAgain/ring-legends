//! Pictures of chests and wardrobes in the three views, for looking at by
//! hand: `cargo test -p game --bin ring-legends -- --ignored
//! fps::chest_shots`. Pictures go to `$CHEST_OUT`; with `$CHEST_BARE` set
//! the rooms have neither.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{
    Area, Command, DebugAction, Furniture, ItemKind, MaterialId, Pos, Shape, Tile, World, ZoneKind,
    material,
};

const Z: i32 = SURFACE - 3;
/// Woods, stone and every metal a forge works.
const MADE: [MaterialId; 9] = [
    material::OAK,
    material::PINE,
    material::BIRCH,
    material::BLOCK,
    material::COPPER_BAR,
    material::TIN_BAR,
    material::BRONZE_BAR,
    material::IRON_BAR,
    material::STEEL_BAR,
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall under the ground: chests and wardrobes of each material at the
/// top, then a row of pieces they could be taken for, then two bedrooms.
fn hall(bare: bool) -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(47, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
    for p in Area::new(at(30, 10), at(46, 18)).positions() {
        map.set(p, floor);
    }
    for (a, b) in [((31, 20), (34, 23)), ((36, 20), (41, 23))] {
        for p in Area::new(at(a.0, a.1), at(b.0, b.1)).positions() {
            map.set(p, floor);
        }
    }
    map.set(at(33, 19), floor);
    map.set(at(38, 19), floor);
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(45, 17) });
    for (a, b) in [((31, 20), (34, 23)), ((36, 20), (41, 23))] {
        world.submit(Command::SetZone {
            area: Area::new(at(a.0, a.1), at(b.0, b.1)),
            zone: Some(ZoneKind::Bedroom),
        });
    }
    world.submit(Command::Debug(DebugAction::Items {
        at: at(33, 16),
        kind: ItemKind::Box,
        material: material::OAK,
        count: 1,
    }));
    world.submit(Command::PlaceFurniture {
        area: Area::single(at(39, 16)),
        furniture: Furniture::Bookcase,
    });
    world.apply_pending();
    let mut put = |x, y, piece, made| {
        let own = matches!(piece, Furniture::Chest | Furniture::Wardrobe);
        if !(bare && own) {
            world.put_made_for_tests(at(x, y), piece, made);
        }
    };
    for (i, made) in MADE.into_iter().enumerate() {
        put(31 + i as i32, 11, Furniture::Wardrobe, made);
        put(31 + i as i32, 13, Furniture::Chest, made);
    }
    let oak = material::OAK;
    put(31, 16, Furniture::Chest, oak);
    put(35, 16, Furniture::Coffin, oak);
    put(37, 16, Furniture::Wardrobe, oak);
    put(41, 16, Furniture::Bed, oak);
    put(43, 16, Furniture::Table, oak);
    for (x, y, piece, made) in [
        (31, 20, Furniture::Bed, oak),
        (32, 20, Furniture::Chest, oak),
        (34, 20, Furniture::Wardrobe, oak),
        (36, 20, Furniture::Bed, material::BIRCH),
        (37, 20, Furniture::Bed, material::BIRCH),
        (38, 20, Furniture::Wardrobe, material::BIRCH),
        (40, 20, Furniture::Wardrobe, material::BLOCK),
        (36, 22, Furniture::Chest, material::IRON_BAR),
        (36, 23, Furniture::Chest, material::BRONZE_BAR),
        (40, 22, Furniture::Table, material::BIRCH),
        (41, 22, Furniture::Chair, material::BIRCH),
    ] {
        put(x, y, piece, made);
    }
    if !bare {
        let gem = |i: usize| material::cut_of(material::GEMS[i], 1);
        for (i, (made, stone)) in [(oak, gem(0)), (material::STEEL_BAR, gem(1))]
            .into_iter()
            .enumerate()
        {
            let x = 42 + 2 * i as i32;
            world.put_piece_for_tests(at(x, 11), Furniture::Wardrobe, made, stone);
            world.put_piece_for_tests(at(x, 13), Furniture::Chest, made, stone);
        }
        for (i, kind) in [ItemKind::Chest, ItemKind::Wardrobe]
            .into_iter()
            .enumerate()
        {
            let x = 42 + 2 * i as i32;
            world.lay_item_for_tests(kind, oak, at(x - 1, 14));
            let set = world.lay_item_for_tests(kind, oak, at(x, 14));
            world.set_gem_for_tests(set, gem(2), sim::Quality::Plain);
        }
    }
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $CHEST_OUT"]
fn pictures_of_chests() {
    let dir = std::env::var("CHEST_OUT").expect("CHEST_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    let mut walk = Walk::on(hall(std::env::var("CHEST_BARE").is_ok()), true);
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
        ("flat-made", false, 0, at(36, 12), 0.4),
        ("flat-gems", false, 0, at(42, 13), 0.4),
        ("iso-gems", true, 0, at(42, 13), 0.4),
        ("flat-row", false, 0, at(37, 16), 0.4),
        ("flat-rooms", false, 0, at(36, 21), 0.4),
        ("flat-all", false, 0, at(38, 17), 1.0),
        ("iso-made", true, 0, at(36, 12), 0.45),
        ("iso-row", true, 0, at(37, 16), 0.45),
        ("iso-rooms", true, 0, at(36, 21), 0.45),
        ("iso-turned", true, 2, at(36, 12), 0.45),
        ("iso-all", true, 0, at(38, 17), 1.0),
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
    let eyes = View::adults(&walk.sim().world)[0];
    walk.enter_as(eyes);
    for (name, from, to, pitch) in [
        ("fp-chests", at(33, 14), (33.5, 13.3), -0.6),
        ("fp-metal", at(38, 14), (38.5, 13.3), -0.6),
        ("fp-wardrobes", at(33, 13), (33.5, 11.0), -0.2),
        ("fp-row", at(35, 18), (35.5, 16.0), -0.4),
        ("fp-room", at(33, 23), (33.0, 20.0), -0.4),
        ("fp-shared", at(40, 23), (37.0, 20.5), -0.35),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
