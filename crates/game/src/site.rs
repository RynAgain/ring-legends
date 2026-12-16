//! Picking a site: move a marker over the world map, read what the site
//! offers, choose the play area and settle there.

use std::path::PathBuf;

use crate::founding::Founding;
use crate::newworld::{MAP_PX, button, describe, map_image, row, text};
use crate::{Screen, button_color};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sim::{Atlas, SEA_LEVEL, Water};

/// Play area presets, in chunks a side.
pub const AREAS: [(&str, i32); 4] = [("Small", 3), ("Medium", 4), ("Large", 6), ("Huge", 10)];
pub const MIN_AREA: i32 = 3;
pub const MAX_AREA: i32 = 16;
/// Busy tick p99 in ms by play area (chunks a side), from the soak with 250
/// citizens over 4 seeds of 10,000 ticks on an M4.
const MEASURED: [(i32, f32); 4] = [(4, 0.75), (6, 1.38), (10, 4.83), (16, 9.59)];
pub const TICK_BUDGET_MS: f32 = 4.0;
const METRES_PER_HEIGHT: i32 = 5;

/// The world a colony is being settled in.
#[derive(Resource)]
pub struct Chosen {
    pub dir: PathBuf,
    pub atlas: Atlas,
}

/// Busy tick cost for a play area, read off the soak timings by tile count
/// and scaled in proportion below the smallest one measured.
pub fn tick_cost(chunks: i32) -> f32 {
    let area = |c: i32| (c * c) as f32;
    let (first, last) = (MEASURED[0], MEASURED[MEASURED.len() - 1]);
    if chunks <= first.0 {
        return first.1 * area(chunks) / area(first.0);
    }
    for pair in MEASURED.windows(2) {
        let ((a, ma), (b, mb)) = (pair[0], pair[1]);
        if chunks <= b {
            let t = (area(chunks) - area(a)) / (area(b) - area(a));
            return ma + (mb - ma) * t;
        }
    }
    last.1 * area(chunks) / area(last.0)
}

pub fn area_lines(chunks: i32) -> (String, String) {
    let tiles = chunks * sim::CHUNK;
    let cost = tick_cost(chunks);
    let size = format!("{chunks}x{chunks} chunks, {tiles}x{tiles} tiles");
    let note = if cost > TICK_BUDGET_MS {
        format!(
            "Busy tick about {cost:.1} ms with 250 citizens: over the {TICK_BUDGET_MS:.0} ms budget, so fast speeds may lag"
        )
    } else {
        format!("Busy tick about {cost:.1} ms with 250 citizens (budget {TICK_BUDGET_MS:.0} ms)")
    };
    (size, note)
}

pub fn site_lines(atlas: &Atlas, x: u32, y: u32) -> Vec<String> {
    let region = atlas.get(x, y);
    if !atlas.can_settle(x, y) {
        return vec![describe(region), "Water cannot be settled".to_owned()];
    }
    let site = atlas.site(x, y);
    let metres = (region.height as i32 - SEA_LEVEL as i32) * METRES_PER_HEIGHT;
    let trees = match site.trees {
        0 => "No trees",
        1..=9 => "Few trees",
        10..=34 => "Some trees",
        _ => "Many trees",
    };
    let ore = match site.ore {
        0..=24 => "Little ore",
        25..=49 => "Some ore",
        _ => "Rich in ore",
    };
    let water = match site.water {
        Water::River => "A river runs through",
        Water::Lake => "A lake nearby",
        Water::Coast => "On the coast",
        Water::NearRiver => "A river nearby",
        Water::Dry => "No water nearby",
    };
    vec![
        describe(region),
        format!("{metres} m above the sea"),
        format!("{trees} ({}% cover)", site.trees),
        ore.to_owned(),
        water.to_owned(),
    ]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Area(i32),
    Smaller,
    Larger,
    Settle,
    Back,
}

#[derive(Component)]
struct PickButton(Pick);

#[derive(Component)]
struct SiteMap;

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

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Site), open)
        .add_systems(OnExit(Screen::Site), |mut commands: Commands| {
            commands.remove_resource::<Picking>();
        })
        .add_systems(
            Update,
            (keys, click, show).chain().run_if(in_state(Screen::Site)),
        );
}

