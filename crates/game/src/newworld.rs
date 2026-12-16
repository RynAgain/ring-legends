//! The new world screen: choose a seed and a world map size, see the map,
//! then make the world and go on to pick a site in it.

use crate::site::Chosen;
use crate::{Screen, button_color, title, worlds};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use sim::{ATLAS_SIZES, Atlas, Biome, Region, SEA_LEVEL};

pub const WORLDS: [&str; 3] = ["Small", "Medium", "Large"];
const MAX_SEED_DIGITS: usize = 18;
pub const MAP_PX: f32 = 514.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub seed: u64,
    pub world: usize,
}

impl Setup {
    pub fn new(seed: u64) -> Setup {
        Setup {
            seed: seed % 10u64.pow(MAX_SEED_DIGITS as u32),
            world: 1,
        }
    }

    pub fn world_size(self) -> u32 {
        ATLAS_SIZES[self.world]
    }

    pub fn type_digit(&mut self, digit: u8) {
        if self.seed.to_string().len() < MAX_SEED_DIGITS {
            self.seed = self.seed * 10 + u64::from(digit);
        }
    }

    pub fn erase_digit(&mut self) {
        self.seed /= 10;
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
    atlas: Atlas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    NewSeed,
    World(usize),
    Create,
    Back,
}

#[derive(Component)]
struct PickButton(Pick);

#[derive(Component)]
struct MapImage;

#[derive(Component)]
struct SeedText;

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

pub fn map_image(images: &mut Assets<Image>, atlas: &Atlas) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: atlas.size,
            height: atlas.size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        preview(atlas),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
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

fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let setup = Setup::new(title::seed_from_clock());
    let atlas = Atlas::generate(setup.seed, setup.world_size());
    commands.spawn((Camera2d, DespawnOnExit(Screen::NewWorld)));
    let map = commands
        .spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(MAP_PX),
                ..default()
            },
            ImageNode::new(map_image(&mut images, &atlas)),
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

    let seed = commands
        .spawn((text(format!("Seed {}", setup.seed), 17.0), SeedText))
        .id();
    let new_seed = button(&mut commands, "New seed", PickButton(Pick::NewSeed));
    let seed_row = commands
        .spawn(Node {
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_children(&[seed, new_seed])
        .id();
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
        .add_children(&[seed_row, worlds, actions])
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
    commands.insert_resource(Shown { setup, atlas });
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
    shown.setup = setup;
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
    mut seed_text: Query<&mut Text, (With<SeedText>, Without<Status>)>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let setup = shown.setup;
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = match button.0 {
            Pick::World(i) => i == setup.world,
            _ => false,
        };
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
        Some(Pick::NewSeed) => changed.seed = Setup::new(title::seed_from_clock()).seed,
        Some(Pick::World(i)) => changed.world = i,
        Some(Pick::Create) => {
            let made = worlds::root()
                .ok_or_else(|| "no home folder to keep worlds in".to_owned())
                .and_then(|root| worlds::create(&root, &shown.atlas).map_err(|e| e.to_string()));
            match made {
                Ok(dir) => {
                    let atlas = shown.atlas.clone();
                    commands.insert_resource(Chosen { dir, atlas });
                    next.set(Screen::Site);
                }
                Err(e) => {
                    for mut text in &mut status {
                        text.0 = format!("Could not make the world: {e}");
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
    if shown.atlas.seed != changed.seed || shown.atlas.size != changed.world_size() {
        shown.atlas = Atlas::generate(changed.seed, changed.world_size());
        for mut node in &mut map {
            node.image = map_image(&mut images, &shown.atlas);
        }
    }
    let said = format!("Seed {}", changed.seed);
    for mut text in &mut seed_text {
        if text.0 != said {
            text.0.clone_from(&said);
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
            let s = shown.atlas.size;
            let cell = |v: f32| (((v + 0.5) * s as f32) as u32).min(s - 1);
            describe(shown.atlas.get(cell(at.x), cell(at.y)))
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
        };
        assert_eq!(describe(&region), "Forest, 14 C, rain 62%, river");
        region.biome = Biome::Ocean;
        assert_eq!(describe(&region), "Ocean");
    }
}
