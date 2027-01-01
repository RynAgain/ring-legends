use super::*;
use crate::fps::shots::{H, W, Walk, shoot};
use crate::tests::test_view;
use sim::{Climate, Tile};

pub(crate) const Z: i32 = SURFACE;

/// Open ground with, round its middle, a roofed room with a doorway, a
/// shaft three levels deep with a room dug off its foot, a pond and trees.
pub(crate) fn yard() -> Sim {
    let mut map = Map::layered(4, 4, FLAT_DEPTH, Z, &mut sim::Rng::new(3));
    let mut set = |x: i32, y: i32, z: i32, m, shape| {
        map.set(Pos::new(x, y, z), Tile::new(m, shape).with_revealed(true));
    };
    for (x, y) in (22..=28).flat_map(|x| (25..=30).map(move |y| (x, y))) {
        let wall = (x == 22 || x == 28 || y == 25 || y == 30) && (x, y) != (25, 30);
        let shape = if wall { Shape::Wall } else { Shape::Floor };
        set(x, y, Z, sim::material::WOOD, shape);
        set(x, y, Z + 1, sim::material::WOOD, Shape::Floor);
    }
    for (x, y) in (33..=35).flat_map(|x| (25..=27).map(move |y| (x, y))) {
        for z in Z - 2..=Z {
            set(x, y, z, sim::material::AIR, Shape::Open);
        }
        set(x, y, Z - 3, sim::material::STONE, Shape::Floor);
        set(x + 3, y, Z - 3, sim::material::STONE, Shape::Floor);
    }
    for (x, y) in (35..=43).flat_map(|x| (32..=37).map(move |y| (x, y))) {
        set(x, y, Z, sim::material::WATER, Shape::Liquid);
    }
    let people = sim::Register::lineage(1, 6);
    let plan = founding::Plan::standard(&people, 1);
    let trees = [
        (19, 27),
        (20, 33),
        (31, 24),
        (38, 27),
        (40, 24),
        (46, 33),
        (24, 35),
    ]
    .map(|(x, y)| Pos::new(x, y, Z));
    let ground = sim::Ground {
        map,
        start: Pos::new(30, 32, Z),
        trees: trees.to_vec(),
        plants: Vec::new(),
        animals: Vec::new(),
        magma: Vec::new(),
    };
    found(ground, people, &plan)
}

fn climate(sim: &mut Sim, temperature: i8, rain: u8) {
    let mut map = sim.world.world_map().clone();
    map.climate = Some(Climate { temperature, rain });
    sim.world.set_world_map(map);
}

/// Plays on until `weather`.
pub(crate) fn until(sim: &mut Sim, weather: Weather) {
    climate(sim, if weather == Weather::Snow { -2 } else { 20 }, 100);
    for _ in 0..60 * sim::DAY_TICKS {
        if sim.world.weather() == weather {
            return;
        }
        sim.world.step();
    }
    panic!("{weather:?} never came");
}

pub(crate) const FALLS: [Weather; 3] = [Weather::Rain, Weather::Storm, Weather::Snow];
const MOMENTS: [f64; 4] = [0.1, 1.37, 9.02, 400.6];

fn seen(sim: &Sim, view: &View, secs: f64) -> Quads {
    let map = sim.world.map();
    let mut tops = Tops::default();
    tops.follow(sim.era, map);
    let c = tile_world(view, map, Pos::new(32, 30, view.z));
    let window = [c.x - 640.0, c.y - 360.0, c.x + 640.0, c.y + 360.0];
    falling(&sim.world, view, &mut tops, window, 1.0, secs)
}

fn all(style: &Style, tile: (i32, i32), secs: f64) -> Vec<Drop> {
    let mut out = Vec::new();
    drops(style, tile, 3.0, 1.0, secs, |d| out.push(d));
    out
}

