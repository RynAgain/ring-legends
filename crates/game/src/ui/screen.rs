//! The one template the menu screens share: a title across the top, a
//! picture on the left and the form on the right, Back at the bottom left
//! and the main action at the bottom right.

#[cfg(test)]
use super::shell::Rect;
use super::theme::{self, Size};
use crate::*;

/// Gap between the window edge and the regions.
pub(crate) const MARGIN: f32 = 24.0;
pub(crate) const GAP: f32 = 32.0;
pub(crate) const HEADER_HEIGHT: f32 = 56.0;
pub(crate) const FOOTER_HEIGHT: f32 = 56.0;
/// The picture pane is this many pixels square.
pub(crate) const PREVIEW: f32 = 514.0;
/// Widest the form grows beside a picture.
pub(crate) const FORM_WIDTH: f32 = 700.0;
/// Narrowest form the screens read well in.
const LEAST_FORM: f32 = 320.0;
const BACK_WIDTH: f32 = 160.0;
const PRIMARY_WIDTH: f32 = 260.0;

/// The UI size a menu screen can use in `window` physical pixels: the one
/// asked for, cut so the 514 px picture, the header and the footer fit.
pub(crate) fn fit_scale(window: Vec2, wanted: f32) -> f32 {
    let need_h = 2.0 * MARGIN + HEADER_HEIGHT + FOOTER_HEIGHT + PREVIEW;
    let need_w = 2.0 * MARGIN + PREVIEW + GAP + LEAST_FORM;
    wanted
        .min(window.y / need_h)
        .min(window.x / need_w)
        .max(0.25)
}

/// The least logical window the playing screen's bars, tray and hub are
/// laid out for: at a larger UI size than this the bars would take the map.
pub(crate) const PLAY_WIDTH: f32 = 1000.0;
pub(crate) const PLAY_HEIGHT: f32 = 600.0;

/// The UI size the playing screen can use in `window` physical pixels: the
/// one asked for, cut so the window is still `PLAY_WIDTH` by `PLAY_HEIGHT`
/// UI pixels. Never below 100%, so a small window is left as it is.
pub(crate) fn play_scale(window: Vec2, wanted: f32) -> f32 {
    wanted
        .min((window.y / PLAY_HEIGHT).max(1.0))
        .min((window.x / PLAY_WIDTH).max(1.0))
        .max(0.25)
}

/// Where each region of a menu screen sits, for the layout test.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Regions {
    pub(crate) title: Rect,
    pub(crate) preview: Option<Rect>,
    pub(crate) form: Rect,
    pub(crate) back: Rect,
    pub(crate) primary: Rect,
}

/// The regions of a window of `window` pixels, with or without a picture.
#[cfg(test)]
pub(crate) fn regions(window: Vec2, preview: bool) -> Regions {
    let inner = (window.x - 2.0 * MARGIN).max(0.0);
    let body_y = MARGIN + HEADER_HEIGHT;
    let body_h = (window.y - 2.0 * MARGIN - HEADER_HEIGHT - FOOTER_HEIGHT).max(0.0);
    let footer_y = window.y - MARGIN - FOOTER_HEIGHT;
    let (preview, form_x, form_w) = if preview {
        let side = PREVIEW.min(body_h).min(inner);
        let x = MARGIN + side + GAP;
        let rect = Rect {
            x: MARGIN,
            y: body_y,
            w: side,
            h: side,
        };
        let room = (window.x - MARGIN - x).max(0.0);
        (Some(rect), x, room.min(FORM_WIDTH))
    } else {
        (None, MARGIN, inner)
    };
    Regions {
        title: Rect {
            x: MARGIN,
            y: MARGIN,
            w: inner,
            h: HEADER_HEIGHT,
        },
        preview,
        form: Rect {
            x: form_x,
            y: body_y,
            w: form_w,
            h: body_h,
        },
        back: Rect {
            x: MARGIN,
            y: footer_y,
            w: BACK_WIDTH,
            h: FOOTER_HEIGHT,
        },
        primary: Rect {
            x: window.x - MARGIN - PRIMARY_WIDTH,
            y: footer_y,
            w: PRIMARY_WIDTH,
            h: FOOTER_HEIGHT,
        },
    }
}

