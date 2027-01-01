//! The long panels in a real, window-less app: Bevy lays them out, picks
//! what is under the pointer and reads the mouse.

use super::fit_tests::colony;
use crate::*;
use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::window::{CursorMoved, PrimaryWindow, WindowEvent};

/// The game with a window of `win` pixels that is never shown.
pub(crate) fn windowless(win: (u32, u32), screen: Screen) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: win.into(),
                    ..default()
                }),
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    );
    app.insert_state(screen);
    app.add_plugins(game);
    app
}

fn app(win: (u32, u32), ui: u32, n: i32, citizen: bool) -> App {
    let mut app = windowless(win, Screen::Playing);
    let mut sim = colony(n);
    // Held still, so the pages do not change under the pointer.
    sim.paused = true;
    app.insert_resource(sim);
    app.finish();
    app.cleanup();
    frames(&mut app, 4);
    let id = app
        .world()
        .resource::<Sim>()
        .world
        .citizens()
        .iter()
        .next()
        .unwrap()
        .0;
    let mut view = app.world_mut().resource_mut::<View>();
    view.feel.ui_scale = ui;
    if citizen {
        view.selected = Some(id);
    } else {
        view.panel = Some(Panel::Citizens);
    }
    if citizen {
        // The longest of the tabs.
        view.card_tab = ui::inspector::CardTab::Work;
    }
    frames(&mut app, 6);
    app
}

pub(crate) fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn window_of(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap()
}

/// The pointer at `at` physical pixels, as the window backend reports it.
pub(crate) fn point(app: &mut App, at: Vec2) {
    let window = window_of(app);
    let mut w = app.world_mut().get_mut::<Window>(window).unwrap();
    w.set_physical_cursor_position(Some(at.as_dvec2()));
    let position = at / w.scale_factor();
    let moved = CursorMoved {
        window,
        position,
        delta: None,
    };
    app.world_mut().write_message(moved.clone());
    app.world_mut()
        .write_message(WindowEvent::CursorMoved(moved));
    frames(app, 2);
}

fn wheel(app: &mut App, y: f32) {
    let window = window_of(app);
    let turn = MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y,
        window,
        phase: bevy::input::touch::TouchPhase::Moved,
    };
    app.world_mut().write_message(turn);
    app.world_mut().write_message(WindowEvent::MouseWheel(turn));
    frames(app, 2);
}

fn click(app: &mut App) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        button(app, state);
    }
}

fn button(app: &mut App, state: ButtonState) {
    let window = window_of(app);
    let press = MouseButtonInput {
        button: MouseButton::Left,
        state,
        window,
    };
    app.world_mut().write_message(press);
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(press));
    frames(app, 2);
}

/// Where layout put a node, in physical pixels.
pub(crate) fn rect(app: &App, node: Entity) -> Rect {
    let size = app.world().get::<ComputedNode>(node).unwrap().size();
    let at = app.world().get::<UiGlobalTransform>(node).unwrap();
    Rect::from_center_size(at.translation, size)
}

fn one<M: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<M>>()
        .single(app.world())
        .unwrap()
}

/// The bar beside a list.
fn track_of(app: &mut App, list: Entity) -> Entity {
    let wrapper = app.world().get::<ChildOf>(list).unwrap().parent();
    app.world_mut()
        .query_filtered::<(Entity, &ChildOf), With<scroll::Track>>()
        .iter(app.world())
        .find(|(_, child)| child.parent() == wrapper)
        .unwrap()
        .0
}

fn bar(app: &App, list: Entity) -> scroll::Bar {
    app.world().get::<scroll::Scroll>(list).unwrap().bar
}

fn shows(app: &App, track: Entity) -> bool {
    app.world().get::<Node>(track).unwrap().display != Display::None
}

fn citizen_rows(app: &mut App) -> Vec<(Entity, CitizenId)> {
    app.world_mut()
        .query::<(Entity, &UiButton)>()
        .iter(app.world())
        .filter_map(|(e, b)| match b.0 {
            Action::SelectCitizen(id) => Some((e, id)),
            _ => None,
        })
        .collect()
}

