//! Pictures of gems, jewellery and things set with gems beside ore, coins
//! and magic rings, for looking at by hand: `cargo test -p game --bin
//! ring-legends -- --ignored fps::jewel_shots`. Pictures go to `$JEWEL_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{
    Area, BeastKind, Command, Folk, Furniture, ItemKind, Likeness, MaterialId, Pos, Pose, Quality,
    Shape, Tile, WorkshopKind, World, material,
};

const Z: i32 = SURFACE - 3;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn add(world: &mut World, at: Pos, material: MaterialId, amount: u16) {
    world.submit(Command::AddGoods {
        at,
        material,
        amount,
    });
}

/// A lit hall. A row for each gem: rough, a few, half a tile and a full
/// one, then cut well the same way, then a full tile finely and one
/// flawlessly cut, then ore, a metal and coins. Below, the jeweler's
/// workshop, and people who carry gems to the stores on the right. To the
/// right of the coins lie rings, amulets and crowns in three metals with
/// the magic ones in the row below, and below that stand three who wear
/// them, the last a noble. Two columns further right the same things lie
/// with gems in them, and chairs, tables, beds and coffins stand plain and
/// with a gem.
pub(crate) fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(51, 27)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(50, 26)).positions() {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(p, floor);
    }
    let mut world = World::new(map);
    statues(&mut world);
    // Statues show the past, and these people's has no map to go with it.
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    world.submit(Command::SpawnCitizen { at: at(38, 22) });
    world.submit(Command::SetStockpile {
        area: Area::new(at(49, 19), at(49, 25)),
        on: true,
    });
    world.apply_pending();
    for n in (5..).step_by(5) {
        world.fill_for_tests(n);
        if View::adults(&world).len() >= 6 {
            break;
        }
    }
    let loads = [
        material::RUBY,
        material::cut_of(material::RUBY, 1),
        material::SAPPHIRE,
        material::cut_of(material::SAPPHIRE, 1),
        material::cut_of(material::DIAMOND, 1),
    ];
    for (i, m) in loads.into_iter().enumerate() {
        add(&mut world, at(32, 20 + i as i32), m, 10);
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
    let beside = [
        material::COPPER_ORE,
        material::IRON_ORE,
        material::SILVER,
        material::GOLD,
        material::SYLUVEL,
    ];
    for (i, gem) in material::GEMS.into_iter().enumerate() {
        let y = 11 + i as i32;
        let cut = |n| material::cut_of(gem, n);
        let coins = material::COPPER_COINS + i as u16 % 4;
        for (x, m, n) in [
            (32, gem, 5),
            (33, gem, 20),
            (34, gem, 40),
            (36, cut(0), 5),
            (37, cut(0), 20),
            (38, cut(0), 40),
            (39, cut(1), 40),
            (40, cut(2), 40),
            (42, beside[i], 40),
            (43, coins, 40),
        ] {
            add(&mut world, at(x, y), m, n);
        }
    }
    world.submit(Command::PlaceFurniture {
        area: Area::single(at(37, 18)),
        furniture: Furniture::Workshop(WorkshopKind::Jeweler),
    });
    world.apply_pending();
    jewellery(&mut world);
    Sim::running(world)
}

fn jewellery(world: &mut World) {
    let metals = [material::SILVER, material::GOLD, material::SYLUVEL];
    let kinds = [ItemKind::PlainRing, ItemKind::PlainAmulet, ItemKind::Crown];
    for (i, kind) in kinds.into_iter().enumerate() {
        for (j, metal) in metals.into_iter().enumerate() {
            world.lay_item_for_tests(kind, metal, at(45 + i as i32, 11 + j as i32));
        }
    }
    for (x, metal, gem) in [
        (48, material::GOLD, material::RUBY),
        (49, material::SILVER, material::SAPPHIRE),
    ] {
        for (j, kind) in kinds.into_iter().enumerate() {
            let item = world.lay_item_for_tests(kind, metal, at(x, 11 + j as i32));
            world.set_gem_for_tests(item, material::cut_of(gem, 2), Quality::Plain);
        }
    }
    let things = [
        (ItemKind::Chair, material::WOOD),
        (ItemKind::Table, material::WOOD),
        (ItemKind::Bed, material::WOOD),
        (ItemKind::Coffin, material::WOOD),
        (ItemKind::Sword, material::STEEL_BAR),
        (ItemKind::Hammer, material::STEEL_BAR),
        (ItemKind::Spear, material::STEEL_BAR),
        (ItemKind::Shield, material::STEEL_BAR),
        (ItemKind::Helm, material::STEEL_BAR),
    ];
    for (i, (kind, made)) in things.into_iter().enumerate() {
        let x = 39 + i as i32;
        world.lay_item_for_tests(kind, made, at(x, 23));
        let set = world.lay_item_for_tests(kind, made, at(x, 24));
        world.set_gem_for_tests(
            set,
            material::cut_of(material::GEMS[i % 5], 1),
            Quality::Plain,
        );
    }
    let pieces = [
        Furniture::Chair,
        Furniture::Table,
        Furniture::Bed,
        Furniture::Coffin,
    ];
    for (i, piece) in pieces.into_iter().enumerate() {
        let x = 40 + 2 * i as i32;
        world.submit(Command::PlaceFurniture {
            area: Area::single(at(x, 20)),
            furniture: piece,
        });
        let gem = material::cut_of(material::GEMS[4 - i], 2);
        world.put_piece_for_tests(at(x + 1, 20), piece, material::WOOD, gem);
    }
    let magic = sim::Magic::from_tiers([3, 3, 3], 1);
    world.lay_magic_for_tests(ItemKind::MagicRing, magic, at(45, 14));
    world.lay_magic_for_tests(ItemKind::Amulet, magic, at(46, 14));
    let known: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
    for x in 45..48 {
        world.submit(Command::SpawnCitizen { at: at(x, 17) });
    }
    world.apply_pending();
    let all: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
    let new = all.into_iter().filter(|id| !known.contains(id));
    for (n, citizen) in new.enumerate() {
        world.seat_noble_for_tests(citizen);
        for (i, &kind) in kinds.iter().enumerate() {
            if n == 2 || n == i {
                let at = world.citizens().get(citizen).expect("here").pos;
                let item = world.lay_item_for_tests(kind, metals[(n + i) % 3], at);
                if n == 2 {
                    world.set_gem_for_tests(
                        item,
                        material::cut_of(material::GEMS[3 - i], 2),
                        Quality::Plain,
                    );
                }
                world.submit(Command::WearJewel { citizen, item });
            }
        }
        world.apply_pending();
    }
}

