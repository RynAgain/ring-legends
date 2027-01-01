//! Draws a page's lines into a scrolling list. Only the lines that changed
//! are rebuilt, so the list keeps its place and a hover on a line that did
//! not change.

use super::fit;
use super::page::{Cell, Line, Look};
use super::theme;
use crate::render::icons::IconSlot;
use crate::*;

/// Words shown in the hover box while the pointer is on the node, for a
/// picture with no words beside it.
#[derive(Component)]
pub(crate) struct Tip(pub(crate) String);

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
        .map(|(j, cell)| spawn_cell(commands, line, cell, (j, first, reading)))
        .collect();
    let row = Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: if reading || !table {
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
) -> Entity {
    let width = fit::cell_width(line, j, first, reading);
    if let Some(full) = cell.bar {
        return spawn_bar(commands, full, cell, width.unwrap_or(fit::BAR_WIDTH));
    }
    let size = fit::line_size(line.look, first);
    let color = match (line.look, cell.tint, cell.tone) {
        (Look::Head, None, _) => theme::DIM,
        (Look::Section, None, super::Tone::Normal) => theme::WARN,
        _ => cell.color(),
    };
    let label = fit::shown_label(line, j, first, reading);
    let alone = fit::picture_only(line, j, first, reading);
    let mut parts = Vec::new();
    if let Some(icon) = cell.icon {
        parts.push(spawn_icon(commands, icon));
    }
    if !alone {
        parts.push(
            commands
                .spawn((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(size.px()),
                        ..default()
                    },
                    TextColor(color),
                ))
                .id(),
        );
    }
    let pad = fit::cell_pad(cell, width, reading);
    let width = width.map_or(Val::Auto, Val::Px);
    match cell.action {
        Some(action) => {
            let mut button = commands.spawn((
                Hovered::default(),
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(ICON_GAP),
                    padding: UiRect::axes(Val::Px(pad), Val::Px(theme::PAD_Y)),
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
        None => {
            let mut plain = commands.spawn(Node {
                width,
                overflow: Overflow::clip(),
                align_items: AlignItems::Center,
                column_gap: Val::Px(ICON_GAP),
                ..default()
            });
            if alone {
                plain.insert((Hovered::default(), Tip(cell.label.clone())));
            }
            plain.add_children(&parts).id()
        }
    }
}

/// Pixels left of a bar in its column.
const BAR_GAP: f32 = 4.0;

/// Pixels between an icon and the words after it.
const ICON_GAP: f32 = fit::ICON_GAP;

fn spawn_icon(commands: &mut Commands, icon: crate::render::icons::Icon) -> Entity {
    let (width, height) = icon.size();
    commands
        .spawn((
            Node {
                width: Val::Px(width as f32),
                height: Val::Px(height as f32),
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
                width: Val::Px(width - BAR_GAP),
                height: Val::Px(theme::BAR_HEIGHT),
                margin: UiRect::right(Val::Px(BAR_GAP)),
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
