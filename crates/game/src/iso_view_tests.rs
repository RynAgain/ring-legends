//! What the iso view keeps between frames: how much work a change costs,
//! and that the picture it leaves is the one a fresh bake gives.

use super::*;
use crate::tests::test_view;
use bevy::mesh::VertexAttributeValues;
use bevy::window::PrimaryWindow;
use sim::{Area, Command, DigKind, DigOrder, Priority, Select};

/// An app holding only what `draw_iso` reads, looking at `at` through a
/// window of `screen` pixels.
fn iso_app(sim: Sim, z: i32, at: Pos, screen: (u32, u32)) -> App {
    let mut view = test_view();
    view.iso = true;
    view.z = z;
    let spot = tile_world(&view, sim.world.map(), at);
    let chunks = sim.world.map().size().0 / CHUNK;
    let mut app = App::new();
    app.insert_resource(sim)
        .insert_resource(view)
        .insert_resource(MapArt {
            art: Box::new(render::Baked::new()),
            chunks: Vec::new(),
            chunks_wide: chunks,
            cache: render::LevelCache::default(),
            drawn: None,
            turning: Turning::default(),
        })
        .init_resource::<IsoArt>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_systems(Update, draw_iso);
    app.world_mut().spawn((
        Window {
            resolution: screen.into(),
            ..default()
        },
        PrimaryWindow,
    ));
    app.world_mut().spawn((
        Transform::from_xyz(spot.x, spot.y, 0.0),
        Projection::Orthographic(OrthographicProjection::default_2d()),
        MainCamera,
    ));
    app
}

/// One frame, with the counts of that frame alone.
fn frame(app: &mut App) -> Stats {
    app.world_mut().resource_mut::<IsoArt>().stats = Stats::default();
    app.update();
    app.world().resource::<IsoArt>().stats
}

/// Frames until nothing is left to bring up, returning the layers looked
/// at, layers baked and levels marked over all of them.
fn settle(app: &mut App) -> (usize, usize, usize) {
    let mut sum = (0, 0, 0);
    for n in 0.. {
        let s = frame(app);
        sum = (sum.0 + s.looked, sum.1 + s.baked, sum.2 + s.marked);
        if n >= 64 && !app.world().resource::<IsoArt>().behind {
            break;
        }
        assert!(n < 4000, "still behind");
    }
    sum
}

fn send(app: &mut App, command: Command) {
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world.submit(command);
    sim.world.apply_pending();
}

/// The chunk levels the window shows now.
fn on_show(app: &mut App) -> Vec<Chunk> {
    let mut camera = app
        .world_mut()
        .query_filtered::<(&Transform, &Projection), With<MainCamera>>();
    let (t, p) = camera.single(app.world()).unwrap();
    let Projection::Orthographic(o) = p else {
        panic!("an orthographic camera");
    };
    let (c, scale) = (t.translation.truncate(), o.scale);
    let mut windows = app.world_mut().query::<&Window>();
    let half = windows.single(app.world()).unwrap().size() / 2.0 * scale;
    let screen = Some([c.x - half.x, c.y - half.y, c.x + half.x, c.y + half.y]);
    let view = app.world().resource::<View>();
    let size = app.world().resource::<Sim>().world.map().size();
    let frame = Frame::new(view.rot, (size.0, size.1));
    let mut out = Vec::new();
    for z in levels(view.z) {
        for cy in 0..size.1 / CHUNK {
            for cx in 0..size.0 / CHUNK {
                if on_screen(frame, (cx, cy), z, screen) {
                    out.push((cx, cy, z));
                }
            }
        }
    }
    out
}

