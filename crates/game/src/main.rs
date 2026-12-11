mod render;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use render::TILE;
use sim::{Area, CitizenId, Command, DigKind, Map, Pos, Rng, Shape, World};

const CHUNKS: (i32, i32, i32) = (4, 4, 2);
const SURFACE: i32 = 20;
const START_CITIZENS: i32 = 7;
/// Ticks per real second at each speed.
const SPEEDS: [f32; 3] = [10.0, 30.0, 90.0];
/// Longest frame the simulation catches up on, so a stall does not turn
/// into a burst of fast-forwarded play.
const MAX_CATCH_UP: f32 = 0.1;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;
const PAN_SPEED: f32 = 700.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Dig(DigKind),
    Cancel,
}

impl Tool {
    const BAR: [(Tool, &'static str); 6] = [
        (Tool::Select, "Select (Esc)"),
        (Tool::Dig(DigKind::Floor), "Mine (M)"),
        (Tool::Dig(DigKind::Stair), "Stairs (U)"),
        (Tool::Dig(DigKind::Channel), "Channel (H)"),
        (Tool::Dig(DigKind::Ramp), "Ramp (R)"),
        (Tool::Cancel, "Cancel (X)"),
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Dig(kind) => dig_name(kind),
            Tool::Cancel => "Cancel designation",
        }
    }
}

fn dig_name(kind: DigKind) -> &'static str {
    match kind {
        DigKind::Floor => "Mine",
        DigKind::Stair => "Stairs",
        DigKind::Channel => "Channel",
        DigKind::Ramp => "Ramp",
    }
}

#[derive(Resource)]
struct Sim {
    world: World,
    paused: bool,
    speed: usize,
    accumulator: f32,
}

#[derive(Resource)]
struct View {
    z: i32,
    tool: Tool,
    hover: Option<Pos>,
    drag_start: Option<Pos>,
    selected: Option<CitizenId>,
    pointer_on_ui: bool,
}

#[derive(Resource)]
struct MapArt {
    image: Handle<Image>,
    drawn: Option<(u64, i32)>,
}

#[derive(Component)]
struct MainCamera;
#[derive(Component)]
struct CitizenSprite(CitizenId);
#[derive(Component)]
struct HoverMarker;
#[derive(Component)]
struct DragMarker;
#[derive(Component)]
struct SelectMarker;
#[derive(Component)]
struct Hud;
#[derive(Component)]
struct ToolButton(Tool);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Ring Legends".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb_u8(10, 10, 14)))
        .insert_resource(new_sim(1))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                tool_buttons,
                keyboard,
                camera_controls,
                pointer,
                step_sim,
                draw_map,
                sync_citizens,
                markers,
                hud,
            )
                .chain(),
        )
        .run();
}

fn new_sim(seed: u64) -> Sim {
    let mut rng = Rng::new(seed);
    let map = Map::layered(CHUNKS.0, CHUNKS.1, CHUNKS.2, SURFACE, &mut rng);
    let (sx, sy, _) = map.size();
    let mut world = World::new(map);
    for i in 0..START_CITIZENS {
        world.submit(Command::SpawnCitizen {
            at: Pos::new(sx / 2 - START_CITIZENS / 2 + i, sy / 2, SURFACE),
        });
    }
    world.apply_pending();
    Sim {
        world,
        paused: false,
        speed: 0,
        accumulator: 0.0,
    }
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, sim: Res<Sim>) {
    let (sx, sy, _) = sim.world.map().size();
    commands.spawn((Camera2d, MainCamera));

    let mut image = Image::new_fill(
        Extent3d {
            width: (sx * TILE) as u32,
            height: (sy * TILE) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    let image = images.add(image);
    commands.spawn(Sprite::from_image(image.clone()));
    commands.insert_resource(MapArt { image, drawn: None });
    commands.insert_resource(View {
        z: SURFACE,
        tool: Tool::Select,
        hover: None,
        drag_start: None,
        selected: None,
        pointer_on_ui: false,
    });

    let t = TILE as f32;
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 1.0, 1.0, 0.18), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 5.0),
        Visibility::Hidden,
        HoverMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 0.85, 0.3, 0.25), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 6.0),
        Visibility::Hidden,
        DragMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(1.0, 1.0, 1.0), Vec2::splat(t * 0.85)),
        Transform::from_xyz(0.0, 0.0, 9.0),
        Visibility::Hidden,
        SelectMarker,
    ));

    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(10.0),
            ..default()
        },
        Hud,
    ));

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(8.0),
            left: Val::Px(8.0),
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|bar| {
            for (tool, label) in Tool::BAR {
                bar.spawn((
                    Hovered::default(),
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    ToolButton(tool),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                    ));
                });
            }
        });
}

