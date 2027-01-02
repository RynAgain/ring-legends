//! Going into the view and back, and drawing it frame by frame.

use super::atlas::{self, Atlas, SIDE, Tex, uv};
use super::cards::{facing, frame, shows, side, spot};
use super::hands::{Held, hands};
use super::hud::{self, hud};
use super::mesh::{self, Layer, Quads, ROOFED};
use super::orders;
use super::page;
use super::plants::leafless;
use super::scene::{self, Chunk, Grid, LEVEL};
use super::slots;
use super::sway::{self, Swaying};
use super::walk::Eye;
use super::waves::{self, Waving};
use crate::action::{Action, dispatch};
use crate::land::Lands;
use crate::motion::Glide;
use crate::render::{Art, Baked};
use crate::shell_spawn::{
    AnimalSprite, BodySprite, CitizenSprite, MainCamera, MonsterSprite, RaiderSprite, UiButton,
    button_color, button_row,
};
use crate::systems::{
    Looks, citizen_look, hide_blood, level_decor, raider_look, sim_time, sync_monsters,
};
use crate::tools::{Category, Tool};
use crate::view::View;
use crate::water::Survey;
use crate::year::{Almanac, Year};
use crate::{SPEEDS, Screen, Sim};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::VisibilityRange;
use bevy::ecs::system::SystemParam;
use bevy::image::ImageSampler;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::{IsDefaultUiCamera, UiTargetCamera};
use bevy::window::{CursorGrabMode, CursorOptions};
use sim::{CHUNK, CitizenId, Command, DAY_TICKS, Pos, Weather, World};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Levels read at once on the way in, above and below the eye's.
const AT_ONCE: i32 = 1;
/// Time a frame may spend drawing changed chunks again.
const MESH_BUDGET: Duration = Duration::from_millis(4);
/// Further than this from the middle of a patch of plants, they are drawn
/// with fewer faces.
const NEAR: f32 = 12.0;
/// One level is read again every this many frames.
const EVERY: u32 = 3;
/// Time a frame may spend painting textures.
const PAINT_BUDGET: Duration = Duration::from_millis(6);
/// Time a frame may spend painting them again when the year goes on.
const REPAINT_BUDGET: Duration = Duration::from_millis(2);
const TURN: f32 = 0.003;
/// Tiles a second the eye may go, however fast the fort runs.
const TOP_PACE: f32 = 10.0;
/// Steps the body may be behind before the eye waits for it.
const LEASH: i32 = 3;
/// Seconds the body may stand still short of the eye before the eye goes
/// back to it.
const PATIENCE: f32 = 0.5;
const STEPS: [KeyCode; 8] = [
    KeyCode::KeyW,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
];

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<crate::rain::Rain>();
    app.init_resource::<Survey>();
    app.add_plugins((sway::plugin, waves::plugin));
    app.add_systems(
        Update,
        (
            enter_or_leave,
            slots::choose,
            orders::orders,
            page::page,
            hands,
            controls,
            refresh,
            draw,
            turn_year,
            paint,
            reveal,
            creatures,
            doors,
            light,
            super::rain::rain,
            orders::areas,
            hud,
            slots::show,
        )
            .chain()
            .after(sync_monsters)
            .run_if(in_state(Screen::Playing))
            .run_if(wanted),
    )
    .add_systems(OnExit(Screen::Playing), close);
}

/// The fort takes the mouse and keys only while nobody is in first person.
pub(crate) fn in_fort(view: Option<Res<View>>) -> bool {
    view.is_none_or(|v| v.first_person.is_none())
}

/// Nothing here runs, or asks for the renderer's stores, until the view
/// is asked for.
fn wanted(view: Option<Res<View>>, session: Option<Res<Session>>) -> bool {
    session.is_some() || !in_fort(view)
}

/// Everything that lasts while the eye is in the fort.
#[derive(Resource)]
pub(super) struct Session {
    pub(super) who: CitizenId,
    /// Blood shows.
    blood: bool,
    era: u64,
    pub(super) grid: Grid,
    pub(super) eye: Eye,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) camera: Entity,
    bar: Entity,
    /// Whether the player has let the pointer go, to click the buttons.
    /// Otherwise the mouse turns the head.
    pub(super) free: bool,
    /// The citizen lives on their own, and the eye goes where they go.
    pub(super) auto: bool,
    /// The tile the body was last sent to.
    sent: Option<Pos>,
    /// Seconds the body has stood still short of the eye.
    apart: f32,
    pub(super) hud: Entity,
    /// The list of things to do, while it is open.
    pub(super) menu: Option<Entity>,
    pub(super) held: Option<Held>,
    /// The list of orders, asked for with its button.
    pub(super) asked: bool,
    /// The citizen's own page, asked for with its button.
    pub(super) paged: bool,
    /// This frame's click was for the orders, and is for nothing else.
    pub(super) spent: bool,
    pub(super) tab: Category,
    /// The tile looked at with an order in hand.
    pub(super) aimed: Option<Pos>,
    /// From the tile the button went down on to the last one looked at.
    pub(super) swept: Option<(Pos, Pos)>,
    /// Notches the wheel has turned short of the next slot.
    pub(super) wheel: f32,
    /// Pictures for the slots.
    pub(super) icons: HashMap<Tex, Handle<Image>>,
    pub(super) art: Box<dyn Art + Send + Sync>,
    pub(super) atlas: Atlas,
    painted: usize,
    almanac: Almanac,
    /// The time of the year the picture shows, or is on its way to.
    year: Year,
    repaint: Option<Repaint>,
    /// Whether the eye's camera has taken over from the fort's.
    pub(super) shown: bool,
    picture: Handle<Image>,
    /// One for each [`Layer`].
    pub(super) materials: [Handle<StandardMaterial>; 4],
    pub(super) plants: Handle<Swaying>,
    pub(super) water: Handle<Waving>,
    card: Handle<Mesh>,
    /// Creatures' materials, asked for anew each frame.
    cards: HashMap<CardKey, Handle<StandardMaterial>>,
    /// Loose things' materials, by their slot and whether under the sky.
    pub(super) still: HashMap<(URect, bool), Handle<StandardMaterial>>,
    /// The card standing for each of the fort view's sprites.
    standing: HashMap<Entity, Entity>,
    chunks: HashMap<Chunk, Vec<Entity>>,
    pub(super) dirty: BTreeSet<Chunk>,
    /// Chunks whose plants take another shape now, built again one a frame.
    pub(super) aging: BTreeSet<Chunk>,
    /// Levels not yet read since coming in.
    pub(super) unread: VecDeque<i32>,
    turn: u32,
    next: i32,
    version: u64,
    /// How light the sky is, in 32 steps.
    day: u8,
    /// What is falling round the eye.
    pub(super) shower: Option<super::rain::Shower>,
}

