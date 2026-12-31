//! The page window: a bench, room or machine clicked on the map opens its
//! page in a window of its own, over the map and outside the layout grid.
//! Drag it by its title bar; it keeps its place for the next page.

use super::{Block, Page, render, theme};
use crate::*;
use bevy::picking::hover::Hovered;

/// Width of the window, and the height of its title bar.
pub(crate) const WIDTH: f32 = 420.0;
pub(crate) const TITLE_HEIGHT: f32 = 30.0;
/// Smallest the page list is cut to, however little room is left.
const LEAST_LIST: f32 = 60.0;

#[derive(Component)]
pub(crate) struct FloatWindow;
/// The title bar, which is the handle.
#[derive(Component)]
pub(crate) struct FloatBar;
#[derive(Component)]
pub(crate) struct FloatTitle;
#[derive(Component)]
pub(crate) struct FloatClose;
#[derive(Component)]
pub(crate) struct FloatList;

/// Where the window's top left corner is, in UI pixels, kept between pages.
#[derive(Resource, Default, Debug)]
pub(crate) struct FloatPos {
    /// None until the window is first moved: it opens at the default spot.
    pub(crate) at: Option<Vec2>,
    /// Where in the window the title bar was grabbed, while it is held.
    grab: Option<Vec2>,
}

/// The window's width: the usual one, less than that in a small window.
pub(crate) fn width(layout: &ui::shell::Layout) -> f32 {
    WIDTH.min((layout.window.x - 2.0 * ui::shell::MARGIN).max(0.0))
}

/// Where it first opens: left of the right column, below the top bar.
pub(crate) fn default_pos(layout: &ui::shell::Layout) -> Vec2 {
    let x = layout.column().x - ui::shell::MARGIN - width(layout);
    clamp(
        Vec2::new(x, layout.top.bottom() + ui::shell::MARGIN),
        layout,
    )
}

/// Keeps the title bar whole and in view: inside the window sideways, and
/// between the top bar and the dock.
pub(crate) fn clamp(at: Vec2, layout: &ui::shell::Layout) -> Vec2 {
    let top = layout.top.bottom();
    let most_y = (layout.dock.y - TITLE_HEIGHT).max(top);
    let most_x = (layout.window.x - width(layout)).max(0.0);
    Vec2::new(at.x.clamp(0.0, most_x), at.y.clamp(top, most_y))
}

/// The corner after the pointer moved while holding the bar at `grab`.
pub(crate) fn dragged(pointer: Vec2, grab: Vec2, layout: &ui::shell::Layout) -> Vec2 {
    clamp(pointer - grab, layout)
}

/// What the window draws for what is open on the map, with the title cut
/// off the body: the title bar says it.
pub(crate) fn page(sim: &Sim, view: &View) -> Option<(String, Vec<Block>)> {
    let site = view.site_page?;
    let mut blocks = pages::drawn_page(&sim.world, view, site).blocks;
    let title = match blocks.first() {
        Some(Block::Header(cell)) => cell.label.clone(),
        _ => return None,
    };
    blocks.remove(0);
    Some((title, blocks))
}

/// The room a page has across: the window less its padding and scroll track.
pub(crate) fn room(layout: &ui::shell::Layout) -> f32 {
    (width(layout) - 2.0 * ui::shell::CARD_PAD - ui::shell::LIST_TRACK).max(0.0)
}

pub(crate) fn spawn(commands: &mut Commands) {
    let lists = scroll::spawn(
        commands,
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(ui::shell::CARD_PAD)),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        },
        Val::Vh(70.0),
        FloatList,
    );
    let title = commands
        .spawn((
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.9, 0.55)),
            TextLayout::no_wrap(),
            FloatTitle,
        ))
        .id();
    let close = commands
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(theme::PAD_X), Val::Px(theme::PAD_Y)),
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            Hovered::default(),
            UiButton(Action::Back),
            FloatClose,
        ))
        .with_child((
            Text::new("x"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
        ))
        .id();
    let bar = commands
        .spawn((
            Node {
                height: Val::Px(TITLE_HEIGHT),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::horizontal(Val::Px(ui::shell::CARD_PAD)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(34, 34, 44)),
            Hovered::default(),
            FloatBar,
        ))
        .add_children(&[title, close])
        .id();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(4),
            Hovered::default(),
            FloatWindow,
        ))
        .add_children(&[bar, lists.wrapper]);
}

