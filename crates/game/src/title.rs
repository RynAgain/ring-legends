//! The title screen: start a colony, carry on from the newest save, load
//! another one, read the credits, or quit.

use crate::arena;
use crate::legends;
use crate::scroll::{self, Scroll};
use crate::site::Chosen;
use crate::ui::{screen, theme};
use crate::worlds::{self, Known};
use crate::{Screen, Sim, button_color, saves};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    NewWorld,
    /// The sandbox world, with a panel to spawn and step things.
    Arena,
    Load(PathBuf, String),
    Open(Page),
    Settle(PathBuf),
    /// Reads the world's history; Close returns to the page.
    History(PathBuf, Page),
    /// Deletes one save of the world, or all of it. Asked for twice: this
    /// choice is only on the confirm page.
    Delete(PathBuf, Option<String>),
    /// Orders the Worlds table.
    Sort(Sort),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Main,
    Worlds,
    /// The worlds whose history can be read, when there are several.
    Histories,
    World(PathBuf),
    /// What can be deleted from a world.
    Manage(PathBuf),
    /// Asks again before deleting a save, or the world when none is named.
    Confirm(PathBuf, Option<String>),
    Credits,
}

const ARENA_CHUNKS: i32 = 4;

/// Shown on the Credits page. Kept in step with CREDITS.md by a test.
pub const CREDITS: &[&str] = &[
    "Design and code: Ryan Satterfield",
    "Contributors: everyone in the git history. Thank you.",
    "Built with Bevy, under the MIT or Apache 2.0 licence,",
    "and the open source crates Bevy and the game depend on.",
    "Each is under its own licence, in THIRD_PARTY_LICENSES.html.",
    "Font: Fira Mono by The Mozilla Foundation and Telefonica S.A.,",
    "under the SIL Open Font License 1.1.",
];

/// A save's name in a list.
fn listed(s: &saves::Saved) -> String {
    let mark = if s.debug { " (debug used)" } else { "" };
    format!("{}{mark}", label(&s.name))
}

