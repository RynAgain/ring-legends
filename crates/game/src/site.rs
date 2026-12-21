//! Picking a site: move a marker over the world map, read what the site
//! offers, choose the play area and settle there.

use std::path::PathBuf;

use crate::founding::Founding;
use crate::newworld::{MAP_PX, describe};
use crate::sitemap::{
    Filter, Landmark, Layer, Lens, Overlay, Window, faction_color, pixels_per_region,
};
use crate::ui::screen::{self, button, caption, label, row, text};
use crate::ui::theme::Size;
use crate::{Screen, button_color};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use sim::{Atlas, SEA_LEVEL, SettlementKind, Water};

/// Play area presets, in chunks a side.
pub const AREAS: [(&str, i32); 4] = [("Small", 3), ("Medium", 6), ("Large", 8), ("Huge", 10)];
pub const MIN_AREA: i32 = 3;
pub const MAX_AREA: i32 = 16;
/// Busy tick p99 in ms by play area (chunks a side) at [`MEASURED_DEPTH`]
/// chunks deep, from the soak with 250 citizens on a real embark: 4 and 6
/// chunks are the mean p99 of 8 seeds of 20,000 ticks, 8 and 10 of 3 seeds,
/// 16 of 2 (worst seed 11.3 ms), on an M4 with the machine busy.
const MEASURED: [(i32, f32); 5] = [(4, 1.19), (6, 2.08), (8, 3.29), (10, 5.33), (16, 8.26)];
/// How deep the soak maps were, in chunks.
const MEASURED_DEPTH: i32 = 4;
/// Extra tick cost per measured depth, as a fraction. Doubling the depth
/// to 8 chunks changed p99 by under 1% at 4 and 6 chunks; this keeps a
/// margin for the deeper pathing regions, and for saves and memory.
const DEPTH_COST: f32 = 0.05;
/// Tick p99 up to which no warning shows: 6 ms is about 54% of one core at
/// the top speed of 90 ticks a second, leaving the frame room to render.
pub const TICK_BUDGET_MS: f32 = 6.0;
/// Tick p99 up to which the warning is only that top speed may lag.
pub const TICK_HIGH_END_MS: f32 = 12.0;
const METRES_PER_HEIGHT: i32 = 5;

/// The world a colony is being settled in.
#[derive(Resource)]
pub struct Chosen {
    pub dir: PathBuf,
    pub atlas: Atlas,
}

/// Busy tick cost for a play area `depth` chunks deep, read off the soak
/// timings by tile count and scaled in proportion below the smallest one
/// measured. Going a whole measured depth deeper adds [`DEPTH_COST`].
pub fn tick_cost(chunks: i32, depth: i32) -> f32 {
    let area = |c: i32| (c * c) as f32;
    let (first, last) = (MEASURED[0], MEASURED[MEASURED.len() - 1]);
    let flat = if chunks <= first.0 {
        first.1 * area(chunks) / area(first.0)
    } else {
        let mut cost = last.1 * area(chunks) / area(last.0);
        for pair in MEASURED.windows(2) {
            let ((a, ma), (b, mb)) = (pair[0], pair[1]);
            if chunks <= b {
                let t = (area(chunks) - area(a)) / (area(b) - area(a));
                cost = ma + (mb - ma) * t;
                break;
            }
        }
        cost
    };
    flat * (1.0 + DEPTH_COST * (depth - MEASURED_DEPTH) as f32 / MEASURED_DEPTH as f32)
}

/// The warning for a busy tick p99 in ms, if any.
pub fn tick_warning(cost: f32) -> Option<&'static str> {
    if cost > TICK_HIGH_END_MS {
        Some("Needs a high-end CPU: fast speeds will lag")
    } else if cost > TICK_BUDGET_MS {
        Some("Needs a fast CPU: top speed may lag")
    } else {
        None
    }
}

pub fn area_lines(chunks: i32, depth: i32) -> (String, String) {
    let tiles = chunks * sim::CHUNK;
    let cost = tick_cost(chunks, depth);
    let size = format!("{chunks}x{chunks} chunks, {tiles}x{tiles} tiles");
    let busy = format!("Busy tick about {cost:.1} ms with 250 citizens");
    let note = match tick_warning(cost) {
        Some(warning) => format!("{busy}. {warning}"),
        None => format!("{busy} (budget {TICK_BUDGET_MS:.0} ms)"),
    };
    (size, note)
}

/// The climate in words: how warm, how wet.
fn climate_words(temperature: i8, rain: u8) -> String {
    let warmth = match temperature {
        i8::MIN..=-1 => "freezing",
        0..=4 => "cold",
        5..=11 => "cool",
        12..=19 => "mild",
        20..=25 => "warm",
        _ => "hot",
    };
    let wet = match rain {
        0..=24 => "dry",
        25..=49 => "some rain",
        50..=74 => "wet",
        _ => "soaked",
    };
    format!("{warmth} ({temperature} C), {wet}")
}

