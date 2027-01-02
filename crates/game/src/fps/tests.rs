use super::atlas::Atlas;
use super::cards::{Side, facing, shows, side};
use super::hands::{Choice, Offer, Ring, What, aim};
use super::hud::{Gauge, News, gauges};
use super::mesh::{self, ChunkMesh};
use super::orders::{Pick, target};
use super::scene::LEVEL;
use super::scene::{Grid, Kind};
use super::slots::{Count, Slot};
use super::view::{Door, Session, outdoor_colour, sky_colour, sky_step};
use super::walk::Eye;
use crate::action::{Action, dispatch};
use crate::render::{Decor, Facing};
use crate::shell_spawn::MainCamera;
use crate::shell_spawn::UiButton;
use crate::ui::theme;
use crate::view::View;
use crate::{Screen, Sim};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorGrabMode, CursorOptions};
use sim::{Folk, Map, MaterialId, Pos, Shape, Tile, material};

const Z: i32 = 8;

fn rock() -> Map {
    Map::new(
        2,
        2,
        1,
        Tile::new(material::STONE, Shape::Wall).with_revealed(false),
    )
}

fn set(map: &mut Map, x: i32, y: i32, z: i32, shape: Shape) {
    let m = if shape == Shape::Open {
        material::AIR
    } else {
        material::STONE
    };
    map.set(Pos::new(x, y, z), Tile::new(m, shape).with_revealed(true));
}

/// A passage one tile wide running east from (2, 2) to (6, 2).
fn passage() -> Map {
    let mut map = rock();
    for x in 2..=6 {
        set(&mut map, x, 2, Z, Shape::Floor);
    }
    set(&mut map, 7, 2, Z, Shape::Wall);
    map
}

fn grid(map: &Map) -> Grid {
    Grid::build(map, |_| Vec::new())
}

fn at(x: i32, y: i32) -> Eye {
    Eye::at(Pos::new(x, y, Z))
}

fn built(grid: &Grid) -> ChunkMesh {
    mesh::build(grid, &mut Atlas::default(), (0, 0, 0))
}

fn triangles(m: &ChunkMesh) -> usize {
    m.layers.iter().map(mesh::Quads::triangles).sum()
}

#[test]
fn a_name_on_a_coffin_is_drawn_and_drawn_again_when_it_changes() {
    let map = passage();
    let mut g = grid(&map);
    let bare = triangles(&built(&g));
    let p = Pos::new(3, 2, Z);
    let named = |n: &str| std::collections::BTreeMap::from([(p, n.to_string())]);
    let here = vec![(0, 0, Z / sim::CHUNK)];
    assert_eq!(g.set_names(Z, named("Ida Fen")), here);
    assert!(g.set_names(Z, named("Ida Fen")).is_empty());
    let drawn = super::plate::strokes("Ida Fen").len() + 1;
    assert_eq!(triangles(&built(&g)), bare + 2 * drawn);
    assert_eq!(g.set_names(Z, named("Bo Fen")), here);
    assert!(g.set_names(Z + 1, Default::default()).is_empty());
    assert_eq!(g.set_names(Z, Default::default()), here);
    assert_eq!(triangles(&built(&g)), bare);
}

#[test]
fn nothing_unseen_shows_in_the_mesh() {
    let plain = passage();
    let mut secret = passage();
    // Silver, a room and water behind the rock, none of it seen.
    let gold: MaterialId = material::SILVER;
    for x in 2..=6 {
        secret.set(Pos::new(x, 4, Z), Tile::new(gold, Shape::Wall));
        secret.set(Pos::new(x, 5, Z), Tile::new(material::AIR, Shape::Open));
        secret.set(Pos::new(x, 6, Z), Tile::new(material::WATER, Shape::Liquid));
    }
    let decor = |_| {
        let mut marks = vec![Decor::default(); 32 * 32];
        marks[5 * 32 + 3].water = 7;
        marks[5 * 32 + 3].fire = true;
        marks
    };
    let hidden = Grid::build(&secret, decor);
    assert_eq!(hidden.cell(Pos::new(3, 5, Z)).kind, Kind::Hidden);
    assert_eq!(built(&hidden), built(&grid(&plain)));
}

#[test]
fn faces_nothing_can_see_are_left_out() {
    // Solid rock, seen or not, has no face to draw.
    assert_eq!(triangles(&built(&grid(&rock()))), 0);
    let mut one = rock();
    set(&mut one, 4, 4, Z, Shape::Floor);
    // One dug tile: its floor, four walls and the ceiling over it.
    assert_eq!(triangles(&built(&grid(&one))), 6 * 2);
    set(&mut one, 5, 4, Z, Shape::Floor);
    // Two side by side: no wall between them.
    assert_eq!(triangles(&built(&grid(&one))), 10 * 2);
}

#[test]
fn a_level_read_again_names_only_the_chunks_that_changed() {
    let mut map = passage();
    let mut grid = grid(&map);
    assert_eq!(grid.set_level(&map, Z, &[]), []);
    set(&mut map, 7, 2, Z, Shape::Floor);
    let dirty = grid.set_level(&map, Z, &[]);
    assert!(dirty.contains(&(0, 0, 0)), "{dirty:?}");
    assert!(!dirty.contains(&(1, 1, 0)), "{dirty:?}");
    assert_eq!(grid.set_level(&map, Z, &[]), []);
    // Past a chunk's edge the neighbour is drawn again too.
    set(&mut map, 15, 2, Z, Shape::Floor);
    let dirty = grid.set_level(&map, Z, &[]);
    assert!(dirty.contains(&(1, 0, 0)), "{dirty:?}");
}

#[test]
fn walls_stop_the_eye() {
    let grid = grid(&passage());
    let mut eye = at(2, 2);
    eye.walk(&grid, 20.0, 0.0, 0.0);
    assert!(eye.x > 6.5 && eye.x < 6.8, "{}", eye.x);
    eye.walk(&grid, 0.0, 9.0, 0.0);
    assert!(eye.y > 2.5 && eye.y < 2.8, "{}", eye.y);
    eye.walk(&grid, -9.0, -9.0, 0.0);
    assert_eq!(eye.tile(), Pos::new(2, 2, Z));
    assert!(eye.x >= 2.25 && eye.y >= 2.25);
}

#[test]
fn a_shut_door_or_hatch_and_a_raised_bridge_stop_the_eye() {
    let mut map = passage();
    let shut = map
        .get(Pos::new(4, 2, Z))
        .expect("inside")
        .with_blocked(true);
    map.set(Pos::new(4, 2, Z), shut);
    let mut eye = at(2, 2);
    eye.walk(&grid(&map), 5.0, 0.0, 0.0);
    assert_eq!(eye.tile().x, 3);
    // A raised bridge is a wall in its place.
    set(&mut map, 4, 2, Z, Shape::Wall);
    let mut eye = at(2, 2);
    eye.walk(&grid(&map), 5.0, 0.0, 0.0);
    assert_eq!(eye.tile().x, 3);
    set(&mut map, 4, 2, Z, Shape::Floor);
    let mut eye = at(2, 2);
    eye.walk(&grid(&map), 3.0, 0.0, 0.0);
    assert_eq!(eye.tile().x, 5);
}

#[test]
fn a_stair_carries_the_eye_up_and_down() {
    let mut map = passage();
    set(&mut map, 4, 2, Z, Shape::Stair);
    set(&mut map, 4, 2, Z + 1, Shape::Stair);
    set(&mut map, 5, 2, Z + 1, Shape::Floor);
    let grid = grid(&map);
    // Looking level, the eye walks past the stair.
    let mut eye = at(3, 2);
    eye.walk(&grid, 2.0, 0.0, 0.0);
    assert_eq!(eye.tile(), Pos::new(5, 2, Z));
    let mut eye = at(3, 2);
    eye.walk(&grid, 1.0, 0.0, 0.0);
    eye.walk(&grid, 1.25, 0.0, 0.8);
    assert_eq!(eye.tile(), Pos::new(4, 2, Z + 1));
    assert_eq!(eye.climb, 0.0);
    eye.walk(&grid, 1.0, 0.0, 0.0);
    assert_eq!(eye.tile(), Pos::new(5, 2, Z + 1));
    eye.walk(&grid, -1.0, 0.0, 0.0);
    eye.walk(&grid, 0.0, 1.3, -0.8);
    assert_eq!(eye.tile(), Pos::new(4, 2, Z));
}