fn lowest_row(app: &mut App) -> (Entity, CitizenId) {
    let rows = citizen_rows(app);
    let y = |row: &(Entity, CitizenId)| rect(app, row.0).center().y;
    *rows.iter().max_by(|a, b| y(a).total_cmp(&y(b))).unwrap()
}

/// The map's zoom and where it looks.
fn map_view(app: &mut App) -> (f32, Vec3) {
    let mut camera = app
        .world_mut()
        .query_filtered::<(&Transform, &Projection), With<MainCamera>>();
    let (at, projection) = camera.single(app.world()).unwrap();
    let Projection::Orthographic(flat) = projection else {
        panic!("the map's camera is flat");
    };
    (flat.scale, at.translation)
}

/// Turns the wheel down until the list is at its end.
pub(crate) fn to_the_end(app: &mut App, list: Entity) {
    for _ in 0..100 {
        wheel(app, -5.0);
    }
    let bar = bar(app, list);
    // Layout rounds sizes by a pixel or two at the odd scales.
    assert!(
        bar.most() > 0.0 && bar.most() - bar.offset < 2.0 || bar.fits(),
        "the wheel reaches the end: {} of {}",
        bar.offset,
        bar.most()
    );
}

pub(crate) fn every_size() -> impl Iterator<Item = ((u32, u32), u32)> {
    [(1280, 720), (1600, 900), (1920, 1080)]
        .into_iter()
        .flat_map(|win| [100, 125, 150].map(|ui| (win, ui)))
}

/// The last citizen is brought into view and picked with the mouse.
fn click_the_last_citizen(app: &mut App, list: Entity, at: &str) {
    to_the_end(app, list);
    let (row, id) = lowest_row(app);
    let (row, view) = (rect(app, row), rect(app, list));
    // The content's height shifts by two pixels with how far it is scrolled.
    assert!(
        row.min.y >= view.min.y - 2.0 && row.max.y <= view.max.y + 2.0,
        "{at}: the last row {row:?} is in view {view:?}"
    );
    point(app, row.center());
    click(app);
    assert_eq!(app.world().resource::<View>().selected, Some(id), "{at}");
}

#[test]
fn sixty_citizens_scroll_inside_their_panel_down_to_the_last_one() {
    for (win, ui) in every_size() {
        let at = format!("{win:?} at {ui}%");
        let mut app = app(win, ui, 60, false);
        let list = one::<SideList>(&mut app);
        let frame = one::<SidePanel>(&mut app);
        let scale = app.world().resource::<UiScale>().0;
        let hub = app.world().resource::<ui::shell::Layout>().hub;
        let (held, view) = (rect(&app, frame), rect(&app, list));
        // With the header and tabs taking nearly all of a small window, the
        // list keeps its least height and runs a little past the frame.
        let least = view.height() <= ui::shell::LEAST_LIST * scale + 1.0;
        assert!(
            (view.max.y <= held.max.y || least) && held.max.y <= hub.bottom() * scale + 1.0,
            "{at}: list {view:?} in frame {held:?} in the hub's region {hub:?}"
        );
        assert!(
            view.height() >= ui::shell::LEAST_LIST * scale - 1.0,
            "{at}: the list is squeezed to {}",
            view.height()
        );
        let track = track_of(&mut app, list);
        assert!(shows(&app, track), "{at}: no scrollbar");
        assert_eq!(citizen_rows(&mut app).len(), 60);

        let map = map_view(&mut app);
        point(&mut app, view.center());
        wheel(&mut app, -1.0);
        assert!(bar(&app, list).offset > 0.0, "{at}: the wheel moves it");
        // The frame's own edge, where there is neither a button nor a list.
        point(&mut app, Vec2::new(held.center().x, held.min.y + 3.0));
        wheel(&mut app, -1.0);
        assert_eq!(map_view(&mut app), map, "{at}: the map stays put");

        point(&mut app, view.center());
        click_the_last_citizen(&mut app, list, &at);
    }
}

