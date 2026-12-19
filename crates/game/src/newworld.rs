//! The new world screen: choose a land seed, a history seed, how many years
//! of history and a world map size, see the land, then make the world (at
//! once, or watching its history unfold) and go on to pick a site in it.

use crate::watch;
use crate::{Screen, button_color, title};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use sim::{
    ATLAS_SIZES, Atlas, Biome, HISTORY_LENGTHS, Region, SEA_LEVEL, SettlementKind, Worldgen,
};

pub const WORLDS: [&str; 3] = ["Small", "Medium", "Large"];
const MAX_SEED_DIGITS: usize = 18;
pub const MAP_PX: f32 = 514.0;

/// Which seed typed digits go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Land,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    /// Shapes the land only.
    pub seed: u64,
    /// Shapes the history only, on whatever land there is.
    pub history_seed: u64,
    pub world: usize,
    /// Index into [`HISTORY_LENGTHS`].
    pub length: usize,
    /// Watch the history run instead of making the world at once.
    pub watch: bool,
    pub focus: Focus,
}

impl Setup {
    pub fn new(seed: u64) -> Setup {
        let cap = 10u64.pow(MAX_SEED_DIGITS as u32);
        Setup {
            seed: seed % cap,
            history_seed: sim::Rng::mixed(seed).next_u64() % cap,
            world: 1,
            length: 2,
            watch: false,
            focus: Focus::Land,
        }
    }

    pub fn world_size(self) -> u32 {
        ATLAS_SIZES[self.world]
    }

    pub fn years(self) -> i32 {
        HISTORY_LENGTHS[self.length]
    }

    fn focused(&mut self) -> &mut u64 {
        match self.focus {
            Focus::Land => &mut self.seed,
            Focus::History => &mut self.history_seed,
        }
    }

    pub fn type_digit(&mut self, digit: u8) {
        let seed = self.focused();
        if seed.to_string().len() < MAX_SEED_DIGITS {
            *seed = *seed * 10 + u64::from(digit);
        }
    }

    pub fn erase_digit(&mut self) {
        *self.focused() /= 10;
    }
}

pub fn biome_color(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [38, 66, 128],
        Biome::Lake => [66, 118, 186],
        Biome::Meadow => [124, 170, 84],
        Biome::Forest => [46, 110, 54],
        Biome::Wetland => [72, 128, 104],
        Biome::Steppe => [178, 168, 98],
        Biome::Desert => [222, 200, 140],
        Biome::Tundra => [196, 206, 206],
        Biome::Hills => [134, 122, 82],
        Biome::Mountains => [142, 132, 132],
    }
}

const RIVER: [u8; 3] = [70, 120, 220];

/// One pixel a region. The sea darkens with depth, land lightens with
/// height, and slopes facing north-west catch the light.
pub fn preview(atlas: &Atlas) -> Vec<u8> {
    let s = atlas.size;
    let mut out = Vec::with_capacity((s * s * 4) as usize);
    for y in 0..s {
        for x in 0..s {
            let r = atlas.get(x, y);
            let color = if r.river { RIVER } else { biome_color(r.biome) };
            let shade = if r.biome == Biome::Ocean {
                0.6 + 0.4 * r.height as f32 / SEA_LEVEL as f32
            } else {
                let lit = atlas.get(x.saturating_sub(1), y.saturating_sub(1));
                let slope = (r.height as f32 - lit.height as f32) / 40.0;
                0.9 + 0.2 * (r.height.saturating_sub(SEA_LEVEL) as f32 / 600.0)
                    - slope.clamp(-0.15, 0.15)
            };
            out.extend(color.map(|c| (c as f32 * shade).clamp(0.0, 255.0) as u8));
            out.push(255);
        }
    }
    out
}