/// The buttons on a page, top to bottom. Continue and Load only show when
/// there is something to carry on from.
pub fn entries(page: &Page, known: &[Known], now: SystemTime) -> Vec<(Choice, String)> {
    let ago = |at| saves::age(now, at);
    match page {
        Page::Main => {
            let mut out = vec![(Choice::NewWorld, "New world".to_owned())];
            if let Some((world, save)) = worlds::newest(known) {
                out.push((
                    Choice::Load(world.dir.clone(), save.name.clone()),
                    format!(
                        "Continue ({} in {}, {})",
                        listed(save),
                        world.name,
                        ago(save.written)
                    ),
                ));
            }
            if !known.is_empty() {
                out.push((Choice::Open(Page::Worlds), "Worlds".to_owned()));
            }
            let mut readable = known.iter().filter(|k| k.has_map);
            match (readable.next(), readable.next()) {
                (Some(only), None) => out.push((
                    Choice::History(only.dir.clone(), Page::Main),
                    "History".to_owned(),
                )),
                (Some(_), Some(_)) => {
                    out.push((Choice::Open(Page::Histories), "History".to_owned()));
                }
                _ => {}
            }
            out.push((Choice::Arena, "Arena".to_owned()));
            out.push((Choice::Open(Page::Credits), "Credits".to_owned()));
            out.push((Choice::Quit, "Quit".to_owned()));
            out
        }
        Page::Worlds => known
            .iter()
            .map(|k| {
                let [name, _, saved, size, when] = world_cells(k, now);
                (
                    Choice::Open(Page::World(k.dir.clone())),
                    format!("{name}, {saved}, {size}, {when}"),
                )
            })
            .chain([(Choice::Open(Page::Main), "Back".to_owned())])
            .collect(),
        Page::Histories => known
            .iter()
            .filter(|k| k.has_map)
            .map(|k| {
                (
                    Choice::History(k.dir.clone(), Page::Histories),
                    format!("{}, {}", k.name, ago(k.written)),
                )
            })
            .chain([(Choice::Open(Page::Main), "Back".to_owned())])
            .collect(),
        Page::Credits => vec![(Choice::Open(Page::Main), "Back".to_owned())],
        Page::World(dir) => {
            let Some(world) = known.iter().find(|k| &k.dir == dir) else {
                return vec![(Choice::Open(Page::Worlds), "Back".to_owned())];
            };
            let map = |choice, label: &str| world.has_map.then(|| (choice, label.to_owned()));
            map(Choice::Settle(dir.clone()), "New colony here")
                .into_iter()
                .chain(map(
                    Choice::History(dir.clone(), Page::World(dir.clone())),
                    "History",
                ))
                .chain(world.saves.iter().map(|s| {
                    (
                        Choice::Load(dir.clone(), s.name.clone()),
                        format!("{}, {}", listed(s), ago(s.written)),
                    )
                }))
                .chain([
                    (Choice::Open(Page::Manage(dir.clone())), "Delete".to_owned()),
                    (Choice::Open(Page::Worlds), "Back".to_owned()),
                ])
                .collect()
        }
        Page::Manage(dir) => {
            let Some(world) = known.iter().find(|k| &k.dir == dir) else {
                return vec![(Choice::Open(Page::Worlds), "Back".to_owned())];
            };
            let whole = if world.has_map {
                format!("Delete world {}", world.name)
            } else {
                "Delete all older saves".to_owned()
            };
            world
                .saves
                .iter()
                .map(|s| {
                    (
                        Choice::Open(Page::Confirm(dir.clone(), Some(s.name.clone()))),
                        format!("Delete {}, {}", listed(s), ago(s.written)),
                    )
                })
                .chain([
                    (Choice::Open(Page::Confirm(dir.clone(), None)), whole),
                    (Choice::Open(Page::World(dir.clone())), "Back".to_owned()),
                ])
                .collect()
        }
        Page::Confirm(dir, save) => {
            let cancel = (Choice::Open(Page::Manage(dir.clone())), "Cancel".to_owned());
            let Some(world) = known.iter().find(|k| &k.dir == dir) else {
                return vec![cancel];
            };
            let what = match save {
                Some(name) => format!("Delete {} for good", label(name)),
                None => {
                    let n = world.saves.len();
                    let plural = if n == 1 { "" } else { "s" };
                    let map = if world.has_map { "the map and " } else { "" };
                    format!(
                        "Delete {} for good: {map}{n} save{plural}, {}",
                        world.name,
                        worlds::size_text(world.bytes)
                    )
                }
            };
            vec![(Choice::Delete(dir.clone(), save.clone()), what), cancel]
        }
    }
}

/// The page a page's Back button goes to; none from the main page.
pub fn back(page: &Page) -> Option<Page> {
    match page {
        Page::Main => None,
        Page::Worlds | Page::Histories | Page::Credits => Some(Page::Main),
        Page::World(_) => Some(Page::Worlds),
        Page::Manage(dir) => Some(Page::World(dir.clone())),
        Page::Confirm(dir, _) => Some(Page::Manage(dir.clone())),
    }
}

fn label(name: &str) -> String {
    let (colony, kind) = saves::split(name);
    let kind = match kind {
        saves::AUTO => "autosave",
        saves::QUICK => "quicksave",
        other => other,
    };
    let mut out = saves::named(colony, kind);
    out[..1].make_ascii_uppercase();
    out
}

pub fn known() -> Vec<Known> {
    worlds::root().map_or_else(Vec::new, |root| {
        worlds::list(&root, saves::user_dir().as_deref())
    })
}

/// Where the title screen opens, when coming back from the history.
#[derive(Resource)]
pub struct Return(pub Page);

#[derive(Component)]
struct TitleButton(Choice);

/// The button column and the page it shows.
#[derive(Component)]
struct Menu(Page);

/// How the Worlds table is ordered.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Newest,
    Oldest,
    Name,
}

/// Bottom left and bottom right of the screen.
#[derive(Component)]
struct FooterBack;