/// Every quad of the layers on show: its corners, its shade and the pixels
/// it shows.
fn picture(app: &mut App) -> Vec<([i32; 5], [u32; 4], Vec<u8>)> {
    let shown = on_show(app);
    let ids: Vec<Entity> = {
        let art = app.world().resource::<IsoArt>();
        shown
            .iter()
            .filter_map(|k| art.layers.get(k).expect("no hole").quads.as_ref())
            .map(|q| q.0)
            .collect()
    };
    let world = app.world();
    let images = world.resource::<Assets<Image>>();
    let mut out = Vec::new();
    for e in ids {
        let mesh = world.resource::<Assets<Mesh>>();
        let mesh = mesh.get(&world.get::<Mesh2d>(e).unwrap().0).unwrap();
        let material = world.get::<MeshMaterial2d<ColorMaterial>>(e).unwrap();
        let material = world
            .resource::<Assets<ColorMaterial>>()
            .get(&material.0)
            .unwrap();
        let image = images.get(material.texture.as_ref().unwrap()).unwrap();
        let data = image.data.as_ref().unwrap();
        let (width, height) = (image.width(), image.height());
        let Some(VertexAttributeValues::Float32x3(at)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("uvs");
        };
        let c = material.color.to_srgba();
        for (at, uv) in at.chunks(4).zip(uv.chunks(4)) {
            let x = |u: f32| (u * width as f32).round() as usize;
            let y = |v: f32| (v * height as f32).round() as usize;
            let (l, r) = (x(uv[0][0]), x(uv[2][0]));
            let pixels: Vec<u8> = (y(uv[0][1])..y(uv[2][1]))
                .flat_map(|row| {
                    let row = row * width as usize;
                    data[(row + l) * 4..(row + r) * 4].iter().copied()
                })
                .collect();
            out.push((
                [
                    at[0][0] as i32,
                    at[0][1] as i32,
                    at[2][0] as i32,
                    at[2][1] as i32,
                    (at[0][2] * 1e6) as i32,
                ],
                [c.red, c.green, c.blue, c.alpha].map(f32::to_bits),
                pixels,
            ));
        }
    }
    out.sort_unstable();
    out
}

/// Meshes standing in the world, and layers held that have pieces.
fn meshes(app: &mut App) -> (usize, usize) {
    let mut q = app.world_mut().query_filtered::<(), With<IsoPiece>>();
    let spawned = q.iter(app.world()).count();
    let art = app.world().resource::<IsoArt>();
    (
        spawned,
        art.layers.values().filter(|b| b.pieces > 0).count(),
    )
}

/// The picture a bake from nothing gives of the same colony and view.
fn rebuilt(app: &mut App) -> Vec<([i32; 5], [u32; 4], Vec<u8>)> {
    app.world_mut().resource_mut::<View>().iso = false;
    app.update();
    app.world_mut().resource_mut::<View>().iso = true;
    settle(app);
    picture(app)
}

/// Settles, then holds what is kept against a fresh bake.
fn same_as_rebuilt(app: &mut App, what: &str) -> Vec<([i32; 5], [u32; 4], Vec<u8>)> {
    settle(app);
    let kept = picture(app);
    let z = app.world().resource::<View>().z;
    let held = &app.world().resource::<IsoArt>().layers;
    assert!(
        held.keys().all(|k| levels(z).contains(&k.2)),
        "{what}: layers held from outside the view's levels"
    );
    if let Some((_, tops)) = &app.world().resource::<IsoArt>().tops {
        let map = app.world().resource::<Sim>().world.map();
        assert!(*tops == iso::column_tops(map), "{what}: old column tops");
    }
    let (spawned, shown) = meshes(app);
    assert_eq!(spawned, shown, "{what}: a mesh left behind");
    let fresh = rebuilt(app);
    assert!(
        kept == fresh,
        "{what}: kept layers differ from a fresh bake"
    );
    kept
}

/// An open surface tile near the middle of a flat colony.
fn open_floor(sim: &Sim) -> Pos {
    let size = sim.world.map().size();
    (0..size.0)
        .map(|d| Pos::new(size.0 / 2 + d % 8, size.1 / 2 + d / 8, SURFACE))
        .find(|&p| {
            sim.world.map().walkable(p)
                && !sim.world.tree_parts().any(|(q, ..)| q == p)
                && !sim.world.plants().contains_key(&p)
        })
        .expect("open floor near the middle")
}

#[test]
fn goods_dropped_in_one_chunk_look_at_that_layer_alone() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (1920, 1080));
    let (looked, ..) = settle(&mut app);
    let held = app.world().resource::<IsoArt>().layers.len();
    assert_eq!(looked, held, "a first pass looks at every layer");
    let (spawned, shown) = meshes(&mut app);
    assert_eq!(spawned, shown, "one mesh to a layer, however many pieces");
    let art = app.world().resource::<IsoArt>();
    let pieces: usize = art.layers.values().map(|b| b.pieces).sum();
    assert!(pieces > 20 * spawned, "{pieces} pieces in {spawned} meshes");
    assert_eq!(settle(&mut app), (0, 0, 0), "a still view does nothing");
    send(
        &mut app,
        Command::AddGoods {
            at,
            material: sim::material::STONE,
            amount: 3,
        },
    );
    let first = frame(&mut app);
    assert_eq!(first.marked, STALE_LEVELS, "a few levels a pass");
    let (looked, baked, marked) = settle(&mut app);
    assert_eq!((first.looked + looked, first.baked + baked), (1, 1));
    let levels = app.world().resource::<IsoArt>().marks.len();
    assert_eq!(first.marked + marked, levels, "each level's marks once");
}