fn open(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    chosen: Res<Chosen>,
    picking: Option<Res<Picking>>,
) {
    let atlas = &chosen.atlas;
    commands.spawn((Camera2d, DespawnOnExit(Screen::Site)));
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
            ImageNode::new(map_image(&mut images, atlas)),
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
    let settle = button(&mut commands, "Settle here", PickButton(Pick::Settle));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    let actions = commands
        .spawn(Node {
            column_gap: Val::Px(8.0),
            margin: UiRect::top(Val::Px(12.0)),
            ..default()
        })
        .add_children(&[settle, back])
        .id();
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(14.0),
            max_width: Val::Px(560.0),
            ..default()
        })
        .with_child(text(format!("Choose a site in {}", atlas.name), 28.0))
        .with_child((text("", 16.0), Info))
        .add_child(areas)
        .with_child((text("", 15.0), AreaSize))
        .with_child((text("", 14.0), AreaNote))
        .add_child(actions)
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
            DespawnOnExit(Screen::Site),
        ))
        .add_children(&[map, right]);
    if picking.is_none() {
        commands.insert_resource(Picking {
            at: start(atlas),
            chunks: AREAS[1].1,
        });
    }
}

fn keys(keyboard: Res<ButtonInput<KeyCode>>, chosen: Res<Chosen>, mut picking: ResMut<Picking>) {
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
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    chosen: Res<Chosen>,
    mut picking: ResMut<Picking>,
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
        let s = atlas.size;
        let cell = |v: f32| (((v + 0.5) * s as f32) as u32).min(s - 1);
        picking.at = (cell(at.x), cell(at.y));
    }
    let mut chosen_pick = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = button.0 == Pick::Area(picking.chunks);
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
        Some(Pick::Back) => next.set(Screen::Title),
        None => {}
    }
}

/// The last region checked for reach, and what it said.
type Reached = Option<((u32, u32), Option<&'static str>)>;

type Lines<'a> = (With<Info>, Without<AreaSize>, Without<AreaNote>);

fn show(
    chosen: Res<Chosen>,
    picking: Res<Picking>,
    mut marker: Query<&mut Node, With<Marker>>,
    mut info: Query<&mut Text, Lines>,
    mut size: Query<&mut Text, (With<AreaSize>, Without<AreaNote>)>,
    mut note: Query<&mut Text, With<AreaNote>>,
    mut reached: Local<Reached>,
) {
    if !picking.is_changed() {
        return;
    }
    let atlas = &chosen.atlas;
    let (x, y) = picking.at;
    let scale = MAP_PX / atlas.size as f32;
    let cell = scale.max(6.0);
    for mut node in &mut marker {
        node.left = Val::Px((x as f32 + 0.5) * scale - cell / 2.0);
        node.top = Val::Px((y as f32 + 0.5) * scale - cell / 2.0);
    }
    let lines = info_text(atlas, (x, y), &mut reached);
    let (area, cost) = area_lines(picking.chunks);
    for mut text in &mut info {
        text.0.clone_from(&lines);
    }
    for mut text in &mut size {
        text.0.clone_from(&area);
    }
    for mut text in &mut note {
        text.0.clone_from(&cost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_cost_follows_the_soak_and_flags_areas_over_budget() {
        for (chunks, ms) in MEASURED {
            assert_eq!(tick_cost(chunks), ms);
        }
        assert!(tick_cost(3) < tick_cost(4) && tick_cost(3) > 0.0);
        assert!(tick_cost(8) > tick_cost(6) && tick_cost(8) < tick_cost(10));
        let (size, note) = area_lines(4);
        assert_eq!(size, "4x4 chunks, 64x64 tiles");
        assert!(note.contains("0.8 ms") && !note.contains("over"), "{note}");
        assert!(area_lines(10).1.contains("over the 4 ms budget"));
        assert!(!area_lines(8).1.contains("over"), "{}", area_lines(8).1);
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
        assert_eq!(lines.len(), 5);
        assert!(lines[1].ends_with("m above the sea"), "{}", lines[1]);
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
}