#[test]
fn a_drop_falls_where_it_lands_and_never_twice_on_one_spot() {
    for style in [&RAIN, &STORM, &SNOW] {
        let mut spots: Vec<(f32, f32)> = Vec::new();
        for step in 0..3000 {
            let secs = f64::from(step) * 0.016;
            for d in all(style, (5, 9), secs) {
                assert!((5.0..6.0).contains(&d.at.0) && (9.0..10.0).contains(&d.at.1));
                match d.life {
                    Life::Falling(up) => assert!((0.0..=3.0).contains(&up)),
                    Life::Landed(f) => assert!((0.0..1.0).contains(&f) && d.aside == 0.0),
                }
                if !spots.contains(&d.at) {
                    spots.push(d.at);
                }
            }
        }
        let falls = f64::from(style.drops) * 48.0
            / f64::from(3.0 / (style.speed * 0.85) + style.land + style.rest);
        assert!(spots.len() as f64 > falls * 0.9, "{} spots", spots.len());
    }
}

#[test]
fn neighbours_fall_apart_and_a_drop_moves_down_between_frames() {
    let here = all(&RAIN, (5, 9), 3.0);
    let there = all(&RAIN, (6, 9), 3.0);
    let inside = |v: &[Drop]| -> Vec<(f32, f32)> {
        v.iter().map(|d| (d.at.0.fract(), d.at.1.fract())).collect()
    };
    assert_ne!(inside(&here), inside(&there));
    assert_eq!(here, all(&RAIN, (5, 9), 3.0));
    let mut moved = 0;
    for step in 0..200 {
        let secs = f64::from(step) * 0.05;
        for d in all(&RAIN, (5, 9), secs) {
            let next = all(&RAIN, (5, 9), secs + 0.005);
            let same = next.iter().find(|n| n.at == d.at);
            if let (Life::Falling(up), Some(Life::Falling(then))) = (d.life, same.map(|n| n.life)) {
                assert!(then < up && up - then < 0.1, "{up} to {then}");
                moved += 1;
            }
        }
    }
    assert!(moved > 20, "{moved}");
}

#[test]
fn a_storm_is_denser_and_faster_than_rain_and_snow_is_slow() {
    let count = |style| -> usize {
        (0..400)
            .map(|x| all(style, (x, 0), 7.0).len())
            .sum::<usize>()
    };
    assert!(count(&STORM) * 2 > count(&RAIN) * 3);
    const { assert!(STORM.speed > RAIN.speed && SNOW.speed * 5.0 < RAIN.speed) };
}

#[test]
fn zooming_out_only_takes_drops_away() {
    for secs in MOMENTS {
        let mut few = Vec::new();
        drops(&STORM, (3, 3), 3.0, 0.4, secs, |d| few.push(d));
        let whole = all(&STORM, (3, 3), secs);
        assert!(few.iter().all(|d| whole.contains(d)));
    }
}

/// The quads' middles, as tiles of the viewed level.
fn over(sim: &Sim, view: &View, quads: &Quads) -> Vec<Pos> {
    let size = sim.world.map().size();
    let up = if view.iso {
        ((view.z + 1) * iso::Z) as f32
    } else {
        0.0
    };
    quads
        .positions
        .chunks(4)
        .map(|c| {
            let sum = c.iter().fold(Vec2::ZERO, |s, p| s + Vec2::new(p[0], p[1]));
            let (x, y) = iso_view::tile_of((view.iso, view.rot), size, sum / 4.0, up);
            Pos::new(x.floor() as i32, y.floor() as i32, view.z)
        })
        .collect()
}

#[test]
fn from_above_it_rains_on_open_ground_and_down_a_shaft_but_under_no_roof() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        let mut view = test_view();
        for (z, deep) in [
            (Z, false),
            (Z, true),
            (Z + 1, false),
            (Z - 1, false),
            (Z - 3, false),
        ] {
            (view.z, view.deep) = (z, deep);
            let mut shaft = 0;
            let mut open = 0;
            for secs in MOMENTS {
                for p in over(&sim, &view, &seen(&sim, &view, secs)) {
                    assert!(sim.world.open_sky(p), "{weather:?} at {p:?}");
                    let down = (33..=35).contains(&p.x) && (25..=27).contains(&p.y);
                    shaft += usize::from(down);
                    open += usize::from(!down);
                }
            }
            assert!(shaft > 0, "{weather:?} misses the shaft from {z}");
            assert_eq!(open > 0, z >= Z, "{weather:?} from {z}");
        }
    }
}

