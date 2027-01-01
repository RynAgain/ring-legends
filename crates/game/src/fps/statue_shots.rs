//! Pictures of statues in the three views, for looking at by hand:
//! `cargo test -p game --bin ring-legends -- --ignored fps::statue_shots`.
//! Pictures go to `$STATUE_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{
    Area, BeastKind, Command, Folk, Furniture, Likeness, MaterialId, Pos, Pose, Shape, Tile, World,
    ZoneKind, material,
};

const Z: i32 = SURFACE - 3;
const MADE: [MaterialId; 6] = [
    material::STONE,
    material::MARBLE,
    material::COPPER_BAR,
    material::SILVER,
    material::GOLD,
    material::SYLUVEL,
];
const BEASTS: [BeastKind; 6] = [
    BeastKind::Wyrm,
    BeastKind::Giant,
    BeastKind::Roc,
    BeastKind::Hydra,
    BeastKind::Titan,
    BeastKind::Demon,
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Two halls under the ground. In the upper one a row of people of each
/// folk, a row of beasts and fights and one man in each material, then
/// living people beside statues, statues lying, and two that are carried.
/// The lower one is a finished throne room.
fn halls() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(47, 41)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    let rooms = [
        (Area::new(at(30, 10), at(46, 24)), material::STONE),
        (Area::new(at(32, 28), at(44, 38)), material::MARBLE),
    ];
    for (area, made) in rooms {
        for p in area.positions() {
            map.set(p, Tile::new(made, Shape::Floor).with_revealed(true));
        }
    }
    let mut world = World::new(map);
    world.set_migration(false);
    let person = Likeness::Person;
    for (i, folk) in Folk::ALL.into_iter().enumerate() {
        let (x, pose) = (31 + i as i32, Pose::ALL[i % 6]);
        let shows = person(folk, pose);
        world.put_statue_for_tests(at(x, 11), MADE[i % 6], shows, 2);
    }
    for (i, pose) in Pose::ALL.into_iter().enumerate() {
        let shows = person(Folk::Men, pose);
        world.put_statue_for_tests(at(41 + i as i32, 11), material::MARBLE, shows, 2);
    }
    for (i, kind) in BEASTS.into_iter().enumerate() {
        let x = 31 + i as i32;
        world.put_statue_for_tests(at(x, 14), MADE[i], Likeness::Beast(kind), 2);
        let fight = Likeness::Fight(Folk::ALL[i], kind);
        world.put_statue_for_tests(at(x + 8, 14), MADE[(i + 3) % 6], fight, 2);
    }
    for (i, made) in MADE.into_iter().enumerate() {
        let x = 31 + 2 * i as i32;
        let shows = person(Folk::Men, Pose::Fighting);
        world.put_statue_for_tests(at(x, 17), made, shows, 2);
        world.lay_statue_for_tests(at(x, 20), made, shows, 2);
    }
    for (i, y) in [30, 32, 34, 36].into_iter().enumerate() {
        let (folk, pose) = (Folk::ALL[i + 1], Pose::ALL[(i + 1) % 6]);
        world.put_statue_for_tests(at(36, y), material::MARBLE, person(folk, pose), 4);
        let other = match i {
            0 | 2 => Likeness::Beast(BEASTS[i]),
            _ => Likeness::Fight(Folk::ALL[i], BEASTS[i]),
        };
        world.put_statue_for_tests(at(40, y), material::GOLD, other, 4);
    }
    // Statues show the past, and these people's has no map to go with it.
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.submit(Command::SetStockpile {
        area: Area::new(at(31, 24), at(36, 24)),
        on: true,
    });
    for x in [39, 41] {
        world.submit(Command::SpawnCitizen { at: at(x, 21) });
    }
    let carried = |world: &World| {
        let all = world.citizens().iter();
        all.filter(|(_, c)| c.carry.is_some_and(|k| k.carrying))
            .count()
    };
    for _ in 0..600 {
        if carried(&world) == 2 {
            break;
        }
        world.step();
    }
    assert_eq!(carried(&world), 2, "two statues are carried");
    for x in [32, 34, 36, 38, 40] {
        world.submit(Command::SpawnCitizen { at: at(x, 17) });
    }
    world.submit(Command::SetZone {
        area: Area::new(at(32, 28), at(44, 38)),
        zone: Some(ZoneKind::ThroneRoom),
    });
    world.submit(Command::PlaceFurniture {
        area: Area::single(at(38, 30)),
        furniture: Furniture::Chair,
    });
    for (x, y) in [(38, 32), (35, 35), (42, 33)] {
        world.submit(Command::SpawnCitizen { at: at(x, y) });
    }
    world.apply_pending();
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $STATUE_OUT"]
fn pictures_of_statues() {
    let dir = std::env::var("STATUE_OUT").expect("STATUE_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    let mut walk = Walk::on(halls(), true);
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
        ("flat-people", false, 0, at(38, 13), 0.35),
        ("flat-living", false, 0, at(37, 19), 0.35),
        ("flat-hall", false, 0, at(38, 33), 0.35),
        ("flat-normal", false, 0, at(38, 20), 1.0),
        ("iso-people", true, 0, at(35, 13), 0.45),
        ("iso-beasts", true, 0, at(42, 13), 0.45),
        ("iso-living", true, 0, at(36, 19), 0.45),
        ("iso-hall", true, 0, at(38, 33), 0.5),
        ("iso-turned", true, 1, at(38, 33), 0.5),
        ("iso-normal", true, 0, at(38, 20), 1.0),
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
    let world = &walk.sim().world;
    let eyes = (world.citizens().iter())
        .find(|(_, c)| c.carry.is_none())
        .expect("someone with free hands")
        .0;
    walk.enter_as(eyes);
    for (name, from, to, pitch) in [
        ("fp-people", at(34, 13), (34.5, 11.0), -0.1),
        ("fp-poses", at(43, 13), (43.5, 11.0), -0.1),
        ("fp-beasts", at(33, 16), (33.5, 14.0), -0.15),
        ("fp-fights", at(41, 16), (41.5, 14.0), -0.15),
        ("fp-living", at(36, 19), (36.0, 17.0), -0.1),
        ("fp-lying", at(35, 22), (35.0, 20.0), -0.5),
        ("fp-carried", at(38, 24), (37.5, 20.0), -0.15),
        ("fp-hall", at(38, 36), (38.5, 30.0), -0.05),
        ("fp-hall-side", at(38, 35), (40.0, 32.0), -0.05),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