/// The land with every road and bridge, town (light), warren (dark red)
/// and camp (light red) that stands.
pub fn preview_settled(atlas: &Atlas) -> Vec<u8> {
    let mut out = preview(atlas);
    for road in &atlas.roads {
        let bridges = road.bridges(atlas);
        for &(x, y) in &road.cells {
            let color = if bridges.contains(&(x, y)) {
                crate::sitemap::BRIDGE
            } else {
                crate::sitemap::ROAD
            };
            let at = (y * atlas.size + x) as usize * 4;
            out[at..at + 3].copy_from_slice(&color[..3]);
        }
    }
    for (i, town) in atlas.settlements.iter().enumerate() {
        let ruined = atlas.people.lore.is_ruin(i as sim::SettlementId);
        let color: [u8; 3] = if ruined {
            [90, 90, 90]
        } else {
            match town.kind {
                SettlementKind::Town => [255, 244, 210],
                SettlementKind::Warren => [170, 40, 40],
                SettlementKind::Camp => [225, 120, 90],
            }
        };
        let at = (town.y * atlas.size + town.x) as usize * 4;
        out[at..at + 3].copy_from_slice(&color);
    }
    out
}

pub fn describe(region: &Region) -> String {
    let mut name = region.biome.name().to_owned();
    name[..1].make_ascii_uppercase();
    if region.biome.is_water() {
        return name;
    }
    let river = if region.river { ", river" } else { "" };
    format!(
        "{name}, {} C, rain {}%{river}",
        region.temperature, region.rain
    )
}

#[derive(Resource)]
struct Shown {
    setup: Setup,
    /// The land alone, which only the land seed and map size change.
    land: Atlas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Field(Focus),
    NewSeed(Focus),
    World(usize),
    Length(usize),
    Watch(bool),
    Create,
    Back,
}

#[derive(Component)]
pub struct PickButton(pub Pick);

#[derive(Component)]
struct MapImage;

#[derive(Component)]
struct SeedText(Focus);

#[derive(Component)]
struct HoverText;

#[derive(Component)]
struct Status;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::NewWorld), open)
        .add_systems(
            Update,
            (keys, click, hover).run_if(in_state(Screen::NewWorld)),
        );
}

pub fn map_image_of(size: u32, rgba: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
}

pub fn map_image(images: &mut Assets<Image>, atlas: &Atlas) -> Handle<Image> {
    let mut image = map_image_of(atlas.size, preview(atlas));
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

pub fn text(s: impl Into<String>, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
    )
}

pub fn button(commands: &mut Commands, label: &str, tag: impl Component) -> Entity {
    commands
        .spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            tag,
        ))
        .with_child(text(label, 16.0))
        .id()
}

pub fn row(commands: &mut Commands, label: &str, buttons: Vec<Entity>) -> Entity {
    let row = commands
        .spawn(Node {
            column_gap: Val::Px(6.0),
            ..default()
        })
        .add_children(&buttons)
        .id();
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_child(text(label, 15.0))
        .add_child(row)
        .id()
}

fn field(commands: &mut Commands, label: &str, which: Focus, shown: u64) -> Entity {
    commands
        .spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                min_width: Val::Px(300.0),
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            PickButton(Pick::Field(which)),
        ))
        .with_child((text(format!("{label} {shown}"), 16.0), SeedText(which)))
        .id()
}