#[test]
fn from_a_corner_nothing_falls_over_what_the_level_cuts_open() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        let mut view = test_view();
        view.iso = true;
        for (z, rot) in [(Z, 0), (Z, 1), (Z, 2), (Z, 3), (Z - 3, 0), (Z - 11, 0)] {
            (view.z, view.rot) = (z, rot);
            let mut streaks = 0;
            for secs in MOMENTS {
                let quads = seen(&sim, &view, secs);
                for (p, c) in over(&sim, &view, &quads)
                    .iter()
                    .zip(quads.positions.chunks(4))
                {
                    let tall = (c[2][1] - c[0][1]) / TILE as f32;
                    if tall > 0.3 {
                        assert!(sim.world.open_sky(*p), "{weather:?} at {p:?}");
                    }
                    streaks += 1;
                }
            }
            assert_eq!(streaks > 0, z > Z - 11, "{weather:?} from {z}");
        }
    }
}

#[test]
fn drops_land_in_front_of_their_tile_and_behind_a_nearer_wall() {
    let frame = Frame::new(0, (16, 16));
    let (at, z) = ((4.5, 4.5), 3);
    let levels = 16;
    let feet = iso::feet(Shape::Floor, z) as f32 / iso::Z as f32;
    let landed = frame.drop_depth(at, z, feet);
    assert!(landed >= frame.creature_depth(at, z));
    let nearer = (4 + 5 + z) as f32;
    assert!(landed < nearer, "the wall in front hides the splash");
    assert!(
        frame.drop_depth(at, z, feet + 2.0) > nearer,
        "but not the sky over it"
    );
    assert!(frame.layer(landed, levels) < ISO_Z);
}

#[test]
fn water_gets_rings_and_ground_gets_specks() {
    assert_eq!(specks(0.0).map(|s| s.1), [0.0; 3]);
    assert!(specks(0.5).iter().all(|s| s.1 > 0.1));
    let wide = |f| ring(f).map(|[_, (x, _)]| x).fold(0.0, f32::max);
    assert!(wide(0.9) > wide(0.1));
    let mut sim = yard();
    until(&mut sim, Weather::Rain);
    let shape = |x, y| sim.world.map().get(Pos::new(x, y, Z)).unwrap().shape();
    assert!(wet(&sim.world, Pos::new(38, 34, Z), shape(38, 34)));
    assert!(!wet(&sim.world, Pos::new(30, 30, Z), shape(30, 30)));
}

#[test]
fn rain_keeps_one_pace_at_every_speed_and_stops_with_the_game() {
    let mut sim = Sim::running(yard().world);
    for (speed, rate) in SPEEDS.into_iter().enumerate() {
        sim.speed = speed;
        let mut rain = Rain::default();
        rain.pass(&sim);
        for _ in 0..60 {
            sim.accumulator += rate / 60.0;
            while sim.accumulator >= 1.0 {
                sim.accumulator -= 1.0;
                sim.world.step();
            }
            rain.pass(&sim);
        }
        assert!((rain.secs - 1.0).abs() < 0.01, "{} at {rate}", rain.secs);
        sim.paused = true;
        sim.accumulator = 0.0;
        rain.pass(&sim);
        rain.pass(&sim);
        assert!((rain.secs - 1.0).abs() < 0.01);
        sim.paused = false;
    }
}

