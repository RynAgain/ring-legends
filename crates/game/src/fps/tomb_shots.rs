//! Pictures of bodies, graves and coffins in the three views, for looking
//! at by hand: `cargo test -p game --bin ring-legends -- --ignored
//! fps::tomb_shots`. Pictures go to `$TOMB_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{Area, CitizenId, Command, MaterialId, Pos, Shape, Tile, World, ZoneKind, material};

const Z: i32 = SURFACE - 3;
const MADE: [MaterialId; 4] = [
    material::OAK,
    material::PINE,
    material::BLOCK,
    material::IRON_BAR,
];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall under the ground. At the top a free tomb tile, a grave and the
/// coffins, empty and then taken; then the dead with no grave, one of them
/// in someone's arms; and a tomb half full below.
pub(crate) fn hall() -> Sim {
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
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(40, 23) });
    for area in [
        Area::new(at(32, 12), at(43, 12)),
        Area::new(at(32, 14), at(43, 14)),
        Area::new(at(32, 20), at(41, 22)),
    ] {
        world.submit(Command::SetZone {
            area,
            zone: Some(ZoneKind::Tomb),
        });
    }
    world.apply_pending();
    for n in (20..).step_by(20) {
        world.fill_for_tests(n);
        if View::adults(&world).len() > 24 {
            break;
        }
        assert!(n < 400, "too few people");
    }
    let mut living: Vec<CitizenId> = View::adults(&world);
    let hauler = living.remove(0);
    let mut dead = living.into_iter();
    let mut dies = |world: &mut World, p: Pos| {
        world.die_for_tests(dead.next().expect("enough"), p);
    };
    for (i, made) in MADE.into_iter().enumerate() {
        let x = 36 + 2 * i as i32;
        world.put_coffin_for_tests(at(x, 12), made);
        world.put_coffin_for_tests(at(x, 14), made);
        dies(&mut world, at(x, 14));
    }
    dies(&mut world, at(34, 14));
    for x in [32, 33, 34, 35] {
        dies(&mut world, at(x, 20));
        world.put_coffin_for_tests(at(x + 4, 20), MADE[x as usize % 4]);
        dies(&mut world, at(x + 4, 20));
    }
    for x in [32, 34, 36] {
        world.put_coffin_for_tests(at(x, 22), material::OAK);
    }
    dies(&mut world, at(32, 22));
    for x in [32, 34, 36, 38, 40, 42] {
        dies(&mut world, at(x, 17));
    }
    for id in dead {
        world.submit(Command::SetLabors {
            citizen: id,
            labors: sim::Labors::NONE,
        });
    }
    world.apply_pending();
    for _ in 0..400 {
        if world.bearing(hauler).is_some() {
            break;
        }
        world.step();
    }
    for _ in 0..12 {
        world.step();
    }
    assert!(world.bearing(hauler).is_some(), "someone is carried");
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $TOMB_OUT"]
fn pictures_of_a_tomb() {
    let dir = std::env::var("TOMB_OUT").expect("TOMB_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    shoot_all(
        hall(),
        &dir,
        &[
            ("flat-row", false, 0, at(37, 14), 0.3),
            ("flat-tomb", false, 0, at(37, 20), 0.3),
            ("flat-all", false, 0, at(38, 17), 0.6),
            ("iso-row", true, 0, at(38, 14), 0.45),
            ("iso-tomb", true, 0, at(37, 20), 0.45),
            ("iso-turned", true, 1, at(38, 14), 0.45),
            ("iso-all", true, 0, at(38, 17), 0.8),
        ],
        &[
            ("fp-empty", at(38, 13), (38.6, 12.2), -0.85),
            ("fp-taken", at(39, 16), (39.5, 14.0), -0.6),
            ("fp-graves", at(33, 16), (34.5, 14.0), -0.5),
            ("fp-bodies", at(36, 19), (36.5, 17.0), -0.5),
            ("fp-body", at(38, 18), (38.5, 17.2), -0.7),
            ("fp-tomb", at(34, 24), (37.0, 20.0), -0.4),
            ("fp-across", at(44, 24), (36.0, 18.0), -0.25),
        ],
    );
}

/// A picture of the map: its name, whether from the corner and how turned,
/// what it looks at and how near.
pub(crate) type FromAbove = (&'static str, bool, u8, Pos, f32);
/// A picture through somebody's eyes: its name, where they stand, what they
/// look at and how far up.
pub(crate) type ByEye = (&'static str, Pos, (f32, f32), f32);

/// Draws `sim` from above and through the eyes of a grown citizen.
pub(crate) fn shoot_all(sim: Sim, dir: &str, above: &[FromAbove], by_eye: &[ByEye]) {
    let mut walk = Walk::on(sim, true);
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
    for &(name, iso, rot, p, zoom) in above {
        let mut view = walk.app.world_mut().resource_mut::<View>();
        (view.z, view.iso, view.rot) = (p.z, iso, rot);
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
    let eyes = View::adults(world)
        .into_iter()
        .find(|&id| world.bearing(id).is_none())
        .expect("someone with free hands");
    walk.enter_as(eyes);
    for &(name, from, to, pitch) in by_eye {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
