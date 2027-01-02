//! Pictures drawn with no window, for looking at by hand:
//! `cargo test -p game --bin ring-legends -- --ignored fps::shots`.

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::RenderTarget;
use bevy::input::ButtonState;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::atlas::Atlas;
use super::mesh;
use super::mesh::Layer;
use super::scene::{Grid, Kind, LEVEL};
use super::view::{Door, Session, bevy_mesh};
use super::walk::Eye;
use sim::{Command, Deed, DigKind, Pos};

fn out() -> PathBuf {
    let home = std::env::var_os("HOME").expect("home");
    PathBuf::from(home).join(".aki/reports/ring-legends-first-person")
}

#[derive(Resource, Default)]
struct Taken(bool);

fn headless() -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_once())
    .init_resource::<Taken>();
    app.finish();
    app.cleanup();
    app
}

/// Draws what the camera sees into `name`.
pub(crate) fn shoot(app: &mut App, target: Handle<Image>, name: &str) {
    let path = out().join(name);
    let _ = std::fs::remove_file(&path);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().resource_mut::<Taken>().0 = false;
    app.world_mut()
        .spawn(Screenshot::image(target))
        .observe(save_to_disk(path.clone()))
        .observe(|_: On<ScreenshotCaptured>, mut taken: ResMut<Taken>| taken.0 = true);
    for _ in 0..200 {
        app.update();
        if app.world().resource::<Taken>().0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.world().resource::<Taken>().0, "no picture for {name}");
}

#[test]
#[ignore = "draws with the GPU"]
fn a_box_and_a_sprite_draw_without_a_window() {
    let mut app = headless();
    let world = app.world_mut();
    let target = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            640,
            360,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let cube = world
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(1.0, 1.0, 1.0));
    let quad = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(0.6, 1.0));
    let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
    let red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.8, 0.2, 0.2),
        unlit: true,
        ..default()
    });
    let green = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.8, 0.2),
        unlit: true,
        ..default()
    });
    world.spawn((
        Mesh3d(cube),
        MeshMaterial3d(red),
        Transform::from_xyz(-0.8, 0.0, 0.0),
    ));
    world.spawn((
        Mesh3d(quad),
        MeshMaterial3d(green),
        Transform::from_xyz(0.8, 0.0, 0.0),
    ));
    world.spawn((
        Camera3d::default(),
        RenderTarget::Image(target.clone().into()),
        Transform::from_xyz(0.0, 1.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    shoot(&mut app, target, "probe.png");
}

fn mat() -> sim::World {
    let home = std::env::var_os("HOME").expect("home");
    let path = PathBuf::from(home).join(".aki/tmp/rl-loop/spot/mat.rlsave");
    let bytes = std::fs::read(path).expect("mat.rlsave reads");
    sim::World::load_bytes(&bytes).expect("mat.rlsave loads")
}

#[test]
#[ignore = "counts on a saved fort"]
fn pictures_a_saved_fort_asks_for() {
    println!("{} pictures", build(&grid(&mat())));
}

#[test]
#[ignore = "timing on a saved fort"]
fn level_decor_over_every_level() {
    let world = mat();
    let map = world.map();
    let (sx, sy, sz) = map.size();
    let seen: Vec<i32> = (0..sz)
        .filter(|&z| {
            (0..sy).any(|y| {
                (0..sx).any(|x| {
                    map.get(sim::Pos::new(x, y, z))
                        .is_some_and(|t| t.revealed())
                })
            })
        })
        .collect();
    for _ in 0..3 {
        let start = std::time::Instant::now();
        let mut worst = std::time::Duration::ZERO;
        for &z in &seen {
            let one = std::time::Instant::now();
            std::hint::black_box(crate::systems::level_decor(&world, z, false));
            worst = worst.max(one.elapsed());
        }
        println!(
            "size {sx}x{sy}x{sz}, {} levels seen, {} citizens: all {:?}, worst level {worst:?}",
            seen.len(),
            world.citizens().iter().count(),
            start.elapsed()
        );
    }
}

pub(crate) const W: u32 = 1280;
pub(crate) const H: u32 = 720;

/// The real game, windowless, on the saved fort and looking through the
/// eyes of its first adult into a picture.
pub(crate) struct Walk {
    pub(crate) app: App,
    pub(crate) target: Handle<Image>,
}

impl Walk {
    /// `waits` holds a frame until its shaders are ready, so that a picture
    /// is whole; the game does not.
    fn new(waits: bool) -> Walk {
        Walk::on(crate::Sim::running(mat()), waits)
    }

    pub(crate) fn on(sim: crate::Sim, waits: bool) -> Walk {
        Walk::sized(sim, waits, None)
    }

    /// With `window` the panels lay themselves out as in a window of that
    /// size; none is opened.
    pub(crate) fn sized(mut sim: crate::Sim, waits: bool, window: Option<(u32, u32)>) -> Walk {
        let (w, h) = window.unwrap_or((W, H));
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: window.map(|size| Window {
                        resolution: size.into(),
                        ..default()
                    }),
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: waits,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_once())
        .init_resource::<Taken>()
        .insert_state(crate::Screen::Playing)
        .add_plugins(crate::game);
        sim.paused = true;
        app.insert_resource(sim);
        app.finish();
        app.cleanup();
        let target =
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::new_target_texture(
                    w,
                    h,
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    None,
                ));
        for _ in 0..5 {
            app.update();
        }
        Walk { app, target }
    }

    pub(crate) fn sim(&self) -> &crate::Sim {
        self.app.world().resource::<crate::Sim>()
    }

    pub(super) fn session(&mut self) -> Mut<'_, Session> {
        self.app.world_mut().resource_mut::<Session>()
    }

    /// Goes in and waits for every level and chunk; returns each frame's
    /// time.
    pub(crate) fn enter(&mut self) -> Vec<Duration> {
        let adult = crate::view::View::adults(&self.sim().world)[0];
        self.enter_as(adult)
    }

    pub(crate) fn enter_as(&mut self, who: sim::CitizenId) -> Vec<Duration> {
        self.app
            .world_mut()
            .resource_mut::<crate::view::View>()
            .first_person = Some(who);
        let mut frames = Vec::new();
        loop {
            let start = Instant::now();
            self.app.update();
            frames.push(start.elapsed());
            if frames.len() == 1 {
                let camera = self.session().camera;
                self.app
                    .world_mut()
                    .entity_mut(camera)
                    .insert(RenderTarget::Image(self.target.clone().into()))
                    // Makes Bevy measure the new target.
                    .get_mut::<Projection>()
                    .expect("a projection")
                    .set_changed();
            }
            let s = self.session();
            if s.shown && s.unread.is_empty() && s.dirty.is_empty() && s.aging.is_empty() {
                return frames;
            }
        }
    }

    /// Runs the fort until the tick is `of_day` within the day.
    pub(super) fn hour(&mut self, of_day: u64) {
        let mut sim = self.app.world_mut().resource_mut::<crate::Sim>();
        loop {
            sim.world.step();
            if sim.world.tick() % sim::DAY_TICKS == of_day {
                return;
            }
        }
    }

    pub(crate) fn stand(&mut self, at: Pos, toward: Vec2, pitch: f32) {
        let mut s = self.session();
        s.eye = Eye::at(at);
        let d = toward - Vec2::new(s.eye.x, s.eye.y);
        s.yaw = (-d.x).atan2(-d.y);
        s.pitch = pitch;
    }

    pub(crate) fn picture(&mut self, at: Pos, toward: Vec2, pitch: f32, name: &str) {
        self.stand(at, toward, pitch);
        // Sprites finish their glides and doors their sliding.
        for _ in 0..40 {
            self.app.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        shoot(&mut self.app, self.target.clone(), name);
        println!("{name}: eye {at:?} toward {toward}");
    }
}