fn button_color(active: bool, hovered: bool) -> Color {
    match (active, hovered) {
        (true, _) => Color::srgb_u8(150, 110, 40),
        (false, true) => Color::srgb_u8(70, 70, 82),
        (false, false) => Color::srgb_u8(40, 40, 50),
    }
}

fn tool_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut buttons: Query<(&Hovered, &ToolButton, &mut BackgroundColor)>,
) {
    view.pointer_on_ui = false;
    for (hovered, button, _) in &buttons {
        if hovered.get() {
            view.pointer_on_ui = true;
            if mouse.just_pressed(MouseButton::Left) {
                view.tool = button.0;
                view.drag_start = None;
            }
        }
    }
    for (hovered, button, mut color) in &mut buttons {
        *color = BackgroundColor(button_color(button.0 == view.tool, hovered.get()));
    }
}

fn keyboard(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<View>, mut sim: ResMut<Sim>) {
    let tool = [
        (KeyCode::Escape, Tool::Select),
        (KeyCode::KeyM, Tool::Dig(DigKind::Floor)),
        (KeyCode::KeyU, Tool::Dig(DigKind::Stair)),
        (KeyCode::KeyH, Tool::Dig(DigKind::Channel)),
        (KeyCode::KeyR, Tool::Dig(DigKind::Ramp)),
        (KeyCode::KeyX, Tool::Cancel),
    ]
    .into_iter()
    .find(|(k, _)| keys.just_pressed(*k));
    if let Some((_, tool)) = tool {
        view.tool = tool;
        view.drag_start = None;
    }
    if keys.just_pressed(KeyCode::Space) {
        sim.paused = !sim.paused;
    }
    for (i, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3]
        .into_iter()
        .enumerate()
    {
        if keys.just_pressed(key) {
            sim.speed = i;
            sim.paused = false;
        }
    }
    let levels = sim.world.map().size().2;
    if keys.just_pressed(KeyCode::PageUp) || keys.just_pressed(KeyCode::Period) {
        view.z = (view.z + 1).min(levels - 1);
    }
    if keys.just_pressed(KeyCode::PageDown) || keys.just_pressed(KeyCode::Comma) {
        view.z = (view.z - 1).max(0);
    }
    if keys.just_pressed(KeyCode::KeyN)
        && let Some(at) = view.hover
    {
        sim.world.submit(Command::SpawnCitizen { at });
    }
}

#[allow(clippy::too_many_arguments)]
fn camera_controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    sim: Res<Sim>,
    mut view: ResMut<View>,
    mut camera: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if scroll.delta.y != 0.0 && !view.pointer_on_ui {
        if shift {
            let levels = sim.world.map().size().2;
            let step = scroll.delta.y.signum() as i32;
            view.z = (view.z + step).clamp(0, levels - 1);
        } else {
            let factor = 1.1_f32.powf(-scroll.delta.y.clamp(-5.0, 5.0));
            ortho.scale = (ortho.scale * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        }
    }

    let mut pan = Vec2::ZERO;
    for (keys_for, dir) in [
        ([KeyCode::KeyW, KeyCode::ArrowUp], Vec2::Y),
        ([KeyCode::KeyS, KeyCode::ArrowDown], -Vec2::Y),
        ([KeyCode::KeyA, KeyCode::ArrowLeft], -Vec2::X),
        ([KeyCode::KeyD, KeyCode::ArrowRight], Vec2::X),
    ] {
        if keys_for.iter().any(|k| keys.pressed(*k)) {
            pan += dir;
        }
    }
    let scale = ortho.scale;
    transform.translation += (pan * PAN_SPEED * scale * time.delta_secs()).extend(0.0);
    if mouse.pressed(MouseButton::Middle) {
        transform.translation.x -= motion.delta.x * scale;
        transform.translation.y += motion.delta.y * scale;
    }
}