#[test]
fn marks_are_worked_out_again_after_ticks_that_move_no_version() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    settle(&mut app);
    for _ in 0..STALE_TICKS {
        app.world_mut().resource_mut::<Sim>().world.step();
    }
    let versions = {
        let sim = app.world().resource::<Sim>();
        let view = app.world().resource::<View>();
        (map_versions(sim, view), sim.world.commands_applied())
    };
    for level in app.world_mut().resource_mut::<IsoArt>().marks.values_mut() {
        level.versions = versions;
    }
    let (.., marked) = settle(&mut app);
    assert_eq!(marked, app.world().resource::<IsoArt>().marks.len());
}

#[test]
fn another_colony_is_drawn_from_nothing() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    let first = same_as_rebuilt(&mut app, "start");
    let era = app.world().resource::<Sim>().era;
    let mut next = new_sim(2, AREA);
    next.era = era + 1;
    app.insert_resource(next);
    let second = same_as_rebuilt(&mut app, "another colony");
    assert!(second != first, "another colony: nothing changed on screen");
    app.world_mut().resource_mut::<Sim>().era += 1;
    let (_, baked, _) = settle(&mut app);
    let held = app.world().resource::<IsoArt>().layers.len();
    assert_eq!(baked, held, "a loaded colony keeps no layer of the last");
}

#[test]
fn a_command_that_moves_no_version_still_has_the_marks_worked_out_again() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    settle(&mut app);
    let versions = |app: &App| {
        let (sim, view) = (
            app.world().resource::<Sim>(),
            app.world().resource::<View>(),
        );
        map_versions(sim, view)
    };
    let was = versions(&app);
    send(&mut app, Command::RemoveBurrow { burrow: 99 });
    assert_eq!(versions(&app), was);
    let (.., marked) = settle(&mut app);
    assert_eq!(marked, app.world().resource::<IsoArt>().marks.len());
}

#[test]
fn kept_layers_show_what_a_fresh_bake_would() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    let area = |p: Pos| Area::new(p, p);
    let mut last = same_as_rebuilt(&mut app, "start");
    let mut changed = |app: &mut App, what: &str| {
        let now = same_as_rebuilt(app, what);
        assert!(now != last, "{what}: nothing changed on screen");
        last = now;
    };
    send(&mut app, Command::AddBurrow);
    let burrow = *app
        .world()
        .resource::<Sim>()
        .world
        .burrows()
        .keys()
        .next()
        .unwrap();
    send(
        &mut app,
        Command::PaintBurrow {
            burrow,
            area: area(at),
            on: true,
        },
    );
    changed(&mut app, "a burrow painted while paused");
    send(
        &mut app,
        Command::PlaceFurniture {
            area: area(at.offset(1, 0, 0)),
            furniture: sim::Furniture::Table,
        },
    );
    changed(&mut app, "furniture");
    send(
        &mut app,
        Command::PlaceMechanism {
            area: area(at.offset(2, 0, 0)),
            kind: sim::MechKind::Lever,
        },
    );
    changed(&mut app, "a lever");
    send(
        &mut app,
        Command::PlaceMechanism {
            area: area(at.offset(3, 0, 0)),
            kind: sim::MechKind::Door,
        },
    );
    changed(&mut app, "a door");
    send(
        &mut app,
        Command::AddGoods {
            at: at.offset(0, 1, 0),
            material: sim::material::STONE,
            amount: 3,
        },
    );
    changed(&mut app, "goods");
    let under = at.offset(-1, 0, 0);
    send(
        &mut app,
        Command::Designate {
            area: area(under),
            order: DigOrder {
                kind: DigKind::Channel,
                priority: Priority::DEFAULT,
                select: Select::All,
                blueprint: false,
            },
        },
    );
    changed(&mut app, "a designation");
    send(&mut app, Command::SpawnCitizen { at });
    let was = app.world().resource::<Sim>().world.map().get(under);
    let mut ticks = 0;
    while app.world().resource::<Sim>().world.map().get(under) == was {
        app.world_mut().resource_mut::<Sim>().world.step();
        ticks += 1;
        assert!(ticks < 2000, "dug in time");
    }
    changed(&mut app, "dug out");
    app.world_mut().resource_mut::<View>().z = SURFACE - 1;
    changed(&mut app, "a level down");
    app.world_mut().resource_mut::<View>().z = SURFACE;
    changed(&mut app, "a level up");
    app.world_mut().resource_mut::<View>().rot = 1;
    changed(&mut app, "turned");
}