fn middle(p: Pos) -> Vec2 {
    Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5)
}

fn places(grid: &Grid) -> impl Iterator<Item = Pos> + '_ {
    let (sx, sy, sz) = grid.size;
    (0..sz)
        .flat_map(move |z| (0..sy).flat_map(move |y| (0..sx).map(move |x| Pos::new(x, y, z))))
        .filter(|&p| grid.walkable(p))
}

/// How many tiles running one way from `p` can be walked.
fn run(grid: &Grid, p: Pos, (dx, dy): (i32, i32)) -> i32 {
    (1..20)
        .take_while(|&n| grid.walkable(p.offset(dx * n, dy * n, 0)))
        .count() as i32
}

const WAYS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn ahead(p: Pos, (dx, dy): (i32, i32), n: i32) -> Vec2 {
    middle(p.offset(dx * n, dy * n, 0))
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_the_saved_fort() {
    let mut walk = Walk::new(true);
    walk.hour(sim::DAY_TICKS / 2);
    walk.enter();
    let grid = walk.session().grid.clone();
    let roofed = |p: Pos| !grid.cell(p).sky;
    let things = |p: Pos, r: i32, of: &dyn Fn(sim::Pos) -> bool| {
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| of(p.offset(dx, dy, 0)))
            .count()
    };

    // A hall: roofed, wide and with something in it. Looked at from a side.
    let hall = places(&grid)
        .filter(|&p| roofed(p))
        .max_by_key(|&p| {
            let room = things(p, 4, &|q| grid.walkable(q));
            let fitted = things(p, 4, &|q| grid.cell(q).things.piece.is_some());
            room + 2 * fitted.min(20)
        })
        .expect("a hall");
    let way = WAYS
        .into_iter()
        .max_by_key(|&w| run(&grid, hall, w))
        .expect("four ways");
    let back = (run(&grid, hall, (-way.0, -way.1))).min(4);
    let from = hall.offset(-way.0 * back, -way.1 * back, 0);
    walk.picture(from, ahead(from, way, 5), -0.2, "hall.png");

    // A corridor: walls close on both sides for a long way.
    let narrow = |p: Pos, (dx, dy): (i32, i32)| {
        (0..14)
            .take_while(|&n| {
                let q = p.offset(dx * n, dy * n, 0);
                grid.walkable(q)
                    && roofed(q)
                    && grid.cell(q.offset(dy, dx, 0)).solid()
                    && grid.cell(q.offset(-dy, -dx, 0)).solid()
            })
            .count()
    };
    let (from, way) = places(&grid)
        .flat_map(|p| WAYS.map(|w| (p, w)))
        .max_by_key(|&(p, w)| narrow(p, w))
        .expect("a corridor");
    walk.picture(from, ahead(from, way, 5), -0.05, "corridor.png");

    // An open door. No door of the save stands in a doorway, so one is
    // hung across the corridor for this picture and taken down again.
    let at = from.offset(way.0 * 2, way.1 * 2, 0);
    let door = {
        let world = walk.app.world_mut();
        let slab = world.resource_scope(|_, mut s: Mut<Session>| {
            let s = &mut *s;
            mesh::door(&mut s.atlas, &s.grid, at)
        });
        let mesh = world.resource_mut::<Assets<Mesh>>().add(bevy_mesh(slab));
        let s = world.resource::<Session>();
        let material = s.materials[Layer::Indoor as usize].clone();
        let jamb = mesh::jamb(&s.grid, at);
        let place = Transform::from_xyz(at.x as f32 + 0.5, at.z as f32 * LEVEL, at.y as f32 + 0.5);
        world
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                place,
                Door(at, jamb),
            ))
            .id()
    };
    let near = from.offset(way.0, way.1, 0);
    walk.picture(near, ahead(near, way, 3), -0.1, "door_open.png");
    walk.app.world_mut().despawn(door);

    // A stair, from two tiles off.
    let stair = places(&grid)
        .filter(|&p| grid.cell(p).kind == Kind::Stair && grid.cell(p.up()).kind == Kind::Stair)
        .flat_map(|p| WAYS.map(|w| (p, w)))
        .max_by_key(|&(p, w)| {
            // A stairwell standing alone, seen from a little way off.
            let beside = WAYS
                .iter()
                .filter(|w| grid.cell(p.offset(w.0, w.1, 0)).kind == Kind::Stair)
                .count();
            (run(&grid, p, w).min(3), 4 - beside, roofed(p))
        });
    if let Some((p, way)) = stair {
        let back = run(&grid, p, way).min(2);
        walk.picture(
            p.offset(way.0 * back, way.1 * back, 0),
            middle(p),
            -0.1,
            "stair.png",
        );
    }

    // Open ground with trees ahead.
    let wooded = |p: Pos, w: (i32, i32)| {
        let spot = p.offset(w.0 * 6, w.1 * 6, 0);
        let clear = (0..4)
            .take_while(|&n| {
                grid.cell(p.offset(w.0 * n, w.1 * n, 0))
                    .things
                    .tree
                    .is_none()
            })
            .count();
        things(spot, 4, &|q| grid.cell(q).things.tree.is_some()).min(14)
            + run(&grid, p, w).min(5) as usize
            + 10 * clear
    };
    let (ground, way) = places(&grid)
        .filter(|&p| grid.cell(p).sky && grid.cell(p).things.tree.is_none())
        .flat_map(|p| WAYS.map(|w| (p, w)))
        .max_by_key(|&(p, w)| wooded(p, w))
        .expect("open ground");
    walk.picture(ground, ahead(ground, way, 6), 0.05, "trees_day.png");
    walk.hour(0);
    walk.picture(ground, ahead(ground, way, 6), 0.05, "trees_darkest.png");
    walk.hour(sim::DAY_TICKS / 6);
    walk.picture(ground, ahead(ground, way, 6), 0.05, "trees_dusk.png");

    // Loose things under the sky at midnight. The save has none, so some
    // are laid on the open ground a little before it, on this copy.
    walk.hour(sim::DAY_TICKS - 12);
    {
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        for (i, kind) in [
            sim::ItemKind::Chair,
            sim::ItemKind::Barrel,
            sim::ItemKind::Pick,
        ]
        .into_iter()
        .enumerate()
        {
            for aside in [-1, 0, 1] {
                let n = 2 + i as i32;
                let at = ground.offset(way.0 * n - way.1 * aside, way.1 * n + way.0 * aside, 0);
                sim.world.submit(sim::Command::AddItem {
                    at,
                    kind,
                    material: sim::material::WOOD,
                });
            }
        }
        sim.world.step();
    }
    walk.hour(0);
    walk.picture(ground, ahead(ground, way, 3), -0.4, "items_darkest.png");
    walk.hour(sim::DAY_TICKS / 2);
    walk.picture(ground, ahead(ground, way, 3), -0.4, "items_day.png");

    // The thickest roofed crowd of the next few days.
    let mut best = (0, 0, Pos::new(0, 0, 0));
    let mut probe = mat();
    for tick in 0..1500u32 {
        probe.step();
        if tick % 25 != 0 {
            continue;
        }
        let at: Vec<Pos> = probe.citizens().iter().map(|(_, c)| c.pos).collect();
        for &p in &at {
            let n = at
                .iter()
                .filter(|q| q.z == p.z && (q.x - p.x).abs() <= 3 && (q.y - p.y).abs() <= 3)
                .count();
            if n > best.0 && roofed(p) && grid.walkable(p) {
                best = (n, tick, p);
            }
        }
    }
    let (n, tick, centre) = best;
    println!("crowd of {n} at {centre:?} after {tick} ticks");
    {
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        sim.world = mat();
        for _ in 0..=tick {
            sim.world.step();
        }
    }
    let way = WAYS
        .into_iter()
        .max_by_key(|&w| run(&grid, centre, w).min(4))
        .expect("four ways");
    let back = run(&grid, centre, way).min(4);
    let from = centre.offset(way.0 * back, way.1 * back, 0);
    walk.picture(from, middle(centre), -0.2, "crowd.png");
}