#[test]
fn a_ramp_carries_the_eye_up_and_back_down() {
    let mut map = passage();
    set(&mut map, 5, 2, Z, Shape::Ramp);
    set(&mut map, 6, 2, Z, Shape::Wall);
    set(&mut map, 5, 2, Z + 1, Shape::Open);
    set(&mut map, 6, 2, Z + 1, Shape::Floor);
    set(&mut map, 7, 2, Z + 1, Shape::Floor);
    let grid = grid(&map);
    let mut eye = at(3, 2);
    let low = eye.height(&grid);
    eye.walk(&grid, 4.0, 0.0, 0.0);
    assert_eq!(eye.tile(), Pos::new(7, 2, Z + 1));
    assert!(eye.height(&grid) > low + 1.0);
    eye.walk(&grid, -4.0, 0.0, 0.0);
    assert_eq!(eye.tile(), Pos::new(3, 2, Z));
    assert_eq!(eye.height(&grid), low);
}

#[test]
fn a_pit_does_not_swallow_the_eye() {
    let mut map = passage();
    set(&mut map, 4, 2, Z, Shape::Open);
    for z in Z - 3..Z {
        set(&mut map, 4, 2, z, Shape::Open);
    }
    set(&mut map, 4, 2, Z - 4, Shape::Floor);
    let grid = grid(&map);
    let mut eye = at(2, 2);
    eye.walk(&grid, 6.0, 0.0, -1.0);
    assert_eq!(eye.tile(), Pos::new(3, 2, Z));
}

#[test]
fn an_eye_whose_floor_is_dug_away_is_stood_somewhere() {
    let mut map = passage();
    set(&mut map, 4, 2, Z, Shape::Open);
    let grid = grid(&map);
    let mut eye = at(4, 2);
    eye.walk(&grid, 0.0, 0.0, 0.0);
    assert!(grid.walkable(eye.tile()), "{eye:?}");
}

#[test]
fn a_walker_shows_the_side_the_eye_would_see() {
    let north = Vec2::new(0.0, -1.0);
    // Looking north at someone walking away, toward, and across.
    assert_eq!(side(north, north), Side::Back);
    assert_eq!(side(-north, north), Side::Front);
    assert_eq!(side(Vec2::ZERO, north), Side::Front);
    let east = Vec2::X;
    assert_eq!(side(east, north), Side::Across { leftward: false });
    assert_eq!(side(-east, north), Side::Across { leftward: true });
}

#[test]
fn a_person_shows_the_drawing_of_the_side_turned_to_the_eye() {
    // The walker stands north of the eye and faces each way in turn.
    let north = Vec2::new(0.0, -1.0);
    let seen = |heading| shows(side(heading, north), true, false);
    assert_eq!(seen(north), (Facing::Back, false));
    assert_eq!(seen(-north), (Facing::Front, false));
    assert_eq!(seen(Vec2::X), (Facing::Side, false));
    assert_eq!(seen(-Vec2::X), (Facing::Side, true));
    // The eye walking round a walker who stands still sees every side.
    let round =
        [Vec2::Y, -Vec2::Y, Vec2::X, -Vec2::X].map(|eye| shows(side(Vec2::Y, eye), true, false).0);
    assert_eq!(
        round,
        [Facing::Back, Facing::Front, Facing::Side, Facing::Side]
    );
}

#[test]
fn a_card_turns_to_face_the_eye() {
    for eye in [Vec3::new(5.0, 9.0, 0.0), Vec3::new(-2.0, 0.0, -3.0)] {
        let card = Vec3::new(1.0, 1.0, 1.0);
        let face = facing(card, eye) * Vec3::Z;
        let flat = Vec3::new(eye.x - card.x, 0.0, eye.z - card.z).normalize();
        assert!(face.distance(flat) < 1e-4, "{face:?} {flat:?}");
    }
}

/// The view alone on a colony, with the input it reads.
fn app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ))
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .init_asset::<TextureAtlasLayout>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<AccumulatedMouseMotion>()
    .insert_state(Screen::Playing)
    .add_plugins(super::plugin);
    let sim = crate::new_sim(3, 2);
    let mut view = crate::tests::test_view();
    view.binds = crate::KEYS.to_vec();
    view.z = 9;
    view.zoom = 2.0;
    view.selected = Some(View::adults(&sim.world)[0]);
    app.insert_resource(sim)
        .insert_resource(view)
        .insert_resource(crate::systems::Looks {
            people: crate::people_art::PeopleArt::new(Box::new(crate::render::Baked::new())),
            animals: Vec::new(),
            monsters: Default::default(),
            layouts: Default::default(),
        });
    let camera = app
        .world_mut()
        .spawn((Camera2d, MainCamera, Transform::from_xyz(12.0, 34.0, 0.0)))
        .id();
    let cursor = app.world_mut().spawn(CursorOptions::default()).id();
    (app, camera, cursor)
}

fn press(app: &mut App, action: Action) {
    app.world_mut()
        .resource_scope(|world, mut view: Mut<View>| {
            let mut sim = world.resource_mut::<Sim>();
            dispatch(&mut view, &mut sim, action);
        });
}

fn inside(app: &App) -> bool {
    app.world().contains_resource::<Session>()
}

fn enter(app: &mut App) {
    press(app, Action::FirstPerson);
    app.update();
    assert!(inside(app));
    for _ in 0..100 {
        if app.world().resource::<Session>().shown {
            return;
        }
        app.update();
    }
    panic!("the eye never took over");
}

fn tap(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(key);
    keys.clear();
    app.update();
}

/// Moves the year so that the selected citizen is `age` years old.
fn aged(app: &mut App, age: impl Fn(Folk) -> i32) {
    let id = app.world().resource::<View>().selected.expect("selected");
    let mut sim = app.world_mut().resource_mut::<Sim>();
    let person = sim.world.citizens().get(id).and_then(|c| c.person);
    let mut people = sim.world.people().clone();
    let who = people.get(person.expect("registered"));
    people.year = who.born + age(who.folk);
    sim.world.set_people(people);
}

#[test]
fn a_child_is_played_and_a_baby_is_not() {
    let (mut app, ..) = app();
    aged(&mut app, |folk| folk.adult_age() - 1);
    enter(&mut app);
    press(&mut app, Action::FirstPerson);
    app.update();
    assert!(!inside(&app));
    aged(&mut app, |_| 0);
    press(&mut app, Action::FirstPerson);
    app.update();
    assert!(!inside(&app));
    assert!(app.world().resource::<View>().first_person.is_none());
}

#[test]
fn the_fort_stays_up_until_the_eye_has_its_textures() {
    let (mut app, fort, _) = app();
    press(&mut app, Action::FirstPerson);
    app.update();
    let session = app.world().resource::<Session>();
    assert!(!session.shown);
    let active = |app: &App, camera: Entity| {
        let of = app.world().entity(camera).get::<Camera>();
        of.expect("camera").is_active
    };
    let eye = session.camera;
    assert!(active(&app, fort) && !active(&app, eye));
    for _ in 0..100 {
        app.update();
    }
    assert!(!active(&app, fort) && active(&app, app.world().resource::<Session>().camera));
}