/// Wild plants and game the ground starts with, by biome and warmth.
fn life_lines(region: &sim::Region) -> [String; 2] {
    let flora = sim::Flora::at(region.biome, region.temperature);
    let plants: Vec<&str> = [
        (flora.grass, "grass"),
        (flora.shrub, "shrubs"),
        (flora.berry, "berries"),
        (flora.apple, "apples"),
        (flora.pear, "pears"),
    ]
    .into_iter()
    .filter(|&(share, _)| share > 0.0)
    .map(|(_, name)| name)
    .collect();
    let terrain = region.biome.terrain();
    let game: Vec<&str> = ["fernstag", "burrowhop", "tuskhog"]
        .into_iter()
        .zip(terrain.fauna)
        .filter(|&(_, odds)| odds > 0)
        .map(|(name, _)| name)
        .collect();
    let list = |names: Vec<&str>| {
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    };
    [
        format!("Plants: {}", list(plants)),
        format!("Animals: {}", list(game)),
    ]
}

pub fn site_lines(atlas: &Atlas, x: u32, y: u32) -> Vec<String> {
    let region = atlas.get(x, y);
    if !atlas.can_settle(x, y) {
        return vec![describe(region), "Water cannot be settled".to_owned()];
    }
    let site = atlas.site(x, y);
    let terrain = region.biome.terrain();
    let metres = (region.height as i32 - SEA_LEVEL as i32) * METRES_PER_HEIGHT;
    let soil = if terrain.bare_tops {
        format!("{} levels of soil, bare rock above", terrain.soil)
    } else {
        format!("{} levels of soil", terrain.soil)
    };
    let trees = match site.trees {
        0 => "No trees",
        1..=9 => "Few trees",
        10..=34 => "Some trees",
        _ => "Many trees",
    };
    let ore = match site.ore {
        0..=24 => "fair",
        25..=49 => "good",
        _ => "rich",
    };
    let ore = format!("Ore: {ore}, mostly {}", atlas.leading_ore(x, y));
    let water = match site.water {
        Water::River => "A river runs through",
        Water::Lake => "A lake nearby",
        Water::Coast => "On the coast",
        Water::NearRiver => "A river nearby",
        Water::Dry => "No water nearby",
    };
    let ley = {
        let label = match sim::alignment(region) {
            sim::Alignment::Neutral => String::new(),
            other => format!(". {} region", other.name()),
        };
        format!(
            "Ley: {}, {}{label}. Charge {}",
            sim::ley_word(region.ley),
            sim::corruption_word(region.corruption),
            region.ley
        )
    };
    let caverns = match atlas.cavern_layers(x, y) {
        0 => "No caverns".to_owned(),
        1 => "Caverns: 1 layer".to_owned(),
        n => format!("Caverns: {n} layers"),
    };
    let aquifer = format!("Aquifer: {}", atlas.aquifer(x, y).name());
    let mut lines = vec![
        format!(
            "{}, {}",
            describe_biome(region),
            climate_words(region.temperature, region.rain)
        ),
        format!(
            "{metres} m above the sea. Ground rises {} levels; {soil}",
            terrain.relief
        ),
        format!("{trees} ({}% cover)", site.trees),
        ore,
        ley,
        caverns,
        aquifer,
        water.to_owned(),
    ];
    lines.extend(life_lines(region));
    lines
}

fn describe_biome(region: &sim::Region) -> String {
    let mut name = region.biome.name().to_owned();
    name[..1].make_ascii_uppercase();
    name
}

const NO_REACH: &str = "No town can reach this site.";

/// A warning for a settleable site no town can walk to, so no migrants will
/// come. Settling there is still allowed.
pub fn reach_line(atlas: &Atlas, x: u32, y: u32) -> Option<&'static str> {
    if !atlas.can_settle(x, y) {
        return None;
    }
    let map = sim::WorldMap::new(atlas, (x, y));
    map.days_away
        .iter()
        .all(Option::is_none)
        .then_some(NO_REACH)
}

/// Everything the site panel says about a region. Working out reach walks
/// the whole map, so it is kept for as long as the region stays the same.
fn info_text(atlas: &Atlas, at: (u32, u32), reached: &mut Reached) -> String {
    let warning = match *reached {
        Some((was, line)) if was == at => line,
        _ => {
            let line = reach_line(atlas, at.0, at.1);
            *reached = Some((at, line));
            line
        }
    };
    let mut lines = site_lines(atlas, at.0, at.1);
    lines.extend(warning.map(str::to_owned));
    lines.join("\n")
}

/// The land region nearest the middle of the map.
pub fn start(atlas: &Atlas) -> (u32, u32) {
    let mid = (atlas.size / 2) as i64;
    (0..atlas.size)
        .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y))
        .min_by_key(|&(x, y)| (x as i64 - mid).pow(2) + (y as i64 - mid).pow(2))
        .unwrap_or((atlas.size / 2, atlas.size / 2))
}