#[derive(Component)]
struct FooterAction;

#[derive(Component)]
struct Status;

#[derive(Clone, Copy)]
struct Targets {
    menu: Entity,
    back: Entity,
    action: Entity,
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Title), open)
        .add_systems(Update, click.run_if(in_state(Screen::Title)));
}

fn open(mut commands: Commands, back: Option<Res<Return>>) {
    let page = back.map_or(Page::Main, |r| r.0.clone());
    commands.remove_resource::<Return>();
    let slots = screen::spawn(&mut commands, Screen::Title, "Ring Legends", 44.0, false);
    commands.entity(slots.back).insert(FooterBack);
    commands.entity(slots.primary).insert(FooterAction);
    let list = scroll::spawn(
        &mut commands,
        Node::default(),
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            row_gap: Val::Px(8.0),
            min_width: Val::Px(280.0),
            ..default()
        },
        Val::Vh(60.0),
        Menu(page.clone()),
    );
    let centred = commands
        .spawn(Node {
            justify_content: JustifyContent::Center,
            ..default()
        })
        .add_child(list.wrapper)
        .id();
    let status = commands.spawn((screen::text(""), Status)).id();
    screen::fill(&mut commands, slots.form, &[centred, status]);
    let targets = Targets {
        menu: list.viewport,
        back: slots.back,
        action: slots.primary,
    };
    refill(&mut commands, targets, &page, Sort::Newest);
}

pub(crate) const WORLD_COLUMNS: [f32; 5] = [220.0, 90.0, 100.0, 80.0, 160.0];

/// What one world says in each column of the Worlds table.
fn world_cells(k: &Known, now: SystemTime) -> [String; 5] {
    let mut colonies: Vec<&str> = k.saves.iter().map(|s| saves::split(&s.name).0).collect();
    colonies.sort_unstable();
    colonies.dedup();
    let saved = match k.saves.len() {
        0 => "no saves".to_owned(),
        1 => "1 save".to_owned(),
        n => format!("{n} saves"),
    };
    [
        k.name.clone(),
        colonies.len().to_string(),
        saved,
        worlds::size_text(k.bytes),
        saves::age(now, k.written),
    ]
}

/// The worlds in the order the table shows them.
fn sorted(known: &[Known], sort: Sort) -> Vec<&Known> {
    let mut out: Vec<&Known> = known.iter().collect();
    match sort {
        Sort::Newest => out.sort_by(|a, b| b.written.cmp(&a.written).then(a.name.cmp(&b.name))),
        Sort::Oldest => out.sort_by(|a, b| a.written.cmp(&b.written).then(a.name.cmp(&b.name))),
        Sort::Name => out.sort_by(|a, b| a.name.cmp(&b.name)),
    }
    out
}

fn clear(commands: &mut Commands, slot: Entity) {
    commands.entity(slot).despawn_related::<Children>();
}

/// Draws `page` of what is on disk now.
fn refill(commands: &mut Commands, at: Targets, page: &Page, sort: Sort) {
    fill(commands, at, page, sort, &known(), SystemTime::now());
}