#[test]
fn leaving_gives_the_fort_view_back_as_it_was() {
    let (mut app, camera, _) = app();
    enter(&mut app);
    let world = app.world();
    assert!(
        !world
            .entity(camera)
            .get::<Camera>()
            .expect("camera")
            .is_active
    );
    for _ in 0..20 {
        app.update();
    }
    tap(&mut app, KeyCode::Escape);
    assert!(!inside(&app));
    let world = app.world();
    let fort = world.entity(camera);
    assert!(fort.get::<Camera>().expect("camera").is_active);
    assert!(!fort.contains::<bevy::ui::IsDefaultUiCamera>());
    let placed = fort.get::<Transform>().expect("placed").translation;
    assert_eq!(placed, Vec3::new(12.0, 34.0, 0.0));
    let view = world.resource::<View>();
    assert_eq!((view.z, view.zoom), (9, 2.0));
    assert!(view.selected.is_some());
    // Nothing of the view is left behind.
    let mut drawn = app.world_mut().query::<&Mesh3d>();
    assert_eq!(drawn.iter(app.world()).count(), 0);
}

/// One frame of the game: the player's orders, a tenth of a second and
/// the ticks in it.
fn frame(app: &mut App) {
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world.apply_pending();
    if !sim.paused {
        for _ in 0..crate::SPEEDS[sim.speed] as u32 / 10 {
            sim.world.step();
        }
    }
    app.update();
}

/// The view with time running, a tenth of a second a frame.
fn running() -> App {
    let (mut app, ..) = app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(100),
    ));
    enter(&mut app);
    frame(&mut app);
    app
}

fn hold(app: &mut App, key: KeyCode, down: bool) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    if down {
        keys.press(key);
    } else {
        keys.release(key);
    }
    keys.clear();
}

fn body(app: &App) -> Pos {
    let who = app.world().resource::<Session>().who;
    let sim = app.world().resource::<Sim>();
    sim.world.citizens().get(who).expect("alive").pos
}

fn played(app: &App) -> Option<sim::CitizenId> {
    app.world().resource::<Sim>().world.played()
}

#[test]
fn going_in_plays_the_citizen_and_leaving_lets_them_go() {
    let mut app = running();
    let who = app.world().resource::<Session>().who;
    assert_eq!(played(&app), Some(who));
    tap(&mut app, KeyCode::Escape);
    frame(&mut app);
    assert!(!inside(&app));
    assert_eq!(played(&app), None);
    enter(&mut app);
    frame(&mut app);
    assert_eq!(played(&app), Some(who));
    // Leaving the play screen lets them go too.
    app.world_mut()
        .resource_mut::<NextState<Screen>>()
        .set(Screen::Title);
    app.update();
    app.world_mut().resource_mut::<Sim>().world.apply_pending();
    assert_eq!(played(&app), None);
}

#[test]
fn the_body_follows_the_eye_and_the_eye_does_not_run_ahead() {
    let mut app = running();
    let start = body(&app);
    hold(&mut app, KeyCode::KeyW, true);
    let mut far = 0;
    for _ in 0..30 {
        frame(&mut app);
        let (eye, at) = (app.world().resource::<Session>().eye.tile(), body(&app));
        let apart = (eye.x - at.x).abs().max((eye.y - at.y).abs());
        assert!(apart <= 3, "{eye:?} {at:?}");
        far = far.max((at.x - start.x).abs().max((at.y - start.y).abs()));
    }
    assert!(far >= 3, "only {far} tiles");
    hold(&mut app, KeyCode::KeyW, false);
    for _ in 0..20 {
        frame(&mut app);
    }
    assert_eq!(app.world().resource::<Session>().eye.tile(), body(&app));
}

#[test]
fn nobody_walks_while_the_fort_is_paused() {
    let mut app = running();
    app.world_mut().resource_mut::<Sim>().paused = true;
    let start = app.world().resource::<Session>().eye;
    hold(&mut app, KeyCode::KeyW, true);
    for _ in 0..10 {
        frame(&mut app);
    }
    assert_eq!(app.world().resource::<Session>().eye, start);
    assert_ne!(turned(&mut app), Vec2::ZERO);
}

#[test]
fn an_eye_the_body_cannot_follow_goes_back() {
    let mut app = running();
    let at = body(&app);
    // The fort has a wall where the eye was let through.
    app.world_mut().resource_mut::<Session>().eye = Eye::at(at.offset(0, 0, 2));
    for _ in 0..10 {
        frame(&mut app);
    }
    let session = app.world().resource::<Session>();
    assert_eq!(session.eye.tile(), body(&app));
}

#[test]
fn on_auto_the_citizen_lives_and_the_eye_rides_along() {
    let mut app = running();
    let who = app.world().resource::<Session>().who;
    tap(&mut app, KeyCode::KeyR);
    frame(&mut app);
    assert!(app.world().resource::<Session>().auto);
    assert_eq!(played(&app), None);
    app.world_mut().resource_mut::<Session>().eye = at(1, 1);
    frame(&mut app);
    assert_eq!(app.world().resource::<Session>().eye.tile(), body(&app));
    // A step takes over again.
    hold(&mut app, KeyCode::KeyW, true);
    frame(&mut app);
    frame(&mut app);
    assert!(!app.world().resource::<Session>().auto);
    assert_eq!(played(&app), Some(who));
    hold(&mut app, KeyCode::KeyW, false);
    // So does a click, and the button turns it on.
    app.world_mut().resource_mut::<Session>().auto = true;
    click(&mut app, MouseButton::Left);
    assert!(!app.world().resource::<Session>().auto);
    click(&mut app, MouseButton::Right);
    let button = app
        .world_mut()
        .query::<(Entity, &UiButton)>()
        .iter(app.world())
        .find(|(_, b)| b.0 == Action::PlayAuto)
        .expect("a button")
        .0;
    app.world_mut().entity_mut(button).insert(Hovered(true));
    app.update();
    click(&mut app, MouseButton::Left);
    assert!(app.world().resource::<Session>().auto);
}

#[test]
fn the_gauges_follow_needs_and_wounds() {
    let mut app = running();
    let who = app.world().resource::<Session>().who;
    let sim = app.world_mut().resource_mut::<Sim>().into_inner();
    let before = gauges(&sim.world, who);
    assert_eq!(before[0], (1.0, theme::GOOD));
    for _ in 0..sim::Need::Thirst.def().urgent {
        sim.world.step();
    }
    let after = gauges(&sim.world, who);
    assert!(after[2].0 < before[2].0);
    assert_eq!(after[2].1, theme::BAD);
    app.update();
    let mut bars = app.world_mut().query::<(&Gauge, &Node)>();
    let mut drawn: Vec<_> = bars
        .iter(app.world())
        .map(|(g, node)| (g.0, node.width))
        .collect();
    drawn.sort_by_key(|&(i, _)| i);
    let wanted: Vec<_> = (0..4)
        .map(|i| (i, Val::Percent((after[i].0 * 100.0).round())))
        .collect();
    assert_eq!(drawn, wanted);
}

#[test]
fn pause_and_speed_keys_work_in_the_view() {
    let (mut app, ..) = app();
    enter(&mut app);
    tap(&mut app, KeyCode::Space);
    assert!(app.world().resource::<Sim>().paused);
    press(&mut app, Action::Speed(1));
    app.update();
    let sim = app.world().resource::<Sim>();
    assert_eq!((sim.paused, sim.speed), (false, 1));
    assert!(inside(&app));
}

fn grab(app: &App, cursor: Entity) -> CursorGrabMode {
    let options = app.world().entity(cursor).get::<CursorOptions>();
    options.expect("cursor").grab_mode
}

fn click(app: &mut App, button: MouseButton) {
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.press(button);
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    mouse.release(button);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
}

/// Moves the mouse for one frame and says how far the head turned.
fn turned(app: &mut App) -> Vec2 {
    let head = |app: &App| {
        let s = app.world().resource::<Session>();
        Vec2::new(s.yaw, s.pitch)
    };
    let before = head(app);
    app.world_mut()
        .resource_mut::<AccumulatedMouseMotion>()
        .delta = Vec2::new(40.0, 20.0);
    app.update();
    app.world_mut()
        .resource_mut::<AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    head(app) - before
}