#[test]
#[ignore = "timing on a saved fort"]
fn costs_of_the_view() {
    let world = mat();
    let mut walk = Walk::new(false);
    for round in ["first", "second"] {
        let frames = walk.enter();
        let (nth, worst) = (1..)
            .zip(frames.iter().skip(1).copied())
            .max_by_key(|&(_, t)| t)
            .unwrap_or_default();
        println!("{round} frames: {:?}", &frames[..10]);
        println!(
            "{round} entry: entering frame {:?}, worst later frame {worst:?} (frame {nth}), {} frames to draw all",
            frames[0],
            frames.len()
        );
        walk.app
            .world_mut()
            .resource_mut::<crate::view::View>()
            .first_person = None;
        let start = Instant::now();
        walk.app.update();
        println!("{round} leaving frame {:?}", start.elapsed());
        for _ in 0..5 {
            walk.app.update();
        }
    }
    walk.enter();
    let grid = walk.session().grid.clone();
    let eye = walk.session().eye.tile();
    let (sx, sy, sz) = grid.size;
    let mut atlas = Atlas::default();
    let start = Instant::now();
    let mut triangles = 0;
    let mut worst = Duration::ZERO;
    let mut slowest = (0, 0, 0);
    for cz in 0..sz / sim::CHUNK {
        for cy in 0..sy / sim::CHUNK {
            for cx in 0..sx / sim::CHUNK {
                let one = Instant::now();
                let built = mesh::build(&grid, &mut atlas, (cx, cy, cz));
                if one.elapsed() > worst {
                    (worst, slowest) = (one.elapsed(), (cx, cy, cz));
                }
                triangles += built
                    .layers
                    .iter()
                    .map(mesh::Quads::triangles)
                    .sum::<usize>();
            }
        }
    }
    println!(
        "all chunks {:?}, slowest {worst:?} {slowest:?}, {triangles} triangles, {} textures, eye {eye:?}",
        start.elapsed(),
        atlas.len()
    );
    let start = Instant::now();
    let near = Grid::build(world.map(), |z| {
        crate::systems::level_decor(&world, z, false)
    });
    println!(
        "reading every level at once {:?} ({})",
        start.elapsed(),
        near.size.2
    );

    let average = |walk: &mut Walk, what: &str| {
        let mut frames: Vec<Duration> = (0..200)
            .map(|_| {
                let start = Instant::now();
                walk.app.update();
                start.elapsed()
            })
            .collect();
        frames.sort();
        println!(
            "{what}: median frame {:?}, 99th {:?}, worst {:?}",
            frames[100], frames[198], frames[199]
        );
    };
    walk.app.world_mut().resource_mut::<crate::Sim>().paused = false;
    average(&mut walk, "running, 43 citizens");
    // 207 more cards in front of the eye, for a fort of 250.
    let (card, material) = {
        let mut q = walk
            .app
            .world_mut()
            .query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &Transform)>();
        q.iter(walk.app.world())
            .find(|(.., t)| t.scale.x == 1.0 && t.rotation != Quat::IDENTITY)
            .map(|(m, mat, _)| (m.clone(), mat.clone()))
            .expect("a creature card")
    };
    let (yaw, height) = {
        let s = walk.session();
        (s.yaw, s.eye.height(&s.grid))
    };
    let (x, y) = {
        let s = walk.session();
        (s.eye.x, s.eye.y)
    };
    let turn = Quat::from_rotation_y(yaw);
    for i in 0..207 {
        let off = turn
            * Vec3::new(
                (i % 15) as f32 * 0.3 - 2.1,
                -0.35,
                -2.0 - (i / 15) as f32 * 0.4,
            );
        let at = Vec3::new(x, height, y) + off;
        walk.app.world_mut().spawn((
            card.clone(),
            material.clone(),
            Transform::from_translation(at).with_rotation(turn),
        ));
    }
    average(&mut walk, "running, 250 cards");
}