fn fill(
    commands: &mut Commands,
    at: Targets,
    page: &Page,
    sort: Sort,
    known: &[Known],
    now: SystemTime,
) {
    let Targets { menu, back, action } = at;
    commands.entity(menu).insert((
        Menu(page.clone()),
        sort,
        Scroll::pixels(),
        ScrollPosition::default(),
    ));
    for slot in [menu, back, action] {
        clear(commands, slot);
    }
    if *page == Page::Credits {
        for line in CREDITS {
            let text = commands
                .spawn((screen::text(*line), TextLayout::justify(Justify::Center)))
                .id();
            commands.entity(menu).add_child(text);
        }
    }
    if *page == Page::Worlds {
        let table = worlds_table(commands, known, sort, now);
        commands.entity(menu).add_children(&table);
    }
    let entries = entries(page, known, now);
    let leave = back_of(page);
    for (choice, label) in entries {
        if *page == Page::Worlds && !matches!(choice, Choice::Open(Page::Main)) {
            continue;
        }
        let tag = TitleButton(choice.clone());
        if leave.as_ref() == Some(&choice) {
            let b = screen::button(commands, &label, tag);
            commands.entity(back).add_child(b);
            continue;
        }
        match (&choice, page) {
            (Choice::Delete(..), _) => {
                let ask = commands.spawn(screen::text(label)).id();
                commands.entity(menu).add_child(ask);
                let b = screen::primary(commands, "Delete", tag);
                commands.entity(action).add_child(b);
            }
            (Choice::Settle(_), _) => {
                let b = screen::primary(commands, &label, tag);
                commands.entity(action).add_child(b);
            }
            (Choice::Load(..), Page::Main) => {
                let (name, caption) = continue_words(&label);
                let b = screen::primary(commands, name, tag);
                let said = commands.spawn(screen::caption(caption)).id();
                let both = screen::column(commands, 2.0, &[b, said]);
                commands.entity(menu).add_child(both);
            }
            (Choice::Load(..), Page::World(_)) => {
                let (what, when) = label.rsplit_once(", ").unwrap_or((&label, ""));
                let cells = [what.to_owned(), when.to_owned()];
                let row = screen::grid_row(commands, &SAVE_COLUMNS, &cells, theme::TEXT);
                screen::clickable(commands, row, tag);
                commands.entity(menu).add_child(row);
            }
            (Choice::Open(Page::Manage(_)), _) => {
                let b = screen::button(commands, &label, tag);
                commands.entity(b).insert(Node {
                    margin: UiRect::top(Val::Px(24.0)),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                });
                commands.entity(menu).add_child(b);
            }
            _ => {
                let b = screen::button(commands, &label, tag);
                commands.entity(menu).add_child(b);
            }
        }
    }
}

pub(crate) const SAVE_COLUMNS: [f32; 2] = [320.0, 200.0];

/// The "Continue" and what is said under it, from the entry's one line.
fn continue_words(label: &str) -> (&str, &str) {
    match label.split_once(" (") {
        Some((name, rest)) => (name, rest.trim_end_matches(')')),
        None => (label, ""),
    }
}

/// The Worlds table: a heading row (Name and Last played sort it), then a
/// clickable row a world.
fn worlds_table(
    commands: &mut Commands,
    known: &[Known],
    sort: Sort,
    now: SystemTime,
) -> Vec<Entity> {
    let titles = ["Name", "Colonies", "Saves", "Size", "Last played"];
    let mut head = Vec::new();
    for (i, title) in titles.iter().enumerate() {
        let target = match i {
            0 => Some(Sort::Name),
            4 if sort == Sort::Newest => Some(Sort::Oldest),
            4 => Some(Sort::Newest),
            _ => None,
        };
        let mark = match (i, sort) {
            (0, Sort::Name) => " ^",
            (4, Sort::Newest) => " v",
            (4, Sort::Oldest) => " ^",
            _ => "",
        };
        head.push(screen::grid_cell(
            commands,
            &format!("{title}{mark}"),
            WORLD_COLUMNS[i],
            if target.is_some() {
                theme::LINK
            } else {
                theme::DIM
            },
        ));
        if let Some(target) = target {
            screen::clickable(commands, head[i], TitleButton(Choice::Sort(target)));
        }
    }
    let heading = commands
        .spawn(Node {
            padding: UiRect::axes(Val::Px(theme::PAD_X), Val::Px(theme::PAD_Y)),
            ..default()
        })
        .add_children(&head)
        .id();
    let mut out = vec![heading];
    for k in sorted(known, sort) {
        let row = screen::grid_row(commands, &WORLD_COLUMNS, &world_cells(k, now), theme::TEXT);
        screen::clickable(
            commands,
            row,
            TitleButton(Choice::Open(Page::World(k.dir.clone()))),
        );
        out.push(row);
    }
    out
}

fn back_of(page: &Page) -> Option<Choice> {
    back(page).map(Choice::Open)
}