/// The places a screen puts its parts in.
pub(crate) struct Slots {
    pub(crate) preview: Option<Entity>,
    pub(crate) form: Entity,
    /// Bottom left.
    pub(crate) back: Entity,
    /// Bottom right.
    pub(crate) primary: Entity,
}

/// Spawns the template for `screen`, with its camera, and returns the
/// empty slots.
pub(crate) fn spawn(
    commands: &mut Commands,
    screen: Screen,
    title: &str,
    title_px: f32,
    preview: bool,
) -> Slots {
    commands.spawn((Camera2d, DespawnOnExit(screen)));
    let header = commands
        .spawn(Node {
            height: Val::Px(HEADER_HEIGHT),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child(label(title, title_px))
        .id();
    let preview = preview.then(|| {
        commands
            .spawn(Node {
                width: Val::Px(PREVIEW),
                height: Val::Px(PREVIEW),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            })
            .id()
    });
    let form = commands
        .spawn(Node {
            flex_grow: 1.0,
            min_width: Val::Px(0.0),
            max_width: if preview.is_some() {
                Val::Px(FORM_WIDTH)
            } else {
                Val::Auto
            },
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.0),
            ..default()
        })
        .id();
    let mut parts = Vec::new();
    parts.extend(preview);
    parts.push(form);
    let body = commands
        .spawn(Node {
            flex_grow: 1.0,
            min_height: Val::Px(0.0),
            column_gap: Val::Px(GAP),
            ..default()
        })
        .add_children(&parts)
        .id();
    let slot = |commands: &mut Commands, width: f32, end: bool| {
        commands
            .spawn(Node {
                width: Val::Px(width),
                column_gap: Val::Px(8.0),
                justify_content: if end {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::FlexStart
                },
                ..default()
            })
            .id()
    };
    let back = slot(commands, BACK_WIDTH, false);
    let primary = slot(commands, PRIMARY_WIDTH, true);
    let footer = commands
        .spawn(Node {
            height: Val::Px(FOOTER_HEIGHT),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .add_children(&[back, primary])
        .id();
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                // A percentage grows with a form too long for the window.
                height: Val::Vh(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(MARGIN)),
                ..default()
            },
            DespawnOnExit(screen),
        ))
        .add_children(&[header, body, footer]);
    Slots {
        preview,
        form,
        back,
        primary,
    }
}

/// Words at `px` pixels.
pub(crate) fn label(words: impl Into<String>, px: f32) -> impl Bundle {
    (
        Text::new(words),
        TextFont {
            font_size: FontSize::Px(px),
            ..default()
        },
        TextColor(theme::TEXT),
    )
}

/// Body-size words.
pub(crate) fn text(words: impl Into<String>) -> impl Bundle {
    label(words, Size::Body.px())
}

/// Smaller, dim words, such as a caption.
pub(crate) fn caption(words: impl Into<String>) -> impl Bundle {
    (
        Text::new(words),
        TextFont {
            font_size: FontSize::Px(Size::Small.px()),
            ..default()
        },
        TextColor(theme::DIM),
    )
}

/// A button that does what `tag` says when the screen's click system sees
/// it pressed.
pub(crate) fn button(commands: &mut Commands, words: &str, tag: impl Component) -> Entity {
    sized_button(commands, words, tag, Size::Heading.px(), 12.0, 6.0)
}