fn pointer(
    windows: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
) {
    let size = sim.world.map().size();
    view.hover = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (camera, transform) = camera.single().ok()?;
        let world = camera.viewport_to_world_2d(transform, cursor).ok()?;
        let (x, y) = render::tile_at(size, world.x, world.y)?;
        Some(Pos::new(x, y, view.z))
    })();

    if mouse.just_pressed(MouseButton::Right) {
        if view.drag_start.is_some() {
            view.drag_start = None;
        } else {
            view.tool = Tool::Select;
            view.selected = None;
        }
    }
    if view.pointer_on_ui {
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        match view.tool {
            Tool::Select => {
                view.selected = view.hover.and_then(|at| {
                    sim.world
                        .citizens()
                        .iter()
                        .find(|(_, c)| c.pos == at)
                        .map(|(id, _)| id)
                });
            }
            Tool::Dig(_) | Tool::Cancel => view.drag_start = view.hover,
        }
    }
    if mouse.just_released(MouseButton::Left)
        && let (Some(start), Some(end)) = (view.drag_start.take(), view.hover)
    {
        let area = Area::new(start, end);
        match view.tool {
            Tool::Dig(kind) => sim.world.submit(Command::Designate { area, kind }),
            Tool::Cancel => sim.world.submit(Command::CancelDesignation { area }),
            Tool::Select => {}
        }
    }
}

fn step_sim(time: Res<Time>, mut sim: ResMut<Sim>, mut view: ResMut<View>) {
    let sim = &mut *sim;
    sim.world.apply_pending();
    if !sim.paused {
        sim.accumulator += time.delta_secs().min(MAX_CATCH_UP) * SPEEDS[sim.speed];
        while sim.accumulator >= 1.0 {
            sim.world.step();
            sim.accumulator -= 1.0;
        }
    }
    if view
        .selected
        .is_some_and(|id| !sim.world.citizens().contains(id))
    {
        view.selected = None;
    }
}

fn draw_map(
    sim: Res<Sim>,
    view: Res<View>,
    mut art: ResMut<MapArt>,
    mut images: ResMut<Assets<Image>>,
) {
    let map = sim.world.map();
    let key = (map.version(), view.z);
    if art.drawn == Some(key) {
        return;
    }
    let Some(mut image) = images.get_mut(&art.image) else {
        return;
    };
    let jobs = sim.world.jobs().iter().map(|(_, j)| (j.target, j.kind));
    let marks = render::designations(map, jobs, view.z);
    if let Some(data) = &mut image.data {
        render::draw_level(map, &marks, view.z, data);
        art.drawn = Some(key);
    }
}