pub fn seed_from_clock() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut buttons: Query<(&Hovered, &TitleButton, &mut BackgroundColor)>,
    menu: Query<(Entity, &Menu, &Sort)>,
    back_slot: Query<Entity, With<FooterBack>>,
    action_slot: Query<Entity, With<FooterAction>>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        *color = BackgroundColor(button_color(false, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            chosen = Some(button.0.clone());
        }
    }
    let (Ok((menu, Menu(page), &sort)), Ok(back_slot), Ok(action_slot)) =
        (menu.single(), back_slot.single(), action_slot.single())
    else {
        return;
    };
    let at = Targets {
        menu,
        back: back_slot,
        action: action_slot,
    };
    if keyboard.just_pressed(KeyCode::Escape) {
        chosen = back(page).map(Choice::Open);
    }
    let Some(choice) = chosen else {
        return;
    };
    let mut say = |e: String| {
        for mut text in &mut status {
            text.0.clone_from(&e);
        }
    };
    match choice {
        Choice::NewWorld => next.set(Screen::NewWorld),
        Choice::Arena => {
            commands.insert_resource(Sim::running(sim::arena_world(ARENA_CHUNKS)));
            commands.insert_resource(arena::Arena::default());
            next.set(Screen::Playing);
        }
        Choice::Load(dir, name) => match saves::read(&dir, &name) {
            Ok(world) => {
                let colony = saves::split(&name).0.to_owned();
                commands.insert_resource(Sim::running(world).in_dir(dir, &colony));
                next.set(Screen::Playing);
            }
            Err(e) => say(format!("Could not load: {e}")),
        },
        Choice::Settle(dir) => match worlds::read(&dir) {
            Ok(atlas) => {
                commands.insert_resource(Chosen { dir, atlas });
                next.set(Screen::Site);
            }
            Err(e) => say(format!("Could not open the world: {e}")),
        },
        Choice::History(dir, from) => match worlds::read_as_played(&dir) {
            Ok(atlas) => {
                commands.insert_resource(legends::Reading::new(atlas, from));
                next.set(Screen::Legends);
            }
            Err(e) => say(format!("Could not open the world: {e}")),
        },
        Choice::Delete(dir, save) => {
            let root = worlds::root().unwrap_or_default();
            let done = worlds::delete(&root, saves::user_dir().as_deref(), &dir, save.as_deref());
            let page = match (save, known().iter().any(|k| k.dir == dir)) {
                (Some(_), true) => Page::Manage(dir),
                (None, true) => Page::World(dir),
                _ => Page::Worlds,
            };
            refill(&mut commands, at, &page, sort);
            say(match done {
                Ok(()) => "Deleted".to_owned(),
                Err(e) => e,
            });
        }
        Choice::Open(page) => refill(&mut commands, at, &page, sort),
        Choice::Sort(by) => refill(&mut commands, at, page, by),
        Choice::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn known_world(dir: &str, saves: &[(&str, u64)], has_map: bool, now: SystemTime) -> Known {
        let saves: Vec<_> = saves
            .iter()
            .map(|&(name, ago)| saves::Saved {
                name: name.into(),
                written: now - Duration::from_secs(ago),
                debug: false,
            })
            .collect();
        Known {
            dir: PathBuf::from(dir),
            name: dir.into(),
            has_map,
            bytes: 0,
            written: saves
                .first()
                .map_or(now - Duration::from_secs(5_000), |s| s.written),
            saves,
        }
    }

    #[test]
    fn esc_goes_where_the_back_button_does() {
        let now = SystemTime::UNIX_EPOCH;
        assert_eq!(back(&Page::Main), None);
        let known = [known_world("w", &[(saves::QUICK, 60)], true, now)];
        let w = || PathBuf::from("w");
        for (page, label) in [
            (Page::Worlds, "Back"),
            (Page::World(w()), "Back"),
            (Page::Credits, "Back"),
            (Page::Manage(w()), "Back"),
            (Page::Confirm(w(), None), "Cancel"),
            (Page::Confirm(w(), Some(saves::QUICK.into())), "Cancel"),
        ] {
            let last = entries(&page, &known, now).pop().unwrap();
            assert_eq!(last.1, label);
            assert_eq!(Some(last.0), back(&page).map(Choice::Open));
        }
    }

    #[test]
    fn continue_takes_the_newest_save_of_any_world_and_load_lists_worlds() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000);
        let choices = |page: &Page, known: &[Known]| -> Vec<Choice> {
            entries(page, known, now).into_iter().map(|e| e.0).collect()
        };
        let credits = Choice::Open(Page::Credits);
        assert_eq!(
            choices(&Page::Main, &[]),
            [
                Choice::NewWorld,
                Choice::Arena,
                credits.clone(),
                Choice::Quit
            ]
        );
        let fresh = known_world("Vaeth", &[], true, now);
        assert_eq!(
            choices(&Page::Main, std::slice::from_ref(&fresh)),
            [
                Choice::NewWorld,
                Choice::Open(Page::Worlds),
                Choice::History("Vaeth".into(), Page::Main),
                Choice::Arena,
                credits,
                Choice::Quit
            ],
            "a world with no colony yet has nothing to continue"
        );
        let mut known = [
            known_world(
                "Draen",
                &[("Kelmor auto", 120), (saves::QUICK, 7_200)],
                true,
                now,
            ),
            fresh,
            known_world(worlds::OLDER, &[(saves::QUICK, 600)], false, now),
        ];
        known[0].bytes = 2_500_000;
        let main = entries(&Page::Main, &known, now);
        assert_eq!(
            main[1].0,
            Choice::Load("Draen".into(), "Kelmor auto".into())
        );
        assert_eq!(
            main[1].1,
            "Continue (Kelmor autosave in Draen, 2 minutes ago)"
        );
        let listed = entries(&Page::Worlds, &known, now);
        assert_eq!(listed[0].1, "Draen, 2 saves, 2 MB, 2 minutes ago");
        assert_eq!(listed[1].1, "Vaeth, no saves, 0 B, 1 hour ago");
        assert_eq!(listed[3].0, Choice::Open(Page::Main));
        assert_eq!(
            choices(&Page::World("Draen".into()), &known),
            [
                Choice::Settle("Draen".into()),
                Choice::History("Draen".into(), Page::World("Draen".into())),
                Choice::Load("Draen".into(), "Kelmor auto".into()),
                Choice::Load("Draen".into(), saves::QUICK.into()),
                Choice::Open(Page::Manage("Draen".into())),
                Choice::Open(Page::Worlds),
            ]
        );
        let older = entries(&Page::World(worlds::OLDER.into()), &known, now);
        assert_eq!(
            older[0].1, "Quicksave, 10 minutes ago",
            "older saves cannot be settled"
        );
    }

    #[test]
    fn the_credits_page_says_what_credits_md_says() {
        let file: String = include_str!("../../../CREDITS.md")
            .replace(['[', ']', '`'], "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let words = |s: &str| {
            s.split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
                .filter(|w| w.len() > 3)
                .map(|w| w.trim_end_matches('.').to_owned())
                .collect::<Vec<_>>()
        };
        for line in CREDITS {
            assert!(line.is_ascii(), "the game font is ASCII only: {line}");
            for word in words(line) {
                assert!(file.contains(&word), "{word:?} is not in CREDITS.md");
            }
        }
        for name in [
            "Ryan Satterfield",
            "Bevy",
            "Fira Mono",
            "SIL Open Font License",
        ] {
            assert!(
                CREDITS.iter().any(|l| l.contains(name)),
                "{name} not credited"
            );
        }
    }

    #[test]
    fn the_title_menu_scrolls_so_a_long_list_of_worlds_is_reachable() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(open).unwrap();
        let mut menus = world.query_filtered::<Entity, With<Menu>>();
        let menu = menus.single(&world).unwrap();
        crate::scroll::assert_has_bar(&mut world, menu);
        assert_eq!(world.get::<Node>(menu).unwrap().max_height, Val::Vh(60.0));
    }

    #[test]
    fn manage_lists_each_save_then_the_whole_world_and_confirm_asks_again() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000);
        let known = [
            known_world(
                "Draen",
                &[("Kelmor auto", 120), (saves::QUICK, 7_200)],
                true,
                now,
            ),
            known_world(worlds::OLDER, &[(saves::QUICK, 600)], false, now),
        ];
        let w = || PathBuf::from("Draen");
        let manage = entries(&Page::Manage(w()), &known, now);
        let choices: Vec<Choice> = manage.iter().map(|e| e.0.clone()).collect();
        assert_eq!(
            choices,
            [
                Choice::Open(Page::Confirm(w(), Some("Kelmor auto".into()))),
                Choice::Open(Page::Confirm(w(), Some(saves::QUICK.into()))),
                Choice::Open(Page::Confirm(w(), None)),
                Choice::Open(Page::World(w())),
            ],
            "one delete per save, then the whole world, then Back"
        );
        assert_eq!(manage[2].1, "Delete world Draen");
        let older = entries(&Page::Manage(worlds::OLDER.into()), &known, now);
        assert_eq!(older[1].1, "Delete all older saves");
        let ask = entries(&Page::Confirm(w(), None), &known, now);
        assert_eq!(ask[0].0, Choice::Delete(w(), None));
        assert!(ask[0].1.contains("the map and 2 saves"), "{}", ask[0].1);
        assert_eq!(ask[1].1, "Cancel");
        let one = entries(&Page::Confirm(w(), Some(saves::QUICK.into())), &known, now);
        assert_eq!(one[0].0, Choice::Delete(w(), Some(saves::QUICK.into())));
        let gone = entries(&Page::Manage("Nowhere".into()), &known, now);
        assert_eq!(gone, [(Choice::Open(Page::Worlds), "Back".to_owned())]);
        let world_page = entries(&Page::World(w()), &known, now);
        assert!(
            world_page
                .iter()
                .any(|e| e.0 == Choice::Open(Page::Manage(w())) && e.1 == "Delete")
        );
    }

    fn draw(page: &Page, sort: Sort, known: &[Known], now: SystemTime) -> World {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let at = Targets {
            menu: world.spawn(Menu(Page::Main)).id(),
            back: world.spawn_empty().id(),
            action: world.spawn_empty().id(),
        };
        let page = page.clone();
        let known = known.to_vec();
        world
            .run_system_once(move |mut commands: Commands| {
                fill(&mut commands, at, &page, sort, &known, now);
            })
            .unwrap();
        world
    }

    fn words(world: &mut World) -> Vec<String> {
        let mut texts = world.query::<&Text>();
        texts.iter(world).map(|t| t.0.clone()).collect()
    }

    fn choices(world: &mut World) -> Vec<Choice> {
        let mut buttons = world.query::<&TitleButton>();
        buttons.iter(world).map(|b| b.0.clone()).collect()
    }

    #[test]
    fn the_worlds_table_has_its_columns_and_sorts_by_last_played_or_name() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000);
        let known = [
            known_world("Draen", &[("Kelmor auto", 120)], true, now),
            known_world(
                "Aleth",
                &[("Orrin auto", 9_000), ("Tam auto", 9_500)],
                true,
                now,
            ),
            known_world("Vaeth", &[(saves::QUICK, 600)], true, now),
        ];
        let dirs = |sort| -> Vec<String> {
            sorted(&known, sort)
                .iter()
                .map(|k| k.name.clone())
                .collect()
        };
        assert_eq!(dirs(Sort::Newest), ["Draen", "Vaeth", "Aleth"]);
        assert_eq!(dirs(Sort::Oldest), ["Aleth", "Vaeth", "Draen"]);
        assert_eq!(dirs(Sort::Name), ["Aleth", "Draen", "Vaeth"]);
        let cells = world_cells(&known[1], now);
        assert_eq!(cells[1], "2", "two colonies");
        assert_eq!(cells[2], "2 saves");
        let mut table = draw(&Page::Worlds, Sort::Newest, &known, now);
        let said = words(&mut table);
        for heading in ["Name", "Colonies", "Saves", "Size", "Last played v"] {
            assert!(said.contains(&heading.to_owned()), "{heading} missing");
        }
        let open = |name: &str| Choice::Open(Page::World(name.into()));
        let listed: Vec<Choice> = choices(&mut table)
            .into_iter()
            .filter(|c| matches!(c, Choice::Open(Page::World(_))))
            .collect();
        assert_eq!(listed, [open("Draen"), open("Vaeth"), open("Aleth")]);
        assert!(choices(&mut table).contains(&Choice::Sort(Sort::Oldest)));
        assert!(choices(&mut table).contains(&Choice::Sort(Sort::Name)));
        let mut oldest = draw(&Page::Worlds, Sort::Oldest, &known, now);
        assert!(words(&mut oldest).contains(&"Last played ^".to_owned()));
        assert!(choices(&mut oldest).contains(&Choice::Sort(Sort::Newest)));
    }

    #[test]
    fn deleting_still_takes_two_clicks_after_the_one_that_opens_the_list() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000);
        let known = [known_world("Draen", &[(saves::QUICK, 600)], true, now)];
        let w = || PathBuf::from("Draen");
        for page in [Page::World(w()), Page::Manage(w())] {
            let mut drawn = draw(&page, Sort::Newest, &known, now);
            assert!(
                !choices(&mut drawn)
                    .iter()
                    .any(|c| matches!(c, Choice::Delete(..))),
                "{page:?} offers a delete that needs no asking"
            );
        }
        let mut ask = draw(&Page::Confirm(w(), None), Sort::Newest, &known, now);
        assert!(choices(&mut ask).contains(&Choice::Delete(w(), None)));
        let mut world_page = draw(&Page::World(w()), Sort::Newest, &known, now);
        let found = choices(&mut world_page);
        assert!(found.contains(&Choice::Open(Page::Manage(w()))));
        assert!(found.contains(&Choice::Load(w(), saves::QUICK.into())));
    }

    #[test]
    fn every_title_entry_is_a_button_and_the_ones_that_leave_go_where_they_did() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000);
        let known = [known_world("Draen", &[("Kelmor auto", 120)], true, now)];
        let mut main = draw(&Page::Main, Sort::Newest, &known, now);
        let drawn = choices(&mut main);
        for (choice, _) in entries(&Page::Main, &known, now) {
            assert!(drawn.contains(&choice), "{choice:?} has no button");
        }
        let said = words(&mut main);
        assert!(said.contains(&"Continue".to_owned()));
        assert!(
            said.contains(&"Kelmor autosave in Draen, 2 minutes ago".to_owned()),
            "the world and its age sit under Continue"
        );
    }

    #[test]
    fn clicking_new_world_arena_credits_and_quit_goes_where_it_went() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<Screen>()
            .add_message::<AppExit>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Startup, open)
            .add_systems(Update, click);
        app.update();
        let press = |app: &mut App, choice: Choice| {
            let found: Vec<(Entity, Choice)> = app
                .world_mut()
                .query::<(Entity, &TitleButton)>()
                .iter(app.world())
                .map(|(e, b)| (e, b.0.clone()))
                .collect();
            assert!(found.iter().any(|f| f.1 == choice), "{choice:?} not drawn");
            for (entity, button) in found {
                app.world_mut()
                    .entity_mut(entity)
                    .insert(Hovered(button == choice));
            }
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(MouseButton::Left);
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
        };
        press(&mut app, Choice::Open(Page::Credits));
        let page = app
            .world_mut()
            .query::<&Menu>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        assert_eq!(page, Page::Credits);
        press(&mut app, Choice::Open(Page::Main));
        press(&mut app, Choice::Quit);
        assert!(!app.world().resource::<Messages<AppExit>>().is_empty());
        press(&mut app, Choice::Arena);
        app.update();
        assert_eq!(*app.world().resource::<State<Screen>>(), Screen::Playing);
    }
}