#[test]
fn the_wheel_over_open_map_still_zooms() {
    let mut app = app((1280, 720), 100, 60, false);
    let map = map_view(&mut app);
    point(&mut app, Vec2::new(900.0, 360.0));
    wheel(&mut app, -1.0);
    assert_ne!(map_view(&mut app), map);
}

#[test]
fn a_few_citizens_too_many_for_the_panel_still_get_a_scrollbar() {
    let mut app = app((1280, 720), 100, 8, false);
    let list = one::<SideList>(&mut app);
    let frame = one::<SidePanel>(&mut app);
    assert!(rect(&app, list).max.y <= rect(&app, frame).max.y);
    let track = track_of(&mut app, list);
    assert!(shows(&app, track), "no scrollbar");
    let at = rect(&app, list).center();
    point(&mut app, at);
    click_the_last_citizen(&mut app, list, "eight citizens");
}

#[test]
fn the_scrollbar_drags_with_the_mouse() {
    let mut app = app((1600, 900), 100, 60, false);
    let list = one::<SideList>(&mut app);
    let track = track_of(&mut app, list);
    let thumb = app.world().get::<Children>(track).unwrap()[0];
    let grip = rect(&app, thumb).center();
    point(&mut app, grip);
    button(&mut app, ButtonState::Pressed);
    point(&mut app, grip + Vec2::new(40.0, 500.0));
    let held = bar(&app, list);
    assert!(held.most() > 0.0);
    assert_eq!(held.offset, held.most(), "dragged to the end");
    button(&mut app, ButtonState::Released);
    point(&mut app, grip);
    assert_eq!(bar(&app, list).offset, held.most(), "let go");
}

#[test]
fn the_place_in_the_citizens_list_is_kept_when_the_rows_change() {
    let mut app = app((1280, 720), 100, 60, false);
    let list = one::<SideList>(&mut app);
    let at = rect(&app, list).center();
    point(&mut app, at);
    wheel(&mut app, -4.0);
    let offset = bar(&app, list).offset;
    assert!(offset > 0.0);
    let mut sim = app.world_mut().resource_mut::<Sim>();
    sim.world.submit(Command::SpawnCitizen {
        at: Pos::new(2, 14, 10),
    });
    sim.world.apply_pending();
    frames(&mut app, 6);
    assert_eq!(citizen_rows(&mut app).len(), 61, "the rows did change");
    assert_eq!(bar(&app, list).offset, offset);
}

#[test]
fn a_citizens_own_page_scrolls_inside_the_right_column() {
    for (win, ui) in every_size() {
        let at = format!("{win:?} at {ui}%");
        let mut app = app(win, ui, 60, true);
        let list = one::<ui::shell::CardList>(&mut app);
        let frame = one::<CardPanel>(&mut app);
        let column = one::<ui::shell::RightColumn>(&mut app);
        let (held, room) = (rect(&app, frame), rect(&app, column));
        assert!(
            rect(&app, list).max.y <= held.max.y && held.max.y <= room.max.y + 1.0,
            "{at}: the page {held:?} in the column {room:?}"
        );
        let track = track_of(&mut app, list);
        assert_eq!(shows(&app, track), !bar(&app, list).fits(), "{at}");

        let map = map_view(&mut app);
        let view = rect(&app, list);
        // The frame's own padding.
        point(&mut app, Vec2::new(held.center().x, held.min.y + 3.0));
        wheel(&mut app, -1.0);
        point(&mut app, view.center());
        to_the_end(&mut app, list);
        assert_eq!(map_view(&mut app), map, "{at}: the map stays put");

        let doctor = app
            .world_mut()
            .query::<(Entity, &UiButton)>()
            .iter(app.world())
            .find(|(_, b)| b.0 == Action::ToggleDoctor)
            .unwrap()
            .0;
        let row = rect(&app, doctor);
        assert!(
            row.max.y <= view.max.y + 1.0,
            "{at}: the last button {row:?} is in view {view:?}"
        );
        let id = app.world().resource::<View>().selected.unwrap();
        point(&mut app, row.center());
        click(&mut app);
        frames(&mut app, 4);
        let sim = app.world().resource::<Sim>();
        assert!(sim.world.citizens().get(id).unwrap().doctor, "{at}");
    }
}

