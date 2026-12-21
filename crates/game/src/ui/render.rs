//! Draws a page's lines into a scrolling list. Only the lines that changed
//! are rebuilt, so the list keeps its place and a hover on a line that did
//! not change.

use super::page::{Cell, Line, Look};
use super::theme;
use crate::render::icons::IconSlot;
use crate::*;

/// Lists longer than this draw only the rows in view.
const LONG_LIST: usize = 80;
/// The height every row takes once a list draws only a window of its rows.
pub(crate) const ROW_HEIGHT: f32 = 26.0;
/// Rows drawn past each edge of the view, and the step the window moves in.
const OVERSCAN: usize = 12;
const STEP: usize = 8;

/// Where a list is scrolled to and how much of it shows, in UI pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub(crate) offset: f32,
    pub(crate) height: f32,
}

/// The rows `[first, end)` of `total` a list draws at `view`. The window
/// moves in steps so a slow scroll does not respawn rows every frame.
pub(crate) fn window(total: usize, view: View) -> (usize, usize) {
    let top = (view.offset.max(0.0) / ROW_HEIGHT) as usize;
    let first = (top / STEP * STEP).saturating_sub(OVERSCAN).min(total);
    let shown = (view.height.max(0.0) / ROW_HEIGHT).ceil() as usize + 2 * OVERSCAN + STEP;
    (first, (first + shown).min(total))
}

/// What is drawn in a list now, line by line.
#[derive(Default)]
pub(crate) struct Shown {
    list: Option<Entity>,
    reading: bool,
    /// The rows from `first` on, between two spacers when `spacers` is set.
    lines: Vec<(Line, Entity)>,
    first: usize,
    spacers: Option<[Entity; 2]>,
    /// How many rows the spacers stand in for, above and below.
    hidden: [usize; 2],
}

/// Brings the list to `now`. `reading` is the history, whose lines wrap
/// and sit tight. A long list with a `view` draws only the rows in it,
/// with a spacer above and below to keep the scroll bar honest.
pub(crate) fn sync(
    commands: &mut Commands,
    list: Entity,
    shown: &mut Shown,
    now: Vec<Line>,
    reading: bool,
    view: Option<View>,
) {
    let view = view.filter(|_| !reading && now.len() > LONG_LIST);
    if shown.list != Some(list)
        || shown.reading != reading
        || shown.spacers.is_some() != view.is_some()
    {
        commands.entity(list).despawn_related::<Children>();
        shown.lines.clear();
        shown.list = Some(list);
        shown.reading = reading;
        shown.first = 0;
        shown.spacers = None;
        shown.hidden = [0; 2];
    }
    let (first, end) = view.map_or((0, now.len()), |v| window(now.len(), v));
    if view.is_some() {
        if shown.first != first {
            for (_, old) in shown.lines.drain(..) {
                commands.entity(old).despawn();
            }
            shown.first = first;
        }
        let spacers = *shown.spacers.get_or_insert_with(|| {
            let both = [
                commands.spawn(Node::default()).id(),
                commands.spawn(Node::default()).id(),
            ];
            commands.entity(list).add_children(&both);
            both
        });
        let hidden = [first, now.len() - end];
        for (i, spacer) in spacers.into_iter().enumerate() {
            if shown.hidden[i] != hidden[i] {
                commands.entity(spacer).insert(Node {
                    height: Val::Px(hidden[i] as f32 * ROW_HEIGHT),
                    flex_shrink: 0.0,
                    ..default()
                });
            }
        }
        shown.hidden = hidden;
    }
    let lead = usize::from(shown.spacers.is_some());
    for (i, line) in now[first..end].iter().enumerate() {
        let tall = view.is_some();
        match shown.lines.get(i) {
            Some((old, _)) if old == line => continue,
            Some((_, old)) => {
                commands.entity(*old).despawn();
                let new = spawn_line(commands, line, first + i == 0, reading, tall);
                commands.entity(list).insert_children(lead + i, &[new]);
                shown.lines[i] = (line.clone(), new);
            }
            None => {
                let new = spawn_line(commands, line, first + i == 0, reading, tall);
                commands.entity(list).insert_children(lead + i, &[new]);
                shown.lines.push((line.clone(), new));
            }
        }
    }
    for (_, old) in shown.lines.drain((end - first).min(shown.lines.len())..) {
        commands.entity(old).despawn();
    }
}

fn spawn_line(
    commands: &mut Commands,
    line: &Line,
    first: bool,
    reading: bool,
    tall: bool,
) -> Entity {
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
        height: if tall { Val::Px(ROW_HEIGHT) } else { Val::Auto },
        flex_shrink: if tall { 0.0 } else { 1.0 },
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
