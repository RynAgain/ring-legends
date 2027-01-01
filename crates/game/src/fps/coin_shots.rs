//! Pictures of coins beside ore, bars and food in the three views, for
//! looking at by hand: `cargo test -p game --bin ring-legends -- --ignored
//! fps::coin_shots`. Pictures go to `$COIN_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{Area, Command, MaterialId, Pos, Shape, Tile, World, material};

const Z: i32 = SURFACE - 3;
const ROWS: [[MaterialId; 3]; 4] = [
    [
        material::COPPER_ORE,
        material::COPPER_BAR,
        material::COPPER_COINS,
    ],
    [material::TIN_ORE, material::SILVER, material::SILVER_COINS],
    [material::ORE, material::GOLD, material::GOLD_COINS],
    [
        material::IRON_ORE,
        material::SYLUVEL,
        material::SYLUVEL_COINS,
    ],
];
const FOOD: [MaterialId; 4] = [
    material::FOOD,
    material::MEAL,
    material::EXTRAVAGANT_MEAL,
    material::BREW,
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A lit hall. On the left, for each metal: ore, bars, food, then a few
/// coins, half a tile and a full one. Below, people carry coins and a bar
/// to the stores on the right.
pub(crate) fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(51, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(50, 24)).positions() {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(p, floor);
    }
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(38, 20) });
    world.submit(Command::SetStockpile {
        area: Area::new(at(49, 18), at(49, 23)),
        on: true,
    });
    world.apply_pending();
    for n in (5..).step_by(5) {
        world.fill_for_tests(n);
        if View::adults(&world).len() >= 6 {
            break;
        }
    }
    let add = |world: &mut World, at, material, amount| {
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    };
    let loads = ROWS.map(|r| r[2]).into_iter().chain([material::SILVER]);
    for (i, m) in loads.enumerate() {
        add(&mut world, at(32, 18 + i as i32), m, 10);
    }
    let carrying = |w: &World| {
        let hauls = w.citizens().iter().filter_map(|(_, c)| c.haul);
        hauls.filter(|h| h.carrying).count()
    };
    for _ in 0..900 {
        world.step();
        if carrying(&world) >= 4 {
            break;
        }
    }
    println!("{} carry", carrying(&world));
    for (i, [ore, bar, coins]) in ROWS.into_iter().enumerate() {
        let y = 11 + i as i32;
        for (x, m, n) in [
            (32, ore, 40),
            (33, bar, 40),
            (34, FOOD[i], 40),
            (36, coins, 5),
            (37, coins, 20),
            (38, coins, 40),
            (39, coins, 40),
            (41, bar, 5),
            (42, bar, 20),
        ] {
            add(&mut world, at(x, y), m, n);
        }
    }
    world.apply_pending();
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $COIN_OUT"]
fn pictures_of_coins() {
    let dir = std::env::var("COIN_OUT").expect("COIN_OUT is a folder");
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
        ("flat-normal", false, at(39, 16), 1.0),
        ("flat-near", false, at(37, 13), 0.35),
        ("flat-carried", false, at(35, 19), 0.35),
        ("iso-normal", true, at(39, 16), 1.0),
        ("iso-near", true, at(37, 13), 0.5),
        ("iso-carried", true, at(35, 19), 0.35),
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
    let world = &walk.sim().world;
    let eyes = world.citizens().iter();
    let eyes = eyes.filter(|(_, c)| c.haul.is_none_or(|h| !h.carrying));
    let eyes = eyes.map(|(id, _)| id).next().expect("free hands");
    let hauler = world.citizens().iter();
    let hauler = hauler.filter(|(_, c)| c.haul.is_some_and(|h| h.carrying));
    let hauler = hauler.map(|(_, c)| c.pos).next().expect("a load");
    walk.enter_as(eyes);
    let spot = |p: Pos| (p.x as f32 + 0.5, p.y as f32 + 0.5);
    for (name, from, to, pitch) in [
        ("fp-all", at(37, 16), (37.0, 12.5), -0.45),
        ("fp-copper", at(37, 12), (37.5, 11.2), -0.8),
        ("fp-gold", at(37, 14), (37.5, 13.2), -0.8),
        ("fp-side", at(40, 12), (37.0, 12.2), -0.4),
        ("fp-carried", hauler.offset(1, 2, 0), spot(hauler), -0.25),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
