//! Pictures of dry and wet books on the floor, in a stack, in a box and in
//! a bookcase, for looking at by hand: `cargo test -p game --bin
//! ring-legends -- --ignored fps::book_shots`. Pictures go to `$BOOKS_OUT`.

use super::shots::{Walk, shoot};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use sim::{
    Area, Command, DebugAction, Folk, Furniture, Knowledge, Medium, Pos, Shape, Tile, World,
    material,
};

const Z: i32 = SURFACE - 3;

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall with books in two rows: dry ones, and below them the same after a
/// flood, one of them still under.
fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(48, 23)).positions() {
        for p in [p.down(), p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(47, 22)).positions() {
        // A wall keeps the flood from the dry half.
        let shape = if p.y == 15 { Shape::Wall } else { Shape::Floor };
        map.set(p, Tile::new(material::STONE, shape).with_revealed(true));
    }
    let mut world = World::new(map);
    world.set_migration(false);
    for y in [12, 18] {
        world.submit(Command::PlaceFurniture {
            area: Area::single(at(40, y)),
            furniture: Furniture::Bookcase,
        });
    }
    world.apply_pending();
    for y in [12, 18] {
        for (x, n) in [(34, 1), (37, 3), (40, 2)] {
            for _ in 0..n {
                let words = vec![Knowledge::Lore(0)];
                world.write_book(
                    at(x, y),
                    "Notes".into(),
                    None,
                    Medium::Codex,
                    Folk::Men,
                    words,
                );
            }
        }
        world.write_book(
            at(43, y),
            "Notes".into(),
            None,
            Medium::Codex,
            Folk::Men,
            vec![Knowledge::Lore(0)],
        );
    }
    let pour = |area, on| Command::Debug(DebugAction::Water { area, on });
    let flooded = Area::new(at(30, 16), at(47, 22));
    world.submit(pour(flooded, true));
    while world.tick() < 20 {
        world.step();
    }
    world.submit(pour(flooded, false));
    world.submit(pour(Area::single(at(43, 18)), true));
    world.submit(Command::SpawnCitizen { at: at(33, 21) });
    world.apply_pending();
    Sim::running(world)
}

#[test]
#[ignore = "draws with the GPU to $BOOKS_OUT"]
fn pictures_of_books() {
    let dir = std::env::var("BOOKS_OUT").expect("BOOKS_OUT is a folder");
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
    for (name, iso, zoom) in [
        ("flat-normal", false, 1.0),
        ("flat-near", false, 0.3),
        ("iso-normal", true, 1.0),
        ("iso-near", true, 0.35),
    ] {
        let mut view = walk.app.world_mut().resource_mut::<View>();
        (view.z, view.iso) = (Z, iso);
        for _ in 0..3 {
            walk.app.update();
        }
        let mut view = walk.app.world_mut().resource_mut::<View>();
        view.look_at = Some(at(39, 15));
        view.zoom_request = Some(zoom);
        for _ in 0..20 {
            walk.app.update();
        }
        let target = walk.target.clone();
        shoot(&mut walk.app, target, &format!("{dir}/{name}.png"));
    }
    walk.app.world_mut().resource_mut::<View>().iso = false;
    walk.enter();
    for (name, from, to) in [
        ("fp-dry", at(37, 14), (37.5, 12.0)),
        ("fp-wet", at(37, 20), (37.5, 18.0)),
        ("fp-wet-shelf", at(42, 20), (42.0, 18.0)),
    ] {
        let to = Vec2::new(to.0, to.1);
        walk.picture(from, to, -0.5, &format!("{dir}/{name}.png"));
    }
}