/// The coldest wet site of a small world, where snow falls soon.
fn cold_colony() -> Sim {
    let atlas = sim::Atlas::generate(5, 65);
    let at = (0..atlas.size * atlas.size)
        .map(|i| (i % atlas.size, i / atlas.size))
        .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.get(x, y).rain >= 40)
        .min_by_key(|&(x, y)| atlas.get(x, y).temperature)
        .expect("a wet site");
    let plan = founding::Plan::standard(&atlas.people, atlas.site_seed(at.0, at.1));
    crate::site_sim(&atlas, at, AREA, &plan)
}

#[test]
fn snow_starting_or_stopping_bakes_no_layer() {
    let mut sim = cold_colony();
    let mut ticks = 0;
    while sim.world.weather() != sim::Weather::Snow {
        sim.world.step();
        ticks += 1;
        assert!(ticks < 40 * sim::DAY_TICKS, "it snowed");
    }
    let at = sim.world.map().size();
    let at = sim.world.map().top(at.0 / 2, at.1 / 2).expect("ground");
    let mut app = iso_app(sim, at.z, at, (640, 360));
    settle(&mut app);
    let white = picture(&mut app);
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    let mut map = world.world_map().clone();
    map.climate = None;
    world.set_world_map(map);
    assert_eq!(world.weather(), sim::Weather::Clear);
    assert_eq!(settle(&mut app), (0, 0, 0));
    assert!(picture(&mut app) == white);
}

#[test]
fn a_jump_or_a_fast_pan_leaves_no_holes_and_the_cache_stays_bounded() {
    let sim = new_sim(1, 8);
    let at = Pos::new(8, 8, SURFACE);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    settle(&mut app);
    let start: Vec<Chunk> = on_show(&mut app);
    let all = app.world().resource::<Sim>().world.map().size();
    let all = (all.0 / CHUNK * (all.1 / CHUNK)) as usize * levels(SURFACE).count();
    let step = |app: &mut App, by: Vec2| {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Transform, With<MainCamera>>();
        q.single_mut(app.world_mut()).unwrap().translation += by.extend(0.0);
        let was: Vec<Chunk> = app
            .world()
            .resource::<IsoArt>()
            .layers
            .keys()
            .copied()
            .collect();
        frame(app);
        let shown = on_show(app);
        let art = app.world().resource::<IsoArt>();
        let early = art
            .layers
            .keys()
            .filter(|k| !was.contains(k) && !shown.contains(k))
            .count();
        assert!(early <= AHEAD_BAKES, "{early} baked ahead in one pass");
        assert!(
            shown.iter().all(|k| art.layers.contains_key(k)),
            "a hole on screen"
        );
        assert!(art.layers.len() < all / 2, "{} layers", art.layers.len());
    };
    let view = app.world().resource::<View>();
    let far = tile_world(
        view,
        app.world().resource::<Sim>().world.map(),
        Pos::new(120, 120, SURFACE),
    );
    let near = tile_world(view, app.world().resource::<Sim>().world.map(), at);
    let by = (far - near) / 8.0;
    for _ in 0..8 {
        step(&mut app, by);
    }
    {
        let art = app.world().resource::<IsoArt>();
        assert!(start.iter().any(|k| !art.layers.contains_key(k)), "dropped");
    }
    same_as_rebuilt(&mut app, "after a fast pan");
    step(&mut app, near - far);
    let jumped = picture(&mut app);
    assert!(
        jumped == rebuilt(&mut app),
        "a jump shows a fresh bake at once"
    );
}

#[test]
fn a_quad_shows_its_art_unscaled_and_writes_depth_the_camera_can_tell_apart() {
    let sim = new_sim(1, AREA);
    let at = open_floor(&sim);
    let mut app = iso_app(sim, SURFACE, at, (640, 360));
    app.add_systems(Update, iso_camera);
    settle(&mut app);
    let mut camera = app
        .world_mut()
        .query_filtered::<&Projection, With<MainCamera>>();
    let Projection::Orthographic(o) = camera.single(app.world()).unwrap() else {
        panic!("an orthographic camera");
    };
    assert_eq!((o.near, o.far), (-DEPTH_RANGE, DEPTH_RANGE));
    let world = app.world();
    let materials = world.resource::<Assets<ColorMaterial>>();
    assert!(
        materials
            .iter()
            .all(|(_, m)| m.alpha_mode == AlphaMode2d::Mask(0.5)),
        "a blended quad writes no depth"
    );
    let quads = picture(&mut app);
    assert!(!quads.is_empty());
    for ([x0, y1, x1, y0, _], _, pixels) in quads {
        assert!(x1 > x0 && y1 > y0, "a quad faces the camera");
        assert_eq!(pixels.len() as i32, (x1 - x0) * (y1 - y0) * 4);
    }
}

