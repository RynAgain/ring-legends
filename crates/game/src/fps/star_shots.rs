//! Pictures of the First Star's page and of the card of who wears it, for
//! looking at by hand: `cargo test -p game --bin ring-legends -- --ignored
//! fps::star_shots`. Pictures go to `$STAR_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{ATLAS_SIZES, Area, Atlas, Command, Pos, Subject, World, WorldMap};

const Z: i32 = SURFACE - 3;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall in a world, with one of its people wearing the First Star.
fn hall() -> (Sim, sim::CitizenId) {
    let atlas = Atlas::generate(3, ATLAS_SIZES[0]);
    let site = (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .find(|&(x, y)| atlas.can_settle(x, y))
        .expect("a site");
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(48, 23)).positions() {
        for p in [p.down(), p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(47, 22)).positions() {
        map.set(
            p,
            sim::Tile::new(sim::material::STONE, sim::Shape::Floor).with_revealed(true),
        );
    }
    let mut world = World::new(map);
    world.set_migration(false);
    world.set_world_map(WorldMap::new(&atlas, site));
    world.set_people(atlas.people.clone());
    // Whoever has it in this world's history brings it in with them.
    let person = atlas.people.ring.expect("a holder");
    world.submit(Command::SpawnPerson {
        at: at(39, 15),
        person,
    });
    world.step();
    let wearer = world.citizens().iter().next().expect("a citizen").0;
    world.submit(Command::PutOnRing { citizen: wearer });
    world.apply_pending();
    assert_eq!(world.first_star().wearer, Some(wearer));
    (Sim::running(world), wearer)
}

#[test]
#[ignore = "draws with the GPU to $STAR_OUT"]
fn pictures_of_the_first_star() {
    let dir = std::env::var("STAR_OUT").expect("STAR_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    for (w, h, scale) in [(1280, 720, 100), (1280, 720, 150), (1600, 900, 125)] {
        let (sim, wearer) = hall();
        let mut walk = Walk::sized(sim, true, Some((w, h)));
        let world = walk.app.world_mut();
        let mut camera = world.query_filtered::<Entity, With<crate::shell_spawn::MainCamera>>();
        let camera = camera.single(walk.app.world()).expect("one camera");
        walk.app.world_mut().entity_mut(camera).insert((
            RenderTarget::Image(walk.target.clone().into()),
            bevy::ui::IsDefaultUiCamera,
        ));
        let mut view = walk.app.world_mut().resource_mut::<View>();
        view.feel.ui_scale = scale;
        view.z = Z;
        view.look_at = Some(at(39, 15));
        view.selected = Some(wearer);
        view.card_tab = crate::ui::inspector::CardTab::Gear;
        for _ in 0..20 {
            walk.app.update();
        }
        // Magic, where the ring is told of, is the last part of the tab.
        let world = walk.app.world_mut();
        for mut list in world.query::<&mut crate::scroll::Scroll>().iter_mut(world) {
            list.bar.move_to(2000.0);
        }
        for _ in 0..10 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/card-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
        let world = walk.app.world_mut();
        let sim = world.remove_resource::<Sim>().expect("a sim");
        let mut view = world.resource_mut::<View>();
        view.selected = None;
        view.panel = Some(crate::action::Panel::History);
        view.legends.apply(
            crate::legends::Act::Go(crate::legends::Page::Of(Subject::Ring)),
            &crate::legends::names_of_world(&sim.world),
            true,
        );
        world.insert_resource(sim);
        for _ in 0..20 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/page-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
    }
}