fn app(sim: Sim, view: View) -> App {
    let at = tile_world(&view, sim.world.map(), Pos::new(32, 30, view.z));
    let mut app = App::new();
    app.insert_resource(sim)
        .insert_resource(view)
        .init_resource::<Rain>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_systems(Update, (pass, draw).chain());
    app.world_mut().spawn(Window {
        resolution: (640, 360).into(),
        ..default()
    });
    app.world_mut().spawn((
        Transform::from_translation(at.extend(0.0)),
        Projection::Orthographic(OrthographicProjection::default_2d()),
        MainCamera,
    ));
    app
}

fn meshes(app: &mut App) -> Vec<Vec<[f32; 3]>> {
    let mut q = app.world_mut().query::<&Mesh2d>();
    let world = app.world();
    q.iter(world)
        .map(|m| {
            let mesh = world.resource::<Assets<Mesh>>().get(&m.0).expect("a mesh");
            let at = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            at.as_float3().unwrap().to_vec()
        })
        .collect()
}

#[test]
fn one_mesh_moves_in_play_holds_still_paused_and_goes_with_the_rain() {
    for iso in [false, true] {
        let mut sim = yard();
        until(&mut sim, Weather::Rain);
        let mut view = test_view();
        (view.z, view.iso) = (Z, iso);
        let mut app = app(sim, view);
        app.update();
        let first = meshes(&mut app);
        assert_eq!(first.len(), 1);
        app.world_mut().resource_mut::<Sim>().accumulator += 0.3;
        app.update();
        let second = meshes(&mut app);
        assert!(second.len() == 1 && second != first, "it moves");
        app.world_mut().resource_mut::<Sim>().paused = true;
        for _ in 0..3 {
            app.update();
            assert!(meshes(&mut app) == second, "it holds still");
        }
        let who = app
            .world()
            .resource::<Sim>()
            .world
            .citizens()
            .iter()
            .next()
            .unwrap()
            .0;
        app.world_mut().resource_mut::<View>().first_person = Some(who);
        app.update();
        assert!(meshes(&mut app).is_empty(), "not under first person");
        app.world_mut().resource_mut::<View>().first_person = None;
        app.update();
        assert!(meshes(&mut app) == second, "and back");
        climate(&mut app.world_mut().resource_mut::<Sim>(), 20, 0);
        app.update();
        assert!(meshes(&mut app).is_empty(), "over with the rain");
    }
}

#[test]
fn leaving_play_takes_the_rain_along() {
    let mut sim = yard();
    until(&mut sim, Weather::Storm);
    let mut view = test_view();
    view.z = Z;
    let mut app = app(sim, view);
    app.update();
    assert_eq!(meshes(&mut app).len(), 1);
    app.add_systems(Last, leave);
    app.update();
    assert!(meshes(&mut app).is_empty());
}

#[test]
fn the_weather_is_no_reason_to_draw_the_map_again() {
    let mut sim = yard();
    until(&mut sim, Weather::Storm);
    let view = test_view();
    let drawn = |sim: &Sim| (map_versions(sim, &view), level_decor(&sim.world, Z, false));
    let wet = drawn(&sim);
    climate(&mut sim, 20, 0);
    assert_eq!(sim.world.weather(), Weather::Clear);
    let dry = drawn(&sim);
    assert_eq!(wet.0, dry.0);
    assert!(wet.1 == dry.1);
}

pub(crate) fn pictures() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").expect("home");
    let dir = std::path::PathBuf::from(home).join(".aki/reports/ring-legends-rain");
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

/// The game itself, with no window on the screen, looking at `at`.
pub(crate) fn fort(sim: Sim, at: Pos, waits: bool) -> Walk {
    let mut walk = Walk::on(sim, waits);
    let target = walk.target.clone();
    let world = walk.app.world_mut();
    world.spawn(Window {
        resolution: (W, H).into(),
        ..default()
    });
    let camera = world
        .query_filtered::<Entity, With<MainCamera>>()
        .single(world)
        .expect("a camera");
    world
        .entity_mut(camera)
        .insert(bevy::camera::RenderTarget::Image(target.into()));
    look(&mut walk, at, false, 1.0);
    walk
}