fn seed_row(commands: &mut Commands, label: &str, which: Focus, shown: u64) -> Entity {
    let field = field(commands, label, which, shown);
    let random = button(commands, "Random", PickButton(Pick::NewSeed(which)));
    commands
        .spawn(Node {
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_children(&[field, random])
        .id()
}

fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let setup = Setup::new(title::seed_from_clock());
    let land = Atlas::generate_land(setup.seed, setup.world_size());
    commands.spawn((Camera2d, DespawnOnExit(Screen::NewWorld)));
    let map = commands
        .spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(MAP_PX),
                ..default()
            },
            ImageNode::new(map_image(&mut images, &land)),
            RelativeCursorPosition::default(),
            MapImage,
        ))
        .id();
    let hover = commands.spawn((text("", 15.0), HoverText)).id();
    let left = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .add_children(&[map, hover])
        .id();

    let land_row = seed_row(&mut commands, "Land seed", Focus::Land, setup.seed);
    let history_row = seed_row(
        &mut commands,
        "History seed",
        Focus::History,
        setup.history_seed,
    );
    let worlds = WORLDS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let s = ATLAS_SIZES[i];
            button(
                &mut commands,
                &format!("{name} {s}x{s}"),
                PickButton(Pick::World(i)),
            )
        })
        .collect();
    let worlds = row(&mut commands, "World map", worlds);
    let lengths = HISTORY_LENGTHS
        .iter()
        .enumerate()
        .map(|(i, years)| {
            button(
                &mut commands,
                &format!("{years}"),
                PickButton(Pick::Length(i)),
            )
        })
        .collect();
    let lengths = row(&mut commands, "Years of history", lengths);
    let modes = [(false, "Instant"), (true, "Watch")]
        .map(|(watch, name)| button(&mut commands, name, PickButton(Pick::Watch(watch))))
        .to_vec();
    let modes = row(&mut commands, "Making the history", modes);
    let create = button(&mut commands, "Create world", PickButton(Pick::Create));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    let actions = commands
        .spawn(Node {
            column_gap: Val::Px(8.0),
            margin: UiRect::top(Val::Px(12.0)),
            ..default()
        })
        .add_children(&[create, back])
        .id();
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(18.0),
            ..default()
        })
        .with_child(text("New world", 32.0))
        .add_children(&[land_row, history_row, worlds, lengths, modes, actions])
        .with_child((text("", 15.0), Status))
        .id();
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(32.0),
                ..default()
            },
            DespawnOnExit(Screen::NewWorld),
        ))
        .add_children(&[left, right]);
    commands.insert_resource(Shown { setup, land });
}

fn keys(keyboard: Res<ButtonInput<KeyCode>>, mut shown: ResMut<Shown>) {
    if keyboard.get_just_pressed().len() == 0 {
        return;
    }
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    let mut setup = shown.setup;
    for (digit, key) in DIGITS.iter().enumerate() {
        if keyboard.just_pressed(*key) {
            setup.type_digit(digit as u8);
        }
    }
    if keyboard.just_pressed(KeyCode::Backspace) {
        setup.erase_digit();
    }
    if keyboard.just_pressed(KeyCode::Tab) {
        setup.focus = match setup.focus {
            Focus::Land => Focus::History,
            Focus::History => Focus::Land,
        };
    }
    shown.setup = setup;
}

fn is_active(pick: Pick, setup: Setup) -> bool {
    match pick {
        Pick::Field(f) => f == setup.focus,
        Pick::World(i) => i == setup.world,
        Pick::Length(i) => i == setup.length,
        Pick::Watch(w) => w == setup.watch,
        _ => false,
    }
}

/// The world the screen is set to make, history run at once.
fn make_now(shown: &Shown) -> Atlas {
    let mut run = Worldgen::start(shown.land.clone(), shown.setup.history_seed);
    while run.year() < shown.setup.years() {
        run.step();
    }
    run.finish()
}