#[test]
fn the_mouse_turns_the_head_with_no_button_and_does_not_walk() {
    let (mut app, _, cursor) = app();
    enter(&mut app);
    app.update();
    assert_eq!(grab(&app, cursor), CursorGrabMode::Locked);
    let start = app.world().resource::<Session>().eye;
    let by = turned(&mut app);
    assert!(by.x < -0.1 && by.y < -0.05, "{by}");
    let now = app.world().resource::<Session>().eye;
    assert_eq!((now.x, now.y), (start.x, start.y));
}

#[test]
fn a_right_click_frees_the_pointer_and_a_click_on_the_fort_takes_it_back() {
    let (mut app, _, cursor) = app();
    enter(&mut app);
    click(&mut app, MouseButton::Right);
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
    assert_eq!(turned(&mut app), Vec2::ZERO);
    let start = app.world().resource::<Session>().eye;
    click(&mut app, MouseButton::Left);
    assert_eq!(grab(&app, cursor), CursorGrabMode::Locked);
    let now = app.world().resource::<Session>().eye;
    assert_eq!((now.x, now.y), (start.x, start.y), "that click walked");
    assert_ne!(turned(&mut app), Vec2::ZERO);
}

#[test]
fn buttons_are_clicked_only_with_the_pointer_free() {
    let (mut app, _, cursor) = app();
    enter(&mut app);
    let pause = app
        .world_mut()
        .query::<(Entity, &UiButton)>()
        .iter(app.world())
        .find(|(_, b)| b.0 == Action::TogglePause)
        .expect("a pause button")
        .0;
    app.world_mut().entity_mut(pause).insert(Hovered(true));
    app.update();
    click(&mut app, MouseButton::Left);
    assert!(!app.world().resource::<Sim>().paused);
    click(&mut app, MouseButton::Right);
    click(&mut app, MouseButton::Left);
    assert!(app.world().resource::<Sim>().paused);
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
}

#[test]
fn leaving_or_another_window_frees_the_pointer() {
    let (mut app, _, cursor) = app();
    enter(&mut app);
    app.update();
    tap(&mut app, KeyCode::Escape);
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
    enter(&mut app);
    app.update();
    // A menu opening takes the player back.
    app.world_mut().resource_mut::<View>().menu = true;
    app.update();
    assert!(!inside(&app));
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
    // Closing it does not go back in by itself.
    app.world_mut().resource_mut::<View>().menu = false;
    app.update();
    assert!(!inside(&app));
    enter(&mut app);
    app.update();
    let window = app.world_mut().spawn(Window::default()).id();
    app.world_mut()
        .get_mut::<Window>(window)
        .expect("window")
        .focused = false;
    app.update();
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
    app.world_mut()
        .get_mut::<Window>(window)
        .expect("window")
        .focused = true;
    app.update();
    assert_eq!(grab(&app, cursor), CursorGrabMode::None);
    assert!(inside(&app));
}

#[test]
fn holding_the_left_button_does_not_walk() {
    let mut app = running();
    let start = app.world().resource::<Session>().eye;
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    for _ in 0..10 {
        frame(&mut app);
    }
    assert_eq!(app.world().resource::<Session>().eye, start);
}

#[test]
fn a_death_or_a_load_brings_the_player_back() {
    let (mut app, ..) = app();
    enter(&mut app);
    app.world_mut().resource_mut::<Sim>().era += 1;
    app.update();
    assert!(!inside(&app));
    enter(&mut app);
    // The citizen is gone from the world.
    app.world_mut().resource_mut::<Sim>().world = sim::World::new(rock());
    app.update();
    assert!(!inside(&app));
    assert!(app.world().resource::<View>().first_person.is_none());
    app.update();
}

#[test]
fn news_shows_in_the_view_and_goes_away_by_itself() {
    let mut app = running();
    let shown = |app: &mut App| {
        let mut news = app.world_mut().query::<(&News, &Visibility)>();
        *news.single(app.world()).expect("one").1 != Visibility::Hidden
    };
    assert!(!shown(&mut app));
    app.world_mut().resource_mut::<Sim>().paused = true;
    app.world_mut().resource_mut::<View>().status = Some("Paused: a raid".into());
    for _ in 0..200 {
        app.update();
    }
    assert!(inside(&app));
    assert!(shown(&mut app), "gone before time ran");
    let mut texts = app.world_mut().query::<&Text>();
    assert!(texts.iter(app.world()).any(|t| t.0 == "Paused: a raid"));
    app.world_mut().resource_mut::<Sim>().paused = false;
    for _ in 0..100 {
        app.update();
    }
    assert!(!shown(&mut app));
}

/// Steps the fort until the sky is a few steps on.
fn later(app: &mut App) -> u8 {
    let mut sim = app.world_mut().resource_mut::<Sim>();
    let from = sky_step(sim.world.tick());
    while sky_step(sim.world.tick()).abs_diff(from) < 8 {
        sim.world.step();
    }
    let day = sky_step(sim.world.tick());
    app.update();
    day
}

#[test]
fn loose_things_under_the_sky_follow_the_hour_and_keep_their_picture() {
    let (mut app, ..) = app();
    // Into the entering frame only, so the day has yet to be set.
    press(&mut app, Action::FirstPerson);
    app.update();
    let first = app.world().resource::<Session>().still.clone();
    assert!(first.keys().any(|k| k.1), "nothing lies under the sky");
    for _ in 0..100 {
        app.update();
    }
    // A thing under a roof, which the hour leaves alone.
    let dim = Color::srgb(0.85, 0.85, 0.85);
    let roofed = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial::from_color(dim));
    app.world_mut()
        .resource_mut::<Session>()
        .still
        .insert((URect::default(), false), roofed.clone());
    let day = later(&mut app);
    let session = app.world().resource::<Session>();
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    let images = app.world().resource::<Assets<Image>>();
    assert_eq!(materials.get(&roofed).expect("kept").base_color, dim);
    for (&(rect, outdoor), handle) in &first {
        assert_eq!(session.still[&(rect, outdoor)], *handle);
        let material = materials.get(handle).expect("kept");
        if outdoor {
            assert_eq!(material.base_color, outdoor_colour(day));
        }
        let texture = material.base_color_texture.as_ref().expect("textured");
        let picture = images.get(texture).expect("the atlas");
        // Bevy writes later paint into the texture the material holds.
        use bevy::render::render_resource::TextureUsages;
        let usage = picture.texture_descriptor.usage;
        assert!(usage.contains(TextureUsages::COPY_DST));
        let (side, data) = (picture.width(), picture.data.as_ref().expect("kept"));
        let painted = (rect.min.y..rect.max.y)
            .flat_map(|y| (rect.min.x..rect.max.x).map(move |x| (y * side + x) as usize))
            .any(|i| data[i * 4 + 3] > 0);
        assert!(painted, "blank slot {rect:?}");
    }
}

#[test]
fn an_open_door_stays_in_its_own_tile_and_level() {
    let (mut app, ..) = app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(50),
    ));
    enter(&mut app);
    let p = app.world().resource::<Session>().eye.tile();
    for (side, jamb) in [
        ((-1, 0), Vec3::NEG_X),
        ((1, 0), Vec3::X),
        ((0, -1), Vec3::NEG_Z),
    ] {
        let mut map = rock();
        set(&mut map, 2, 2, Z, Shape::Floor);
        for (x, y) in [(1, 2), (3, 2), (2, 1), (2, 3)] {
            set(&mut map, x, y, Z, Shape::Floor);
        }
        set(&mut map, 2 + side.0, 2 + side.1, Z, Shape::Wall);
        let slab_at = Pos::new(2, 2, Z);
        assert_eq!(mesh::jamb(&grid(&map), slab_at), jamb);
        let slab = mesh::door(&mut Atlas::default(), &grid(&map), slab_at);
        let shut = Vec3::new(p.x as f32 + 0.5, p.z as f32 * LEVEL, p.y as f32 + 0.5);
        let door = app
            .world_mut()
            .spawn((Door(p, jamb), Transform::from_translation(shut)))
            .id();
        for _ in 0..20 {
            app.update();
        }
        let open = *app.world().get::<Transform>(door).expect("a door");
        let width = open.scale.dot(jamb.abs());
        assert!(width < 0.2, "did not open: {width}");
        for &at in &slab.positions {
            let at = open.transform_point(Vec3::from(at)) - shut;
            assert!((0.0..=LEVEL + 1e-4).contains(&at.y), "{at}");
            assert!(at.x.abs() <= 0.5 + 1e-4 && at.z.abs() <= 0.5 + 1e-4, "{at}");
        }
        app.world_mut().despawn(door);
    }
}