#[test]
#[ignore = "timing on a saved fort"]
fn costs_with_a_crowd() {
    for n in [80, 200] {
        let mut world = mat();
        world.fill_for_tests(n);
        let mut walk = Walk::on(crate::Sim::running(world), false);
        walk.app.world_mut().resource_mut::<crate::Sim>().paused = false;
        let frames = |walk: &mut Walk, what: &str| {
            let mut all: Vec<Duration> = (0..600)
                .map(|_| {
                    let start = Instant::now();
                    walk.app.update();
                    start.elapsed()
                })
                .collect();
            all.sort();
            println!(
                "{n} people, {what}: median {:?}, 99th {:?}",
                all[300], all[594]
            );
        };
        frames(&mut walk, "fort view");
        let who = crate::view::View::adults(&walk.sim().world)[0];
        let mut view = walk.app.world_mut().resource_mut::<crate::view::View>();
        view.selected = Some(who);
        frames(&mut walk, "fort view with a page open");
        walk.enter();
        frames(&mut walk, "first person");
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn picture_of_the_words_over_it() {
    let mut walk = Walk::new(true);
    walk.hour(sim::DAY_TICKS / 2);
    walk.enter();
    let who = walk.session().who;
    let at = walk.sim().world.citizens().get(who).expect("live").pos;
    walk.app
        .world_mut()
        .resource_mut::<crate::view::View>()
        .status = Some("A caravan from Bruckhaven is here to trade".into());
    let grid = walk.session().grid.clone();
    let way = WAYS
        .into_iter()
        .max_by_key(|&w| run(&grid, at, w))
        .expect("four ways");
    walk.picture(at, ahead(at, way, 5), -0.1, "hud.png");

    let front = at.offset(way.0, way.1, 0);
    let give = |walk: &mut Walk, command| {
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        sim.world.submit(command);
        sim.world.apply_pending();
    };
    let things = [
        (sim::ItemKind::Pick, sim::material::IRON_BAR),
        (sim::ItemKind::Sword, sim::material::SILVER),
        (sim::ItemKind::Barrel, sim::material::WOOD),
    ];
    for (kind, material) in things {
        give(&mut walk, Command::AddItem { at, kind, material });
        give(
            &mut walk,
            Command::Do {
                at,
                deed: Deed::Take,
            },
        );
    }
    for (material, amount) in [
        (sim::material::BLOCK, 10),
        (sim::material::PEARS, 7),
        (sim::material::PEARS, 24),
    ] {
        let to = front;
        give(
            &mut walk,
            Command::AddGoods {
                at: to,
                material,
                amount,
            },
        );
        if amount != 24 {
            give(
                &mut walk,
                Command::Do {
                    at: to,
                    deed: Deed::TakeLoad,
                },
            );
        }
    }
    give(&mut walk, Command::HoldSlot { slot: 1 });
    walk.picture(at, middle(front), -0.9, "slots.png");
    walk.app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Right,
        state: ButtonState::Pressed,
        window: Entity::PLACEHOLDER,
    });
    walk.picture(at, middle(front), -0.9, "list.png");

    let world = &walk.sim().world;
    let pick = |load: &Option<sim::Load>| {
        matches!(load, Some(sim::Load::Item(i))
            if world.items().get(*i).is_some_and(|i| i.kind == sim::ItemKind::Pick))
    };
    let slots = &world.bag().expect("played").slots;
    let slot = slots.iter().position(pick).expect("a pick") as u8;
    give(&mut walk, Command::HoldSlot { slot });
    walk.session().free = false;
    give(
        &mut walk,
        Command::Do {
            at: front,
            deed: Deed::Dig(DigKind::Stair),
        },
    );
    {
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        for _ in 0..sim::DIG_TICKS / 2 {
            sim.world.step();
        }
        assert!(sim.world.at_work().is_some());
    }
    walk.picture(at, middle(front), -0.9, "work.png");
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_your_own_page() {
    use crate::ui::inspector::CardTab;
    use crate::view::View;
    let mut world = mat();
    world.fill_for_tests(40);
    let mut walk = Walk::on(crate::Sim::running(world), true);
    walk.hour(sim::DAY_TICKS / 2);
    let adults = View::adults(&walk.sim().world);
    // The fort's own camera, into the same picture.
    let mut camera = walk
        .app
        .world_mut()
        .query_filtered::<Entity, With<crate::shell_spawn::MainCamera>>();
    let camera = camera.single(walk.app.world()).expect("one camera");
    walk.app.world_mut().entity_mut(camera).insert((
        RenderTarget::Image(walk.target.clone().into()),
        bevy::ui::IsDefaultUiCamera,
    ));
    // What the fort's panels are laid out for.
    let window = Window {
        resolution: (W, H).into(),
        ..default()
    };
    let window = walk
        .app
        .world_mut()
        .spawn((window, bevy::window::PrimaryWindow))
        .id();
    for (i, tab) in CardTab::ALL.into_iter().enumerate() {
        let mut view = walk.app.world_mut().resource_mut::<View>();
        view.selected = Some(adults[i * 5 % adults.len()]);
        view.card_tab = tab;
        for _ in 0..10 {
            walk.app.update();
        }
        let target = walk.target.clone();
        shoot(
            &mut walk.app,
            target,
            &format!("fort_page_{}.png", tab.name()),
        );
    }
    walk.app.world_mut().despawn(window);
    walk.enter();
    let who = walk.session().who;
    let at = walk.sim().world.citizens().get(who).expect("live").pos;
    let grid = walk.session().grid.clone();
    let way = WAYS
        .into_iter()
        .max_by_key(|&w| run(&grid, at, w))
        .expect("four ways");
    for tab in CardTab::ALL {
        walk.app.world_mut().resource_mut::<View>().card_tab = tab;
        if tab == CardTab::ALL[0] {
            walk.session().paged = true;
        }
        let name = format!("own_page_{}.png", tab.name());
        walk.picture(at, ahead(at, way, 5), -0.1, &name);
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_orders() {
    use crate::tools::{Category, Tool};
    let mut walk = Walk::new(true);
    walk.hour(sim::DAY_TICKS / 2);
    walk.enter();
    let who = walk.session().who;
    let at = walk.sim().world.citizens().get(who).expect("live").pos;
    let grid = walk.session().grid.clone();
    let way = WAYS
        .into_iter()
        .max_by_key(|&w| run(&grid, at, w))
        .expect("four ways");
    let n = run(&grid, at, way);
    let tile =
        |n: i32, aside: i32| at.offset(way.0 * n + way.1 * aside, way.1 * n + way.0 * aside, 0);
    let give = |walk: &mut Walk, command| {
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        sim.world.submit(command);
        sim.world.apply_pending();
    };
    let end = sim::Area::new(tile(n + 1, -1), tile(n + 1, 1));
    let order = |kind| sim::DigOrder::new(kind);
    let dig = Command::Designate {
        area: end,
        order: order(DigKind::Floor),
    };
    give(&mut walk, dig);
    let area = sim::Area::single(tile(2, 0));
    let order = order(DigKind::Channel);
    give(&mut walk, Command::Designate { area, order });
    let area = sim::Area::new(tile(3, -1), tile(3, 1));
    give(&mut walk, Command::SetStockpile { area, on: true });
    let area = sim::Area::single(tile(4, 0));
    let material = None;
    give(&mut walk, Command::PlanWall { area, material });
    walk.picture(at, ahead(at, way, n), -0.25, "marks.png");
    walk.app
        .world_mut()
        .resource_mut::<crate::view::View>()
        .tool = Tool::Stockpile(true);
    walk.picture(at, ahead(at, way, n), -0.5, "sweep.png");
    walk.app
        .world_mut()
        .resource_mut::<crate::view::View>()
        .tool = Tool::Select;
    for tab in [Category::Build, Category::Dig] {
        walk.session().tab = tab;
        walk.session().asked = true;
        walk.picture(at, ahead(at, way, n), -0.25, &format!("orders-{tab:?}.png"));
        walk.session().free = false;
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_benches() {
    use sim::WorkshopKind;
    for kind in [WorkshopKind::Carpenter, WorkshopKind::Forge] {
        let mut walk = Walk::new(true);
        walk.hour(sim::DAY_TICKS / 2);
        let world = &mut walk.app.world_mut().resource_mut::<crate::Sim>().world;
        let (bench, at) = world
            .workshops()
            .iter()
            .filter(|(_, w)| w.kind == kind)
            .find_map(|(&bench, _)| {
                let far = kind.footprint(bench).iter().map(|p| p.y).max()? - bench.y + 1;
                let at = bench.offset(0, far, 0);
                world.map().walkable(at).then_some((bench, at))
            })
            .expect("the fort has one");
        world.submit(Command::SpawnCitizen { at });
        world.apply_pending();
        let who = world.citizens().iter().filter(|(_, c)| c.pos == at).last();
        let who = who.expect("came").0;
        walk.enter_as(who);
        let mut sim = walk.app.world_mut().resource_mut::<crate::Sim>();
        let material = sim::material::WOOD;
        let amount = 1;
        sim.world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
        let deed = sim::Deed::TakeLoad;
        sim.world.submit(Command::Do { at, deed });
        sim.world.apply_pending();
        walk.picture(at, middle(bench), -0.7, &format!("bench-{kind:?}.png"));
        walk.app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state: ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
        walk.picture(at, middle(bench), -0.7, &format!("makes-{kind:?}.png"));
    }
}

/// A camera in no window before all of `grid`, still.
pub(super) struct Stage {
    app: App,
    target: Handle<Image>,
    camera: Entity,
}

pub(crate) fn grid(world: &sim::World) -> Grid {
    Grid::build(world.map(), |z| {
        crate::systems::level_decor(world, z, false)
    })
}

/// Builds all of `grid`, and says how many pictures it asks for.
pub(crate) fn build(grid: &Grid) -> usize {
    let (sx, sy, sz) = grid.size;
    let mut atlas = Atlas::default();
    for cz in 0..sz / sim::CHUNK {
        for cy in 0..sy / sim::CHUNK {
            for cx in 0..sx / sim::CHUNK {
                std::hint::black_box(mesh::build(grid, &mut atlas, (cx, cy, cz)));
            }
        }
    }
    atlas.len()
}

const VIEW: (u32, u32) = (480, 300);

impl Stage {
    pub(super) fn new(grid: &Grid) -> Stage {
        let art = &crate::render::Baked::even();
        let mut atlas = Atlas::default();
        let mut app = headless();
        let (sx, sy, sz) = grid.size;
        let (mut quads, mut plants) = (Vec::new(), Vec::new());
        for cz in 0..sz / 16 {
            for (cx, cy) in (0..sx / 16).flat_map(|x| (0..sy / 16).map(move |y| (x, y))) {
                let built = mesh::build(grid, &mut atlas, (cx, cy, cz));
                quads.extend(built.layers);
                plants.extend(built.patches);
                for p in built.doors {
                    let mut slab = mesh::door(&mut atlas, grid, p);
                    let middle = middle(p);
                    for [x, y, z] in &mut slab.positions {
                        (*x, *y, *z) = (*x + middle.x, *y + p.z as f32 * LEVEL, *z + middle.y);
                    }
                    let none = mesh::Quads::default;
                    quads.extend([slab, none(), none(), none(), none()]);
                }
            }
        }
        println!("{} atlas slots", atlas.len());
        let mut rgba = vec![0u8; super::atlas::SIDE * super::atlas::SIDE * 4];
        for slot in 0..atlas.len() {
            atlas.paint(art, slot, &mut rgba);
        }
        let size = bevy::render::render_resource::Extent3d {
            width: super::atlas::SIDE as u32,
            height: super::atlas::SIDE as u32,
            depth_or_array_layers: 1,
        };
        let world = app.world_mut();
        let mut picture = Image::new(
            size,
            bevy::render::render_resource::TextureDimension::D2,
            rgba,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        picture.sampler = bevy::image::ImageSampler::nearest();
        let picture = world.resource_mut::<Assets<Image>>().add(picture);
        for (i, q) in quads.into_iter().enumerate() {
            if q.positions.is_empty() || i % 5 == 3 {
                continue;
            }
            let mesh = world.resource_mut::<Assets<Mesh>>().add(bevy_mesh(q));
            let material = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    base_color_texture: Some(picture.clone()),
                    unlit: true,
                    alpha_mode: if i % 5 < 2 {
                        AlphaMode::Mask(0.5)
                    } else {
                        AlphaMode::Blend
                    },
                    ..default()
                });
            world.spawn((Mesh3d(mesh), MeshMaterial3d(material)));
        }
        let leaves = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(picture),
                unlit: true,
                cull_mode: None,
                ..default()
            });
        for patch in plants {
            let at = Transform::from_translation(patch.middle());
            let mesh = world
                .resource_mut::<Assets<Mesh>>()
                .add(bevy_mesh(patch.near));
            world.spawn((Mesh3d(mesh), MeshMaterial3d(leaves.clone()), at));
        }
        let target = world
            .resource_mut::<Assets<Image>>()
            .add(Image::new_target_texture(
                VIEW.0,
                VIEW.1,
                bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                None,
            ));
        let camera = world
            .spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 70f32.to_radians(),
                    near: 0.05,
                    ..default()
                }),
                RenderTarget::Image(target.clone().into()),
                Transform::default(),
            ))
            .id();
        Stage {
            app,
            target,
            camera,
        }
    }

    /// One picture for each pair of an eye and what it looks at.
    pub(super) fn sheet(&mut self, name: &str, across: usize, views: Vec<(Vec3, Vec3)>) {
        use crate::render::yard::out;
        let (w, h) = (VIEW.0 as usize, VIEW.1 as usize);
        let mut all =
            crate::render::iso::dump::Image::new(w * across, h * views.len().div_ceil(across));
        for (i, (from, to)) in views.into_iter().enumerate() {
            *self
                .app
                .world_mut()
                .get_mut::<Transform>(self.camera)
                .expect("it") = Transform::from_translation(from).looking_at(to, Vec3::Y);
            let one = out().join(format!("one-{name}"));
            shoot(
                &mut self.app,
                self.target.clone(),
                one.to_str().expect("a path"),
            );
            let file = std::io::BufReader::new(std::fs::File::open(&one).expect("drawn"));
            let mut png = png::Decoder::new(file).read_info().expect("a png");
            let mut buf = vec![0; png.output_buffer_size().expect("small")];
            let info = png.next_frame(&mut buf).expect("a frame");
            let n = info.color_type.samples();
            for y in 0..h {
                for x in 0..w {
                    let (s, d) = (
                        (y * w + x) * n,
                        ((i / across * h + y) * w * across + i % across * w + x) * 4,
                    );
                    all.rgba[d..d + 3].copy_from_slice(&buf[s..s + 3]);
                }
            }
            std::fs::remove_file(one).expect("gone");
        }
        all.save(&out().join(name));
    }
}

