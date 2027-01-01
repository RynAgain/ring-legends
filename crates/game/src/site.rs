//! Picking a site in three steps: a part of the world, a region of the land
//! there, then where in that region the play area goes.

use std::path::PathBuf;

use crate::founding::Founding;
use crate::newworld::{MAP_PX, describe};
use crate::sitemap::{
    Filter, Landmark, Layer, Lens, Overlay, Window, faction_color, land_picture, pixels_per_region,
    region_picture,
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
use sim::{Atlas, REGION_CHUNKS, REGION_TILES, SEA_LEVEL, SettlementKind, Square, Water};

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

/// What the panel says of the ground inside the square, in place of what
/// it says of the whole region: height and rock, trees, water.
fn square_lines(region: &sim::Region, square: &Square) -> [String; 3] {
    let total = square.columns.len();
    let dry: Vec<_> = square.columns.iter().filter(|c| !c.water).collect();
    let share = |n: usize, of: usize| (n * 100 + of / 2) / of.max(1);
    let low = dry.iter().map(|c| c.level).min().unwrap_or(0);
    let high = dry.iter().map(|c| c.level).max().unwrap_or(0);
    let bare = share(dry.iter().filter(|c| c.soil == 0).count(), dry.len());
    let trees = share(dry.iter().filter(|c| c.tree).count(), dry.len());
    let metres = (region.height as i32 - SEA_LEVEL as i32) * METRES_PER_HEIGHT;
    let water = match total - dry.len() {
        0 => "No water in the square".to_owned(),
        wet => format!("Water covers {}% of the square", share(wet, total).max(1)),
    };
    [
        format!(
            "{metres} m above the sea. Ground rises {} levels here; {bare}% bare rock",
            high - low
        ),
        format!("{trees}% tree cover here"),
        water,
    ]
}

/// The square's corner that puts its middle nearest a point given as a share
/// across the region picture.
pub fn corner_at(norm: Vec2, chunks: i32) -> (i32, i32) {
    let at = |v: f32| {
        let middle = v * REGION_CHUNKS as f32 - chunks as f32 / 2.0;
        (middle.round() as i32).clamp(0, REGION_CHUNKS - chunks)
    };
    (at(norm.x), at(norm.y))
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

/// The region free to found on nearest the middle of the map.
#[cfg(test)]
pub fn start(atlas: &Atlas) -> (u32, u32) {
    first_marker(atlas, &atlas.taken())
}

fn first_marker(atlas: &Atlas, taken: &[Option<sim::Taken>]) -> (u32, u32) {
    let mid = (atlas.size / 2) as i64;
    (0..atlas.size)
        .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y) && taken[(y * atlas.size + x) as usize].is_none())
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

/// The marker, play area and square. Kept while founding, so Back returns to
/// them.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct Picking {
    pub at: (u32, u32),
    pub chunks: i32,
    /// Whether the region is open up close, to place the square.
    pub close: bool,
    /// The square's corner in the region, in chunks.
    pub corner: (i32, i32),
    /// Whether the player put the square there.
    moved: bool,
    /// The region and size `corner` was last worked out for.
    started: Option<((u32, u32), i32)>,
}

impl Picking {
    fn new(at: (u32, u32), chunks: i32) -> Picking {
        Picking {
            at,
            chunks,
            close: false,
            corner: sim::middle_corner(chunks),
            moved: false,
            started: None,
        }
    }

    /// Up close with the square where the player left it.
    pub fn placed(at: (u32, u32), corner: (i32, i32), chunks: i32) -> Picking {
        Picking {
            close: true,
            corner,
            moved: true,
            ..Picking::new(at, chunks)
        }
    }

    fn go_to(&mut self, at: (u32, u32)) {
        if at != self.at {
            self.at = at;
            self.moved = false;
            self.started = None;
        }
    }

    /// Changes the play area, keeping a square the player placed about where
    /// it was.
    fn resize(&mut self, chunks: i32) {
        let shift = (self.chunks - chunks) / 2;
        let keep = |v: i32| (v + shift).clamp(0, REGION_CHUNKS - chunks);
        self.corner = (keep(self.corner.0), keep(self.corner.1));
        self.chunks = chunks;
    }

    fn move_to(&mut self, corner: (i32, i32)) {
        let last = REGION_CHUNKS - self.chunks;
        self.corner = (corner.0.clamp(0, last), corner.1.clamp(0, last));
        self.moved = true;
    }

    /// Puts a square the player has not placed where it starts out.
    fn start_square(&mut self, atlas: &Atlas) {
        let key = (self.at, self.chunks);
        if self.close && !self.moved && self.started != Some(key) {
            self.corner = atlas.start_corner(self.at.0, self.at.1, self.chunks);
            self.started = Some(key);
        }
    }
}