/// Shows the window while a page is open, puts it where it was left, and
/// draws the page into it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn panel(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    layout: Res<ui::shell::Layout>,
    pos: Res<FloatPos>,
    mut shown: Local<(render::Shown, Option<String>)>,
    mut window: Query<&mut Node, With<FloatWindow>>,
    mut title: Query<&mut Text, With<FloatTitle>>,
    mut list: Query<
        (Entity, &mut Node, &mut scroll::Scroll),
        (With<FloatList>, Without<FloatWindow>),
    >,
) {
    let (Ok(mut node), Ok((entity, mut list_node, mut bar)), Ok(mut title)) =
        (window.single_mut(), list.single_mut(), title.single_mut())
    else {
        return;
    };
    let open = page(&sim, &view);
    let display = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let Some((name, blocks)) = open else {
        return;
    };
    let at = clamp(pos.at.unwrap_or_else(|| default_pos(&layout)), &layout);
    let (left, top, wide) = (Val::Px(at.x), Val::Px(at.y), Val::Px(width(&layout)));
    if node.left != left || node.top != top || node.width != wide {
        node.left = left;
        node.top = top;
        node.width = wide;
    }
    let below = layout.dock.y - ui::shell::MARGIN - at.y - TITLE_HEIGHT - 2.0 * ui::shell::CARD_PAD;
    let tall = Val::Px(below.max(LEAST_LIST).floor());
    if list_node.max_height != tall {
        list_node.max_height = tall;
    }
    if title.0 != name {
        title.0.clone_from(&name);
    }
    let key = format!("{name:?}{:?}{:?}", view.card_tab, view.shop_tab);
    if shown.1.as_ref() != Some(&key) {
        bar.bar.move_to(0.0);
    }
    let lines = Page { blocks }.lines_in(room(&layout));
    render::sync(&mut commands, entity, &mut shown.0, lines, false, None);
    shown.1 = Some(key);
}

/// Moves the window while its title bar is held.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drag(
    mouse: Res<ButtonInput<MouseButton>>,
    pointer: Res<scroll::Pointer>,
    layout: Res<ui::shell::Layout>,
    mut pos: ResMut<FloatPos>,
    bar: Query<(&Hovered, &ComputedNode), With<FloatBar>>,
    close: Query<&Hovered, With<FloatClose>>,
) {
    let (Ok((hovered, node)), Some(point)) = (bar.single(), pointer.0) else {
        pos.grab = None;
        return;
    };
    let point = point * node.inverse_scale_factor();
    let current = clamp(pos.at.unwrap_or_else(|| default_pos(&layout)), &layout);
    if mouse.just_pressed(MouseButton::Left) && hovered.get() && !close.iter().any(|c| c.get()) {
        pos.grab = Some(point - current);
    }
    if let Some(grab) = pos.grab {
        if mouse.pressed(MouseButton::Left) {
            pos.at = Some(dragged(point, grab, &layout));
        } else {
            pos.grab = None;
        }
    }
}