#[test]
fn the_eye_rests_on_the_first_useful_thing_in_reach() {
    let mut map = passage();
    set(&mut map, 2, 3, Z, Shape::Floor);
    let grid = grid(&map);
    let (east, south) = (-std::f32::consts::FRAC_PI_2, std::f32::consts::PI);
    let p = |x: i32, y: i32| Pos::new(x, y, Z);
    let eye = at(3, 2);
    let seen = |way, useful: &[Pos]| aim(&grid, &eye, way, |q| useful.contains(&q));
    assert_eq!(seen((east, -0.3), &[p(4, 2), p(5, 2)]), Some(p(4, 2)));
    assert_eq!(seen((east, -0.3), &[p(5, 2)]), Some(p(5, 2)));
    assert_eq!(seen((east, -0.3), &[p(6, 2)]), None, "too far");
    assert_eq!(
        seen((east, -1.0), &[p(5, 2)]),
        None,
        "the line meets the floor"
    );
    // South is rock, and the tile behind it is out of sight.
    assert_eq!(seen((south, 0.0), &[p(3, 4)]), None);
    assert_eq!(seen((south, 0.0), &[p(3, 3)]), Some(p(3, 3)));
    // Underfoot only when looked at.
    assert_eq!(seen((east, -0.3), &[p(3, 2)]), None);
    assert_eq!(seen((east, -1.4), &[p(3, 2)]), Some(p(3, 2)));
}

#[test]
fn no_plant_stops_a_step_or_the_aim() {
    use crate::render::{PlantLook, PlotLook, PlotStage};
    let map = passage();
    let bare = grid(&map);
    let crops = sim::CropKind::ALL.map(|kind| Decor {
        plot: Some(PlotLook {
            crop: Some(kind),
            stage: PlotStage::Ripe,
            fed: true,
            soil: false,
        }),
        ..default()
    });
    let plants = sim::PlantKind::ALL.map(|kind| Decor {
        plant: Some(PlantLook {
            kind,
            grown: true,
            ripe: true,
            marked: false,
            form: 0,
            land: crate::land::Land::Meadow,
            wet: false,
        }),
        ..default()
    });
    for thing in crops.into_iter().chain(plants) {
        let grown = Grid::build(&map, |_| vec![thing; 32 * 32]);
        let eyes = [&bare, &grown].map(|grid| {
            let mut eye = at(2, 2);
            for _ in 0..40 {
                eye.walk(grid, 0.1, 0.02, 0.0);
            }
            (eye.x, eye.y, eye.tile())
        });
        assert_eq!(eyes[0], eyes[1], "{thing:?}");
        for pitch in [-0.1, -0.3, -0.5, -1.0, -1.4] {
            for to in [3, 4, 5] {
                let seen = [&bare, &grown].map(|grid| {
                    let way = (-std::f32::consts::FRAC_PI_2, pitch);
                    aim(grid, &at(3, 2), way, |q| q == Pos::new(to, 2, Z))
                });
                assert_eq!(seen[0], seen[1], "{thing:?}");
            }
        }
    }
}

fn choices(app: &mut App) -> Vec<(Entity, sim::Deed)> {
    let mut all = app.world_mut().query::<(Entity, &Choice)>();
    all.iter(app.world())
        .filter_map(|(e, c)| match c.1 {
            What::Do(deed) => Some((e, deed)),
            What::Order(_) | What::Queue(_) => None,
        })
        .collect()
}

/// Someone with `amount` pears at their feet, looking down at them.
fn over_pears(amount: u16) -> App {
    let mut app = running();
    let at = body(&app);
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world.submit(sim::Command::AddGoods {
        at,
        material: material::PEARS,
        amount,
    });
    app.world_mut().resource_mut::<Session>().pitch = -1.4;
    frame(&mut app);
    app
}

/// What the left button would do, if anything.
fn offer(app: &mut App) -> Option<String> {
    let mut offers = app
        .world_mut()
        .query_filtered::<(&Visibility, &Children), With<Offer>>();
    let (shown, children) = offers.single(app.world()).expect("one offer");
    let text = app.world().get::<Text>(children[0]).expect("words");
    (*shown == Visibility::Inherited).then(|| text.0.clone())
}

fn carried(app: &App) -> Vec<sim::Load> {
    let bag = app.world().resource::<Sim>().world.bag();
    bag.expect("played")
        .slots
        .iter()
        .flatten()
        .copied()
        .collect()
}

fn pears(amount: u16) -> sim::Load {
    let material = material::PEARS;
    sim::Load::Goods { material, amount }
}

#[test]
fn a_click_takes_up_and_the_list_offers_the_rest() {
    use sim::Deed;
    let mut app = over_pears(5);
    assert_eq!(offer(&mut app).as_deref(), Some("Take 5 pears"));

    click(&mut app, MouseButton::Right);
    let deeds: Vec<_> = choices(&mut app).iter().map(|o| o.1).collect();
    assert_eq!(
        deeds,
        [Deed::TakeLoad, Deed::TakeOne, Deed::Eat, Deed::Sleep]
    );
    // Escape closes the list and keeps the view.
    tap(&mut app, KeyCode::Escape);
    app.update();
    assert!(inside(&app) && choices(&mut app).is_empty());

    click(&mut app, MouseButton::Left);
    frame(&mut app);
    assert_eq!(carried(&app), [pears(5)]);
    // With nothing to look at, the click eats from the hand.
    app.world_mut().resource_mut::<Session>().pitch = 0.5;
    frame(&mut app);
    assert_eq!(offer(&mut app).as_deref(), Some("Eat pears"));
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    assert_eq!(carried(&app), [pears(4)]);

    // Long enough up to have something to sleep off.
    for _ in 0..300 {
        app.world_mut().resource_mut::<Sim>().world.step();
    }
    click(&mut app, MouseButton::Right);
    let sleep = choices(&mut app)
        .into_iter()
        .find(|o| o.1 == Deed::Sleep)
        .expect("the floor will do")
        .0;
    app.world_mut().entity_mut(sleep).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    assert!(choices(&mut app).is_empty());
    assert!(app.world().resource::<Session>().looking());
    frame(&mut app);
    let who = app.world().resource::<Session>().who;
    assert!(app.world().resource::<Sim>().world.asleep(who));
    // A step wakes them.
    tap(&mut app, KeyCode::KeyW);
    frame(&mut app);
    frame(&mut app);
    assert!(!app.world().resource::<Sim>().world.asleep(who));
}