/// The square on screen: what the panel says of it, or why it cannot be
/// settled.
#[derive(Resource, Default)]
pub struct InSquare(Option<Result<[String; 3], &'static str>>);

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

/// What a layer or filter button does to the lens.
fn apply_lens(lens: &mut Lens, pick: Pick) {
    match pick {
        Pick::Layer(l) => lens.layer = l,
        Pick::Filter(f) => lens.toggle(f),
        _ => {}
    }
}

/// Steps back one level; false when already on the whole map, where Esc
/// leaves the screen.
pub fn go_back(zoom: &mut Zoom, close: &mut bool) -> bool {
    std::mem::take(close) || zoom.0.take().is_some()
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
    Closer,
    Settle,
    Back,
    ZoomOut,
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
struct Ring;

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
        .init_resource::<InSquare>()
        .add_systems(OnEnter(Screen::Site), open)
        .add_systems(OnExit(Screen::Site), |mut commands: Commands| {
            commands.remove_resource::<Picking>();
        })
        .add_systems(
            Update,
            (keys, click, place, rebuild, show, hover)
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
    let zoom_out = button(&mut commands, "Zoom out", PickButton(Pick::ZoomOut));
    commands.entity(zoom_out).insert((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            right: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            ..default()
        },
        ZIndex(10),
    ));
    commands.entity(map).add_child(zoom_out);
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
    let closer = screen::primary(&mut commands, "Look closer", PickButton(Pick::Closer));
    let settle = screen::primary(&mut commands, "Settle here", PickButton(Pick::Settle));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    screen::fill(&mut commands, slots.primary, &[closer, settle]);
    screen::fill(&mut commands, slots.back, &[back]);
    if let Some(preview) = slots.preview {
        screen::fill(&mut commands, preview, &[map]);
    }
    let first = picking
        .is_none()
        .then(|| first_marker(atlas, &overlay.taken));
    commands.insert_resource(overlay);
    if let Some(first) = first {
        commands.insert_resource(Picking::new(first, AREAS[1].1));
        commands.insert_resource(Zoom::default());
    } else if zoom.is_none() {
        let around = picking
            .filter(|p| p.close)
            .map(|p| Window::around(atlas.size, p.at));
        commands.insert_resource(Zoom(around));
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
    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    let stride = match (shift, picking.close) {
        (false, _) => 1,
        (true, false) => 8,
        (true, true) => 4,
    };
    for (key, dx, dy) in [
        (KeyCode::ArrowLeft, -1, 0),
        (KeyCode::ArrowRight, 1, 0),
        (KeyCode::ArrowUp, 0, -1),
        (KeyCode::ArrowDown, 0, 1),
    ] {
        if !keyboard.just_pressed(key) {
            continue;
        }
        if picking.close {
            let (cx, cy) = picking.corner;
            picking.move_to((cx + dx * stride, cy + dy * stride));
        } else {
            let to = step(&chosen.atlas, picking.at, dx * stride, dy * stride);
            picking.go_to(to);
            follow(&mut zoom, chosen.atlas.size, to);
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
    mut dragging: Local<bool>,
) {
    let atlas = &chosen.atlas;
    let pressed = mouse.just_pressed(MouseButton::Left);
    let mut said = None;
    let cursor = map.single().ok();
    let over = cursor.is_some_and(RelativeCursorPosition::cursor_over);
    let point = cursor
        .and_then(|c| c.normalized)
        .map(|at| at + Vec2::splat(0.5));
    *dragging &= mouse.pressed(MouseButton::Left) && picking.close;
    // The button lies on the map, so a press on it is not a press on the map.
    let on_button = buttons
        .iter()
        .any(|(hovered, button, _)| button.0 == Pick::ZoomOut && hovered.get());
    if let Some(point) = point {
        let pressed = pressed && !on_button;
        if pressed && over && picking.close {
            *dragging = true;
        } else if pressed && over {
            let around = zoom.0.is_some();
            let mut spot = picking.at;
            click_map(&overlay, atlas.size, &mut zoom, &mut spot, point);
            picking.go_to(spot);
            if around {
                said = Some(look_closer(atlas, &mut picking));
            }
        }
        if *dragging {
            let corner = corner_at(point, picking.chunks);
            if corner != picking.corner {
                picking.move_to(corner);
                said = Some("");
            }
        }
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
    if over && mouse.just_pressed(MouseButton::Right) {
        chosen_pick = Some(Pick::ZoomOut);
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        let zoomed = zoom.0.is_some() || picking.close;
        chosen_pick = Some(if zoomed { Pick::ZoomOut } else { Pick::Back });
    }
    match chosen_pick {
        Some(Pick::Area(c)) => picking.resize(c),
        Some(Pick::Smaller) => {
            let chunks = (picking.chunks - 1).max(MIN_AREA);
            picking.resize(chunks);
        }
        Some(Pick::Larger) => {
            let chunks = (picking.chunks + 1).min(MAX_AREA);
            picking.resize(chunks);
        }
        Some(Pick::Closer) => {
            if zoom.0.is_none() {
                zoom.0 = Some(Window::around(atlas.size, picking.at));
                said = Some("");
            } else {
                said = Some(look_closer(atlas, &mut picking));
            }
        }
        Some(Pick::Settle) if overlay.taken(picking.at).is_some() => {}
        Some(Pick::Settle) => {
            let (x, y) = picking.at;
            picking.start_square(atlas);
            match atlas.square(x, y, picking.corner, picking.chunks) {
                Ok(_) => {
                    let at = (x, y);
                    let chunks = picking.chunks;
                    commands.insert_resource(Founding::new(&chosen, at, picking.corner, chunks));
                    next.set(Screen::Founding);
                }
                Err(why) => said = Some(why),
            }
        }
        Some(pick @ (Pick::Layer(_) | Pick::Filter(_))) => apply_lens(&mut lens, pick),
        Some(Pick::NextMatch) => {
            if let Some(found) = overlay.next_match(picking.at, &lens) {
                picking.go_to(found);
                follow(&mut zoom, atlas.size, found);
                said = Some("");
            }
        }
        Some(Pick::Back) => next.set(Screen::Title),
        Some(Pick::ZoomOut) if go_back(&mut zoom, &mut picking.close) => said = Some(""),
        Some(Pick::ZoomOut) | None => {}
    }
    if let Some(said) = said {
        for mut text in &mut status {
            said.clone_into(&mut text.0);
        }
    }
}

/// Opens the marked region up close; says why not for one under water.
fn look_closer(atlas: &Atlas, picking: &mut Picking) -> &'static str {
    if !atlas.can_settle(picking.at.0, picking.at.1) {
        return "Pick a site on land";
    }
    picking.close = true;
    ""
}

/// Puts a new square where it starts out.
fn place(chosen: Res<Chosen>, mut picking: ResMut<Picking>) {
    if picking.close && !picking.moved && picking.started != Some((picking.at, picking.chunks)) {
        picking.start_square(&chosen.atlas);
    }
}

/// Pictures of the ground, kept while what they show stays the same.
#[derive(Default)]
struct Pictures {
    land: Kept<Window, (Vec<u8>, usize)>,
    region: Kept<(u32, u32), Vec<u8>>,
}

/// A picture and the world seed and place it shows.
type Kept<K, V> = Option<((u64, K), V)>;

/// What the picture was last drawn for: the view, the world, the lens and,
/// up close, the region and its square.
type Drawn = (
    Option<Window>,
    u64,
    Lens,
    Option<((u32, u32), (i32, i32), i32)>,
);

/// Redraws the map picture and its landmarks when what it shows changes.
#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    chosen: Res<Chosen>,
    overlay: Res<Overlay>,
    picking: Res<Picking>,
    zoom: Res<Zoom>,
    lens: Res<Lens>,
    mut in_square: ResMut<InSquare>,
    mut map: Query<(Entity, &mut ImageNode), With<SiteMap>>,
    marks: Query<Entity, With<Mark>>,
    mut drawn: Local<Option<Drawn>>,
    mut pictures: Local<Pictures>,
) {
    let close = picking
        .close
        .then_some((picking.at, picking.corner, picking.chunks));
    let now = (zoom.0, overlay.stamp, *lens, close);
    let Ok((map, mut node)) = map.single_mut() else {
        return;
    };
    // A new screen has a map with no picture yet, even if nothing changed.
    if *drawn == Some(now) && node.image != Handle::default() {
        return;
    }
    *drawn = Some(now);
    let atlas = &chosen.atlas;
    for mark in &marks {
        commands.entity(mark).despawn();
    }
    if let Some((at, corner, chunks)) = close {
        let key = (atlas.seed, at);
        let ground = match &mut pictures.region {
            Some((was, ground)) if *was == key => ground,
            slot => &mut slot.insert((key, region_picture(atlas, at))).1,
        };
        let square = atlas.square(at.0, at.1, corner, chunks);
        let rgba = overlay.over_region(ground, at, square.as_ref().ok(), corner, &lens);
        node.image = image_of(
            &mut images,
            REGION_TILES as u32,
            rgba,
            ImageSampler::nearest(),
        );
        let lines = square.map(|s| square_lines(atlas.get(at.0, at.1), &s));
        in_square.0 = Some(lines);
        let region = Window {
            x0: at.0,
            y0: at.1,
            span: 1,
        };
        for landmark in overlay.landmarks.iter().filter(|l| l.at == at) {
            let mark = spawn_mark(&mut commands, landmark, region, true);
            commands.entity(map).add_child(mark);
        }
        return;
    }
    in_square.0 = None;
    let window = zoom.0.unwrap_or(Window::whole(atlas.size));
    node.image = match zoom.0 {
        None => {
            let k = pixels_per_region(window);
            let rgba = overlay.paint_with(window, k, &lens);
            image_of(&mut images, window.span * k, rgba, ImageSampler::nearest())
        }
        Some(window) => {
            let key = (atlas.seed, window);
            let (land, side) = match &mut pictures.land {
                Some((was, land)) if *was == key => land,
                slot => &mut slot.insert((key, land_picture(atlas, window))).1,
            };
            let rgba = overlay.over_land(land, *side, window, &lens);
            image_of(&mut images, *side as u32, rgba, ImageSampler::linear())
        }
    };
    for landmark in overlay.landmarks.iter().filter(|l| window.contains(l.at)) {
        let mark = spawn_mark(&mut commands, landmark, window, zoom.0.is_some());
        commands.entity(map).add_child(mark);
    }
    for landmark in overlay.landmarks.iter().filter(|l| window.contains(l.at)) {
        if overlay.taken(landmark.at).is_some() {
            let ring = spawn_ring(&mut commands, landmark.at, window, zoom.0.is_some());
            commands.entity(map).add_child(ring);
        }
    }
    for (at, _) in overlay.beasts.iter().filter(|(at, _)| window.contains(*at)) {
        let mark = spawn_lair(&mut commands, window, *at, zoom.0.is_some());
        commands.entity(map).add_child(mark);
    }
}

/// The mark covers most of its region, so a refused one is ringed too.
fn spawn_ring(commands: &mut Commands, at: (u32, u32), window: Window, big: bool) -> Entity {
    let size: f32 = if big { 20.0 } else { 13.0 };
    let centre = window.centre_px(at);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(centre.x - size / 2.0),
                top: Val::Px(centre.y - size / 2.0),
                width: Val::Px(size),
                height: Val::Px(size),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::from(Color::BLACK),
            Mark,
            Ring,
        ))
        .id()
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

fn image_of(
    images: &mut Assets<Image>,
    side: u32,
    rgba: Vec<u8>,
    sampler: ImageSampler,
) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = sampler;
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
        BackgroundColor(if landmark.ruined.is_some() {
            Color::srgb_u8(40, 40, 40)
        } else {
            Color::srgb_u8(r, g, b)
        }),
        BorderColor::from(if landmark.ruined.is_some() {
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
    in_square: Res<InSquare>,
    mut marker: Query<&mut Node, With<Marker>>,
    mut buttons: Query<(&PickButton, &mut Node), Without<Marker>>,
    mut info: Query<&mut Text, Lines>,
    mut size: Query<&mut Text, (With<AreaSize>, Without<AreaNote>)>,
    mut note: Query<&mut Text, With<AreaNote>>,
    mut heading: Query<&mut Text, Title>,
    mut key: Query<&mut Text, KeyText>,
    mut found: Query<&mut Text, FoundText>,
    mut reached: Local<Reached>,
) {
    let changed = picking.is_changed() || zoom.is_changed() || lens.is_changed();
    if !changed && !in_square.is_changed() {
        return;
    }
    let atlas = &chosen.atlas;
    let (x, y) = picking.at;
    let window = zoom.0.unwrap_or(Window::whole(atlas.size));
    let cell = window.cell_px().max(6.0);
    let centre = window.centre_px(picking.at);
    let chunk = MAP_PX / REGION_CHUNKS as f32;
    for mut node in &mut marker {
        let (left, top, side) = if picking.close {
            let (cx, cy) = picking.corner;
            (
                cx as f32 * chunk,
                cy as f32 * chunk,
                picking.chunks as f32 * chunk,
            )
        } else {
            (centre.x - cell / 2.0, centre.y - cell / 2.0, cell)
        };
        node.display = if picking.close || window.contains(picking.at) {
            Display::Flex
        } else {
            Display::None
        };
        node.left = Val::Px(left);
        node.top = Val::Px(top);
        node.width = Val::Px(side);
        node.height = Val::Px(side);
    }
    for (button, mut node) in &mut buttons {
        let shown = match button.0 {
            Pick::Closer => !picking.close,
            Pick::Settle => picking.close && overlay.taken((x, y)).is_none(),
            Pick::ZoomOut => zoom.0.is_some() || picking.close,
            _ => continue,
        };
        node.display = if shown { Display::Flex } else { Display::None };
    }
    let mut lines = info_text(atlas, (x, y), &mut reached);
    match &in_square.0 {
        Some(Ok([height, trees, water])) if picking.close => {
            let mut parts: Vec<&str> = lines.split('\n').collect();
            (parts[1], parts[2], parts[7]) = (height, trees, water);
            lines = parts.join("\n");
        }
        Some(Err(why)) if picking.close => lines = format!("{why}\n{lines}"),
        _ => {}
    }
    if picking.close && overlay.roads.iter().any(|r| r.cells.contains(&(x, y))) {
        lines = format!("{lines}\nA road crosses this region");
    }
    if atlas.can_settle(x, y) {
        lines = format!("{lines}\n{}", overlay.near_lines((x, y)).join("\n"));
    }
    let near = overlay.here_line((x, y));
    if !near.is_empty() {
        lines = format!("{near}\n{lines}");
    }
    if let Some(why) = overlay.site_line((x, y)) {
        lines = format!("{why}\n{lines}");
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
        text.0 = if picking.close {
            format!("Place your square in {}", atlas.name)
        } else if zoom.0.is_some() {
            format!("Choose a region in {}", atlas.name)
        } else {
            format!("Choose a part of {}", atlas.name)
        };
    }
}

/// Names the town, warren or realm under the pointer.
fn hover(
    chosen: Res<Chosen>,
    overlay: Res<Overlay>,
    zoom: Res<Zoom>,
    picking: Res<Picking>,
    map: Query<&RelativeCursorPosition, With<SiteMap>>,
    mut line: Query<&mut Text, With<Hover>>,
) {
    let window = zoom.0.unwrap_or(Window::whole(chosen.atlas.size));
    let said = match map.single() {
        Ok(cursor) if cursor.cursor_over() && !picking.close => cursor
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
        let mut close = true;
        assert!(go_back(&mut zoom, &mut close), "Back leaves the close view");
        assert_eq!((close, zoom.0), (false, Some(window)));
        assert!(go_back(&mut zoom, &mut close), "Back steps out one level");
        assert_eq!(zoom.0, None);
        assert!(
            !go_back(&mut zoom, &mut close),
            "Back on the whole map leaves"
        );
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

    #[test]
    fn a_point_on_the_region_picture_centres_the_square_and_keeps_it_inside() {
        for chunks in [MIN_AREA, 4, 10, MAX_AREA] {
            let last = REGION_CHUNKS - chunks;
            assert_eq!(corner_at(Vec2::ZERO, chunks), (0, 0));
            assert_eq!(corner_at(Vec2::ONE, chunks), (last, last));
            assert_eq!(corner_at(Vec2::new(-0.5, 1.5), chunks), (0, last));
            let (cx, _) = corner_at(Vec2::splat(0.5), chunks);
            assert!(
                (cx * 2 + chunks - REGION_CHUNKS).abs() <= 1,
                "{chunks}: {cx}"
            );
        }
    }

    #[test]
    fn a_placed_square_keeps_its_middle_when_resized_and_a_new_region_forgets_it() {
        let mut picking = Picking::new((5, 5), 6);
        picking.move_to((10, 12));
        picking.resize(10);
        assert_eq!((picking.corner, picking.moved), ((8, 10), true));
        picking.move_to((99, -3));
        assert_eq!(picking.corner, (REGION_CHUNKS - 10, 0));
        picking.resize(MAX_AREA);
        assert_eq!(picking.corner, (REGION_CHUNKS - MAX_AREA, 0));
        picking.go_to((5, 5));
        assert!(picking.moved, "the same region keeps the square");
        picking.go_to((6, 5));
        assert!(!picking.moved);
    }

    fn screen(atlas: Atlas) -> App {
        let mut app = App::new();
        app.insert_resource(Chosen {
            dir: std::env::temp_dir(),
            atlas,
        })
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<NextState<Screen>>()
        .init_resource::<Lens>()
        .init_resource::<InSquare>()
        .add_systems(Startup, open)
        .add_systems(Update, (click, place, rebuild, show).chain());
        app.update();
        app
    }

    fn point(app: &mut App, over: bool, at: Vec2) {
        let mut map = app
            .world_mut()
            .query_filtered::<&mut RelativeCursorPosition, With<SiteMap>>();
        let mut cursor = map.single_mut(app.world_mut()).unwrap();
        cursor.cursor_over = over;
        cursor.normalized = Some(at - Vec2::splat(0.5));
    }

    fn mouse(app: &mut App, down: bool) {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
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

    fn click_at(app: &mut App, at: Vec2) {
        point(app, true, at);
        mouse(app, true);
        mouse(app, false);
    }

    fn press(app: &mut App, pick: Pick) {
        point(app, false, Vec2::ZERO);
        let mut buttons = app.world_mut().query::<(Entity, &PickButton)>();
        let button = buttons
            .iter(app.world())
            .find(|(_, b)| b.0 == pick)
            .unwrap()
            .0;
        app.world_mut().entity_mut(button).insert(Hovered(true));
        mouse(app, true);
        app.world_mut().entity_mut(button).insert(Hovered(false));
        mouse(app, false);
    }

    fn shown(app: &mut App, pick: Pick) -> bool {
        let mut buttons = app.world_mut().query::<(&PickButton, &Node)>();
        let (_, node) = buttons
            .iter(app.world())
            .find(|(b, _)| b.0 == pick)
            .unwrap();
        node.display != Display::None
    }

    fn picking(app: &App) -> Picking {
        app.world().resource::<Picking>().clone()
    }

    fn info(app: &mut App) -> String {
        let mut text = app.world_mut().query_filtered::<&Text, With<Info>>();
        text.single(app.world()).unwrap().0.clone()
    }

    /// The pixels of the picture on screen.
    fn pixels(app: &mut App) -> Vec<u8> {
        let mut map = app
            .world_mut()
            .query_filtered::<&ImageNode, With<SiteMap>>();
        let handle = map.single(app.world()).unwrap().image.clone();
        let images = app.world().resource::<Assets<Image>>();
        images.get(&handle).unwrap().data.clone().unwrap()
    }

    #[test]
    fn three_clicks_go_from_the_world_to_a_square_and_the_colony_stands_on_it() {
        let atlas = Atlas::generate(3, 65);
        let mut app = screen(atlas.clone());
        let town = start(&atlas);
        click_at(&mut app, norm(Window::whole(atlas.size), town));
        let window = app
            .world()
            .resource::<Zoom>()
            .0
            .expect("a part of the world");
        assert!(!picking(&app).close);
        assert!(shown(&mut app, Pick::Closer) && !shown(&mut app, Pick::Settle));
        let region = picking(&app).at;
        assert!(atlas.can_settle(region.0, region.1));
        click_at(&mut app, norm(window, region));
        let up_close = picking(&app);
        assert!(up_close.close);
        assert_eq!(
            up_close.corner,
            atlas.start_corner(up_close.at.0, up_close.at.1, up_close.chunks)
        );
        assert!(!shown(&mut app, Pick::Closer) && shown(&mut app, Pick::Settle));

        // Press and drag to a spot off the middle.
        point(&mut app, true, Vec2::new(0.8, 0.7));
        mouse(&mut app, true);
        point(&mut app, false, Vec2::new(0.2, 0.3));
        app.update();
        mouse(&mut app, false);
        let placed = picking(&app);
        assert_eq!(placed.corner, corner_at(Vec2::new(0.2, 0.3), placed.chunks));
        point(&mut app, true, Vec2::new(0.9, 0.9));
        app.update();
        assert_eq!(picking(&app).corner, placed.corner, "let go of");

        press(&mut app, Pick::Larger);
        let placed = picking(&app);
        assert_eq!(placed.chunks, AREAS[1].1 + 1);
        let square = atlas
            .square(placed.at.0, placed.at.1, placed.corner, placed.chunks)
            .unwrap();
        let [height, trees, water] = square_lines(atlas.get(placed.at.0, placed.at.1), &square);
        let said = info(&mut app);
        for line in [height, trees, water] {
            assert!(said.lines().any(|l| l == line), "{line} in {said}");
        }
        let drawn = pixels(&mut app);
        let inside = crate::sitemap::ground_picture(&square.columns, square.size as usize);
        let (left, top) = (
            (placed.corner.0 * sim::CHUNK) as usize,
            (placed.corner.1 * sim::CHUNK) as usize,
        );
        for (y, row) in inside.chunks(square.size as usize * 4).enumerate() {
            let at = ((top + y) * REGION_TILES as usize + left) * 4;
            assert_eq!(&drawn[at..at + row.len()], row, "row {y}");
        }

        press(&mut app, Pick::Settle);
        let founding = app.world().resource::<Founding>();
        assert_eq!(
            (founding.at, founding.corner, founding.chunks),
            (placed.at, placed.corner, placed.chunks)
        );
        let plan = founding.plan.clone();
        let sim =
            crate::site_sim_at(&atlas, placed.at, placed.corner, placed.chunks, &plan).unwrap();
        let map = sim.world.map();
        let (sx, sy, _) = map.size();
        assert_eq!((sx, sy), (square.size, square.size));
        for y in 0..sy {
            for x in 0..sx {
                let wet = map
                    .top(x, y)
                    .is_none_or(|p| map.get(p).unwrap().shape() == sim::Shape::Liquid);
                if square.at(x, y).water {
                    assert!(wet, "water at {x}, {y}");
                }
            }
        }
    }

    fn zoom(app: &App) -> Option<Window> {
        app.world().resource::<Zoom>().0
    }

    fn left(app: &App) -> bool {
        !matches!(
            app.world().resource::<NextState<Screen>>(),
            NextState::Unchanged
        )
    }

    fn escape(app: &mut App) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn right_click(app: &mut App) {
        point(app, true, Vec2::splat(0.5));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
    }

    /// A picker with the marked region open up close.
    fn up_close() -> App {
        let mut app = screen(Atlas::generate(3, 65));
        press(&mut app, Pick::Closer);
        press(&mut app, Pick::Closer);
        assert!(picking(&app).close);
        app
    }

    #[test]
    fn zoom_out_shows_on_the_land_around_and_up_close_only() {
        let mut app = screen(Atlas::generate(3, 65));
        assert!(!shown(&mut app, Pick::ZoomOut));
        press(&mut app, Pick::Closer);
        assert!(shown(&mut app, Pick::ZoomOut));
        press(&mut app, Pick::Closer);
        assert!(shown(&mut app, Pick::ZoomOut));
        press(&mut app, Pick::ZoomOut);
        press(&mut app, Pick::ZoomOut);
        assert!(!shown(&mut app, Pick::ZoomOut));
    }

    #[test]
    fn each_way_out_goes_one_step_and_keeps_the_marker() {
        let ways: [fn(&mut App); 3] = [|app| press(app, Pick::ZoomOut), right_click, escape];
        for way in ways {
            let mut app = up_close();
            let (at, window) = (picking(&app).at, zoom(&app));
            way(&mut app);
            assert!(!picking(&app).close);
            assert_eq!((zoom(&app), picking(&app).at), (window, at));
            way(&mut app);
            assert_eq!((zoom(&app), picking(&app).at), (None, at));
            assert!(!left(&app));
        }
    }

    #[test]
    fn on_the_whole_world_a_right_click_does_nothing_and_escape_leaves() {
        let mut app = screen(Atlas::generate(3, 65));
        let before = picking(&app);
        right_click(&mut app);
        assert_eq!((picking(&app), zoom(&app)), (before, None));
        assert!(!left(&app));
        escape(&mut app);
        assert!(left(&app));
    }

    #[test]
    fn back_leaves_the_picker_from_every_step() {
        for steps in 0..3 {
            let mut app = screen(Atlas::generate(3, 65));
            for _ in 0..steps {
                press(&mut app, Pick::Closer);
            }
            press(&mut app, Pick::Back);
            assert!(left(&app), "{steps}");
        }
    }

    #[test]
    fn a_click_on_zoom_out_leaves_the_spot_and_the_square_alone() {
        let mut app = up_close();
        let before = picking(&app);
        let button = app
            .world_mut()
            .query::<(Entity, &PickButton)>()
            .iter(app.world())
            .find(|(_, b)| b.0 == Pick::ZoomOut)
            .unwrap()
            .0;
        for step in 0..2 {
            // The cursor is over the map and the button at once.
            point(&mut app, true, Vec2::new(0.9, 0.05));
            app.world_mut().entity_mut(button).insert(Hovered(true));
            mouse(&mut app, true);
            app.world_mut().entity_mut(button).insert(Hovered(false));
            mouse(&mut app, false);
            assert_eq!(zoom(&app).is_some(), step == 0);
            let now = picking(&app);
            assert_eq!(
                (now.at, now.corner, now.moved, now.close),
                (before.at, before.corner, before.moved, false),
                "{step}"
            );
        }
    }

    #[test]
    fn a_town_or_ruin_is_marked_up_close() {
        let (atlas, overlay) = world();
        let at = overlay.landmarks[0].at;
        let mut app = screen(atlas);
        app.world_mut()
            .insert_resource(Picking::placed(at, (1, 2), 4));
        app.world_mut().resource_mut::<Zoom>().0 = Some(Window::around(65, at));
        app.update();
        let mut marks = app.world_mut().query_filtered::<(), With<Mark>>();
        assert_eq!(marks.iter(app.world()).count(), 1);
    }

    #[test]
    fn coming_back_from_founding_shows_the_square_where_it_was_left() {
        let atlas = Atlas::generate(3, 65);
        let at = start(&atlas);
        let mut app = App::new();
        app.insert_resource(Chosen {
            dir: std::env::temp_dir(),
            atlas,
        })
        .insert_resource(Picking::placed(at, (1, 2), 4))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<NextState<Screen>>()
        .init_resource::<Lens>()
        .init_resource::<InSquare>()
        .add_systems(Startup, open)
        .add_systems(Update, (click, place, rebuild, show).chain());
        app.update();
        assert_eq!(picking(&app), Picking::placed(at, (1, 2), 4));
        assert!(app.world().resource::<Zoom>().0.is_some());
        assert_eq!(
            pixels(&mut app).len(),
            (REGION_TILES * REGION_TILES * 4) as usize
        );
    }

    /// A world and one of its regions with a living place, and one with an
    /// empty ruin.
    fn taken_and_ruin() -> (Atlas, (u32, u32), (u32, u32)) {
        (0..36)
            .find_map(|seed| {
                let atlas = Atlas::generate(seed, 65);
                let overlay = Overlay::build(&atlas);
                let place = |ruin: bool| {
                    overlay
                        .landmarks
                        .iter()
                        .find(|l| {
                            l.ruined.is_some() == ruin && overlay.taken(l.at).is_none() == ruin
                        })
                        .map(|l| l.at)
                };
                let (lived, ruin) = (place(false)?, place(true)?);
                Some((atlas, lived, ruin))
            })
            .expect("a world with a living place and a ruin")
    }

    fn rings(app: &mut App) -> usize {
        let mut rings = app.world_mut().query_filtered::<(), With<Ring>>();
        rings.iter(app.world()).count()
    }

    /// The picker with the marker on `at`, after `steps` presses of Look closer.
    fn picker_on(atlas: &Atlas, at: (u32, u32), steps: usize) -> App {
        let mut app = screen(atlas.clone());
        app.world_mut().resource_mut::<Picking>().at = at;
        app.update();
        for _ in 0..steps {
            press(&mut app, Pick::Closer);
        }
        app
    }

    #[test]
    fn a_lived_in_region_is_marked_and_says_why_and_cannot_be_settled() {
        let (atlas, at, _) = taken_and_ruin();
        let why = Overlay::build(&atlas).site_line(at).unwrap();
        assert!(why.starts_with("The "), "{why}");
        assert!(why.ends_with(" stands here"), "{why}");
        for steps in 0..3 {
            let mut app = picker_on(&atlas, at, steps);
            assert_eq!(picking(&app).close, steps == 2);
            let said = info(&mut app);
            assert_eq!(said.lines().next(), Some(why.as_str()), "{steps}");
            assert!(!shown(&mut app, Pick::Settle), "{steps}");
            assert_eq!(rings(&mut app) > 0, steps < 2, "{steps}");
            press(&mut app, Pick::Settle);
            assert!(!left(&app), "{steps}");
            assert!(!app.world().contains_resource::<Founding>(), "{steps}");
        }
    }

    #[test]
    fn refused_regions_are_tinted_apart_from_ruled_out_ones() {
        let (atlas, at, ruin) = taken_and_ruin();
        let overlay = Overlay::build(&atlas);
        let one = Window {
            x0: at.0,
            y0: at.1,
            span: 1,
        };
        let plain = Lens::default();
        let mut lens = Lens::default();
        lens.toggle(Filter::Warm);
        let ground = vec![90u8; (REGION_TILES * REGION_TILES * 4) as usize];
        let shade = |lens: &Lens| {
            let up_close = overlay.over_region(&ground, at, None, (0, 0), lens);
            (overlay.paint_with(one, 1, lens), up_close)
        };
        assert_eq!(shade(&plain), shade(&lens), "the finder leaves it as it is");
        assert_ne!(shade(&plain).1, ground);
        assert!(!overlay.matches(at, &plain) && overlay.matches(ruin, &plain));
    }

    #[test]
    fn a_ruin_says_so_and_can_be_settled() {
        let (atlas, _, at) = taken_and_ruin();
        let year = atlas
            .people
            .lore
            .ruins
            .iter()
            .filter(|r| {
                let s = &atlas.settlements[usize::from(r.place)];
                (s.x, s.y) == at
            })
            .map(|r| r.since)
            .max()
            .unwrap();
        let mut app = picker_on(&atlas, at, 2);
        let said = info(&mut app);
        let line = said.lines().next().unwrap();
        assert!(line.starts_with("Ruin of "), "{line}");
        assert!(line.ends_with(&format!(", empty since {year}")), "{line}");
        assert!(shown(&mut app, Pick::Settle));
        press(&mut app, Pick::Settle);
        assert_eq!(app.world().resource::<Founding>().at, at);
    }

    #[test]
    fn next_match_passes_over_refused_regions() {
        let (atlas, at, _) = taken_and_ruin();
        let overlay = Overlay::build(&atlas);
        let before = (at.0 - 1, at.1);
        let next = overlay.next_match(before, &Lens::default()).unwrap();
        assert_ne!(next, at);
        assert!(overlay.taken(next).is_none());
    }

    #[test]
    fn every_small_world_has_free_land_and_a_first_marker_on_it() {
        for seed in 0..36 {
            let atlas = Atlas::generate(seed, sim::ATLAS_SIZES[0]);
            let taken = atlas.taken();
            let (x, y) = first_marker(&atlas, &taken);
            assert!(atlas.can_settle(x, y), "{seed}");
            assert_eq!(taken[(y * atlas.size + x) as usize], None, "{seed}");
        }
    }
}