/// A librarian with a copy in work, two loose books and one in water.
fn staff(world: &mut World) {
    use sim::material::{BINDING, INK, PAPER};
    let folk = world.people().adults_at(sim::Home::Town(1));
    for (i, &person) in folk.iter().take(14).enumerate() {
        world.submit(Command::SpawnPerson {
            at: at(32 + i as i32, 17),
            person,
        });
    }
    world.apply_pending();
    let (citizen, _) = world.citizens().iter().last().expect("one");
    world.submit(Command::Appoint {
        post: sim::Post::Librarian,
        citizen,
    });
    let bench = Furniture::Workshop(sim::WorkshopKind::Scriptorium);
    world.submit(Command::PlaceFurniture {
        area: Area::single(at(42, 19)),
        furniture: bench,
    });
    for (x, material) in [(44, PAPER), (45, INK), (46, BINDING)] {
        world.submit(Command::AddGoods {
            at: at(x, 20),
            material,
            amount: 20,
        });
    }
    world.apply_pending();
    let (medium, folk) = (Medium::Codex, Folk::Men);
    let title = "The Deeds of Ash-Gate";
    let tells = vec![Knowledge::History(0)];
    world.write_book(at(33, 12), title.into(), Some(1), medium, folk, tells);
    for _ in 0..200 {
        if world.library_waits().order.is_none() {
            world.step();
        }
    }
    assert!(world.library_waits().order.is_some(), "a copy in work");
    let area = Area::single(at(31, 21));
    world.submit(Command::Debug(DebugAction::Water { area, on: true }));
    world.apply_pending();
    for (x, y) in [(31, 20), (32, 20), (31, 21)] {
        world.write_book(at(x, y), "Songs".into(), None, medium, folk, Vec::new());
    }
}

const MEMOIR: &str = "My Years at Ash-Gate";

/// A memoir on the shelf, by one with parents, a partner and children.
fn memoir(world: &mut World) {
    use sim::{Fact, Home, OwnForm, Tie, Voice, Word};
    let people = world.people();
    let year = people.year;
    let adults = people.adults_at(Home::Town(1));
    let old = |&&p: &&u32| {
        let p = people.get(p);
        p.partner.is_some() && p.mother.is_some() && p.age(year) > 45
    };
    let &me = adults.iter().find(old).expect("one with kin");
    let who = people.get(me);
    let first = |fact| Knowledge::Own(fact);
    let mut tells = vec![
        first(Fact::Opens {
            form: OwnForm::Memoir,
            voice: Voice::Warm,
            roll: 0x4d200,
            year,
            age: who.age(year),
            fort: Word::new("Ash-Gate"),
            to: None,
        }),
        first(Fact::Born {
            year: who.born,
            at: Home::Town(1),
            mother: who.mother,
            father: who.father,
        }),
    ];
    let partner = who.partner.expect("married");
    tells.push(first(Fact::Married { who: partner }));
    for child in people.children(me).take(2) {
        let year = people.get(child).born;
        tells.push(first(Fact::Child { who: child, year }));
    }
    tells.extend([
        first(Fact::Came {
            year: year - 9,
            from: Home::Town(1),
            first: false,
        }),
        first(Fact::Lost {
            who: who.mother.expect("a mother"),
            tie: Tie::Parent,
            year: year - 6,
            age: 71,
            cause: Some(sim::DeathCause::OldAge),
        }),
        first(Fact::Raid {
            from: 2,
            year: year - 4,
            count: 14,
            siege: false,
        }),
        first(Fact::Skill {
            labor: 0,
            level: 12,
            best: false,
        }),
        first(Fact::Closes),
    ]);
    let (medium, folk) = (Medium::Codex, who.folk);
    world.write_book(at(33, 12), MEMOIR.into(), Some(me), medium, folk, tells);
}