/// Textures painted again for another time of the year, all put in the
/// picture at once when the last is done.
struct Repaint {
    left: Vec<usize>,
    done: Vec<(usize, Vec<[u8; 4]>)>,
}

type CardKey = (AssetId<Image>, URect, bool, [u8; 4]);

#[derive(Component)]
pub(super) struct Scenery;

/// A still card, which only has to turn.
#[derive(Component)]
struct Turns;

#[derive(Component)]
struct Standing;

/// A door's tile, and the jamb it draws back to.
#[derive(Component)]
pub(super) struct Door(pub(super) Pos, pub(super) Vec3);

/// Turns toward the longest way open, so the eye does not start at a wall.
fn open_way(grid: &Grid, at: Pos) -> f32 {
    let run = |&(dx, dy, _): &(i32, i32, f32)| {
        (1..12)
            .take_while(|&n| grid.walkable(at.offset(dx * n, dy * n, 0)))
            .count()
    };
    use std::f32::consts::{FRAC_PI_2, PI};
    let ways = [
        (0, -1, 0.0),
        (1, 0, -FRAC_PI_2),
        (0, 1, PI),
        (-1, 0, FRAC_PI_2),
    ];
    ways.iter()
        .rev()
        .max_by_key(|way| run(way))
        .map_or(0.0, |way| way.2)
}

#[derive(SystemParam)]
struct Stores<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    swaying: ResMut<'w, Assets<Swaying>>,
    waving: ResMut<'w, Assets<Waving>>,
    survey: Res<'w, Survey>,
}

fn read_level(world: &World, grid: &mut Grid, z: i32, blood: bool, dirty: &mut BTreeSet<Chunk>) {
    if scene::seen(world.map(), z) {
        let mut decor = level_decor(world, z, false);
        if !blood {
            hide_blood(&mut decor);
        }
        dirty.extend(grid.set_level(world.map(), z, &decor));
        let coffins = world.graves().iter().filter(|&(p, _)| {
            p.z == z && world.furniture().get(p) == Some(&sim::Furniture::Coffin)
        });
        let names = coffins.map(|(&p, &who)| (p, world.people().get(who).name()));
        dirty.extend(grid.set_names(z, names.collect()));
    }
}

#[allow(clippy::too_many_arguments)]
fn enter_or_leave(
    mut commands: Commands,
    mut sim: ResMut<Sim>,
    mut view: ResMut<View>,
    session: Option<Res<Session>>,
    mut stores: Stores,
    fort: Query<Entity, With<MainCamera>>,
    scenery: Query<Entity, With<Scenery>>,
    mut cursor: Query<&mut CursorOptions>,
) {
    if let (Some(id), Some(session)) = (view.first_person, session.as_deref()) {
        // A great monster's page waits for the return to the fort.
        let paged = view.world_page.is_some()
            || view.panel.is_some()
            || view.menu
            || view.help
            || view.keys_page;
        if session.era != sim.era || !sim.world.may_play(id) || paged {
            view.first_person = None;
        }
    }
    match (view.first_person, session.as_deref()) {
        (Some(id), None) => {
            if fort.single().is_err() {
                view.first_person = None;
                return;
            }
            if !sim.world.may_play(id) {
                view.first_person = None;
                return;
            }
            view.panel = None;
            view.site_page = None;
            view.world_page = None;
            view.menu = false;
            view.help = false;
            view.keys_page = false;
            view.hover = None;
            view.drag_start = None;
            view.painted = None;
            view.editing = None;
            view.status = None;
            view.tool = Tool::Select;
            sim.world.submit(Command::Play { citizen: Some(id) });
            let blood = view.feel.blood == 1;
            let session = start(&mut commands, &sim, id, blood, &mut stores);
            commands.insert_resource(session);
        }
        (None, Some(session)) => {
            view.tool = Tool::Select;
            sim.world.submit(Command::Play { citizen: None });
            leave(&mut commands, session, &fort, &scenery, &mut cursor);
        }
        _ => {}
    }
}

fn leave(
    commands: &mut Commands,
    session: &Session,
    fort: &Query<Entity, With<MainCamera>>,
    scenery: &Query<Entity, With<Scenery>>,
    cursor: &mut Query<&mut CursorOptions>,
) {
    for entity in scenery {
        commands.entity(entity).despawn();
    }
    commands.entity(session.camera).despawn();
    commands.entity(session.bar).despawn();
    commands.entity(session.hud).despawn();
    if let Some(menu) = session.menu {
        commands.entity(menu).despawn();
    }
    for camera2d in fort {
        commands
            .entity(camera2d)
            .entry::<Camera>()
            .and_modify(|mut c| c.is_active = true);
        commands.entity(camera2d).remove::<IsDefaultUiCamera>();
    }
    point(cursor, false);
    commands.remove_resource::<Session>();
}