/// The screen's main action: bigger, with an amber edge.
pub(crate) fn primary(commands: &mut Commands, words: &str, tag: impl Component) -> Entity {
    let id = sized_button(commands, words, tag, Size::Title.px(), 16.0, 9.0);
    commands.entity(id).insert((
        BorderColor::from(theme::WARN),
        Node {
            padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
            border: UiRect::all(Val::Px(2.0)),
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    id
}

fn sized_button(
    commands: &mut Commands,
    words: &str,
    tag: impl Component,
    px: f32,
    pad_x: f32,
    pad_y: f32,
) -> Entity {
    commands
        .spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(pad_x), Val::Px(pad_y)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            tag,
        ))
        .with_child(label(words, px))
        .id()
}

/// One cell of a grid: words cut to `width` pixels.
pub(crate) fn grid_cell(commands: &mut Commands, words: &str, width: f32, color: Color) -> Entity {
    commands
        .spawn(Node {
            width: Val::Px(width),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_child((
            Text::new(words),
            TextFont {
                font_size: FontSize::Px(Size::Body.px()),
                ..default()
            },
            TextColor(color),
        ))
        .id()
}

/// One grid row: a cell a column. `tag` makes the whole row a button.
pub(crate) fn grid_row(
    commands: &mut Commands,
    widths: &[f32],
    cells: &[String],
    color: Color,
) -> Entity {
    let cells: Vec<Entity> = widths
        .iter()
        .zip(cells)
        .map(|(&w, words)| grid_cell(commands, words, w, color))
        .collect();
    commands
        .spawn(Node {
            padding: UiRect::axes(Val::Px(theme::PAD_X), Val::Px(theme::PAD_Y)),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_children(&cells)
        .id()
}

/// Makes a row a button.
pub(crate) fn clickable(commands: &mut Commands, row: Entity, tag: impl Component) {
    commands.entity(row).insert((
        Hovered::default(),
        BackgroundColor(button_color(false, false)),
        tag,
    ));
}

/// A name over a row of buttons.
pub(crate) fn row(commands: &mut Commands, words: &str, buttons: Vec<Entity>) -> Entity {
    let line = commands
        .spawn(Node {
            column_gap: Val::Px(6.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .add_children(&buttons)
        .id();
    let name = commands.spawn(label(words, Size::Heading.px())).id();
    column(commands, 6.0, &[name, line])
}

pub(crate) fn column(commands: &mut Commands, gap: f32, children: &[Entity]) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(gap),
            ..default()
        })
        .add_children(children)
        .id()
}

/// Children side by side, centred up and down.
pub(crate) fn line(commands: &mut Commands, gap: f32, children: &[Entity]) -> Entity {
    commands
        .spawn(Node {
            column_gap: Val::Px(gap),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_children(children)
        .id()
}

/// Puts `children` in a slot or pane.
pub(crate) fn fill(commands: &mut Commands, slot: Entity, children: &[Entity]) {
    commands.entity(slot).add_children(children);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_left_of_the_form_and_no_region_overlaps_another() {
        let windows = [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)];
        for ((w, h), percent) in windows
            .into_iter()
            .flat_map(|w| [100.0, 125.0, 150.0].map(|p| (w, p)))
        {
            let physical = Vec2::new(w, h);
            let window = physical / fit_scale(physical, percent / 100.0);
            for with_picture in [true, false] {
                let r = regions(window, with_picture);
                if let Some(p) = r.preview {
                    assert_eq!(
                        p.w, PREVIEW,
                        "the picture keeps its size at {percent}% in {physical}"
                    );
                }
                let mut all = vec![r.title, r.form, r.back, r.primary];
                if let Some(p) = r.preview {
                    assert!(p.right() <= r.form.x, "picture sits left of the form");
                    all.push(p);
                }
                for (i, a) in all.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.right() <= window.x, "{a:?} fits {window}");
                    assert!(a.y >= 0.0 && a.bottom() <= window.y, "{a:?} fits {window}");
                    for b in &all[i + 1..] {
                        assert!(!a.overlaps(b), "{a:?} overlaps {b:?} at {window}");
                    }
                }
                assert!(
                    r.back.x < r.primary.x,
                    "Back bottom left, action bottom right"
                );
            }
        }
    }
}