pub(crate) fn look(walk: &mut Walk, at: Pos, iso: bool, zoom: f32) {
    let world = walk.app.world_mut();
    world.resource_mut::<View>().z = at.z;
    world.resource_mut::<View>().iso = iso;
    for _ in 0..3 {
        walk.app.update();
    }
    let world = walk.app.world_mut();
    let spot = tile_world(
        world.resource::<View>(),
        world.resource::<Sim>().world.map(),
        at,
    );
    let (mut t, mut p) = world
        .query_filtered::<(&mut Transform, &mut Projection), With<MainCamera>>()
        .single_mut(world)
        .expect("a camera");
    (t.translation.x, t.translation.y) = (spot.x, spot.y);
    if let Projection::Orthographic(o) = &mut *p {
        o.scale = zoom;
    }
    for _ in 0..40 {
        walk.app.update();
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_rain_storm_and_snow() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        let name = format!("{weather:?}").to_lowercase();
        let at = Pos::new(32, 30, Z);
        let mut walk = fort(sim, at, true);
        let views = [
            ("flat", at, false, 1.0),
            ("iso", at, true, 1.0),
            ("iso-roof", at.up(), true, 1.0),
            ("flat-shaft", Pos::new(34, 27, Z - 3), false, 0.5),
            ("iso-shaft", Pos::new(34, 27, Z - 3), true, 0.5),
            ("flat-far", at, false, 2.5),
        ];
        for (view, at, iso, zoom) in views {
            look(&mut walk, at, iso, zoom);
            for moment in 1..=2 {
                walk.app.world_mut().resource_mut::<Rain>().secs = 20.0 + 0.11 * f64::from(moment);
                let file = pictures().join(format!("{view}-{name}-{moment}.png"));
                let target = walk.target.clone();
                shoot(&mut walk.app, target, file.to_str().expect("a path"));
            }
        }
    }
}

/// Middle and slowest-of-20 frame in milliseconds, over some seconds of play.
pub(crate) fn pace(walk: &mut Walk) -> (f32, f32) {
    let mut times = Vec::new();
    for i in 0..360 {
        let start = std::time::Instant::now();
        walk.app.update();
        if i >= 60 {
            times.push(start.elapsed().as_secs_f32() * 1000.0);
        }
    }
    times.sort_by(f32::total_cmp);
    (times[times.len() / 2], times[times.len() * 19 / 20])
}

#[test]
#[ignore = "timing with the GPU"]
fn frame_times_with_and_without_rain() {
    let mut sim = new_sim(1, 8);
    until(&mut sim, Weather::Storm);
    while sim.world.tick() % sim::DAY_TICKS != 1 {
        sim.world.step();
    }
    let at = Pos::new(64, 64, Z);
    let mut walk = fort(sim, at, false);
    let timed = |walk: &mut Walk, name: &str| {
        for round in 1..=3 {
            for (falls, rain) in [("without", 0), ("storm", 100)] {
                let mut sim = walk.app.world_mut().resource_mut::<Sim>();
                climate(&mut sim, 20, rain);
                sim.paused = false;
                sim.speed = 0;
                if falls == "storm" {
                    until(&mut sim, Weather::Storm);
                }
                let (middle, slow) = pace(walk);
                let weather = walk.app.world().resource::<Sim>().world.weather();
                println!(
                    "{name} {falls} round {round} ({weather:?}): median {middle:.2} ms, 95% {slow:.2} ms"
                );
            }
        }
        walk.app.world_mut().resource_mut::<Sim>().paused = true;
    };
    timed(&mut walk, "flat");
    look(&mut walk, at, true, 1.0);
    timed(&mut walk, "iso");
    look(&mut walk, at, false, 4.0);
    timed(&mut walk, "flat zoomed out");
    look(&mut walk, at, true, 4.0);
    timed(&mut walk, "iso zoomed out");
    walk.enter();
    timed(&mut walk, "first person");
}