/// Leaving the play screen ends the view too.
fn close(
    mut commands: Commands,
    view: Option<ResMut<View>>,
    sim: Option<ResMut<Sim>>,
    session: Option<Res<Session>>,
    fort: Query<Entity, With<MainCamera>>,
    scenery: Query<Entity, With<Scenery>>,
    mut cursor: Query<&mut CursorOptions>,
) {
    if let Some(mut view) = view {
        view.first_person = None;
    }
    if let Some(session) = session {
        if let Some(mut sim) = sim {
            sim.world.submit(Command::Play { citizen: None });
        }
        leave(&mut commands, &session, &fort, &scenery, &mut cursor);
    }
}

/// Hides and holds the pointer, or gives it back.
fn point(cursor: &mut Query<&mut CursorOptions>, held: bool) {
    for mut options in cursor {
        let (visible, grab) = if held {
            (false, CursorGrabMode::Locked)
        } else {
            (true, CursorGrabMode::None)
        };
        if options.visible != visible || options.grab_mode != grab {
            options.visible = visible;
            options.grab_mode = grab;
        }
    }
}

fn start(
    commands: &mut Commands,
    sim: &Sim,
    who: CitizenId,
    blood: bool,
    stores: &mut Stores,
) -> Session {
    let world = &sim.world;
    let at = world.citizens().get(who).expect("checked").pos;
    let mut grid = Grid::new(world.map());
    let mut dirty = BTreeSet::new();
    let depth = world.map().size().2;
    let mut unread = Vec::new();
    for z in 0..depth {
        if (z - at.z).abs() <= AT_ONCE {
            read_level(world, &mut grid, z, blood, &mut dirty);
        } else {
            unread.push(z);
        }
    }
    unread.sort_by_key(|z| (z - at.z).abs());
    let mut eye = Eye::at(at);
    eye.walk(&grid, 0.0, 0.0, 0.0);

    let mut picture = Image::new_fill(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    picture.sampler = ImageSampler::nearest();
    let picture = stores.images.add(picture);
    let mut material = |alpha_mode| {
        stores.materials.add(StandardMaterial {
            base_color_texture: Some(picture.clone()),
            unlit: true,
            alpha_mode,
            ..default()
        })
    };
    let materials = [
        material(AlphaMode::Mask(0.5)),
        material(AlphaMode::Mask(0.5)),
        material(AlphaMode::Blend),
        material(AlphaMode::Blend),
    ];
    let plants = stores.swaying.add(sway::material(picture.clone()));
    let (wide, tall, _) = world.map().size();
    let land = Lands::of(world.world_map(), (wide, tall)).at(wide / 2, tall / 2)[0].land;
    let water = stores.waving.add(waves::material(&stores.survey, land));
    let camera = commands
        .spawn((
            Camera3d::default(),
            // Smoothing edges would sample past a texture's slot in the
            // atlas, showing the sky in the seams.
            Msaa::Off,
            // Above the fort's camera, so its buttons are picked first.
            // Until there is something to see: the fort stays up.
            Camera {
                order: 1,
                is_active: false,
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: 1.15,
                near: 0.05,
                far: 80.0,
                ..default()
            }),
            DistanceFog {
                falloff: FogFalloff::Linear {
                    start: 10.0,
                    end: 30.0,
                },
                ..default()
            },
        ))
        .id();
    let row = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(8.0),
        top: Val::Px(8.0),
        column_gap: Val::Px(4.0),
        ..default()
    };
    let bar = button_row(
        commands,
        &row,
        &[
            (Action::FirstPerson, "Back to fort (Esc)"),
            (Action::PlayAuto, "Auto (R)"),
            (Action::PlayOrders, "Orders (B)"),
            (Action::PlayPage, "You (C)"),
            (Action::TogglePause, "Pause (Space)"),
            (Action::Speed(0), "1"),
            (Action::Speed(1), "2"),
            (Action::Speed(2), "3"),
        ],
    );
    commands.entity(bar).insert(UiTargetCamera(camera));
    orders::spawn(commands, &mut stores.meshes, &mut stores.materials);
    let art = Baked::even();
    let mut almanac = Almanac::default();
    let year = art.year(almanac.year(sim.era, world));
    Session {
        who,
        blood,
        era: sim.era,
        yaw: open_way(&grid, eye.tile()),
        pitch: -0.1,
        grid,
        eye,
        camera,
        bar,
        free: false,
        auto: false,
        sent: None,
        apart: 0.0,
        hud: hud::spawn(commands, camera),
        menu: None,
        held: None,
        asked: false,
        paged: false,
        spent: false,
        tab: Category::Dig,
        aimed: None,
        swept: None,
        wheel: 0.0,
        icons: HashMap::new(),
        art: Box::new(art),
        atlas: Atlas::at(year),
        painted: 0,
        almanac,
        year,
        repaint: None,
        shown: false,
        picture,
        materials,
        plants,
        water,
        card: stores.meshes.add(Rectangle::new(1.0, 1.0)),
        cards: HashMap::new(),
        still: HashMap::new(),
        standing: HashMap::new(),
        chunks: HashMap::new(),
        dirty,
        aging: BTreeSet::new(),
        unread: unread.into(),
        turn: 0,
        next: 0,
        version: world.map().version(),
        day: 0,
        shower: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut sim: ResMut<Sim>,
    mut view: ResMut<View>,
    session: Option<ResMut<Session>>,
    mut buttons: Query<(&Hovered, &UiButton, &mut BackgroundColor, &ChildOf)>,
    mut cursor: Query<&mut CursorOptions>,
    windows: Query<&Window>,
    walkers: Query<(&CitizenSprite, &Glide)>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let pressed: Vec<Action> = view
        .binds
        .iter()
        .filter(|&&(_, key, ..)| keys.just_pressed(key) && !slots::DIGITS.contains(&key))
        .map(|&(_, _, action, _)| action)
        .collect();
    let speed = pressed
        .iter()
        .copied()
        .find(|a| matches!(a, Action::TogglePause | Action::Speed(_)));
    let back = keys.just_pressed(KeyCode::Escape) || pressed.contains(&Action::Back);
    let mut clicked = speed;
    let mut on_bar = false;
    let looking = session.looking();
    for (hovered, button, mut color, parent) in &mut buttons {
        if parent.parent() != session.bar {
            continue;
        }
        // A held pointer still rests somewhere, maybe on a button.
        let hovered = hovered.get() && !looking;
        if hovered {
            on_bar = true;
            if mouse.just_pressed(MouseButton::Left) {
                clicked = Some(button.0);
            }
        }
        let active = match button.0 {
            Action::TogglePause => sim.paused,
            Action::Speed(i) => sim.speed == i,
            Action::PlayAuto => session.auto,
            Action::PlayOrders => view.tool != Tool::Select,
            _ => false,
        };
        *color = BackgroundColor(button_color(active, hovered));
    }
    if back && session.menu.is_some() {
        session.free = false;
    } else if back && view.tool != Tool::Select {
        view.tool = Tool::Select;
    } else if back {
        view.first_person = None;
    } else if clicked == Some(Action::PlayAuto) || keys.just_pressed(KeyCode::KeyR) {
        let auto = !session.auto;
        session.set_auto(&mut sim, auto);
    } else if clicked == Some(Action::PlayOrders) {
        session.asked = true;
    } else if clicked == Some(Action::PlayPage) {
        session.paged = true;
    } else if let Some(action) = clicked {
        dispatch(&mut view, &mut sim, action);
    }

    if looking {
        session.yaw -= motion.delta.x * TURN;
        session.pitch = (session.pitch - motion.delta.y * TURN).clamp(-1.4, 1.4);
        if mouse.just_pressed(MouseButton::Left) {
            session.set_auto(&mut sim, false);
        }
    } else if mouse.just_pressed(MouseButton::Left) && !on_bar && !session.spent {
        session.free = false;
    }
    let listed = looking && mouse.just_pressed(MouseButton::Right) && !session.spent;
    if listed || windows.iter().any(|w| !w.focused) {
        session.free = true;
    }
    point(
        &mut cursor,
        session.shown && !session.free && view.first_person.is_some(),
    );
    let axis = |plus: [KeyCode; 2], minus: [KeyCode; 2]| {
        f32::from(u8::from(keys.any_pressed(plus))) - f32::from(u8::from(keys.any_pressed(minus)))
    };
    let ahead = axis(
        [KeyCode::KeyW, KeyCode::ArrowUp],
        [KeyCode::KeyS, KeyCode::ArrowDown],
    );
    let aside = axis(
        [KeyCode::KeyD, KeyCode::ArrowRight],
        [KeyCode::KeyA, KeyCode::ArrowLeft],
    );
    if view.first_person.is_some() {
        if ahead != 0.0 || aside != 0.0 {
            session.set_auto(&mut sim, false);
        }
        let (sin, cos) = session.yaw.sin_cos();
        let way = Vec2::new(-sin * ahead + cos * aside, -cos * ahead - sin * aside);
        let seconds = time.delta_secs().min(0.1);
        let c = sim.world.citizens().get(session.who);
        let (here, led) = c.map_or((session.eye.tile(), false), |c| (c.pos, c.errand.is_some()));
        if led && !session.auto {
            session.sent = None;
            session.apart = 0.0;
            // A step that was already being taken does not break it off.
            if STEPS.iter().any(|&k| keys.just_pressed(k)) {
                sim.world.submit(Command::Walk { to: here });
            }
        }
        if session.auto || led {
            session.ride(&sim, &walkers);
        } else {
            session.walk(&mut sim, way.normalize_or_zero(), seconds);
        }
    }
    if let Ok(mut transform) = camera.get_mut(session.camera) {
        *transform = eye_transform(session);
    }
}