fn statues(world: &mut World) {
    let king = Likeness::Person(Folk::Men, Pose::Ruling);
    let statues = [
        (king, material::MARBLE, Some(material::RUBY)),
        (
            Likeness::Beast(BeastKind::Wyrm),
            material::GOLD,
            Some(material::SAPPHIRE),
        ),
        (
            Likeness::Fight(Folk::Dwarf, BeastKind::Giant),
            material::SILVER,
            Some(material::AMETHYST),
        ),
        (king, material::MARBLE, None),
    ];
    for (i, (shows, made, gem)) in statues.into_iter().enumerate() {
        let p = at(40 + i as i32, 18);
        world.put_statue_for_tests(p, made, shows, 2);
        let item = world.placed_items()[&p];
        if let Some(gem) = gem {
            world.set_gem_for_tests(item, material::cut_of(gem, 2), Quality::Plain);
        }
    }
    let item = world.lay_statue_for_tests(at(44, 18), material::STONE, king, 2);
    world.set_gem_for_tests(item, material::cut_of(material::GARNET, 2), Quality::Plain);
}

#[test]
#[ignore = "draws with the GPU to $JEWEL_OUT"]
fn pictures_of_jewels() {
    let dir = std::env::var("JEWEL_OUT").expect("JEWEL_OUT is a folder");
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
        ("flat-shop", false, at(37, 18), 0.25),
        ("flat-carried", false, at(35, 22), 0.35),
        ("flat-jewels", false, at(46, 14), 0.3),
        ("iso-jewels", true, at(46, 14), 0.3),
        ("flat-set", false, at(43, 22), 0.35),
        ("iso-set", true, at(43, 22), 0.35),
        ("flat-statues", false, at(42, 18), 0.25),
        ("iso-statues", true, at(42, 18), 0.25),
        ("iso-normal", true, at(39, 16), 1.0),
        ("iso-near", true, at(37, 13), 0.5),
        ("iso-shop", true, at(37, 18), 0.25),
        ("iso-carried", true, at(35, 22), 0.35),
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
        ("fp-all", at(38, 17), (38.0, 12.5), -0.5),
        ("fp-ruby", at(37, 15), (37.5, 14.2), -0.8),
        ("fp-side", at(41, 13), (38.0, 13.4), -0.5),
        ("fp-jewels", at(46, 16), (46.5, 13.0), -0.6),
        ("fp-worn", at(46, 20), (46.5, 17.5), -0.2),
        ("fp-set-jewels", at(48, 15), (49.0, 12.0), -0.6),
        ("fp-set-lying", at(41, 25), (42.0, 23.7), -0.75),
        ("fp-set-chair", at(41, 22), (41.3, 20.5), -0.4),
        ("fp-set-seat", at(43, 22), (41.3, 20.5), -0.35),
        ("fp-set-coffin", at(46, 22), (46.5, 20.5), -0.55),
        ("fp-set-statues", at(42, 20), (42.0, 18.5), -0.4),
        ("fp-shop", at(37, 20), (37.5, 18.5), -0.5),
        ("fp-carried", hauler.offset(1, 2, 0), spot(hauler), -0.25),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, pitch, &format!("{dir}/{name}.png"));
    }
}