/// Moves the marker, staying on the map. Water may be crossed but not
/// settled.
pub fn step(atlas: &Atlas, (x, y): (u32, u32), dx: i32, dy: i32) -> (u32, u32) {
    let max = atlas.size as i32 - 1;
    (
        (x as i32 + dx).clamp(0, max) as u32,
        (y as i32 + dy).clamp(0, max) as u32,
    )
}

/// The marker and play area. Kept while founding, so Back returns to them.
#[derive(Resource)]
pub struct Picking {
    pub at: (u32, u32),
    pub chunks: i32,
}

/// The zoomed part of the map being looked at, if any. Level one is the
/// whole world; clicking a region there opens level two around it.
#[derive(Resource, Default)]
pub struct Zoom(pub Option<Window>);

/// A click on the map picture, given as a share across it. On the whole
/// map it picks a region and zooms in; zoomed, it picks the exact spot. A
/// landmark under the pointer takes the pick.
pub fn click_map(overlay: &Overlay, size: u32, zoom: &mut Zoom, at: &mut (u32, u32), norm: Vec2) {
    let window = zoom.0.unwrap_or(Window::whole(size));
    let cell = window.cell(norm);
    *at = overlay.landmark_near(window, cell).map_or(cell, |l| l.at);
    if zoom.0.is_none() {
        zoom.0 = Some(Window::around(size, *at));
    }
}

/// Steps back one level; false when already on the whole map, where Back
/// leaves the screen.
/// What a layer or filter button does to the lens.
fn apply_lens(lens: &mut Lens, pick: Pick) {
    match pick {
        Pick::Layer(l) => lens.layer = l,
        Pick::Filter(f) => lens.toggle(f),
        _ => {}
    }
}

pub fn go_back(zoom: &mut Zoom) -> bool {
    zoom.0.take().is_some()
}

/// Keeps the zoomed view on the marker after it moves.
pub fn follow(zoom: &mut Zoom, size: u32, at: (u32, u32)) {
    if zoom.0.is_some_and(|w| !w.contains(at)) {
        zoom.0 = Some(Window::around(size, at));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Area(i32),
    Smaller,
    Larger,
    Settle,
    Back,
    Layer(Layer),
    Filter(Filter),
    NextMatch,
}

#[derive(Component)]
struct PickButton(Pick);

#[derive(Component)]
struct SiteMap;

/// A landmark drawn on the map picture; rebuilt whenever the view changes.
#[derive(Component)]
struct Mark;

#[derive(Component)]
struct Heading;

#[derive(Component)]
struct Hover;

#[derive(Component)]
struct Marker;

#[derive(Component)]
struct Info;

#[derive(Component)]
struct AreaSize;

#[derive(Component)]
struct AreaNote;

#[derive(Component)]
struct Status;

#[derive(Component)]
struct LayerKey;

#[derive(Component)]
struct Matches;

pub fn plugin(app: &mut App) {
    app.init_resource::<Lens>()
        .add_systems(OnEnter(Screen::Site), open)
        .add_systems(OnExit(Screen::Site), |mut commands: Commands| {
            commands.remove_resource::<Picking>();
        })
        .add_systems(
            Update,
            (keys, click, rebuild, show, hover)
                .chain()
                .run_if(in_state(Screen::Site)),
        );
}

fn open(
    mut commands: Commands,
    chosen: Res<Chosen>,
    picking: Option<Res<Picking>>,
    zoom: Option<ResMut<Zoom>>,
) {
    let atlas = &chosen.atlas;
    let overlay = Overlay::build(atlas);
    let slots = screen::spawn(
        &mut commands,
        Screen::Site,
        "Pick a site",
        Size::Title.px(),
        true,
    );
    let cell = (MAP_PX / atlas.size as f32).max(6.0);
    let marker = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(cell),
                height: Val::Px(cell),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::from(Color::srgb(1.0, 0.25, 0.2)),
            ZIndex(5),
            Marker,
        ))
        .id();
    let map = commands
        .spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(MAP_PX),
                ..default()
            },
            ImageNode::default(),
            RelativeCursorPosition::default(),
            SiteMap,
        ))
        .add_child(marker)
        .id();
    let mut presets: Vec<Entity> = AREAS
        .iter()
        .map(|&(name, c)| {
            button(
                &mut commands,
                &format!("{name} {c}x{c}"),
                PickButton(Pick::Area(c)),
            )
        })
        .collect();
    presets.push(button(&mut commands, "-", PickButton(Pick::Smaller)));
    presets.push(button(&mut commands, "+", PickButton(Pick::Larger)));
    let areas = row(&mut commands, "Play area", presets);
    let layers: Vec<Entity> = Layer::ALL
        .iter()
        .map(|&l| button(&mut commands, l.name(), PickButton(Pick::Layer(l))))
        .collect();
    let layers = wrapped(&mut commands, "Map", layers);
    let mut filters: Vec<Entity> = Filter::ALL
        .iter()
        .map(|&f| button(&mut commands, f.name(), PickButton(Pick::Filter(f))))
        .collect();
    filters.push(button(
        &mut commands,
        "Next match",
        PickButton(Pick::NextMatch),
    ));
    let filters = wrapped(&mut commands, "Find", filters);
    let legend = legend(&mut commands, atlas);
    let heading = commands.spawn((label("", Size::Title.px()), Heading)).id();
    let hover = commands.spawn((text(""), Hover)).id();
    let info = commands.spawn((text(""), Info)).id();
    let layer_key = commands.spawn((caption(""), LayerKey)).id();
    let matches = commands.spawn((caption(""), Matches)).id();
    let area_size = commands.spawn((text(""), AreaSize)).id();
    let area_note = commands.spawn((caption(""), AreaNote)).id();
    let status = commands.spawn((text(""), Status)).id();
    screen::fill(
        &mut commands,
        slots.form,
        &[
            heading, hover, info, layers, layer_key, filters, matches, areas, area_size, area_note,
            status, legend,
        ],
    );
    let settle = screen::primary(&mut commands, "Settle here", PickButton(Pick::Settle));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    screen::fill(&mut commands, slots.primary, &[settle]);
    screen::fill(&mut commands, slots.back, &[back]);
    if let Some(preview) = slots.preview {
        screen::fill(&mut commands, preview, &[map]);
    }
    commands.insert_resource(overlay);
    if picking.is_none() {
        commands.insert_resource(Picking {
            at: start(atlas),
            chunks: AREAS[1].1,
        });
        commands.insert_resource(Zoom::default());
    } else if zoom.is_none() {
        commands.insert_resource(Zoom::default());
    }
}