impl Session {
    /// Whether the mouse turns the head.
    pub(super) fn looking(&self) -> bool {
        self.shown && !self.free
    }

    fn set_auto(&mut self, sim: &mut Sim, auto: bool) {
        if self.auto == auto {
            return;
        }
        self.auto = auto;
        self.sent = None;
        self.apart = 0.0;
        sim.world.submit(if auto {
            Command::LiveOn
        } else {
            Command::Play {
                citizen: Some(self.who),
            }
        });
    }

    /// Puts the eye where the fort view draws the citizen.
    fn ride(&mut self, sim: &Sim, walkers: &Query<(&CitizenSprite, &Glide)>) {
        let Some(c) = sim.world.citizens().get(self.who) else {
            return;
        };
        self.eye = Eye::at(c.pos);
        if let Some((_, glide)) = walkers.iter().find(|(sprite, _)| sprite.0 == self.who)
            && glide.tile() == c.pos
        {
            let at = spot(glide, sim_time(sim), sim.world.map().size());
            (self.eye.x, self.eye.y) = (at.x, at.y);
        }
    }

    /// Walks the eye, and has the citizen come after it at their own pace.
    fn walk(&mut self, sim: &mut Sim, way: Vec2, seconds: f32) {
        if sim.paused {
            return;
        }
        let Some(c) = sim.world.citizens().get(self.who) else {
            return;
        };
        let (body, still) = (c.pos, c.path.is_empty());
        let steps = |p: Pos| {
            let level = (p.x - body.x).abs().max((p.y - body.y).abs());
            level + (p.z - body.z).abs()
        };
        let behind = steps(self.eye.tile());
        self.apart = if still && behind > 0 {
            self.apart + seconds
        } else {
            0.0
        };
        if behind > LEASH + 1 || self.apart > PATIENCE {
            self.go_back_to(body);
            return;
        }
        let ease = match LEASH - behind {
            ..=0 => 0.0,
            1 => 0.6,
            _ => 1.0,
        };
        let pace = (SPEEDS[sim.speed] / sim.world.stride(self.who) as f32).min(TOP_PACE);
        let way = way * pace * ease * seconds;
        self.eye.walk(&self.grid, way.x, way.y, self.pitch);
        let to = self.eye.tile();
        if self.sent.unwrap_or(body) != to {
            self.sent = Some(to);
            sim.world.submit(Command::Walk { to });
        }
    }