#[test]
fn the_slots_answer_keys_wheel_and_clicks() {
    let hand = |app: &App| {
        app.world()
            .resource::<Sim>()
            .world
            .bag()
            .expect("played")
            .hand
    };
    let mut app = over_pears(3);
    app.init_resource::<AccumulatedMouseScroll>();
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    let count = |app: &mut App, n: usize| {
        let mut counts = app.world_mut().query::<(&Count, &Text)>();
        let found = counts.iter(app.world()).find(|(c, _)| c.0 == n);
        found.expect("nine").1.0.clone()
    };
    assert_eq!(count(&mut app, 0), "3");
    assert_eq!(count(&mut app, 1), "");

    let speed = app.world().resource::<Sim>().speed;
    tap(&mut app, KeyCode::Digit3);
    frame(&mut app);
    assert_eq!(hand(&app), 2);
    assert_eq!(app.world().resource::<Sim>().speed, speed);

    let wheel = |app: &mut App, y: f32| {
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::new(0.0, y);
        app.update();
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::ZERO;
        frame(app);
    };
    wheel(&mut app, -1.0);
    assert_eq!(hand(&app), 3);
    for _ in 0..4 {
        wheel(&mut app, 1.0);
    }
    assert_eq!(hand(&app), 8, "round from the first to the last");

    // The pointer is let go, then clicks the first slot.
    click(&mut app, MouseButton::Right);
    let mut slots = app.world_mut().query::<(Entity, &Slot)>();
    let first = slots.iter(app.world()).find(|(_, s)| s.0 == 0);
    let first = first.expect("nine").0;
    app.world_mut().entity_mut(first).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    assert_eq!(hand(&app), 0);
    assert!(app.world().resource::<Session>().looking());

    tap(&mut app, KeyCode::KeyQ);
    frame(&mut app);
    assert!(carried(&app).is_empty());
}

#[test]
fn auto_keeps_the_slots_and_leaving_lays_them_down() {
    let mut app = over_pears(3);
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    tap(&mut app, KeyCode::KeyR);
    frame(&mut app);
    assert!(app.world().resource::<Session>().auto);
    assert_eq!(played(&app), None);
    assert_eq!(carried(&app), [pears(3)]);
    tap(&mut app, KeyCode::Escape);
    frame(&mut app);
    assert!(app.world().resource::<Sim>().world.bag().is_none());
}

/// Someone with a pick in hand, looking at a floor beside them that stairs
/// can be dug in.
fn with_a_pick() -> (App, Pos) {
    let mut app = running();
    let at = body(&app);
    let mut sim = app.world_mut().resource_mut::<Sim>();
    let (kind, material) = (sim::ItemKind::Pick, material::IRON_BAR);
    sim.world
        .submit(sim::Command::AddItem { at, kind, material });
    let deed = sim::Deed::Take;
    sim.world.submit(sim::Command::Do { at, deed });
    sim.world.apply_pending();
    let stairs = sim::Deed::Dig(sim::DigKind::Stair);
    let (way, floor) = [(0, -1), (-1, 0), (0, 1), (1, 0)]
        .into_iter()
        .enumerate()
        .map(|(turns, (x, y))| (turns as f32, at.offset(x, y, 0)))
        .find(|&(_, p)| sim.world.deeds(p).contains(&stairs))
        .expect("open floor beside");
    let mut session = app.world_mut().resource_mut::<Session>();
    session.yaw = way * std::f32::consts::FRAC_PI_2;
    session.pitch = -0.5;
    frame(&mut app);
    (app, floor)
}

fn left(app: &mut App, down: bool) {
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    if down {
        mouse.press(MouseButton::Left);
    } else {
        mouse.release(MouseButton::Left);
    }
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
}

fn at_work(app: &App) -> Option<(Pos, sim::Deed, f32)> {
    app.world().resource::<Sim>().world.at_work()
}

fn ringed(app: &mut App) -> bool {
    let mut rings = app.world_mut().query_filtered::<&Visibility, With<Ring>>();
    *rings.single(app.world()).expect("one ring") == Visibility::Inherited
}

#[test]
fn work_goes_on_while_the_button_is_down() {
    use sim::{Command, Deed, DigKind, DigOrder};
    let (mut app, floor) = with_a_pick();
    assert_eq!(offer(&mut app), None, "nobody asked for stairs");
    let area = sim::Area::single(floor);
    let order = DigOrder::new(DigKind::Stair);
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world.submit(Command::Designate { area, order });
    frame(&mut app);
    assert_eq!(offer(&mut app).as_deref(), Some("Dig stairs"));
    assert!(!ringed(&mut app));

    left(&mut app, true);
    for _ in 0..4 {
        frame(&mut app);
    }
    let (at, deed, far) = at_work(&app).expect("digging");
    assert_eq!((at, deed), (floor, Deed::Dig(DigKind::Stair)));
    assert!(far > 0.0 && ringed(&mut app));
    left(&mut app, false);
    frame(&mut app);
    assert_eq!(at_work(&app), None);
    assert!(!ringed(&mut app));

    left(&mut app, true);
    for _ in 0..60 {
        frame(&mut app);
    }
    let shape = app.world().resource::<Sim>().world.map().get(floor);
    assert_eq!(shape.expect("inside").shape(), Shape::Stair);
    assert_eq!(at_work(&app), None, "done, with the button still down");
}

#[test]
fn work_from_the_list_goes_on_until_a_click() {
    use sim::{Deed, DigKind};
    let (mut app, floor) = with_a_pick();
    let pick = |app: &mut App| {
        click(app, MouseButton::Right);
        let stairs = choices(app)
            .into_iter()
            .find(|o| o.1 == Deed::Dig(DigKind::Stair))
            .expect("on the list")
            .0;
        app.world_mut().entity_mut(stairs).insert(Hovered(true));
        click(app, MouseButton::Left);
        for _ in 0..3 {
            frame(app);
        }
    };
    pick(&mut app);
    assert_eq!(at_work(&app).expect("digging").0, floor);
    assert!(ringed(&mut app));
    // Nothing else to click on.
    app.world_mut().resource_mut::<Session>().pitch = 0.5;
    frame(&mut app);
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    assert_eq!(at_work(&app), None);
}

#[test]
fn work_is_named_for_what_it_is_done_to() {
    use super::hands::words;
    use sim::{Command, Deed, DigKind, Furniture, Piece};
    let (mut app, floor) = with_a_pick();
    let area = sim::Area::single(floor);
    let under = body(&app);
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    let down = Deed::Dig(DigKind::Deconstruct);
    assert_eq!(words(world, floor, down), "Take down floor");
    world.submit(Command::PlanWall {
        area,
        material: None,
    });
    world.submit(Command::AddGoods {
        at: under,
        material: material::BLOCK,
        amount: 4,
    });
    let deed = Deed::TakeLoad;
    world.submit(Command::Do { at: under, deed });
    world.submit(Command::HoldSlot { slot: 1 });
    world.apply_pending();
    assert_eq!(world.sites()[&floor].piece, Piece::Wall);
    assert_eq!(words(world, floor, Deed::Bring), "Add block to wall");
    assert_eq!(words(world, floor, Deed::Build), "Build wall");
    world.submit(Command::CancelDesignation { area });
    let furniture = Furniture::Table;
    world.submit(Command::PlaceFurniture { area, furniture });
    world.apply_pending();
    assert_eq!(words(world, floor, down), "Take down table");
}

#[test]
fn an_order_goes_on_the_wall_or_on_the_tile_before_it() {
    use crate::tools::Tool;
    use sim::{DigKind, Furniture, Piece};
    let mut map = passage();
    set(&mut map, 3, 1, Z, Shape::Open);
    set(&mut map, 3, 1, Z - 1, Shape::Floor);
    let grid = grid(&map);
    let east = -std::f32::consts::FRAC_PI_2;
    let p = |x: i32, y: i32| Pos::new(x, y, Z);
    let seen = |yaw, pitch, tool| target(&grid, &at(3, 2), (yaw, pitch), tool);
    let (mine, wall) = (Tool::Dig(DigKind::Floor), Tool::Build(Piece::Wall));
    let bed = Tool::Build(Piece::Furniture(Furniture::Bed));
    assert_eq!(seen(east, 0.0, mine), Some(p(7, 2)));
    assert_eq!(seen(east, 0.0, bed), Some(p(6, 2)));
    assert_eq!(seen(east, -1.4, mine), Some(p(3, 2)), "the floor");
    assert_eq!(seen(east, -0.4, bed), Some(p(5, 2)));
    // North is a gap: a wall or floor goes over it, a bed down in it.
    assert_eq!(seen(0.0, -1.0, wall), Some(p(3, 1)));
    assert_eq!(seen(0.0, -1.0, bed), Some(Pos::new(3, 1, Z - 1)));
}