/// A labelled row of buttons that runs onto more lines when it must.
fn wrapped(commands: &mut Commands, name: &str, buttons: Vec<Entity>) -> Entity {
    row(commands, name, buttons)
}

/// The realms and their colours, one swatch and name each.
fn legend(commands: &mut Commands, atlas: &Atlas) -> Entity {
    let entries: Vec<Entity> = atlas
        .factions
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.towns.is_empty())
        .map(|(i, f)| {
            let [r, g, b] = faction_color(i as sim::FactionId);
            let swatch = commands
                .spawn((
                    Node {
                        width: Val::Px(14.0),
                        height: Val::Px(14.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(r, g, b)),
                ))
                .id();
            commands
                .spawn(Node {
                    column_gap: Val::Px(5.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .add_child(swatch)
                .with_child(caption(f.name.clone()))
                .id()
        })
        .collect();
    commands
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(14.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .add_children(&entries)
        .id()
}

fn keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    chosen: Res<Chosen>,
    mut picking: ResMut<Picking>,
    mut zoom: ResMut<Zoom>,
) {
    let stride = if keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight) {
        8
    } else {
        1
    };
    for (key, dx, dy) in [
        (KeyCode::ArrowLeft, -1, 0),
        (KeyCode::ArrowRight, 1, 0),
        (KeyCode::ArrowUp, 0, -1),
        (KeyCode::ArrowDown, 0, 1),
    ] {
        if keyboard.just_pressed(key) {
            picking.at = step(&chosen.atlas, picking.at, dx * stride, dy * stride);
            follow(&mut zoom, chosen.atlas.size, picking.at);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    chosen: Res<Chosen>,
    overlay: Res<Overlay>,
    mut lens: ResMut<Lens>,
    mut picking: ResMut<Picking>,
    mut zoom: ResMut<Zoom>,
    map: Query<&RelativeCursorPosition, With<SiteMap>>,
    mut buttons: Query<(&Hovered, &PickButton, &mut BackgroundColor)>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let atlas = &chosen.atlas;
    let pressed = mouse.just_pressed(MouseButton::Left);
    if pressed
        && let Ok(cursor) = map.single()
        && cursor.cursor_over()
        && let Some(at) = cursor.normalized
    {
        let mut spot = picking.at;
        click_map(
            &overlay,
            atlas.size,
            &mut zoom,
            &mut spot,
            at + Vec2::splat(0.5),
        );
        picking.at = spot;
    }
    let mut chosen_pick = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = match button.0 {
            Pick::Area(c) => c == picking.chunks,
            Pick::Layer(l) => l == lens.layer,
            Pick::Filter(f) => lens.on(f),
            _ => false,
        };
        *color = BackgroundColor(button_color(active, hovered.get()));
        if hovered.get() && pressed {
            chosen_pick = Some(button.0);
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        chosen_pick = Some(Pick::Back);
    }
    match chosen_pick {
        Some(Pick::Area(c)) => picking.chunks = c,
        Some(Pick::Smaller) => picking.chunks = (picking.chunks - 1).max(MIN_AREA),
        Some(Pick::Larger) => picking.chunks = (picking.chunks + 1).min(MAX_AREA),
        Some(Pick::Settle) => {
            let (x, y) = picking.at;
            if !atlas.can_settle(x, y) {
                for mut text in &mut status {
                    text.0 = "Pick a site on land".into();
                }
                return;
            }
            commands.insert_resource(Founding::new(&chosen, (x, y), picking.chunks));
            next.set(Screen::Founding);
        }
        Some(pick @ (Pick::Layer(_) | Pick::Filter(_))) => apply_lens(&mut lens, pick),
        Some(Pick::NextMatch) => {
            if let Some(found) = overlay.next_match(picking.at, &lens) {
                picking.at = found;
                follow(&mut zoom, atlas.size, found);
            }
        }
        Some(Pick::Back) => {
            let stepped = go_back(&mut zoom);
            if !stepped {
                next.set(Screen::Title);
            }
        }
        None => {}
    }
}

#[allow(clippy::too_many_arguments)]
/// Redraws the map picture and its landmarks when the level changes.
fn rebuild(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    chosen: Res<Chosen>,
    overlay: Res<Overlay>,
    zoom: Res<Zoom>,
    lens: Res<Lens>,
    mut map: Query<(Entity, &mut ImageNode), With<SiteMap>>,
    marks: Query<Entity, With<Mark>>,
    mut drawn: Local<Option<(Option<Window>, u64, Lens)>>,
) {
    let now = (zoom.0, overlay.stamp, *lens);
    if *drawn == Some(now) {
        return;
    }
    *drawn = Some(now);
    let window = zoom.0.unwrap_or(Window::whole(chosen.atlas.size));
    let Ok((map, mut node)) = map.single_mut() else {
        return;
    };
    node.image = picture(&mut images, &overlay, window, &lens);
    for mark in &marks {
        commands.entity(mark).despawn();
    }
    for landmark in overlay.landmarks.iter().filter(|l| window.contains(l.at)) {
        let mark = spawn_mark(&mut commands, landmark, window, zoom.0.is_some());
        commands.entity(map).add_child(mark);
    }
    for (at, _) in overlay.beasts.iter().filter(|(at, _)| window.contains(*at)) {
        let mark = spawn_lair(&mut commands, window, *at, zoom.0.is_some());
        commands.entity(map).add_child(mark);
    }
}

/// A megabeast's lair: a purple diamond.
fn spawn_lair(commands: &mut Commands, window: Window, at: (u32, u32), big: bool) -> Entity {
    let size: f32 = if big { 12.0 } else { 7.0 };
    let centre = window.centre_px(at);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(centre.x - size / 2.0),
                top: Val::Px(centre.y - size / 2.0),
                width: Val::Px(size),
                height: Val::Px(size),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(150, 40, 200)),
            BorderColor::from(Color::WHITE),
            UiTransform::from_rotation(Rot2::degrees(45.0)),
            Mark,
        ))
        .id()
}

fn picture(
    images: &mut Assets<Image>,
    overlay: &Overlay,
    window: Window,
    lens: &Lens,
) -> Handle<Image> {
    let k = pixels_per_region(window);
    let side = window.span * k;
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        overlay.paint_with(window, k, lens),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// A town is a square, a warren a round dot and a camp a smaller one, in the colour of its
/// realm. Zoomed in they carry their names.
fn spawn_mark(commands: &mut Commands, landmark: &Landmark, window: Window, named: bool) -> Entity {
    let size: f32 = if named { 14.0 } else { 7.0 };
    let centre = window.centre_px(landmark.at);
    let [r, g, b] = faction_color(landmark.faction);
    let (round, edge) = match landmark.kind {
        SettlementKind::Town => (0.0, Color::WHITE),
        SettlementKind::Warren => (size, Color::BLACK),
        SettlementKind::Camp => (size, Color::srgb_u8(120, 120, 120)),
    };
    let size = if landmark.kind == SettlementKind::Camp {
        (size * 0.65).round()
    } else {
        size
    };
    let round = if round > 0.0 { size } else { 0.0 };
    let mut mark = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(centre.x - size / 2.0),
            top: Val::Px(centre.y - size / 2.0),
            width: Val::Px(size),
            height: Val::Px(size),
            border: UiRect::all(Val::Px(if named { 2.0 } else { 1.0 })),
            border_radius: BorderRadius::all(Val::Px(round)),
            ..default()
        },
        BackgroundColor(if landmark.ruined {
            Color::srgb_u8(40, 40, 40)
        } else {
            Color::srgb_u8(r, g, b)
        }),
        BorderColor::from(if landmark.ruined {
            Color::srgb_u8(200, 60, 60)
        } else {
            edge
        }),
        Mark,
    ));
    if named {
        mark.with_child((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(size + 2.0),
                top: Val::Px(-2.0),
                width: Val::Px(120.0),
                ..default()
            },
            label(landmark.name.clone(), 13.0),
        ));
    }
    mark.id()
}