    fn go_back_to(&mut self, body: Pos) {
        if self.eye.tile() != body {
            self.eye = Eye::at(body);
        }
        self.sent = None;
        self.apart = 0.0;
    }
}

pub(super) fn eye_transform(session: &Session) -> Transform {
    let eye = &session.eye;
    Transform::from_xyz(eye.x, eye.height(&session.grid), eye.y).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        session.yaw,
        session.pitch,
        0.0,
    ))
}

fn under_water(session: &Session) -> bool {
    let eye = eye_transform(session).translation;
    let level = (eye.y / LEVEL).floor();
    let at = Pos::new(eye.x as i32, eye.z as i32, level as i32);
    let within = [eye.x - eye.x.floor(), eye.z - eye.z.floor()];
    mesh::surface(&session.grid, at, within).is_some_and(|deep| eye.y < level * LEVEL + deep)
}

/// Reads the levels still unread, then one at a time in turn, so digging
/// and building show without a pause in play.
fn refresh(sim: Res<Sim>, session: Option<ResMut<Session>>) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let world = &sim.world;
    session.turn = session.turn.wrapping_add(1);
    let z = if let Some(z) = session.unread.pop_front() {
        z
    } else if !session.turn.is_multiple_of(EVERY) {
        return;
    } else if session.turn.is_multiple_of(EVERY * 3) {
        session.eye.z
    } else {
        let depth = session.grid.size.2;
        let mut z = session.next;
        for _ in 0..depth {
            z = (z + 1) % depth;
            if scene::seen(world.map(), z) {
                break;
            }
        }
        session.next = z;
        z
    };
    if session.version != world.map().version() && session.turn.is_multiple_of(EVERY) {
        session.version = world.map().version();
        session.grid.roof_over(world.map());
    }
    read_level(
        world,
        &mut session.grid,
        z,
        session.blood,
        &mut session.dirty,
    );
}

pub(super) fn bevy_mesh(quads: Quads) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, quads.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, quads.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, quads.colors)
    .with_inserted_indices(Indices::U32(quads.indices));
    if !quads.sway.is_empty() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, quads.sway);
    }
    mesh
}

/// The material showing `rect` of `image`, made the first time asked for.
fn card_material(
    cache: &mut HashMap<CardKey, Handle<StandardMaterial>>,
    materials: &mut Assets<StandardMaterial>,
    image: &Handle<Image>,
    of: UVec2,
    rect: URect,
    flip: bool,
    tint: [u8; 4],
) -> Handle<StandardMaterial> {
    cache
        .entry((image.id(), rect, flip, tint))
        .or_insert_with(|| {
            let [r, g, b, a] = tint;
            materials.add(StandardMaterial {
                base_color: Color::srgba_u8(r, g, b, a),
                base_color_texture: Some(image.clone()),
                uv_transform: frame(rect, of, flip),
                unlit: true,
                cull_mode: None,
                alpha_mode: if a < 255 {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Mask(0.5)
                },
                ..default()
            })
        })
        .clone()
}

/// The colour of a card on `layer` with the sky at `day`.
fn shade(tint: Color, layer: Layer, day: u8) -> [u8; 4] {
    let light = match layer {
        Layer::Outdoor => daylight(day),
        _ => 0.85,
    };
    let [r, g, b, a] = tint.to_srgba().to_f32_array();
    [r * light, g * light, b * light, a].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8)
}

/// What everything under the sky is tinted by.
pub(super) fn outdoor_colour(day: u8) -> Color {
    let light = daylight(day);
    Color::srgb(light, light, (light + 0.08).min(1.0))
}

fn daylight(day: u8) -> f32 {
    0.4 + 0.6 * f32::from(day) / 32.0
}

/// The sky, and the haze far off: blue when clear, grey under rain and
/// snow, darker in a storm.
pub(super) fn sky_colour(day: u8, weather: Weather) -> Color {
    let light = 0.02 + 0.98 * f32::from(day) / 32.0;
    let [r, g, b] = match weather {
        Weather::Clear => [0.45, 0.62, 0.74],
        Weather::Rain => [0.44, 0.49, 0.5],
        Weather::Storm => [0.26, 0.3, 0.31],
        Weather::Snow => [0.56, 0.6, 0.6],
    };
    Color::srgb(0.04 + r * light, 0.05 + g * light, 0.12 + b * light)
}