fn sync_citizens(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut sprites: Query<(Entity, &CitizenSprite, &mut Transform, &mut Visibility)>,
) {
    let size = sim.world.map().size();
    let mut seen = Vec::with_capacity(sim.world.citizens().len());
    for (entity, sprite, mut transform, mut visibility) in &mut sprites {
        let Some(citizen) = sim.world.citizens().get(sprite.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(sprite.0);
        let (x, y) = render::tile_center(size, citizen.pos.x, citizen.pos.y);
        transform.translation = Vec3::new(x, y, 10.0);
        *visibility = if citizen.pos.z == view.z {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (id, _) in sim.world.citizens().iter() {
        if !seen.contains(&id) {
            commands.spawn((
                Sprite::from_color(Color::srgb_u8(90, 170, 255), Vec2::splat(TILE as f32 * 0.6)),
                Transform::from_xyz(0.0, 0.0, 10.0),
                CitizenSprite(id),
            ));
        }
    }
}

#[allow(clippy::type_complexity)]
fn markers(
    sim: Res<Sim>,
    view: Res<View>,
    mut hover: Query<
        (&mut Transform, &mut Visibility),
        (
            With<HoverMarker>,
            Without<DragMarker>,
            Without<SelectMarker>,
        ),
    >,
    mut drag: Query<
        (&mut Transform, &mut Visibility, &mut Sprite),
        (
            With<DragMarker>,
            Without<HoverMarker>,
            Without<SelectMarker>,
        ),
    >,
    mut select: Query<
        (&mut Transform, &mut Visibility),
        (
            With<SelectMarker>,
            Without<HoverMarker>,
            Without<DragMarker>,
        ),
    >,
) {
    let size = sim.world.map().size();
    let t = TILE as f32;
    if let Ok((mut transform, mut visibility)) = hover.single_mut() {
        match view.hover {
            Some(p) if !view.pointer_on_ui => {
                let (x, y) = render::tile_center(size, p.x, p.y);
                transform.translation = Vec3::new(x, y, 5.0);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
    if let Ok((mut transform, mut visibility, mut sprite)) = drag.single_mut() {
        match (view.drag_start, view.hover) {
            (Some(a), Some(b)) => {
                let (x0, y0) = render::tile_center(size, a.x.min(b.x), a.y.min(b.y));
                let (x1, y1) = render::tile_center(size, a.x.max(b.x), a.y.max(b.y));
                transform.translation = Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 6.0);
                sprite.custom_size = Some(Vec2::new((x1 - x0).abs() + t, (y0 - y1).abs() + t));
                let [r, g, b] = match view.tool {
                    Tool::Dig(kind) => render::dig_color(kind),
                    _ => [220, 70, 70],
                };
                sprite.color = Color::srgba_u8(r, g, b, 70);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
    if let Ok((mut transform, mut visibility)) = select.single_mut() {
        match view.selected.and_then(|id| sim.world.citizens().get(id)) {
            Some(c) if c.pos.z == view.z => {
                let (x, y) = render::tile_center(size, c.pos.x, c.pos.y);
                transform.translation = Vec3::new(x, y, 9.0);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

fn hud(sim: Res<Sim>, view: Res<View>, mut text: Query<&mut Text, With<Hud>>) {
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let world = &sim.world;
    let depth = match view.z - SURFACE {
        0 => "surface".to_string(),
        d if d < 0 => format!("{} below surface", -d),
        d => format!("{d} above surface"),
    };
    let speed = if sim.paused {
        "PAUSED".to_string()
    } else {
        format!("{}x", sim.speed + 1)
    };
    let mut s = format!(
        "z {} ({depth})   Tool: {}   Speed: {speed}   Tick {}\nCitizens {}   Dig jobs {}",
        view.z,
        view.tool.name(),
        world.tick(),
        world.citizens().len(),
        world.jobs().len(),
    );
    if let Some(p) = view.hover
        && let Some(tile) = world.map().get(p)
    {
        let shape = match tile.shape() {
            Shape::Open => "open space",
            Shape::Wall => "wall",
            Shape::Floor => "floor",
            Shape::Stair => "stairs",
            Shape::Ramp => "ramp",
        };
        let material = if tile.shape() == Shape::Open {
            ""
        } else {
            render::material_name(tile.material())
        };
        s += &format!("\n{material} {shape} at ({}, {}, {})", p.x, p.y, p.z);
        if let Some((_, job)) = world.jobs().iter().find(|(_, j)| j.target == p) {
            s += &format!(
                "   designated: {}{}",
                dig_name(job.kind),
                if job.worker.is_some() {
                    ", being worked"
                } else {
                    ""
                }
            );
        }
    }
    if let Some(c) = view.selected.and_then(|id| world.citizens().get(id)) {
        s += &format!(
            "\nSelected citizen at ({}, {}, {})   ",
            c.pos.x, c.pos.y, c.pos.z
        );
        match c.job.and_then(|j| world.jobs().get(j)) {
            Some(job) => {
                s += &format!(
                    "{} at ({}, {}, {}), {}",
                    dig_name(job.kind),
                    job.target.x,
                    job.target.y,
                    job.target.z,
                    if c.path.is_empty() {
                        format!("working {}%", job.progress * 100 / sim::DIG_TICKS)
                    } else {
                        format!("{} steps away", c.path.len())
                    }
                );
            }
            None => s += "idle",
        }
    }
    text.0 = s;
}
