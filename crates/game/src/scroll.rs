//! The shared scrollbar: a track and a thumb beside any list that can be
//! longer than its box (see 16, "Lists"). The thumb is as long as the part
//! of the list in view; dragging it, clicking the track (a page at a time),
//! the mouse wheel and a trackpad all move the list. It is hidden when
//! everything fits.
//!
//! `Bar` is the plain arithmetic, tested without a window. A list is a
//! viewport node with a `Scroll` on it, made by `spawn`; most lists are
//! measured in pixels and clip their children. A list that draws only a
//! window of its rows (the history) says its length in rows instead and
//! reads the offset back, see `reconcile`.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub const TRACK_WIDTH: f32 = 12.0;
/// A thumb never gets shorter than this, so it can always be grabbed.
const MIN_THUMB: f32 = 20.0;
/// Pixels one notch of a wheel moves a list.
const NOTCH_PX: f32 = 60.0;
/// A list that is this much too long for its box still counts as fitting;
/// layout rounds sizes.
const SLACK: f32 = 1.0;

/// Which end of a list a click on the track is nearer, and how far along
/// the list the thumb is, all in the list's own units (pixels or rows).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub total: f32,
    pub visible: f32,
    pub offset: f32,
    /// Units one wheel notch moves.
    pub notch: f32,
    /// Units one pixel of a trackpad moves.
    pub per_pixel: f32,
    /// How much too long a list can be and still count as fitting.
    slack: f32,
    /// Where on the thumb it is held, while it is being dragged.
    grab: Option<f32>,
}

impl Bar {
    pub fn pixels() -> Bar {
        Bar {
            total: 0.0,
            visible: 0.0,
            offset: 0.0,
            notch: NOTCH_PX,
            per_pixel: 1.0,
            slack: SLACK,
            grab: None,
        }
    }

    /// A list measured in rows, `row_px` tall on screen, that moves
    /// `notch` rows to a wheel notch.
    pub fn rows(notch: f32, row_px: f32) -> Bar {
        Bar {
            notch,
            per_pixel: 1.0 / row_px,
            slack: 0.0,
            ..Bar::pixels()
        }
    }

    pub fn fits(&self) -> bool {
        self.total <= self.visible + self.slack
    }

    /// The furthest the list can be moved.
    pub fn most(&self) -> f32 {
        if self.fits() {
            0.0
        } else {
            self.total - self.visible
        }
    }

    pub fn set_size(&mut self, total: f32, visible: f32) {
        self.total = total;
        self.visible = visible;
        self.move_to(self.offset);
    }

    pub fn move_to(&mut self, offset: f32) {
        self.offset = offset.clamp(0.0, self.most());
    }

    pub fn dragging(&self) -> bool {
        self.grab.is_some()
    }

    /// Where the thumb starts and how long it is on a track `track` long,
    /// or none when the list fits and there is nothing to show.
    pub fn thumb(&self, track: f32) -> Option<(f32, f32)> {
        if self.fits() || track <= 0.0 {
            return None;
        }
        let len = (track * self.visible / self.total)
            .max(MIN_THUMB)
            .min(track);
        let start = (track - len) * self.offset / self.most();
        Some((start, len))
    }

    /// A press `at` along a track `track` long: on the thumb it takes hold
    /// of it, above or below it moves a page. Whether the bar took it.
    pub fn press(&mut self, track: f32, at: f32) -> bool {
        let Some((start, len)) = self.thumb(track) else {
            return false;
        };
        if at >= start && at <= start + len {
            self.grab = Some(at - start);
        } else if at < start {
            self.move_to(self.offset - self.visible);
        } else {
            self.move_to(self.offset + self.visible);
        }
        true
    }

    /// The pointer moved to `at` along the track while the thumb is held.
    pub fn drag(&mut self, track: f32, at: f32) {
        let (Some(grab), Some((_, len))) = (self.grab, self.thumb(track)) else {
            return;
        };
        let room = track - len;
        if room > 0.0 {
            self.move_to((at - grab) / room * self.most());
        }
    }

    pub fn release(&mut self) {
        self.grab = None;
    }

    /// The wheel or a trackpad. Positive is up, as the mouse reports it.
    pub fn wheel(&mut self, up: f32, unit: MouseScrollUnit) {
        let per = match unit {
            MouseScrollUnit::Line => self.notch,
            MouseScrollUnit::Pixel => self.per_pixel,
        };
        self.move_to(self.offset - up * per);
    }