#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut shown: ResMut<Shown>,
    mut images: ResMut<Assets<Image>>,
    mut buttons: Query<(&Hovered, &PickButton, &mut BackgroundColor)>,
    mut map: Query<&mut ImageNode, With<MapImage>>,
    mut seed_text: Query<(&mut Text, &SeedText), Without<Status>>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let setup = shown.setup;
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = is_active(button.0, setup);
        *color = BackgroundColor(button_color(active, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            chosen = Some(button.0);
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        chosen = Some(Pick::Back);
    }
    let mut changed = setup;
    match chosen {
        Some(Pick::Field(f)) => changed.focus = f,
        Some(Pick::NewSeed(f)) => {
            let fresh = Setup::new(title::seed_from_clock());
            match f {
                Focus::Land => changed.seed = fresh.seed,
                Focus::History => changed.history_seed = fresh.history_seed,
            }
        }
        Some(Pick::World(i)) => changed.world = i,
        Some(Pick::Length(i)) => changed.length = i,
        Some(Pick::Watch(w)) => changed.watch = w,
        Some(Pick::Create) => {
            if setup.watch {
                commands.insert_resource(watch::Watching::new(
                    shown.land.clone(),
                    setup.history_seed,
                    setup.years(),
                ));
                next.set(Screen::Watch);
                return;
            }
            let atlas = make_now(&shown);
            match watch::keep(&atlas) {
                Ok(chosen) => {
                    commands.insert_resource(chosen);
                    next.set(Screen::Site);
                }
                Err(e) => {
                    for mut text in &mut status {
                        text.0 = e.clone();
                    }
                }
            }
            return;
        }
        Some(Pick::Back) => {
            next.set(Screen::Title);
            return;
        }
        None => {}
    }
    shown.setup = changed;
    if shown.land.seed != changed.seed || shown.land.size != changed.world_size() {
        shown.land = Atlas::generate_land(changed.seed, changed.world_size());
        for mut node in &mut map {
            node.image = map_image(&mut images, &shown.land);
        }
    }
    for (mut text, field) in &mut seed_text {
        let said = match field.0 {
            Focus::Land => format!("Land seed {}", changed.seed),
            Focus::History => format!("History seed {}", changed.history_seed),
        };
        if text.0 != said {
            text.0 = said;
        }
    }
}