#[test]
fn marks_show_on_rock_nobody_has_seen_and_zones_lie_apart() {
    use crate::render::Mark;
    let map = passage();
    let plain = built(&grid(&map));
    let marked = Grid::build(&map, |z| {
        let mut decor = vec![Decor::default(); 32 * 32];
        if z == Z {
            decor[32 + 4].mark = Some(Mark {
                kind: sim::DigKind::Floor,
                priority: sim::Priority::default(),
                blueprint: false,
                unreachable: false,
            });
            decor[2 * 32 + 4].stockpile = true;
        }
        decor
    });
    let marked = built(&marked);
    let more = |layer: mesh::Layer| {
        let of = |m: &ChunkMesh| m.layers[layer as usize].triangles();
        of(&marked) - of(&plain)
    };
    assert_eq!(more(mesh::Layer::Liquid), 2, "the one side that shows");
    assert_eq!(more(mesh::Layer::Areas), 2);
    assert_eq!(more(mesh::Layer::Indoor) + more(mesh::Layer::Outdoor), 0);
}

/// Clicks the button of the orders list that `pick` is on.
fn pick_order(app: &mut App, pick: Pick) {
    let mut all = app.world_mut().query::<(Entity, &Pick)>();
    let found = all.iter(app.world()).find(|(_, p)| **p == pick);
    let button = found.expect("listed").0;
    app.world_mut().entity_mut(button).insert(Hovered(true));
    click(app, MouseButton::Left);
}

fn listed(app: &mut App) -> usize {
    let mut all = app.world_mut().query::<&Pick>();
    all.iter(app.world()).count()
}

#[test]
fn an_order_is_picked_swept_and_put_away() {
    use crate::tools::{Category, Tool};
    let (mut app, floor) = with_a_pick();
    app.world_mut().resource_mut::<Session>().pitch = -0.75;
    let piled = |app: &App, p: Pos| {
        let sim = app.world().resource::<Sim>();
        sim.world.stockpile().contains(&p)
    };
    tap(&mut app, KeyCode::KeyB);
    assert!(listed(&mut app) > 0);
    pick_order(&mut app, Pick::Tab(Category::Zones));
    assert!(!app.world().resource::<Session>().looking(), "still open");
    pick_order(&mut app, Pick::Order(Tool::Stockpile(true)));
    assert_eq!(listed(&mut app), 0);
    assert!(app.world().resource::<Session>().looking());
    assert!(
        at_work(&app).is_none() && !piled(&app, floor),
        "only picked"
    );
    assert_eq!(offer(&mut app).as_deref(), Some("Stockpile"));

    // From the tile beside back to the one underfoot.
    let under = body(&app);
    left(&mut app, true);
    app.world_mut().resource_mut::<Session>().pitch = -1.4;
    app.update();
    let size = if under.x == floor.x { "1 x 2" } else { "2 x 1" };
    assert_eq!(offer(&mut app), Some(format!("Stockpile, {size}")));
    assert!(!piled(&app, floor));
    left(&mut app, false);
    frame(&mut app);
    assert!(piled(&app, floor) && piled(&app, under));

    click(&mut app, MouseButton::Right);
    assert!(app.world().resource::<Session>().looking());
    assert!(choices(&mut app).is_empty());
    assert_ne!(offer(&mut app).as_deref(), Some("Stockpile"));

    // Escape puts an order away before it leaves.
    app.world_mut().resource_mut::<View>().tool = Tool::Cancel;
    app.update();
    tap(&mut app, KeyCode::Escape);
    assert!(inside(&app));
    assert_eq!(app.world().resource::<View>().tool, Tool::Select);
}

#[test]
fn the_orders_button_opens_the_list() {
    let (mut app, _) = with_a_pick();
    let mut buttons = app.world_mut().query::<(Entity, &UiButton)>();
    let found = buttons.iter(app.world());
    let button = found.filter(|(_, b)| b.0 == Action::PlayOrders).last();
    let button = button.expect("on the bar").0;
    app.world_mut().resource_mut::<Session>().free = true;
    app.world_mut().entity_mut(button).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    app.update();
    assert!(listed(&mut app) > 0);
    tap(&mut app, KeyCode::KeyB);
    app.update();
    assert_eq!(listed(&mut app), 0);
}

/// The button of the citizen's own page that does `action`, if it is open.
fn own(app: &mut App, action: Action) -> Option<Entity> {
    let mut buttons = app.world_mut().query::<(Entity, &UiButton)>();
    let found: Vec<Entity> = buttons
        .iter(app.world())
        .filter(|(_, b)| b.0 == action)
        .map(|(e, _)| e)
        .collect();
    let mut lists = app
        .world_mut()
        .query_filtered::<Entity, With<super::page::OwnLines>>();
    let list = lists.single(app.world()).ok()?;
    let up = |mut e: Entity| {
        while let Some(parent) = app.world().get::<ChildOf>(e) {
            e = parent.parent();
            if e == list {
                return true;
            }
        }
        false
    };
    found.into_iter().find(|&e| up(e))
}

#[test]
fn your_own_page_opens_over_the_view_and_its_clicks_stay_on_it() {
    use crate::ui::inspector::CardTab;
    let (mut app, _) = with_a_pick();
    let close = Action::CloseCard;
    assert_eq!(own(&mut app, close), None);
    tap(&mut app, KeyCode::KeyC);
    app.update();
    assert!(own(&mut app, close).is_some());
    assert!(!app.world().resource::<Session>().looking());

    // A click on a tab turns the page and does no work in the world.
    let tab = own(&mut app, Action::CardTab(CardTab::Gear)).expect("a tab");
    app.world_mut().entity_mut(tab).insert(Hovered(true));
    let mut frame = app
        .world_mut()
        .query_filtered::<Entity, With<super::page::OwnPage>>();
    let held = frame.single(app.world()).expect("open");
    app.world_mut().entity_mut(held).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    assert_eq!(app.world().resource::<View>().card_tab, CardTab::Gear);
    assert!(own(&mut app, close).is_some(), "the click shut the page");
    assert!(at_work(&app).is_none());

    let shut = own(&mut app, close).expect("a way out");
    app.world_mut().entity_mut(shut).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    app.update();
    assert_eq!(own(&mut app, close), None);
    assert!(inside(&app));
    assert!(app.world().resource::<Session>().looking());

    // The button on the bar opens it too, and the key shuts it.
    let mut buttons = app.world_mut().query::<(Entity, &UiButton)>();
    let mut found = buttons.iter(app.world());
    let button = found.find(|(_, b)| b.0 == Action::PlayPage);
    let button = button.expect("on the bar").0;
    app.world_mut().resource_mut::<Session>().free = true;
    app.world_mut().entity_mut(button).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    app.update();
    assert!(own(&mut app, close).is_some());
    app.world_mut().entity_mut(button).insert(Hovered(false));
    tap(&mut app, KeyCode::KeyC);
    app.update();
    assert_eq!(own(&mut app, close), None);
}

#[test]
fn the_list_on_a_floor_gives_orders_for_it() {
    use crate::tools::Tool;
    let (mut app, floor) = with_a_pick();
    app.world_mut().resource_mut::<Session>().pitch = -0.75;
    let orders = |app: &mut App| -> Vec<(Entity, Pos, Tool)> {
        let mut all = app.world_mut().query::<(Entity, &Choice)>();
        all.iter(app.world())
            .filter_map(|(e, c)| match c.1 {
                What::Order(tool) => Some((e, c.0, tool)),
                What::Do(_) | What::Queue(_) => None,
            })
            .collect()
    };
    let channel = Tool::Dig(sim::DigKind::Channel);
    click(&mut app, MouseButton::Right);
    let found = orders(&mut app);
    let wanted = found.iter().find(|o| (o.1, o.2) == (floor, channel));
    let button = wanted.expect("a floor can be channelled").0;
    app.world_mut().entity_mut(button).insert(Hovered(true));
    click(&mut app, MouseButton::Left);
    frame(&mut app);
    let marked = |app: &App| {
        let sim = app.world().resource::<Sim>();
        sim.world.map().get(floor).expect("inside").designated()
    };
    assert!(marked(&app));
    assert_eq!(app.world().resource::<View>().tool, Tool::Select);

    click(&mut app, MouseButton::Right);
    let found = orders(&mut app);
    assert_eq!(
        found.iter().map(|o| o.2).collect::<Vec<_>>(),
        [Tool::Cancel]
    );
}