/// The sky's step at `tick`: a soft swing from midnight to noon and back.
pub(super) fn sky_step(tick: u64) -> u8 {
    let t = (tick % DAY_TICKS) as f32 / DAY_TICKS as f32;
    let high = 0.5 - 0.5 * (std::f32::consts::TAU * t).cos();
    (high * 32.0).round() as u8
}

/// Draws the chunks that changed, nearest first, as far as the time goes.
fn draw(mut commands: Commands, session: Option<ResMut<Session>>, mut stores: Stores) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    if session.dirty.is_empty() && session.aging.is_empty() {
        return;
    }
    let eye = session.eye.tile();
    let far = |&(x, y, z): &Chunk| {
        (x - eye.x / CHUNK).abs() + (y - eye.y / CHUNK).abs() + 2 * (z - eye.z / CHUNK).abs()
    };
    let mut wanted: Vec<Chunk> = session.dirty.iter().copied().collect();
    wanted.sort_by_key(far);
    if wanted.is_empty() {
        wanted.extend(session.aging.iter().copied().min_by_key(far));
    }
    let started = Instant::now();
    // All round the eye on the way in, so nothing near is missing.
    let first = session.chunks.is_empty();
    for chunk in wanted {
        if started.elapsed() > MESH_BUDGET && !(first && far(&chunk) <= 2) {
            break;
        }
        session.dirty.remove(&chunk);
        session.aging.remove(&chunk);
        let built = mesh::build(&session.grid, &mut session.atlas, chunk);
        let mut drawn = Vec::new();
        for (layer, quads) in built.layers.into_iter().enumerate() {
            if quads.indices.is_empty() {
                continue;
            }
            let mesh = stores.meshes.add(bevy_mesh(quads));
            let mut entity = commands.spawn((Mesh3d(mesh), Scenery));
            match session.materials.get(layer) {
                Some(material) => entity.insert(MeshMaterial3d(material.clone())),
                None => entity.insert(MeshMaterial3d(session.water.clone())),
            };
            if layer == Layer::Areas as usize {
                entity.insert((orders::Areas, Visibility::Hidden));
            }
            drawn.push(entity.id());
        }
        for patch in built.patches {
            let (at, open) = (Transform::from_translation(patch.middle()), patch.open);
            let seen = [(0.0, NEAR), (NEAR, f32::MAX)];
            for (quads, (from, to)) in [patch.near, patch.far].into_iter().zip(seen) {
                let mesh = Mesh3d(stores.meshes.add(bevy_mesh(quads)));
                let mut entity =
                    commands.spawn((mesh, at, VisibilityRange::abrupt(from, to), Scenery));
                if open {
                    entity.insert(MeshMaterial3d(session.plants.clone()));
                } else {
                    let material = &session.materials[Layer::Indoor as usize];
                    entity.insert(MeshMaterial3d(material.clone()));
                }
                drawn.push(entity.id());
            }
        }
        let side = UVec2::splat(SIDE as u32);
        for card in built.cards {
            let corner = |u, v| {
                (Vec2::from(uv(card.slot, u, v)) * SIDE as f32)
                    .round()
                    .as_uvec2()
            };
            let rect = URect::from_corners(corner(0.0, 0.0), corner(1.0, 1.0));
            let outdoor = card.layer == Layer::Outdoor;
            let material = session
                .still
                .entry((rect, outdoor))
                .or_insert_with(|| {
                    stores.materials.add(StandardMaterial {
                        base_color: if outdoor {
                            outdoor_colour(session.day)
                        } else {
                            Color::srgb(0.85, 0.85, 0.85)
                        },
                        base_color_texture: Some(session.picture.clone()),
                        uv_transform: frame(rect, side, false),
                        unlit: true,
                        cull_mode: None,
                        alpha_mode: AlphaMode::Mask(0.5),
                        ..default()
                    })
                })
                .clone();
            let [x, y, z] = card.at;
            drawn.push(
                commands
                    .spawn((
                        Mesh3d(session.card.clone()),
                        MeshMaterial3d(material),
                        Transform::from_xyz(x, y + card.size / 2.0, z)
                            .with_scale(Vec3::splat(card.size)),
                        Turns,
                        Scenery,
                    ))
                    .id(),
            );
        }
        for p in built.doors {
            let slab = mesh::door(&mut session.atlas, &session.grid, p);
            let mesh = stores.meshes.add(bevy_mesh(slab));
            let material = session.materials[Layer::Indoor as usize].clone();
            let at = Transform::from_xyz(p.x as f32 + 0.5, p.z as f32 * LEVEL, p.y as f32 + 0.5);
            drawn.push(
                commands
                    .spawn((
                        Mesh3d(mesh),
                        MeshMaterial3d(material),
                        at,
                        Door(p, mesh::jamb(&session.grid, p)),
                        Scenery,
                    ))
                    .id(),
            );
        }
        for old in session.chunks.insert(chunk, drawn).into_iter().flatten() {
            commands.entity(old).despawn();
        }
    }
}