/// The yard of every bench and piece as the eye sees it, each sheet made of
/// one picture a piece.
#[test]
#[ignore = "draws with the GPU to $YARD_OUT"]
fn pictures_of_the_yard() {
    use crate::render::yard::{MACHINES, Yard, Z, bench_at};
    use sim::{Furniture, WorkshopKind};
    let yard = Yard::new();
    let grid = Grid::build(&yard.map, |z| yard.decor(z));
    let mut stage = Stage::new(&grid);
    let mut sheet = |name: &str, across: usize, views: Vec<(Vec2, Vec2, f32)>| {
        let foot = Z as f32 * LEVEL;
        let views = views.into_iter().map(|(from, to, high)| {
            let eye = Vec3::new(from.x, foot + 0.85, from.y);
            (eye, Vec3::new(to.x, foot + high, to.y))
        });
        stage.sheet(name, across, views.collect());
    };
    let benches = WorkshopKind::ALL.iter().enumerate();
    sheet(
        "fps-benches.png",
        4,
        benches
            .map(|(i, kind)| {
                let bench = bench_at(i);
                let low = Furniture::Workshop(*kind).footprint(bench);
                let front = low.iter().map(|p| p.y).max().expect("tiles") - bench.y;
                let m = middle(bench);
                (m + Vec2::new(0.9, front as f32 + 1.45), m, 0.3)
            })
            .collect(),
    );
    sheet(
        "fps-hall.png",
        2,
        [
            ((32.3, 11.3), (26.0, 4.5), 0.2),
            ((23.5, 8.5), (29.0, 5.0), 0.3),
            ((24.5, 4.5), (24.5, 2.0), 0.3),
            ((28.5, 14.8), (28.5, 11.0), 0.6),
            ((27.5, 26.5), (25.5, 23.5), 0.3),
            ((38.5, 6.0), (38.5, 3.0), 0.1),
            ((24.5, 9.3), (24.2, 11.5), 0.2),
            ((31.0, 7.6), (33.5, 8.5), 0.5),
            ((25.9, 9.6), (25.5, 12.5), 0.3),
            ((31.0, 4.9), (33.5, 5.5), 0.4),
        ]
        .map(|(a, b, h)| (Vec2::from(a), Vec2::from(b), h))
        .to_vec(),
    );
    sheet(
        "fps-machines.png",
        6,
        (0..MACHINES.len() as i32)
            .map(|i| {
                let m = middle(Pos::new(23 + 2 * (i % 8), 15 + 2 * (i / 8), Z));
                (m + Vec2::new(0.45, 1.2), m, 0.3)
            })
            .collect(),
    );
}

