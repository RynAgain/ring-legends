//! Draws a page's lines into a scrolling list. Only the lines that changed
//! are rebuilt, so the list keeps its place and a hover on a line that did
//! not change.

use super::page::{Cell, Line, Look};
use super::theme;
use crate::render::icons::IconSlot;
use crate::*;

/// What is drawn in a list now, line by line.
#[derive(Default)]
pub(crate) struct Shown {
    list: Option<Entity>,
    reading: bool,
    lines: Vec<(Line, Entity)>,
}

/// Brings the list to `now`. `reading` is the history, whose lines wrap
/// and sit tight.
pub(crate) fn sync(
    commands: &mut Commands,
    list: Entity,
    shown: &mut Shown,
    now: Vec<Line>,
    reading: bool,
) {
    if shown.list != Some(list) || shown.reading != reading {
        commands.entity(list).despawn_related::<Children>();
        shown.lines.clear();
        shown.list = Some(list);
        shown.reading = reading;
    }
    for (i, line) in now.iter().enumerate() {
        match shown.lines.get(i) {
            Some((old, _)) if old == line => continue,
            Some((_, old)) => {
                commands.entity(*old).despawn();
                let new = spawn_line(commands, line, i == 0, reading);
                commands.entity(list).insert_children(i, &[new]);
                shown.lines[i] = (line.clone(), new);
            }
            None => {
                let new = spawn_line(commands, line, i == 0, reading);
                commands.entity(list).add_child(new);
                shown.lines.push((line.clone(), new));
            }
        }
    }
    for (_, old) in shown.lines.drain(now.len().min(shown.lines.len())..) {
        commands.entity(old).despawn();
    }
}

fn spawn_line(commands: &mut Commands, line: &Line, first: bool, reading: bool) -> Entity {
    let table = !line.widths.is_empty();
    let cells: Vec<Entity> = line
        .cells
        .iter()
        .enumerate()
        .map(|(j, cell)| {
            let width = line.widths.get(j).copied().or(cell.width);
            spawn_cell(commands, line, cell, (j, first, reading), width)
        })
        .collect();
    let row = Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: if reading {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        align_items: if table {
            AlignItems::Center
        } else {
            AlignItems::Stretch
        },
        padding: if line.action.is_some() && table {
            UiRect::axes(Val::Px(theme::PAD_X), Val::Px(theme::PAD_Y))
        } else {
            UiRect::ZERO
        },
        ..default()
    };
    match line.action {
        Some(action) if table => commands
            .spawn((
                Hovered::default(),
                row,
                BackgroundColor(button_color(false, false)),
                UiButton(action),
            ))
            .add_children(&cells)
            .id(),
        _ => commands.spawn(row).add_children(&cells).id(),
    }
}

fn spawn_cell(
    commands: &mut Commands,
    line: &Line,
    cell: &Cell,
    (j, first, reading): (usize, bool, bool),
    width: Option<f32>,
) -> Entity {
    if let Some(full) = cell.bar {
        return spawn_bar(commands, full, cell, width.unwrap_or(60.0));
    }
    let size = match line.look {
        _ if first => theme::Size::Heading,
        Look::Head => theme::Size::Small,
        _ => theme::Size::Body,
    };
    let color = match (line.look, cell.tint, cell.tone) {
        (Look::Head, None, _) => theme::DIM,
        (Look::Section, None, super::Tone::Normal) => theme::WARN,
        _ => cell.color(),
    };
    let room = cell.icon.map_or(0.0, |i| i.size() as f32 + ICON_GAP);
    let label = match (width, line.widths.is_empty()) {
        (Some(w), false) => fit(&cell.label, w - room),
        _ => cell.label.clone(),
    };
    let text = commands
        .spawn((
            Text::new(label.clone()),
            TextFont {
                font_size: FontSize::Px(size.px()),
                ..default()
            },
            TextColor(color),
        ))
        .id();
    let mut parts = Vec::new();
    if let Some(icon) = cell.icon {
        parts.push(spawn_icon(commands, icon));
    }
    parts.push(text);
    let width = match width {
        Some(w) => Val::Px(w),
        None if line.cells.len() > 1 && !reading => {
            let wide = label.len() as f32 * theme::LETTER + 16.0 + room;
            Val::Px(if j == 0 {
                190.0f32.max(wide)
            } else {
                38.0f32.max(wide)
            })
        }
        None => Val::Auto,
    };
    match cell.action {
        Some(action) => {
            let mut button = commands.spawn((
                Hovered::default(),
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(ICON_GAP),
                    padding: UiRect::axes(
                        Val::Px(if reading { 3.0 } else { theme::PAD_X }),
                        Val::Px(theme::PAD_Y),
                    ),
                    width,
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                UiButton(action),
            ));
            if let Some(alt) = cell.alt {
                button.insert(UiAlt(alt));
            }
            button.add_children(&parts).id()
        }
        None => commands
            .spawn(Node {
                width,
                overflow: Overflow::clip(),
                align_items: AlignItems::Center,
                column_gap: Val::Px(ICON_GAP),
                ..default()
            })
            .add_children(&parts)
            .id(),
    }
}

/// Pixels between an icon and the words after it.
const ICON_GAP: f32 = 3.0;

fn spawn_icon(commands: &mut Commands, icon: crate::render::icons::Icon) -> Entity {
    let side = Val::Px(icon.size() as f32);
    commands
        .spawn((
            Node {
                width: side,
                height: side,
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode::default(),
            IconSlot(icon),
        ))
        .id()
}

fn spawn_bar(commands: &mut Commands, full: f32, cell: &Cell, width: f32) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Px(width),
                height: Val::Px(theme::BAR_HEIGHT),
                margin: UiRect::right(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(theme::BAR_BACK),
        ))
        .with_child((
            Node {
                width: Val::Percent(full * 100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(cell.color()),
        ))
        .id()
}

/// `words` cut with ".." to fit `width` pixels.
fn fit(words: &str, width: f32) -> String {
    let room = (width / theme::LETTER).floor() as usize;
    if words.chars().count() <= room {
        return words.to_string();
    }
    let keep = room.saturating_sub(2);
    format!("{}..", words.chars().take(keep).collect::<String>())
}