/// A bench beside `at`, clear of trees, and the quarter turns to face it.
fn put_bench(app: &mut App, at: Pos, kind: sim::WorkshopKind) -> (Pos, usize) {
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    for (turns, (x, y)) in [(0, -1), (-1, 0), (0, 1), (1, 0)].into_iter().enumerate() {
        for (far, side) in (1..=3).flat_map(|far| [0, -1, 1].map(|side| (far, side))) {
            let bench = at.offset(x * far + y * side, y * far + x * side, 0);
            let tiles = kind.footprint(bench);
            if !tiles.contains(&at.offset(x, y, 0)) || tiles.contains(&at) {
                continue;
            }
            world.submit(sim::Command::PlaceFurniture {
                area: sim::Area::single(bench),
                furniture: sim::Furniture::Workshop(kind),
            });
            world.apply_pending();
            if world.workshops().contains_key(&bench) {
                return (bench, turns);
            }
        }
    }
    panic!("room for a bench");
}

#[test]
fn a_click_on_a_bench_lists_what_it_makes_and_makes_it() {
    use sim::{Command, Deed, WorkshopKind};
    let (mut app, _) = with_a_pick();
    let under = body(&app);
    let (bench, turns) = put_bench(&mut app, under, WorkshopKind::Carpenter);
    let mut session = app.world_mut().resource_mut::<Session>();
    session.yaw = turns as f32 * std::f32::consts::FRAC_PI_2;
    session.pitch = -0.75;
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    world.submit(Command::AddGoods {
        at: under,
        material: material::WOOD,
        amount: 3,
    });
    let deed = Deed::TakeLoad;
    world.submit(Command::Do { at: under, deed });
    world.apply_pending();
    app.world_mut().resource_mut::<Session>().held = None;
    frame(&mut app);
    assert_eq!(offer(&mut app).as_deref(), Some("Carpenter"));
    click(&mut app, MouseButton::Left);
    app.update();
    let listed = |app: &mut App| -> Vec<(Entity, What)> {
        let mut all = app.world_mut().query::<(Entity, &Choice)>();
        all.iter(app.world()).map(|(e, c)| (e, c.1)).collect()
    };
    let all = listed(&mut app);
    let count = WorkshopKind::Carpenter.base_recipes().len();
    let orders = all.iter().filter(|c| matches!(c.1, What::Queue(_)));
    assert_eq!(orders.count(), count, "all can be ordered");
    let make = What::Do(Deed::Make {
        recipe: 0,
        on: false,
    });
    let press = |app: &mut App, what| {
        let all = listed(app);
        let button = all.iter().find(|c| c.1 == what).expect("listed").0;
        app.world_mut().entity_mut(button).insert(Hovered(true));
        click(app, MouseButton::Left);
        frame(app);
    };
    press(&mut app, make);
    assert_eq!(at_work(&app).map(|w| w.0), Some(bench));
    assert!(listed(&mut app).is_empty(), "the list is put away");
    click(&mut app, MouseButton::Right);
    press(&mut app, What::Queue(1));
    let queue = &app.world().resource::<Sim>().world.workshops()[&bench].queue;
    assert_eq!(queue.iter().map(|l| l.recipe).collect::<Vec<_>>(), [1]);
}

#[test]
fn the_sky_and_its_haze_turn_grey_with_rain_and_darker_in_a_storm() {
    use crate::rain::tests::{FALLS, until};
    use sim::Weather;
    let sky = |weather| sky_colour(32, weather).to_srgba();
    let blue = |weather| sky(weather).blue - sky(weather).red;
    for weather in FALLS {
        assert!(blue(weather) * 2.0 < blue(Weather::Clear), "{weather:?}");
        let (mut app, ..) = app();
        until(&mut app.world_mut().resource_mut(), weather);
        enter(&mut app);
        app.update();
        let sim = app.world().resource::<Sim>();
        assert_eq!(sim.world.weather(), weather);
        let want = sky_colour(sky_step(sim.world.tick()), weather);
        let eye = app.world().resource::<Session>().camera;
        let eye = app.world().entity(eye);
        assert!(matches!(
            eye.get::<Camera>().expect("camera").clear_color,
            ClearColorConfig::Custom(c) if c == want
        ));
        assert_eq!(eye.get::<DistanceFog>().expect("fog").color, want);
    }
    let light = |weather| sky(weather).green;
    assert!(light(Weather::Storm) < light(Weather::Rain));
}

#[test]
fn the_view_turns_deep_and_near_with_the_eye_under_water() {
    let (mut app, ..) = app();
    enter(&mut app);
    app.update();
    let haze = |app: &App| {
        let eye = app.world().entity(app.world().resource::<Session>().camera);
        eye.get::<DistanceFog>().expect("fog").clone()
    };
    let end = |fog: &DistanceFog| match fog.falloff {
        FogFalloff::Linear { end, .. } => end,
        _ => panic!("another fog"),
    };
    let dry = haze(&app);
    app.world_mut()
        .resource_scope(|world, mut session: Mut<Session>| {
            let map = world.resource::<Sim>().world.map();
            let (wide, tall, _) = map.size();
            let wet = Decor {
                water: 7,
                ..default()
            };
            let z = session.eye.z;
            session
                .grid
                .set_level(map, z, &vec![wet; (wide * tall) as usize]);
        });
    app.update();
    let wet = haze(&app);
    assert!(end(&wet) < end(&dry), "{wet:?}");
    let colour = wet.color.to_srgba();
    assert!(colour.blue > colour.green && colour.green > colour.red);
    assert_ne!(wet.color, dry.color);
}

/// Where everything that falls is drawn, from the eye.
fn falling(app: &mut App) -> Vec<[f32; 3]> {
    use bevy::camera::visibility::NoFrustumCulling;
    let mut drawn = app
        .world_mut()
        .query_filtered::<&Mesh3d, With<NoFrustumCulling>>();
    let meshes = app.world().resource::<Assets<Mesh>>();
    drawn
        .iter(app.world())
        .flat_map(|m| {
            let mesh = meshes.get(&m.0).expect("a mesh");
            let at = mesh.attribute(Mesh::ATTRIBUTE_POSITION).expect("places");
            at.as_float3().expect("places").to_vec()
        })
        .collect()
}

#[test]
fn rain_falls_round_the_eye_stands_still_paused_and_ends() {
    use crate::rain::{Rain, tests::until};
    let (mut app, ..) = app();
    until(&mut app.world_mut().resource_mut(), sim::Weather::Storm);
    app.world_mut().resource_mut::<Sim>().paused = true;
    enter(&mut app);
    app.update();
    let held = falling(&mut app);
    assert!(!held.is_empty());
    app.update();
    assert!(falling(&mut app) == held, "still while paused");
    app.world_mut().resource_mut::<Rain>().secs += 0.05;
    app.update();
    assert!(falling(&mut app) != held, "it moves with the time");
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    let mut map = world.world_map().clone();
    let climate = map.climate.take();
    world.set_world_map(map.clone());
    app.update();
    assert!(falling(&mut app).is_empty(), "over with the storm");
    map.climate = climate;
    let world = &mut app.world_mut().resource_mut::<Sim>().world;
    world.set_world_map(map);
    app.update();
    assert!(!falling(&mut app).is_empty());
    tap(&mut app, KeyCode::Escape);
    assert!(!inside(&app) && falling(&mut app).is_empty());
}