/// Lets everything outdoors follow the time of the year, a few textures a
/// frame.
fn turn_year(sim: Res<Sim>, session: Option<ResMut<Session>>, mut stores: Stores) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let want = session.almanac.year(sim.era, &sim.world);
    let year = session.art.year(want);
    if year != session.year {
        session.year = year;
        let drawn = session.atlas.yearly().filter(|&s| s < session.painted);
        session.repaint = Some(Repaint {
            left: drawn.collect(),
            done: Vec::new(),
        });
    }
    let Some(repaint) = &mut session.repaint else {
        return;
    };
    let started = Instant::now();
    while started.elapsed() < REPAINT_BUDGET
        && let Some(slot) = repaint.left.pop()
    {
        let pixels = session.atlas.pixels(&*session.art, slot);
        repaint.done.push((slot, pixels));
    }
    if !repaint.left.is_empty() {
        return;
    }
    if let Some(mut picture) = stores.images.get_mut(&session.picture)
        && let Some(data) = picture.data.as_mut()
    {
        for (slot, pixels) in &repaint.done {
            atlas::place(*slot, pixels, data);
        }
    }
    session.repaint = None;
    let shape = |year: Year| (leafless(year), year.sets_fruit());
    if shape(year) != shape(session.atlas.year) {
        session.aging.extend(session.grid.planted());
    }
    session.atlas.year = year;
}

/// Paints the textures the chunks have asked for, a few frames' worth at
/// the start: all at once would hold up a frame.
fn paint(session: Option<ResMut<Session>>, mut stores: Stores) {
    let Some(mut session) = session else {
        return;
    };
    // The entering frame has enough to do.
    if session.is_added() || session.painted == session.atlas.len() {
        return;
    }
    let session = &mut *session;
    let started = Instant::now();
    if let Some(mut picture) = stores.images.get_mut(&session.picture)
        && let Some(data) = picture.data.as_mut()
    {
        while session.painted < session.atlas.len() && started.elapsed() < PAINT_BUDGET {
            session.atlas.paint(&*session.art, session.painted, data);
            session.painted += 1;
        }
    }
}

/// Changes from the fort to the eye once the first textures are all there.
fn reveal(
    mut commands: Commands,
    session: Option<ResMut<Session>>,
    fort: Query<Entity, With<MainCamera>>,
) {
    let Some(mut session) = session else {
        return;
    };
    if session.shown || session.chunks.is_empty() || session.painted < session.atlas.len() {
        return;
    }
    session.shown = true;
    commands
        .entity(session.camera)
        .entry::<Camera>()
        .and_modify(|mut c| c.is_active = true);
    for camera2d in &fort {
        commands
            .entity(camera2d)
            .entry::<Camera>()
            .and_modify(|mut c| c.is_active = false);
        commands.entity(camera2d).insert(IsDefaultUiCamera);
    }
}

type Seen<'a> = (
    Entity,
    &'a Sprite,
    &'a Glide,
    Option<&'a CitizenSprite>,
    Option<&'a RaiderSprite>,
    Option<&'a BodySprite>,
);

type Creature = Or<(
    With<CitizenSprite>,
    With<AnimalSprite>,
    With<RaiderSprite>,
    With<MonsterSprite>,
    With<BodySprite>,
)>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn creatures(
    mut commands: Commands,
    sim: Res<Sim>,
    session: Option<ResMut<Session>>,
    mut stores: Stores,
    mut looks: ResMut<Looks>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    sprites: Query<Seen, Creature>,
    mut cards: Query<
        (&mut Transform, &mut MeshMaterial3d<StandardMaterial>),
        (With<Standing>, Without<Turns>),
    >,
    mut still: Query<&mut Transform, With<Turns>>,
) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let eye = Vec3::new(
        session.eye.x,
        session.eye.height(&session.grid),
        session.eye.y,
    );
    for mut transform in &mut still {
        transform.rotation = facing(transform.translation, eye);
    }
    let world = &sim.world;
    let now = sim_time(&sim);
    let mut gone = session.standing.clone();
    for (entity, sprite, glide, citizen, raider, body) in &sprites {
        let tile = glide.tile();
        let cell = session.grid.cell(tile);
        if cell.kind == scene::Kind::Hidden {
            continue;
        }
        let at = spot(glide, now, world.map().size());
        // The eye does not see the back of its own head.
        if citizen.is_some_and(|c| c.0 == session.who) {
            continue;
        }
        let Some(image) = stores.images.get(&sprite.image) else {
            continue;
        };
        let of = image.size();
        let rect = sprite
            .texture_atlas
            .as_ref()
            .and_then(|a| layouts.get(&a.layout)?.textures.get(a.index).copied())
            .unwrap_or_else(|| URect::from_corners(UVec2::ZERO, of));
        let size = sprite
            .custom_size
            .map_or(1.0, |s| s.x / crate::render::TILE as f32);
        let toward = at - Vec2::new(eye.x, eye.z);
        let colonist = citizen.and_then(|id| {
            let c = world.citizens().get(id.0)?;
            let theirs = looks.people.looks(world, c.person);
            Some(citizen_look(world, id.0, c, theirs))
        });
        let foe = raider.and_then(|r| {
            let r = world.raiders().get(r.0)?;
            let theirs = looks.people.looks(world, Some(r.person));
            Some(raider_look(world, r, theirs))
        });
        // A person keeps facing a way when stood still; a beast does not.
        let person = colonist.is_some() || foe.is_some();
        let heading = if person {
            Vec2::new(glide.way.0 as f32, glide.way.1 as f32)
        } else if glide.moving(now) {
            glide.heading()
        } else {
            Vec2::ZERO
        };
        let turned = side(heading, toward);
        let (facing_side, flip) = shows(turned, person, sprite.flip_x);
        let image = match (colonist, foe) {
            (Some(mut look), _) => {
                look.facing = facing_side;
                looks.people.citizen(look, &mut stores.images)
            }
            (_, Some(mut look)) => {
                look.facing = facing_side;
                looks.people.raider(look, &mut stores.images)
            }
            _ => sprite.image.clone(),
        };
        let layer = if cell.sky {
            Layer::Outdoor
        } else {
            Layer::Indoor
        };
        let material = card_material(
            &mut session.cards,
            &mut stores.materials,
            &image,
            of,
            rect,
            flip,
            shade(sprite.color, layer, session.day),
        );
        let slope = session.grid.slope(tile).map_or(0.0, |(dx, dy)| {
            let (fx, fy) = (at.x - tile.x as f32 - 0.5, at.y - tile.y as f32 - 0.5);
            (0.5 + fx * dx as f32 + fy * dy as f32).clamp(0.0, 1.0)
        });
        let foot = (tile.z as f32 + slope) * LEVEL;
        let mut place = Vec3::new(at.x, foot + size / 2.0, at.y);
        if let Some(bearer) = body.and_then(|b| world.bearer(b.0)) {
            if bearer == session.who {
                continue;
            }
            // In their arms, so nearer the eye.
            let near = (eye - place).normalize_or_zero() * 0.06;
            place += near + Vec3::Y * 0.1;
        }
        let lies = body.is_some_and(|b| world.bearer(b.0).is_none());
        let turned = if lies {
            // Nearly flat, the far side up, so it shows from afar.
            place.y = foot + 0.16;
            facing(place, eye) * Quat::from_rotation_x(-1.1)
        } else {
            facing(place, eye)
        };
        let place = Transform::from_translation(place)
            .with_rotation(turned)
            .with_scale(Vec3::splat(size));
        gone.remove(&entity);
        match session
            .standing
            .get(&entity)
            .and_then(|&card| cards.get_mut(card).ok())
        {
            Some((mut transform, mut shown)) => {
                *transform = place;
                if shown.0 != material {
                    shown.0 = material;
                }
            }
            None => {
                let card = commands
                    .spawn((
                        Mesh3d(session.card.clone()),
                        MeshMaterial3d(material),
                        place,
                        Standing,
                        Scenery,
                    ))
                    .id();
                session.standing.insert(entity, card);
            }
        }
    }
    for (sprite, card) in gone {
        session.standing.remove(&sprite);
        commands.entity(card).despawn();
    }
}