    /// The offset as a whole row, for lists drawn a row at a time.
    pub fn row(&self) -> usize {
        self.offset.round() as usize
    }
}

/// Which side of a two-way link moved since the last look: a list that
/// keeps its own place (the history) and its bar. The bar wins, as the
/// pointer moved it this frame; otherwise the list does. Returns the row
/// both now stand at.
pub fn reconcile(bar_row: usize, list_row: usize, last: usize) -> usize {
    if bar_row != last { bar_row } else { list_row }
}

#[derive(Component)]
#[require(Hovered, ScrollPosition)]
pub struct Scroll {
    pub bar: Bar,
    /// Whether the size comes from the laid-out node (pixels). A list
    /// that draws a window of rows sets its own size instead.
    pub measured: bool,
}

impl Scroll {
    pub fn pixels() -> Scroll {
        Scroll {
            bar: Bar::pixels(),
            measured: true,
        }
    }

    pub fn rows(bar: Bar) -> Scroll {
        Scroll {
            bar,
            measured: false,
        }
    }
}

#[derive(Component)]
#[require(Hovered)]
pub struct Track {
    viewport: Entity,
}

#[derive(Component)]
struct Thumb;

/// Whether the pointer is over a scrolling list or its track this frame,
/// so the map under it does not take the click or the wheel.
#[derive(Resource, Default)]
pub struct OnScroll(pub bool);

/// Where the pointer is, in physical pixels of the primary window.
#[derive(Resource, Default)]
pub struct Pointer(pub Option<Vec2>);

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScrollSet;

pub struct Lists {
    /// The box the list and its track sit in; put this where the list goes.
    pub wrapper: Entity,
    /// The node the list's children go under.
    pub viewport: Entity,
}