#[test]
fn waves_bake_no_layer_and_move_only_where_there_is_water() {
    use crate::rain::Rain;
    use crate::water::Survey;
    use bevy::render::storage::ShaderBuffer;
    let map = crate::water::tests::ground(|x, _| x >= 40);
    let mut sim = Sim::running(World::new(map));
    sim.paused = false;
    let at = Pos::new(32, 32, SURFACE);
    let mut app = iso_app(sim, at.z, at, (3200, 2000));
    app.init_resource::<Survey>()
        .init_resource::<Rain>()
        .init_resource::<Assets<ShaderBuffer>>()
        .init_resource::<Assets<Above>>()
        .add_systems(
            Update,
            (crate::rain::pass, crate::water::survey)
                .chain()
                .before(draw_iso),
        );
    settle(&mut app);
    let clock = |app: &App| {
        let all = app.world().resource::<Assets<ShaderBuffer>>();
        app.world().resource::<Survey>().told(all)
    };
    let before = clock(&app);
    for _ in 0..5 {
        app.world_mut().resource_mut::<Sim>().world.step();
        assert_eq!(frame(&mut app).baked, 0);
    }
    assert_ne!(clock(&app), before);
    let art = app.world().resource::<IsoArt>();
    let mut moving = 0;
    for (&(cx, _, z), layer) in &art.layers {
        let Some((_, look)) = &layer.quads else {
            continue;
        };
        // The open water begins in the third chunk.
        let wet = z == SURFACE && (cx + 1) * CHUNK > 40;
        assert_eq!(matches!(look, Look::Water(_)), wet, "{cx} on {z}");
        moving += usize::from(wet);
    }
    assert!(moving > 0);
}

/// Plays on to deep winter with nothing else changed.
fn snow_in(app: &mut App) {
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world = crate::land_shots::later(&sim, crate::land_shots::DEEP_WINTER).world;
}

#[test]
fn iso_layers_follow_the_year_over_some_frames() {
    let at = Pos::new(30, 31, SURFACE);
    let yard = crate::rain::tests::yard;
    let mut app = iso_app(yard(), SURFACE, at, (1280, 720));
    settle(&mut app);
    let summer = picture(&mut app);
    snow_in(&mut app);
    while app.world().resource::<IsoArt>().year.cover == 0 {
        frame(&mut app);
    }
    settle(&mut app);
    let winter = picture(&mut app);
    assert!(summer != winter);
    let mut fresh = iso_app(yard(), SURFACE, at, (1280, 720));
    snow_in(&mut fresh);
    settle(&mut fresh);
    assert!(picture(&mut fresh) == winter);
}

/// The flat map alone, drawing into pictures it was given.
fn flat_app(sim: Sim, z: i32) -> App {
    let mut view = test_view();
    (view.iso, view.z) = (false, z);
    let mut app = App::new();
    let (chunks, art) = (sim.world.map().size().0 / CHUNK, render::Baked::new());
    let side = (CHUNK * render::Art::px(&art)) as u32;
    let mut images = Assets::<Image>::default();
    let blank = Image::new_fill(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0; 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    app.insert_resource(MapArt {
        art: Box::new(art),
        chunks: (0..chunks * chunks)
            .map(|_| images.add(blank.clone()))
            .collect(),
        chunks_wide: chunks,
        cache: render::LevelCache::default(),
        drawn: None,
        turning: Turning::default(),
    });
    app.insert_resource(sim)
        .insert_resource(view)
        .insert_resource(images)
        .add_systems(Update, draw_map);
    app
}

fn flat_picture(app: &App) -> Vec<Vec<u8>> {
    let (art, images) = (
        app.world().resource::<MapArt>(),
        app.world().resource::<Assets<Image>>(),
    );
    let data = |h| images.get(h).and_then(|i: &Image| i.data.clone());
    art.chunks.iter().map(|h| data(h).expect("drawn")).collect()
}

#[test]
fn the_flat_map_follows_the_year_over_some_frames() {
    let yard = crate::rain::tests::yard;
    let mut app = flat_app(yard(), SURFACE);
    app.update();
    let summer = flat_picture(&app);
    app.update();
    assert!(flat_picture(&app) == summer);
    snow_in(&mut app);
    let mut frames = 0;
    while app.world().resource::<MapArt>().turning.behind() {
        app.update();
        frames += 1;
    }
    assert!(frames > 1);
    let mut fresh = flat_app(yard(), SURFACE);
    snow_in(&mut fresh);
    fresh.update();
    let winter = flat_picture(&app);
    assert!(winter != summer && winter == flat_picture(&fresh));
}