/// Keeps the map from taking a click or wheel that lands on the window,
/// or on the frame of the hub's panel or the inspector's.
#[allow(clippy::type_complexity)]
pub(crate) fn block_map(
    pos: Res<FloatPos>,
    window: Query<
        &Hovered,
        Or<(
            With<FloatWindow>,
            With<crate::SidePanel>,
            With<crate::CardPanel>,
        )>,
    >,
    mut view: ResMut<View>,
) {
    if pos.grab.is_some() || window.iter().any(|w| w.get()) {
        view.pointer_on_ui = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::shell::Layout;

    const SIZES: [(f32, f32); 3] = [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)];

    fn layouts() -> Vec<Layout> {
        let mut all = Vec::new();
        for (w, h) in SIZES {
            for percent in [100.0, 125.0, 150.0] {
                for dock in [60.0, 140.0, 240.0] {
                    let size = Vec2::new(w, h) / (percent / 100.0);
                    all.push(Layout::compute(size, 44.0, dock));
                }
            }
        }
        all
    }

    #[test]
    fn it_opens_left_of_the_right_column_below_the_top_bar() {
        for l in layouts() {
            let at = default_pos(&l);
            assert_eq!(at.y, l.top.bottom() + ui::shell::MARGIN);
            assert!(at.x + width(&l) <= l.column().x, "{l:?}");
        }
    }

    #[test]
    fn dragging_never_loses_the_title_bar() {
        for l in layouts() {
            let w = width(&l);
            for far in [-5000.0, 0.0, 300.0, 5000.0] {
                for other in [-5000.0, 0.0, 300.0, 5000.0] {
                    let at = dragged(Vec2::new(far, other), Vec2::new(10.0, 5.0), &l);
                    assert!(at.x >= 0.0 && at.x + w <= l.window.x + 0.01, "{l:?} {at}");
                    assert!(at.y >= l.top.bottom(), "under the top bar: {l:?} {at}");
                    assert!(
                        at.y + TITLE_HEIGHT <= l.dock.y + 0.01,
                        "under the dock: {l:?} {at}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_drag_follows_the_pointer_by_the_grab_point() {
        let l = Layout::default();
        let at = dragged(Vec2::new(500.0, 300.0), Vec2::new(40.0, 10.0), &l);
        assert_eq!(at, Vec2::new(460.0, 290.0));
    }

    #[test]
    fn a_window_smaller_than_the_width_still_fits() {
        let l = Layout::compute(Vec2::new(300.0, 400.0), 44.0, 44.0);
        assert!(width(&l) <= 300.0);
        let at = clamp(Vec2::new(900.0, 900.0), &l);
        assert!(at.x >= 0.0 && at.x + width(&l) <= 300.0);
    }

    fn rig(held: bool, on_bar: bool) -> App {
        let mut app = App::new();
        let mut mouse = ButtonInput::<MouseButton>::default();
        if held {
            mouse.press(MouseButton::Left);
        }
        app.insert_resource(mouse)
            .init_resource::<FloatPos>()
            .insert_resource(Layout::default())
            .insert_resource(scroll::Pointer(Some(Vec2::new(900.0, 100.0))))
            .add_systems(Update, drag);
        app.world_mut().spawn((
            FloatBar,
            Hovered(on_bar),
            ComputedNode {
                inverse_scale_factor: 1.0,
                ..default()
            },
        ));
        app
    }

    fn point_at(app: &mut App, at: Vec2) {
        app.world_mut().resource_mut::<scroll::Pointer>().0 = Some(at);
    }

    #[test]
    fn holding_the_bar_moves_the_window_and_the_place_is_kept_after_the_release() {
        let mut app = rig(true, true);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);
        let start = default_pos(&Layout::default());
        point_at(&mut app, Vec2::new(900.0, 100.0) + Vec2::new(-200.0, 60.0));
        app.update();
        let moved = app.world().resource::<FloatPos>().at.unwrap();
        assert_eq!(moved, start + Vec2::new(-200.0, 60.0));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        point_at(&mut app, Vec2::new(0.0, 0.0));
        app.update();
        assert_eq!(app.world().resource::<FloatPos>().at, Some(moved));
        assert!(app.world().resource::<FloatPos>().grab.is_none());
    }

    #[test]
    fn a_press_off_the_bar_does_not_move_the_window() {
        let mut app = rig(true, false);
        app.update();
        point_at(&mut app, Vec2::new(10.0, 300.0));
        app.update();
        assert_eq!(app.world().resource::<FloatPos>().at, None);
    }

    #[test]
    fn a_held_bar_cannot_be_dragged_under_the_dock() {
        let mut app = rig(true, true);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);
        point_at(&mut app, Vec2::new(900.0, 5000.0));
        app.update();
        let l = Layout::default();
        let at = app.world().resource::<FloatPos>().at.unwrap();
        assert_eq!(at.y, l.dock.y - TITLE_HEIGHT);
    }

    #[test]
    fn a_click_on_the_window_does_not_reach_the_map() {
        for (hovered, blocked) in [(true, true), (false, false)] {
            let mut app = App::new();
            app.init_resource::<FloatPos>()
                .insert_resource(crate::tests::test_view())
                .add_systems(Update, block_map);
            app.world_mut().spawn((FloatWindow, Hovered(hovered)));
            app.update();
            assert_eq!(
                app.world().resource::<View>().pointer_on_ui,
                blocked,
                "hovered {hovered}"
            );
        }
    }
}
