//! The new world screen: choose a land seed, a history seed, how many years
//! of history and a world map size, see the land, then make the world (at
//! once, or watching its history unfold) and go on to pick a site in it.

use crate::ui::{screen, theme};
use crate::watch;
use crate::{Screen, button_color, title};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use sim::{
    ATLAS_SIZES, Atlas, BEAST_CHOICES, Biome, HISTORY_LENGTHS, Region, SEA_LEVEL, SettlementKind,
    VOLCANO_CHOICES, WARREN_CHOICES, WARREN_ROOM_CHOICES, WorldSettings, Worldgen,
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
    /// The counts to make the world with; unset ones follow the usual rules.
    pub settings: WorldSettings,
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
            settings: WorldSettings::default(),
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
pub const VOLCANO: [u8; 3] = [214, 60, 24];

/// One pixel a region. The sea darkens with depth, land lightens with
/// height, and slopes facing north-west catch the light.
pub fn preview(atlas: &Atlas) -> Vec<u8> {
    let s = atlas.size;
    let mut out = Vec::with_capacity((s * s * 4) as usize);
    for y in 0..s {
        for x in 0..s {
            let r = atlas.get(x, y);
            let color = if r.volcano {
                VOLCANO
            } else if r.river {
                RIVER
            } else {
                biome_color(r.biome)
            };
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
    tint_borders(atlas, &mut out);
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

/// Realm land in each realm's colour, its edge stronger, so borders move
/// as towns grow, fall and are taken.
fn tint_borders(atlas: &Atlas, out: &mut [u8]) {
    let size = atlas.size;
    for y in 0..size {
        for x in 0..size {
            let Some(f) = atlas.owner_at(x, y) else {
                continue;
            };
            if atlas.get(x, y).biome.is_water() {
                continue;
            }
            let edge = [(0i32, -1i32), (0, 1), (-1, 0), (1, 0)]
                .iter()
                .any(|&(dx, dy)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    nx < 0
                        || ny < 0
                        || nx >= size as i32
                        || ny >= size as i32
                        || atlas.owner_at(nx as u32, ny as u32) != Some(f)
                });
            let share = if edge { BORDER_SHARE } else { LAND_SHARE };
            let tint = crate::sitemap::faction_color(f);
            let at = (y * size + x) as usize * 4;
            for (c, t) in out[at..at + 3].iter_mut().zip(tint) {
                *c = (f32::from(*c) * (1.0 - share) + f32::from(t) * share) as u8;
            }
        }
    }
}

/// How much of a realm's colour its land and its border take.
const LAND_SHARE: f32 = 0.25;
const BORDER_SHARE: f32 = 0.8;

pub fn describe(region: &Region) -> String {
    let mut name = region.biome.name().to_owned();
    name[..1].make_ascii_uppercase();
    if region.biome.is_water() {
        return name;
    }
    let river = if region.river { ", river" } else { "" };
    let volcano = if region.volcano { ", volcano" } else { "" };
    format!(
        "{name}, {} C, rain {}%{river}{volcano}",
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
    Warrens(Option<u8>),
    Volcanoes(Option<u8>),
    Beasts(Option<u16>),
    WarrenRoom(Option<u16>),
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

fn field(commands: &mut Commands, label: &str, which: Focus, shown: u64) -> Entity {
    let field = screen::button(commands, "", PickButton(Pick::Field(which)));
    commands
        .entity(field)
        .despawn_children()
        .insert(Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            min_width: Val::Px(300.0),
            ..default()
        })
        .with_child((
            screen::label(format!("{label} {shown}"), theme::Size::Heading.px()),
            SeedText(which),
        ));
    field
}

fn seed_row(commands: &mut Commands, label: &str, which: Focus, shown: u64) -> Entity {
    let field = field(commands, label, which, shown);
    let random = screen::button(commands, "Random", PickButton(Pick::NewSeed(which)));
    screen::line(commands, 8.0, &[field, random])
}

/// A row of buttons: the usual count, then each of `choices`.
fn choice_row<T: std::fmt::Display + Copy>(
    commands: &mut Commands,
    label: &str,
    choices: &[T],
    pick: fn(Option<T>) -> Pick,
) -> Entity {
    let buttons = std::iter::once(None)
        .chain(choices.iter().copied().map(Some))
        .map(|choice| {
            let name = choice.map_or("Usual".to_owned(), |n| n.to_string());
            screen::button(commands, &name, PickButton(pick(choice)))
        })
        .collect();
    screen::row(commands, label, buttons)
}

fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let setup = Setup::new(title::seed_from_clock());
    let land = Atlas::generate_land_with(setup.seed, setup.world_size(), setup.settings);
    let slots = screen::spawn(&mut commands, Screen::NewWorld, "New world", 28.0, true);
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
    let hover = commands.spawn((screen::text(""), HoverText)).id();
    if let Some(preview) = slots.preview {
        screen::fill(&mut commands, preview, &[map, hover]);
    }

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
            screen::button(
                &mut commands,
                &format!("{name} {s}x{s}"),
                PickButton(Pick::World(i)),
            )
        })
        .collect();
    let worlds = screen::row(&mut commands, "World map", worlds);
    let lengths = HISTORY_LENGTHS
        .iter()
        .enumerate()
        .map(|(i, years)| {
            screen::button(
                &mut commands,
                &format!("{years}"),
                PickButton(Pick::Length(i)),
            )
        })
        .collect();
    let lengths = screen::row(&mut commands, "Years of history", lengths);
    let modes = [(false, "Instant"), (true, "Watch")]
        .map(|(watch, name)| screen::button(&mut commands, name, PickButton(Pick::Watch(watch))))
        .to_vec();
    let modes = screen::row(&mut commands, "Making the history", modes);
    let warrens = choice_row(
        &mut commands,
        "Starting warrens",
        &WARREN_CHOICES,
        Pick::Warrens,
    );
    let volcanoes = choice_row(
        &mut commands,
        "Volcanoes",
        &VOLCANO_CHOICES,
        Pick::Volcanoes,
    );
    let beasts = choice_row(&mut commands, "Megabeasts", &BEAST_CHOICES, Pick::Beasts);
    let room = choice_row(
        &mut commands,
        "Goblins a warren holds",
        &WARREN_ROOM_CHOICES,
        Pick::WarrenRoom,
    );
    let status = commands.spawn((screen::text(""), Status)).id();
    screen::fill(
        &mut commands,
        slots.form,
        &[
            land_row,
            history_row,
            worlds,
            lengths,
            modes,
            warrens,
            volcanoes,
            beasts,
            room,
            status,
        ],
    );
    let create = screen::primary(&mut commands, "Create world", PickButton(Pick::Create));
    let back = screen::button(&mut commands, "Back", PickButton(Pick::Back));
    screen::fill(&mut commands, slots.primary, &[create]);
    screen::fill(&mut commands, slots.back, &[back]);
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
        Pick::Warrens(n) => n == setup.settings.warrens,
        Pick::Volcanoes(n) => n == setup.settings.volcanoes,
        Pick::Beasts(n) => n == setup.settings.beasts,
        Pick::WarrenRoom(n) => n == setup.settings.warren_room,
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
        Some(Pick::Warrens(n)) => changed.settings.warrens = n,
        Some(Pick::Volcanoes(n)) => changed.settings.volcanoes = n,
        Some(Pick::Beasts(n)) => changed.settings.beasts = n,
        Some(Pick::WarrenRoom(n)) => changed.settings.warren_room = n,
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
    if shown.land.seed != changed.seed
        || shown.land.size != changed.world_size()
        || shown.land.settings != changed.settings
    {
        shown.land =
            Atlas::generate_land_with(changed.seed, changed.world_size(), changed.settings);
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
            volcano: false,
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
        want.extend([
            Pick::Warrens(None),
            Pick::Volcanoes(None),
            Pick::Beasts(None),
            Pick::WarrenRoom(None),
        ]);
        want.extend(WARREN_CHOICES.map(|n| Pick::Warrens(Some(n))));
        want.extend(VOLCANO_CHOICES.map(|n| Pick::Volcanoes(Some(n))));
        want.extend(BEAST_CHOICES.map(|n| Pick::Beasts(Some(n))));
        want.extend(WARREN_ROOM_CHOICES.map(|n| Pick::WarrenRoom(Some(n))));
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

    #[test]
    fn the_count_buttons_set_the_world_settings_and_remake_the_land() {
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
        press(&mut app, Pick::Volcanoes(Some(4)));
        press(&mut app, Pick::Warrens(Some(3)));
        press(&mut app, Pick::Beasts(Some(0)));
        press(&mut app, Pick::WarrenRoom(Some(50)));
        let shown = app.world().resource::<Shown>();
        assert_eq!(
            shown.setup.settings,
            WorldSettings {
                warrens: Some(3),
                volcanoes: Some(4),
                beasts: Some(0),
                warren_room: Some(50),
            }
        );
        assert_eq!(shown.land.settings, shown.setup.settings);
        let volcanoes = shown.land.regions().iter().filter(|r| r.volcano).count();
        assert_eq!(volcanoes, 4);
        press(&mut app, Pick::Volcanoes(None));
        assert_eq!(
            app.world().resource::<Shown>().setup.settings.volcanoes,
            None
        );
    }
}