#[test]
fn the_forts_page_is_not_laid_out_in_first_person() {
    let mut app = app((1280, 720), 100, 3, true);
    let frame = one::<CardPanel>(&mut app);
    let display = |app: &App| app.world().get::<Node>(frame).unwrap().display;
    assert_eq!(display(&app), Display::Flex);
    let who = app.world().resource::<View>().selected;
    app.world_mut().resource_mut::<View>().first_person = who;
    frames(&mut app, 2);
    assert_eq!(display(&app), Display::None);
    app.world_mut().resource_mut::<View>().first_person = None;
    frames(&mut app, 2);
    assert_eq!(display(&app), Display::Flex);
}

#[test]
fn the_open_combat_log_keeps_its_button_and_shows_only_whole_lines() {
    use bevy::ecs::system::RunSystemOnce;
    let blows: Vec<String> = (0..12)
        .map(|n| match n % 3 {
            0 => format!("{n} Vorgtor misses Mizzle"),
            1 => format!("{n} Korvma strikes Mizzle's leg but the armour holds"),
            _ => format!("{n} Vorgtor of the long name cuts Mizzle's torso with a copper sword"),
        })
        .collect();
    for (win, ui) in every_size() {
        for panel in [None, Some(Panel::Citizens)] {
            let at = format!("{win:?} at {ui}%, {panel:?}");
            let mut app = app(win, ui, 3, false);
            {
                let mut view = app.world_mut().resource_mut::<View>();
                view.panel = panel;
                view.combat_log_open = true;
            }
            frames(&mut app, 2);
            let dock = one::<ui::shell::CombatLogDock>(&mut app);
            let lines = blows.clone();
            app.world_mut()
                .run_system_once(move |mut c: Commands, view: Res<View>| {
                    show_combat_log(&mut c, dock, &view, lines.clone(), 60.0);
                })
                .unwrap();
            frames(&mut app, 3);

            let holder = rect(&app, dock);
            let button = app
                .world_mut()
                .query::<(Entity, &UiButton)>()
                .iter(app.world())
                .find(|(_, b)| matches!(b.0, Action::ToggleCombatLog))
                .unwrap()
                .0;
            let button = rect(&app, button);
            assert!(
                button.min.y >= holder.min.y - 1.0 && button.max.y <= holder.max.y,
                "{at}: the button {button:?} is inside {holder:?}"
            );
            let list = one::<ui::shell::CombatLogLines>(&mut app);
            let room = rect(&app, list);
            let rows: Vec<Entity> = app.world().get::<Children>(list).unwrap().to_vec();
            let (shown, cut): (Vec<Rect>, Vec<Rect>) = rows
                .iter()
                .map(|&row| rect(&app, row))
                .partition(|row| row.min.x < room.max.x - 1.0);
            for row in &shown {
                assert!(
                    row.min.y >= room.min.y - 1.0 && row.max.y <= room.max.y + 1.0,
                    "{at}: {row:?} is whole in {room:?}"
                );
            }
            assert!(cut.iter().all(|row| row.min.x >= room.max.x - 1.0), "{at}");
            let newest = rect(&app, rows[0]);
            assert!(newest.max.y >= room.max.y - 1.0, "{at}: newest at the foot");
            let least = if panel.is_some() { 1 } else { 5 };
            assert!(shown.len() >= least, "{at}: {} lines shown", shown.len());
            println!("{at}: {} lines", shown.len());
        }
    }
}