/// A list box: the viewport, clipped to `max_height` and scrolling, with a
/// track beside it. `wrapper` is the outer node's layout (its position,
/// background and the like); `viewport` is the list's own.
pub fn spawn(
    commands: &mut Commands,
    mut wrapper: Node,
    mut viewport: Node,
    max_height: Val,
    extra: impl Bundle,
) -> Lists {
    wrapper.flex_direction = FlexDirection::Row;
    viewport.overflow = Overflow::scroll_y();
    viewport.max_height = max_height;
    viewport.flex_grow = 1.0;
    let viewport = commands.spawn((viewport, Scroll::pixels(), extra)).id();
    let track = commands
        .spawn((
            Node {
                width: Val::Px(TRACK_WIDTH),
                margin: UiRect::left(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(TRACK),
            Track { viewport },
        ))
        .with_child((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                ..default()
            },
            BackgroundColor(THUMB),
            Thumb,
        ))
        .id();
    let wrapper = commands
        .spawn(wrapper)
        .add_children(&[viewport, track])
        .id();
    Lists { wrapper, viewport }
}

const TRACK: Color = Color::srgb_u8(24, 24, 30);
const THUMB: Color = Color::srgb_u8(90, 90, 105);
const THUMB_HELD: Color = Color::srgb_u8(150, 110, 40);

pub fn plugin(app: &mut App) {
    app.init_resource::<OnScroll>()
        .init_resource::<Pointer>()
        .add_systems(
            Update,
            (find_pointer, measure, input, apply, show_tracks)
                .chain()
                .in_set(ScrollSet),
        );
}

fn find_pointer(window: Query<&Window, With<PrimaryWindow>>, mut pointer: ResMut<Pointer>) {
    pointer.0 = window
        .single()
        .ok()
        .and_then(|w| Some(w.cursor_position()? * w.scale_factor()));
}

/// Takes a measured list's sizes from where layout put it.
fn measure(mut lists: Query<(&mut Scroll, &ComputedNode)>) {
    for (mut scroll, node) in &mut lists {
        if scroll.measured {
            let inverse = node.inverse_scale_factor();
            scroll
                .bar
                .set_size(node.content_size().y * inverse, node.size().y * inverse);
        }
    }
}

/// How far along a track a physical point is, and how long the track is,
/// in logical pixels.
fn along(node: &ComputedNode, at: &UiGlobalTransform, point: Vec2) -> Option<(f32, f32)> {
    let local = at.try_inverse()?.transform_point2(point);
    let inverse = node.inverse_scale_factor();
    Some((
        (local.y + node.size().y / 2.0) * inverse,
        node.size().y * inverse,
    ))
}

fn input(
    pointer: Res<Pointer>,
    mouse: Res<ButtonInput<MouseButton>>,
    wheel: Res<AccumulatedMouseScroll>,
    mut lists: Query<(&mut Scroll, &Hovered)>,
    tracks: Query<(&Track, &Hovered, &ComputedNode, &UiGlobalTransform)>,
    mut on: ResMut<OnScroll>,
) {
    on.0 = false;
    for (track, hovered, node, at) in &tracks {
        let Ok((mut scroll, list_hover)) = lists.get_mut(track.viewport) else {
            continue;
        };
        let bar = &mut scroll.bar;
        let point = pointer.0.and_then(|p| along(node, at, p));
        if hovered.get() && !bar.fits() {
            on.0 = true;
            if let (true, Some((x, len))) = (mouse.just_pressed(MouseButton::Left), point) {
                bar.press(len, x);
            }
        }
        if bar.dragging() {
            on.0 = true;
            match (mouse.pressed(MouseButton::Left), point) {
                (true, Some((x, len))) => bar.drag(len, x),
                _ => bar.release(),
            }
        }
        if wheel.delta.y != 0.0 && (hovered.get() || list_hover.get()) && !bar.fits() {
            bar.wheel(wheel.delta.y, wheel.unit);
        }
    }
    for (_, hovered) in &lists {
        on.0 |= hovered.get();
    }
}

/// Puts a measured list where its bar says.
fn apply(mut lists: Query<(&Scroll, &mut ScrollPosition)>) {
    for (scroll, mut position) in &mut lists {
        if scroll.measured && position.0.y != scroll.bar.offset {
            position.0.y = scroll.bar.offset;
        }
    }
}

fn show_tracks(
    lists: Query<(&Scroll, &ComputedNode)>,
    mut tracks: Query<(&Track, &Children, &mut Node), Without<Thumb>>,
    mut thumbs: Query<(&mut Node, &mut BackgroundColor), With<Thumb>>,
) {
    for (track, children, mut node) in &mut tracks {
        let Ok((scroll, computed)) = lists.get(track.viewport) else {
            continue;
        };
        let bar = &scroll.bar;
        let display = if bar.fits() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        // The track is as tall as its list, and has no size while hidden.
        let length = computed.size().y * computed.inverse_scale_factor();
        let Some((start, len)) = bar.thumb(length) else {
            continue;
        };
        for &child in children {
            let Ok((mut thumb, mut color)) = thumbs.get_mut(child) else {
                continue;
            };
            let (top, height) = (Val::Px(start), Val::Px(len));
            if thumb.top != top || thumb.height != height {
                thumb.top = top;
                thumb.height = height;
            }
            let now = BackgroundColor(if bar.dragging() { THUMB_HELD } else { THUMB });
            if *color != now {
                *color = now;
            }
        }
    }
}

/// Every list is made by `spawn`: a scrolling viewport and a track that
/// points back at it.
#[cfg(test)]
pub fn assert_has_bar(world: &mut World, list: Entity) {
    assert!(world.get::<Scroll>(list).is_some(), "no scroll on the list");
    let mut tracks = world.query::<&Track>();
    assert!(
        tracks.iter(world).any(|t| t.viewport == list),
        "no track beside the list"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Affine2;

    fn bar(total: f32, visible: f32) -> Bar {
        let mut b = Bar::pixels();
        b.set_size(total, visible);
        b
    }

    #[test]
    fn the_thumb_is_as_long_as_the_part_in_view_and_sits_where_the_list_is() {
        let mut b = bar(400.0, 100.0);
        assert_eq!(b.thumb(200.0), Some((0.0, 50.0)));
        b.move_to(150.0);
        assert_eq!(b.thumb(200.0), Some((75.0, 50.0)));
        b.move_to(300.0);
        assert_eq!(
            b.thumb(200.0),
            Some((150.0, 50.0)),
            "ends at the track's end"
        );
        let long = bar(100_000.0, 100.0);
        assert_eq!(
            long.thumb(200.0).unwrap().1,
            MIN_THUMB,
            "never too small to grab"
        );
    }

    #[test]
    fn the_bar_is_hidden_when_everything_fits() {
        assert_eq!(bar(100.0, 100.0).thumb(200.0), None);
        assert_eq!(bar(100.5, 100.0).thumb(200.0), None, "layout rounding");
        assert_eq!(bar(50.0, 100.0).thumb(200.0), None);
        let mut b = bar(100.0, 100.0);
        assert!(!b.press(200.0, 10.0), "nothing to press");
        let mut rows = Bar::rows(3.0, 20.0);
        rows.set_size(14.0, 14.0);
        assert!(rows.fits(), "exactly a page fits");
        rows.set_size(15.0, 14.0);
        assert!(!rows.fits(), "one row too many is still scrollable");
    }

    #[test]
    fn clicking_the_track_moves_a_page_and_stays_inside() {
        let mut b = bar(400.0, 100.0);
        assert!(b.press(200.0, 150.0));
        assert_eq!(b.offset, 100.0, "a page down");
        assert!(!b.dragging(), "a track click is not a grab");
        b.press(200.0, 190.0);
        assert_eq!(b.offset, 200.0);
        b.press(200.0, 199.0);
        b.press(200.0, 199.0);
        assert_eq!(b.offset, 300.0, "no further than the end");
        b.press(200.0, 0.0);
        assert_eq!(b.offset, 200.0, "a page up");
        let mut top = bar(400.0, 100.0);
        top.press(200.0, 190.0);
        top.move_to(0.0);
        top.press(200.0, 100.0);
        top.move_to(-50.0);
        assert_eq!(top.offset, 0.0, "no earlier than the start");
    }

    #[test]
    fn dragging_the_thumb_follows_the_pointer_and_is_clamped() {
        let mut b = bar(400.0, 100.0);
        assert!(b.press(200.0, 10.0), "on the thumb");
        assert!(b.dragging());
        assert_eq!(b.offset, 0.0);
        b.drag(200.0, 85.0);
        assert_eq!(b.offset, 150.0, "75 of the 150 the thumb can go");
        b.drag(200.0, 5_000.0);
        assert_eq!(b.offset, 300.0);
        b.drag(200.0, -5_000.0);
        assert_eq!(b.offset, 0.0);
        b.release();
        b.drag(200.0, 100.0);
        assert_eq!(b.offset, 0.0, "a released thumb does not follow");
    }

    #[test]
    fn the_wheel_moves_a_notch_and_a_trackpad_moves_pixels() {
        let mut b = bar(1000.0, 100.0);
        b.wheel(-1.0, MouseScrollUnit::Line);
        assert_eq!(b.offset, NOTCH_PX, "down a notch");
        b.wheel(-10.0, MouseScrollUnit::Pixel);
        assert_eq!(b.offset, NOTCH_PX + 10.0);
        b.wheel(1.0, MouseScrollUnit::Line);
        b.wheel(1.0, MouseScrollUnit::Line);
        assert_eq!(b.offset, 0.0, "clamped at the top");
        let mut rows = Bar::rows(3.0, 20.0);
        rows.set_size(100.0, 14.0);
        rows.wheel(-1.0, MouseScrollUnit::Line);
        assert_eq!(rows.row(), 3);
        rows.wheel(-40.0, MouseScrollUnit::Pixel);
        assert_eq!(rows.row(), 5, "40 pixels is two rows");
    }

    #[test]
    fn a_list_that_shrinks_pulls_the_offset_back() {
        let mut b = bar(400.0, 100.0);
        b.move_to(300.0);
        b.set_size(150.0, 100.0);
        assert_eq!(b.offset, 50.0);
        b.set_size(80.0, 100.0);
        assert_eq!(b.offset, 0.0);
    }

    #[test]
    fn the_bar_wins_a_disagreement_only_if_it_moved() {
        assert_eq!(reconcile(5, 0, 0), 5, "dragged");
        assert_eq!(reconcile(0, 14, 0), 14, "a button moved the list");
        assert_eq!(reconcile(7, 7, 7), 7);
    }

    /// A window-less app with one list 100 tall holding 400, and its track.
    fn rig() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<OnScroll>()
            .init_resource::<Pointer>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_systems(Update, (input, apply, show_tracks).chain());
        let node = |height: f32| ComputedNode {
            size: Vec2::new(12.0, height),
            content_size: Vec2::new(12.0, 400.0),
            inverse_scale_factor: 1.0,
            ..default()
        };
        let mut scroll = Scroll::pixels();
        scroll.bar.set_size(400.0, 100.0);
        let list = app
            .world_mut()
            .spawn((scroll, node(100.0), Hovered(false)))
            .id();
        let track = app
            .world_mut()
            .spawn((
                Track { viewport: list },
                node(100.0),
                UiGlobalTransform::from(Affine2::from_translation(Vec2::new(300.0, 150.0))),
                Hovered(false),
                Node::default(),
            ))
            .id();
        app.world_mut().spawn((
            Thumb,
            Node::default(),
            BackgroundColor(THUMB),
            ChildOf(track),
        ));
        (app, list, track)
    }

    fn offset(app: &App, list: Entity) -> f32 {
        app.world().get::<Scroll>(list).unwrap().bar.offset
    }

    fn hover(app: &mut App, entity: Entity, on: bool) {
        app.world_mut().entity_mut(entity).insert(Hovered(on));
    }

    #[test]
    fn clicking_and_dragging_the_track_and_the_wheel_move_the_list() {
        let (mut app, list, track) = rig();
        hover(&mut app, track, true);
        app.world_mut().resource_mut::<Pointer>().0 = Some(Vec2::new(300.0, 195.0));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(
            offset(&app, list),
            100.0,
            "a click below the thumb pages down"
        );
        assert!(
            app.world().resource::<OnScroll>().0,
            "the map is not clicked through"
        );
        assert_eq!(
            app.world().get::<ScrollPosition>(list).unwrap().0.y,
            100.0,
            "the viewport follows its bar"
        );
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut().resource_mut::<Pointer>().0 = Some(Vec2::new(300.0, 108.0));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.update();
        assert_eq!(offset(&app, list), 100.0, "released, so nothing is held");
        let mut wheel = app.world_mut().resource_mut::<AccumulatedMouseScroll>();
        wheel.unit = MouseScrollUnit::Line;
        wheel.delta = Vec2::new(0.0, 1.0);
        hover(&mut app, track, false);
        app.update();
        assert_eq!(
            offset(&app, list),
            100.0,
            "the wheel only works over the list"
        );
        hover(&mut app, list, true);
        app.update();
        assert_eq!(offset(&app, list), 40.0, "up a notch");
    }

    #[test]
    fn holding_the_thumb_follows_the_pointer_off_the_track() {
        let (mut app, list, track) = rig();
        hover(&mut app, track, true);
        app.world_mut().resource_mut::<Pointer>().0 = Some(Vec2::new(300.0, 105.0));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(app.world().get::<Scroll>(list).unwrap().bar.dragging());
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        hover(&mut app, track, false);
        app.world_mut().resource_mut::<Pointer>().0 = Some(Vec2::new(900.0, 145.0));
        app.update();
        assert!(
            (offset(&app, list) - 160.0).abs() < 0.01,
            "40 of the 75 the thumb can go, of 300: {}",
            offset(&app, list)
        );
        assert!(app.world().resource::<OnScroll>().0);
    }

    #[test]
    fn the_track_shows_only_a_list_that_overflows() {
        let (mut app, list, track) = rig();
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::Flex
        );
        let thumb = app.world().get::<Children>(track).unwrap()[0];
        assert_eq!(
            app.world().get::<Node>(thumb).unwrap().height,
            Val::Px(25.0)
        );
        app.world_mut()
            .get_mut::<Scroll>(list)
            .unwrap()
            .bar
            .set_size(90.0, 100.0);
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::None
        );
    }

    #[test]
    fn spawn_gives_a_clipped_list_with_a_track() {
        let mut world = World::new();
        let mut commands = world.commands();
        let made = spawn(
            &mut commands,
            Node::default(),
            Node::default(),
            Val::Px(50.0),
            (),
        );
        world.flush();
        assert_has_bar(&mut world, made.viewport);
        let node = world.get::<Node>(made.viewport).unwrap();
        assert_eq!(node.overflow, Overflow::scroll_y());
        assert_eq!(node.max_height, Val::Px(50.0));
        assert_eq!(world.get::<Children>(made.wrapper).unwrap().len(), 2);
    }
}