/// A hall with a library of many books by several writers.
fn library() -> (Sim, sim::ZoneId) {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(30, 10), at(47, 22)).positions() {
        map.set(
            p,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
    }
    let mut world = World::new(map);
    world.set_migration(false);
    let atlas = sim::Atlas::generate(5, 65);
    world.set_people(atlas.people.clone());
    world.set_world_map(sim::WorldMap::new(&atlas, crate::site::start(&atlas)));
    let cases: Vec<Pos> = (0..6).map(|i| at(33 + 2 * i, 12)).collect();
    for &p in &cases {
        world.submit(Command::PlaceFurniture {
            area: Area::single(p),
            furniture: Furniture::Bookcase,
        });
    }
    let area = Area::new(at(32, 11), at(45, 15));
    world.submit(Command::SetZone {
        area,
        zone: Some(sim::ZoneKind::Library),
    });
    world.submit(Command::SpawnCitizen { at: at(36, 18) });
    world.apply_pending();
    let titles = [
        "Notes",
        "On Mining",
        "The Fall of Ash-Gate and What Came After",
        "A Short Account of the Long Winter at Hollow Ford",
        "Songs",
    ];
    let tells = [
        vec![Knowledge::Lore(0)],
        vec![Knowledge::Arcane(3)],
        Vec::new(),
        vec![Knowledge::Belief(0)],
    ];
    for i in 0..64usize {
        world.write_book(
            cases[i / 10 % cases.len()],
            titles[i % titles.len()].into(),
            (i % 3 > 0).then_some(i as u32 % 9),
            [Medium::Codex, Medium::Scroll, Medium::Slab][i % 3],
            [Folk::Men, Folk::Elf][usize::from(i % 7 == 0)],
            tells[i % tells.len()].clone(),
        );
    }
    memoir(&mut world);
    staff(&mut world);
    let all: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
    assert!(all.into_iter().any(|id| world.start_wish(id)), "one wishes");
    let (zone, _) = world.zone_at(at(33, 12)).expect("a library");
    (Sim::running(world), zone)
}

#[test]
#[ignore = "draws with the GPU to $BOOKS_OUT"]
fn pictures_of_the_library_page() {
    let dir = std::env::var("BOOKS_OUT").expect("BOOKS_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    for (w, h, scale) in [(1280, 720, 100), (1280, 720, 150), (1600, 900, 125)] {
        let (sim, zone) = library();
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
        view.look_at = Some(at(38, 15));
        view.site_page = Some(crate::hud::SitePage::Library(zone));
        for _ in 0..20 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/page-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
        let book = walk.sim().world.items().iter().filter_map(|(_, i)| i.book);
        let book = book.max().expect("a book");
        walk.app.world_mut().resource_mut::<View>().site_page =
            Some(crate::hud::SitePage::Book(book));
        for _ in 0..10 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/book-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
        let lore = &walk.sim().world.people().lore;
        let titled = |b: &sim::Book| b.title == MEMOIR;
        let memoir = lore.books.iter().position(titled).expect("a memoir") as u32;
        walk.app.world_mut().resource_mut::<View>().site_page =
            Some(crate::hud::SitePage::Book(memoir));
        for _ in 0..10 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/memoir-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
    }
}

#[test]
#[ignore = "draws with the GPU to $BOOKS_OUT"]
fn pictures_of_the_posts_page() {
    let dir = std::env::var("BOOKS_OUT").expect("BOOKS_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    for (w, h, scale) in [(1280, 720, 100), (1280, 720, 150), (1600, 900, 125)] {
        let (sim, _) = library();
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
        view.look_at = Some(at(38, 15));
        view.act(crate::action::Action::Panel(crate::action::Panel::Posts));
        view.act(crate::action::Action::PickPost(sim::Post::Librarian));
        for _ in 0..10 {
            walk.app.update();
        }
        let world = walk.app.world_mut();
        for mut list in world.query::<&mut crate::scroll::Scroll>().iter_mut(world) {
            list.bar.move_to(110.0);
        }
        for _ in 0..10 {
            walk.app.update();
        }
        let target = walk.target.clone();
        let name = format!("{dir}/posts-{w}x{h}-{scale}.png");
        shoot(&mut walk.app, target, &name);
    }
}