/// A door draws back to its jamb for whoever comes to it, unless shut.
/// It stays inside its own tile, clear of the floor above.
fn doors(
    time: Res<Time>,
    session: Option<Res<Session>>,
    sprites: Query<&Glide, (Creature, Without<BodySprite>)>,
    mut doors: Query<(&Door, &mut Transform)>,
) {
    let Some(session) = session else {
        return;
    };
    for (&Door(p, jamb), mut transform) in &mut doors {
        let near =
            |x: i32, y: i32, z: i32| z == p.z && (x - p.x).abs() <= 1 && (y - p.y).abs() <= 1;
        let eye = Vec2::new(session.eye.x, session.eye.y);
        let by = session.eye.z == p.z
            && eye.distance(Vec2::new(p.x as f32 + 0.5, p.y as f32 + 0.5)) < 1.4
            || sprites
                .iter()
                .any(|g| near(g.tile().x, g.tile().y, g.tile().z));
        let open = by && !session.grid.cell(p).blocked;
        let along = jamb.abs();
        let width = transform.scale.dot(along);
        let step = 4.0 * time.delta_secs().min(0.1);
        let goal: f32 = if open { 0.12 } else { 1.0 };
        let width = width + (goal - width).clamp(-step, step);
        let shut = Vec3::new(p.x as f32 + 0.5, p.z as f32 * LEVEL, p.y as f32 + 0.5);
        transform.scale = Vec3::ONE + along * (width - 1.0);
        transform.translation = shut + jamb * (1.0 - width) / 2.0;
    }
}

/// Sets the sky, the fog and the light outdoors by the hour.
fn light(
    sim: Res<Sim>,
    session: Option<ResMut<Session>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut swaying: ResMut<Assets<Swaying>>,
    mut waving: ResMut<Assets<Waving>>,
    survey: Res<Survey>,
    mut camera: Query<(&mut Camera, &mut DistanceFog)>,
) {
    let Some(mut session) = session else {
        return;
    };
    let day = sky_step(sim.world.tick());
    let changed = session.day != day;
    session.day = day;
    if changed {
        session.cards.clear();
    }
    let white = outdoor_colour(day);
    let loose = session.still.iter().filter(|((_, outdoor), _)| *outdoor);
    let cards = loose.filter(|_| changed).map(|(_, material)| material);
    for handle in cards.chain([&session.materials[Layer::Outdoor as usize]]) {
        if let Some(mut material) = materials.get_mut(handle)
            && material.base_color != white
        {
            material.base_color = white;
        }
    }
    if let Some(mut plants) = swaying.get_mut(&session.plants)
        && plants.base.base_color != white
    {
        plants.base.base_color = white;
    }
    waves::follow(&mut waving, &session.water, white, &survey);
    let Ok((mut camera, mut fog)) = camera.get_mut(session.camera) else {
        return;
    };
    let sky = sky_colour(day, sim.world.weather());
    camera.clear_color = ClearColorConfig::Custom(sky);
    let outside = session.grid.cell(session.eye.tile()).sky;
    let (colour, start, end) = if under_water(&session) {
        let day = if outside { daylight(day) } else { ROOFED };
        (Color::srgb(0.08 * day, 0.25 * day, 0.36 * day), -3.0, 7.0)
    } else if outside {
        (sky, 18.0, 60.0)
    } else {
        (Color::srgb(0.02, 0.02, 0.03), 7.0, 28.0)
    };
    if end < 10.0 {
        camera.clear_color = ClearColorConfig::Custom(colour);
    }
    fog.color = colour;
    fog.falloff = FogFalloff::Linear { start, end };
}