/// The last region checked for reach, and what it said.
type Reached = Option<((u32, u32), Option<&'static str>)>;

type Title = (
    With<Heading>,
    Without<Info>,
    Without<AreaSize>,
    Without<AreaNote>,
);

type Lines<'a> = (With<Info>, Without<AreaSize>, Without<AreaNote>);

type KeyText = (
    With<LayerKey>,
    Without<Matches>,
    Without<Info>,
    Without<AreaSize>,
    Without<AreaNote>,
    Without<Heading>,
);
type FoundText = (
    With<Matches>,
    Without<LayerKey>,
    Without<Info>,
    Without<AreaSize>,
    Without<AreaNote>,
    Without<Heading>,
);

#[allow(clippy::too_many_arguments)]
fn show(
    chosen: Res<Chosen>,
    picking: Res<Picking>,
    zoom: Res<Zoom>,
    overlay: Res<Overlay>,
    lens: Res<Lens>,
    mut marker: Query<&mut Node, With<Marker>>,
    mut info: Query<&mut Text, Lines>,
    mut size: Query<&mut Text, (With<AreaSize>, Without<AreaNote>)>,
    mut note: Query<&mut Text, With<AreaNote>>,
    mut heading: Query<&mut Text, Title>,
    mut key: Query<&mut Text, KeyText>,
    mut found: Query<&mut Text, FoundText>,
    mut reached: Local<Reached>,
) {
    if !picking.is_changed() && !zoom.is_changed() && !lens.is_changed() {
        return;
    }
    let atlas = &chosen.atlas;
    let (x, y) = picking.at;
    let window = zoom.0.unwrap_or(Window::whole(atlas.size));
    let scale = window.cell_px();
    let cell = scale.max(6.0);
    let centre = window.centre_px(picking.at);
    for mut node in &mut marker {
        node.display = if window.contains(picking.at) {
            Display::Flex
        } else {
            Display::None
        };
        node.left = Val::Px(centre.x - cell / 2.0);
        node.top = Val::Px(centre.y - cell / 2.0);
    }
    let mut lines = info_text(atlas, (x, y), &mut reached);
    if atlas.can_settle(x, y) {
        lines = format!("{lines}\n{}", overlay.near_lines((x, y)).join("\n"));
    }
    let near = overlay.here_line((x, y));
    if !near.is_empty() {
        lines = format!("{near}\n{lines}");
    }
    let (area, cost) = area_lines(picking.chunks, crate::DEPTH);
    for mut text in &mut info {
        text.0.clone_from(&lines);
    }
    for mut text in &mut size {
        text.0.clone_from(&area);
    }
    for mut text in &mut note {
        text.0.clone_from(&cost);
    }
    for mut text in &mut key {
        text.0 = lens.layer.key().to_owned();
    }
    for mut text in &mut found {
        text.0 = if lens.any() {
            format!("{} matching regions", overlay.match_count(&lens))
        } else {
            String::new()
        };
    }
    for mut text in &mut heading {
        text.0 = if zoom.0.is_some() {
            format!("Choose the spot in {}", atlas.name)
        } else {
            format!("Choose a region in {}", atlas.name)
        };
    }
}

/// Names the town, warren or realm under the pointer.
fn hover(
    chosen: Res<Chosen>,
    overlay: Res<Overlay>,
    zoom: Res<Zoom>,
    map: Query<&RelativeCursorPosition, With<SiteMap>>,
    mut line: Query<&mut Text, With<Hover>>,
) {
    let window = zoom.0.unwrap_or(Window::whole(chosen.atlas.size));
    let said = match map.single() {
        Ok(cursor) if cursor.cursor_over() => cursor
            .normalized
            .map(|at| overlay.hover_line(window, window.cell(at + Vec2::splat(0.5))))
            .unwrap_or_default(),
        _ => String::new(),
    };
    for mut text in &mut line {
        if text.0 != said {
            text.0 = said.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_cost_follows_the_soak() {
        for (chunks, ms) in MEASURED {
            assert_eq!(tick_cost(chunks, MEASURED_DEPTH), ms);
        }
        assert!(tick_cost(3, 4) < tick_cost(4, 4) && tick_cost(3, 4) > 0.0);
        assert!(tick_cost(8, 4) > tick_cost(6, 4) && tick_cost(8, 4) < tick_cost(10, 4));
        assert!(tick_cost(20, 4) > tick_cost(16, 4));
        let (size, note) = area_lines(4, MEASURED_DEPTH);
        assert_eq!(size, "4x4 chunks, 64x64 tiles");
        assert_eq!(
            note,
            "Busy tick about 1.2 ms with 250 citizens (budget 6 ms)"
        );
    }

    #[test]
    fn depth_counts_in_the_cost() {
        let base = tick_cost(8, MEASURED_DEPTH);
        let deeper = tick_cost(8, MEASURED_DEPTH * 2);
        assert!(
            (deeper / base - (1.0 + DEPTH_COST)).abs() < 1e-5,
            "{base} {deeper}"
        );
        assert!(tick_cost(8, MEASURED_DEPTH / 2) < base);
        assert_eq!(tick_cost(8, MEASURED_DEPTH), base);
    }

    #[test]
    fn up_to_six_ms_shows_no_warning() {
        assert_eq!(tick_warning(0.5), None);
        assert_eq!(tick_warning(TICK_BUDGET_MS), None);
        for chunks in [3, 4, 6, 8] {
            let note = area_lines(chunks, crate::DEPTH).1;
            assert!(!note.contains("Needs"), "{chunks}: {note}");
        }
    }

    #[test]
    fn six_to_twelve_ms_needs_a_fast_cpu() {
        let fast = Some("Needs a fast CPU: top speed may lag");
        assert_eq!(tick_warning(TICK_BUDGET_MS + 0.01), fast);
        assert_eq!(tick_warning(TICK_HIGH_END_MS), fast);
        let note = area_lines(16, crate::DEPTH).1;
        assert!(
            note.ends_with("Needs a fast CPU: top speed may lag"),
            "{note}"
        );
        assert!(tick_cost(10, crate::DEPTH) < TICK_BUDGET_MS);
    }

    #[test]
    fn over_twelve_ms_needs_a_high_end_cpu() {
        let high = Some("Needs a high-end CPU: fast speeds will lag");
        assert_eq!(tick_warning(TICK_HIGH_END_MS + 0.01), high);
        assert_eq!(tick_warning(40.0), high);
        let note = area_lines(30, crate::DEPTH).1;
        assert!(
            note.ends_with("Needs a high-end CPU: fast speeds will lag"),
            "{note}"
        );
    }

    #[test]
    fn depth_can_push_an_area_over_a_tier() {
        let edge = (MIN_AREA..=MAX_AREA).find(|&c| {
            tick_cost(c, MEASURED_DEPTH) <= TICK_BUDGET_MS && tick_cost(c, 80) > TICK_BUDGET_MS
        });
        assert!(edge.is_some());
    }

    #[test]
    fn the_marker_starts_on_land_near_the_middle_and_stays_on_the_map() {
        let atlas = Atlas::generate(6, 65);
        let (x, y) = start(&atlas);
        assert!(atlas.can_settle(x, y));
        assert_eq!(step(&atlas, (0, 3), -8, 0), (0, 3));
        assert_eq!(step(&atlas, (60, 64), 8, 1), (64, 64));
        assert_eq!(step(&atlas, (10, 10), 1, -1), (11, 9));
    }

    #[test]
    fn a_site_reads_its_climate_height_trees_ore_and_water() {
        let atlas = Atlas::generate(6, 65);
        let (x, y) = start(&atlas);
        let lines = site_lines(&atlas, x, y);
        assert_eq!(lines.len(), 8 + life_lines(atlas.get(x, y)).len());
        assert!(lines[4].starts_with("Ley: "), "{}", lines[4]);
        assert!(lines[5].starts_with("No caverns") || lines[5].starts_with("Caverns: "));
        assert!(lines[6].starts_with("Aquifer: "), "{}", lines[6]);
        assert!(
            lines[1].contains("m above the sea. Ground rises"),
            "{}",
            lines[1]
        );
        let ore = &lines[3];
        assert!(ore.starts_with("Ore: "), "{ore}");
        assert!(
            ["copper", "tin", "iron"]
                .iter()
                .any(|m| ore.ends_with(&format!("mostly {m}"))),
            "{ore}"
        );
        assert!(lines[2].contains("% cover"));
        assert_eq!(
            site_lines(&atlas, 0, 0),
            ["Ocean", "Water cannot be settled"]
        );
    }

    #[test]
    fn a_site_no_town_can_reach_says_so_and_a_reachable_one_does_not() {
        let (mut cut_off, mut open, mut partly) = (None, None, None);
        for seed in 1..40 {
            let atlas = Atlas::generate(seed, 65);
            for y in 0..atlas.size {
                for x in 0..atlas.size {
                    if !atlas.can_settle(x, y) {
                        continue;
                    }
                    let away = sim::WorldMap::new(&atlas, (x, y)).days_away;
                    let none = away.iter().all(Option::is_none);
                    if !none && partly.is_none() && away.iter().any(Option::is_none) {
                        partly = Some((atlas.clone(), x, y));
                    }
                    if none && cut_off.is_none() {
                        cut_off = Some((atlas.clone(), x, y));
                    }
                    if !none && open.is_none() {
                        open = Some((atlas.clone(), x, y));
                    }
                }
            }
            if cut_off.is_some() && open.is_some() && partly.is_some() {
                break;
            }
        }
        let (atlas, x, y) = cut_off.expect("some seed has a cut-off site");
        assert_eq!(
            reach_line(&atlas, x, y),
            Some("No town can reach this site.")
        );
        let (atlas, x, y) = partly.expect("some site reaches only some towns");
        assert_eq!(reach_line(&atlas, x, y), None);
        let (atlas, x, y) = open.expect("some site is reachable");
        assert_eq!(reach_line(&atlas, x, y), None);
        assert_eq!(reach_line(&atlas, 0, 0), None);
    }

    #[test]
    fn the_panel_adds_the_warning_last_and_follows_the_region() {
        let (mut cut_off, mut open) = (None, None);
        let atlas = (1..40)
            .map(|seed| Atlas::generate(seed, 65))
            .find(|atlas| {
                let land = (0..atlas.size)
                    .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
                    .filter(|&(x, y)| atlas.can_settle(x, y));
                for at in land {
                    let none = reach_line(atlas, at.0, at.1).is_some();
                    let slot = if none { &mut cut_off } else { &mut open };
                    slot.get_or_insert(at);
                }
                cut_off.is_some() && open.is_some()
            })
            .expect("a world with both kinds of site");
        let (cut_off, open) = (cut_off.unwrap(), open.unwrap());
        let mut reached = None;
        let plain = info_text(&atlas, open, &mut reached);
        assert_eq!(plain, site_lines(&atlas, open.0, open.1).join("\n"));
        let warned = info_text(&atlas, cut_off, &mut reached);
        assert!(
            warned.ends_with("\nNo town can reach this site."),
            "{warned}"
        );
        assert_eq!(warned.lines().count(), plain.lines().count() + 1);
        assert_eq!(info_text(&atlas, cut_off, &mut reached), warned);
        assert_eq!(info_text(&atlas, open, &mut reached), plain);
    }

    fn world() -> (Atlas, Overlay) {
        let atlas = Atlas::generate(3, 65);
        let overlay = Overlay::build(&atlas);
        (atlas, overlay)
    }

    /// Where on the map picture a region sits, as the cursor reports it.
    fn norm(window: Window, cell: (u32, u32)) -> Vec2 {
        window.centre_px(cell) / MAP_PX
    }

    #[test]
    fn a_click_picks_a_region_then_the_zoomed_view_picks_the_spot_and_back_steps_out() {
        let (atlas, overlay) = world();
        let size = atlas.size;
        let whole = Window::whole(size);
        let town = overlay.landmarks[0].at;
        let mut zoom = Zoom::default();
        let mut at = start(&atlas);
        click_map(&overlay, size, &mut zoom, &mut at, norm(whole, town));
        assert_eq!(at, town, "a town takes the click");
        let window = zoom.0.expect("the first click zooms in");
        assert_eq!(window, Window::around(size, town));
        let spot = (window.x0 + 3, window.y0 + 20);
        click_map(&overlay, size, &mut zoom, &mut at, norm(window, spot));
        assert_eq!(
            at,
            overlay.landmark_near(window, spot).map_or(spot, |l| l.at)
        );
        assert_eq!(zoom.0, Some(window), "the second click stays zoomed");
        assert!(go_back(&mut zoom), "Back steps out one level");
        assert_eq!(zoom.0, None);
        assert!(!go_back(&mut zoom), "Back on the whole map leaves");
    }

    #[test]
    fn a_click_on_bare_land_picks_that_region_and_zooms_around_it() {
        let (atlas, overlay) = world();
        let size = atlas.size;
        let whole = Window::whole(size);
        let bare = (0..size)
            .flat_map(|y| (0..size).map(move |x| (x, y)))
            .find(|&c| overlay.landmark_near(whole, c).is_none() && atlas.can_settle(c.0, c.1))
            .unwrap();
        let (mut zoom, mut at) = (Zoom::default(), (0, 0));
        click_map(&overlay, size, &mut zoom, &mut at, norm(whole, bare));
        assert_eq!(at, bare);
        assert!(zoom.0.unwrap().contains(bare));
    }

    #[test]
    fn moving_the_marker_out_of_the_zoomed_view_slides_the_view_along() {
        let size = 65;
        let mut zoom = Zoom(Some(Window::around(size, (30, 30))));
        follow(&mut zoom, size, (31, 30));
        assert_eq!(zoom.0, Some(Window::around(size, (30, 30))));
        follow(&mut zoom, size, (50, 30));
        assert!(zoom.0.unwrap().contains((50, 30)));
        let mut whole = Zoom::default();
        follow(&mut whole, size, (50, 30));
        assert_eq!(whole.0, None);
    }

    #[test]
    fn a_layer_button_picks_one_layer_and_a_filter_button_flips_one_filter() {
        let mut lens = Lens::default();
        for layer in Layer::ALL {
            apply_lens(&mut lens, Pick::Layer(layer));
            assert_eq!(lens.layer, layer);
            assert!(!lens.any(), "a layer changes no filter");
        }
        for filter in Filter::ALL {
            apply_lens(&mut lens, Pick::Filter(filter));
            assert!(lens.on(filter));
            assert_eq!(lens.layer, Layer::ALL[6], "a filter keeps the layer");
        }
        assert!(lens.filters.iter().all(|&f| f));
        apply_lens(&mut lens, Pick::Filter(Filter::NoAquifer));
        assert!(!lens.on(Filter::NoAquifer) && lens.on(Filter::NearBeast));
        apply_lens(&mut lens, Pick::NextMatch);
        assert_eq!(lens.filters.iter().filter(|&&f| f).count(), 7);
    }
}