fn hover(
    shown: Res<Shown>,
    map: Query<&RelativeCursorPosition, With<MapImage>>,
    mut line: Query<&mut Text, With<HoverText>>,
) {
    let Ok(cursor) = map.single() else {
        return;
    };
    let said = match cursor.normalized.filter(|_| cursor.cursor_over()) {
        Some(at) => {
            let s = shown.land.size;
            let cell = |v: f32| (((v + 0.5) * s as f32) as u32).min(s - 1);
            describe(shown.land.get(cell(at.x), cell(at.y)))
        }
        None => String::new(),
    };
    for mut text in &mut line {
        if text.0 != said {
            text.0.clone_from(&said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_builds_the_seed_and_backspace_takes_the_last_digit_off() {
        let mut setup = Setup::new(0);
        for d in [4, 0, 7] {
            setup.type_digit(d);
        }
        assert_eq!(setup.seed, 407);
        setup.erase_digit();
        assert_eq!(setup.seed, 40);
        let mut long = Setup::new(u64::MAX);
        assert_eq!(long.seed.to_string().len(), MAX_SEED_DIGITS);
        let before = long.seed;
        long.type_digit(9);
        assert_eq!(long.seed, before, "a full seed takes no more digits");
    }

    #[test]
    fn the_default_is_the_medium_world() {
        assert_eq!(Setup::new(1).world_size(), 129);
    }

    #[test]
    fn the_preview_has_a_pixel_a_region_with_rivers_drawn_over_the_land() {
        let atlas = Atlas::generate(3, 65);
        let rgba = preview(&atlas);
        assert_eq!(rgba.len(), 65 * 65 * 4);
        let at = |i: usize| [rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2]];
        let river = atlas.regions().iter().position(|r| r.river).unwrap();
        let land = atlas
            .regions()
            .iter()
            .position(|r| !r.river && r.biome == Biome::Meadow)
            .unwrap();
        assert!(at(river)[2] > at(river)[1], "rivers are blue");
        assert!(at(land)[1] > at(land)[2], "meadows are green");
        let deep = atlas
            .regions()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.biome == Biome::Ocean);
        let (shallow, _) = deep.clone().max_by_key(|(_, r)| r.height).unwrap();
        let (deepest, _) = deep.min_by_key(|(_, r)| r.height).unwrap();
        assert!(at(deepest)[2] < at(shallow)[2], "deep water is darker");
    }

    #[test]
    fn hovering_names_the_biome_and_land_says_its_climate() {
        let mut region = Region {
            height: 500,
            water: 500,
            temperature: 14,
            rain: 62,
            biome: Biome::Forest,
            river: true,
            down: 0,
            ley: 0,
            corruption: 0,
        };
        assert_eq!(describe(&region), "Forest, 14 C, rain 62%, river");
        region.biome = Biome::Ocean;
        assert_eq!(describe(&region), "Ocean");
    }

    #[test]
    fn the_two_seeds_are_typed_apart_and_start_apart() {
        let mut setup = Setup::new(5);
        assert_ne!(setup.seed, setup.history_seed);
        setup.history_seed = 4821;
        let history = setup.history_seed;
        setup.type_digit(7);
        assert_eq!(setup.history_seed, history, "the focus is the land seed");
        setup.focus = Focus::History;
        let land = setup.seed;
        setup.type_digit(3);
        assert_eq!(setup.history_seed, history * 10 + 3);
        assert_eq!(setup.seed, land);
        setup.erase_digit();
        assert_eq!(setup.history_seed, history);
    }

    #[test]
    fn history_is_250_years_by_default_and_each_length_is_offered() {
        assert_eq!(Setup::new(1).years(), 250);
        assert!(!Setup::new(1).watch);
        assert_eq!(HISTORY_LENGTHS, [50, 125, 250, 500]);
    }

    #[test]
    fn every_action_of_the_screen_has_a_button_to_click() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        app.add_systems(Startup, open);
        app.update();
        let picks: Vec<Pick> = app
            .world_mut()
            .query::<&PickButton>()
            .iter(app.world())
            .map(|b| b.0)
            .collect();
        let mut want = vec![
            Pick::Field(Focus::Land),
            Pick::Field(Focus::History),
            Pick::NewSeed(Focus::Land),
            Pick::NewSeed(Focus::History),
            Pick::Watch(false),
            Pick::Watch(true),
            Pick::Create,
            Pick::Back,
        ];
        want.extend((0..WORLDS.len()).map(Pick::World));
        want.extend((0..HISTORY_LENGTHS.len()).map(Pick::Length));
        for pick in &want {
            assert!(picks.contains(pick), "{pick:?} has no button");
        }
        assert_eq!(picks.len(), want.len());
    }

    #[test]
    fn clicking_a_length_a_mode_and_a_seed_button_changes_the_setup() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<Screen>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Startup, open)
            .add_systems(Update, click);
        app.update();
        let press = |app: &mut App, pick: Pick| {
            let found: Vec<(Entity, Pick)> = app
                .world_mut()
                .query::<(Entity, &PickButton)>()
                .iter(app.world())
                .map(|(e, b)| (e, b.0))
                .collect();
            for (entity, button) in found {
                app.world_mut()
                    .entity_mut(entity)
                    .insert(Hovered(button == pick));
            }
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(MouseButton::Left);
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
        };
        press(&mut app, Pick::Length(3));
        assert_eq!(app.world().resource::<Shown>().setup.years(), 500);
        press(&mut app, Pick::Length(0));
        assert_eq!(app.world().resource::<Shown>().setup.years(), 50);
        press(&mut app, Pick::Watch(true));
        assert!(app.world().resource::<Shown>().setup.watch);
        press(&mut app, Pick::Field(Focus::History));
        assert_eq!(app.world().resource::<Shown>().setup.focus, Focus::History);
        let before = app.world().resource::<Shown>().setup.history_seed;
        press(&mut app, Pick::NewSeed(Focus::History));
        assert_ne!(app.world().resource::<Shown>().setup.history_seed, before);
    }
}