/// The boxes and barrels of a store, as a citizen beside them sees them.
#[test]
#[ignore = "draws with the GPU to $YARD_OUT"]
fn pictures_of_the_boxes() {
    let (map, decor) = crate::render::bins::tests::shelf();
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    let mut stage = Stage::new(&grid);
    let mut sheet = |name: &str, across: usize, at: Vec<(i32, i32)>| {
        let views = at.into_iter().map(|(x, y)| {
            let m = middle(Pos::new(x, y, 0));
            let eye = Vec3::new(m.x + 0.45, 0.85, m.y + 1.15);
            (eye, Vec3::new(m.x, 0.3, m.y))
        });
        stage.sheet(name, across, views.collect());
    };
    let goods = (0..5).flat_map(|y| (0..11).map(move |x| (1 + 2 * x, 1 + 2 * y)));
    sheet("fps-goods.png", 11, goods.collect());
    let items = [1, 3, 5, 8, 10, 12]
        .into_iter()
        .flat_map(|y| (0..10).map(move |x| (23 + 2 * x, y)));
    sheet(
        "fps-items.png",
        10,
        items.filter(|&(x, y)| x < 41 || y < 8).collect(),
    );
}

/// A hut, a balcony, bridges, a stairwell and a ramp from outside, from
/// under and from within.
#[test]
#[ignore = "draws with the GPU to $YARD_OUT"]
fn pictures_of_floor_edges() {
    let (map, decor) = super::slab_tests::fort();
    let grid = Grid::build(&map, |z| decor[z as usize].clone());
    let mut stage = Stage::new(&grid);
    // Across, down and how high over the ground.
    let at = |(x, y, up): (f32, f32, f32)| {
        Vec3::new(x, super::slab_tests::GROUND as f32 * LEVEL + up, y)
    };
    for (name, views) in [
        (
            "hut.png",
            [
                ((8.5, 11.5, 0.85), (5.0, 7.0, 0.8)),
                ((5.5, 10.2, 0.85), (5.5, 7.0, 1.0)),
                ((4.6, 4.6, 0.85), (5.6, 8.0, 0.9)),
                ((9.5, 11.0, 2.6), (5.0, 6.0, 0.9)),
            ],
        ),
        (
            "balcony.png",
            [
                ((18.5, 12.5, 0.85), (15.0, 8.5, 1.3)),
                ((15.0, 11.5, 0.85), (15.0, 8.0, 1.4)),
                ((14.5, 7.5, 2.1), (16.0, 11.5, 1.0)),
                ((11.0, 9.0, 1.15), (16.0, 9.0, 1.2)),
            ],
        ),
        (
            "bridge.png",
            [
                ((14.5, 13.5, 0.85), (10.5, 15.5, -0.2)),
                ((14.5, 15.5, -0.1), (11.0, 15.5, -0.2)),
                ((23.5, 13.3, 0.85), (20.5, 15.5, -0.2)),
                ((20.5, 12.5, 0.85), (20.5, 16.0, 0.0)),
            ],
        ),
        (
            "stairwell.png",
            [
                ((27.8, 9.5, 0.85), (24.5, 5.5, 1.2)),
                ((24.5, 7.8, 0.85), (24.5, 5.2, 1.5)),
                ((22.5, 7.5, 2.1), (24.5, 5.0, 1.3)),
                ((24.5, 8.5, 0.5), (24.5, 4.5, 1.25)),
            ],
        ),
        (
            "ramp.png",
            [
                ((31.5, 29.5, 0.85), (28.0, 25.0, 1.0)),
                ((28.5, 29.0, 0.85), (28.5, 25.5, 1.0)),
                ((29.3, 23.2, 0.85), (28.4, 27.0, 0.6)),
                ((25.0, 28.0, 0.85), (28.5, 25.5, 1.0)),
            ],
        ),
    ] {
        stage.sheet(name, 2, views.map(|(a, b)| (at(a), at(b))).to_vec());
    }
}
