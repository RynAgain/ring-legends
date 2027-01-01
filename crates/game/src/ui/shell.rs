//! Where the in-play chrome sits. One `Layout` says every region of the
//! window, computed from the window size, the UI size and how tall the two
//! bars came out, so no two regions overlap. The systems here read the
//! bars' measured heights and place the panels in their regions.

use crate::*;

/// Gap between regions and the window edge.
pub(crate) const MARGIN: f32 = 8.0;
/// Widest the hub panel and the right column grow.
pub(crate) const HUB_WIDTH: f32 = 520.0;
pub(crate) const COLUMN_WIDTH: f32 = 380.0;
/// Widest the arena's tools grow.
const ARENA_WIDTH: f32 = 320.0;
/// The share of the right column the alerts may take, the rest being the inspector's.
const ALERTS_SHARE: f32 = 0.4;
/// Share of the room beside the map the hub and the column may each take.
const HUB_SHARE: f32 = 0.42;
const COLUMN_SHARE: f32 = 0.38;
/// Width of the level strip at the left edge of the map.
pub(crate) const STRIP_WIDTH: f32 = 28.0;
/// The box about the pointer: widest, and tall enough for four lines.
pub(crate) const HOVER_WIDTH: f32 = 460.0;
pub(crate) const HOVER_HEIGHT: f32 = 84.0;
/// The combat log above the hover box: its button and a few blows.
pub(crate) const LOG_HEIGHT: f32 = 100.0;
/// Room the combat log's button and frame take above and below its lines.
const LOG_FRAME: f32 = 40.0;
/// How tall the open log's lines may grow while no panel needs the room.
const LOG_LINES_HEIGHT: f32 = 260.0;
/// Padding of the hub frame and the inspector frame, and what a list's
/// scroll track takes beside it.
pub(crate) const HUB_PAD: f32 = 10.0;
pub(crate) const CARD_PAD: f32 = 12.0;
pub(crate) const LIST_TRACK: f32 = crate::scroll::TRACK_WIDTH + 4.0;
/// The help list: widest, gap to the window edges, padding.
pub(crate) const HELP_WIDTH: f32 = 860.0;
pub(crate) const HELP_MARGIN: f32 = 40.0;
pub(crate) const HELP_PAD: f32 = 14.0;
/// Smallest a list is cut to, however little room is left.
pub(crate) const LEAST_LIST: f32 = 60.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl Rect {
    pub(crate) fn right(&self) -> f32 {
        self.x + self.w
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Whether the two share any area; touching edges do not count.
    #[cfg(test)]
    pub(crate) fn overlaps(&self, other: &Rect) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && other.w > 0.0
            && other.h > 0.0
            && self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// The regions of the play window, in UI pixels (the window at the UI size).
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Layout {
    pub(crate) window: Vec2,
    pub(crate) top: Rect,
    pub(crate) dock: Rect,
    pub(crate) hub: Rect,
    pub(crate) alerts: Rect,
    pub(crate) inspector: Rect,
    pub(crate) arena: Rect,
    /// The level strip, at the left edge.
    pub(crate) strip: Rect,
    /// The box about what is under the pointer, above the dock.
    pub(crate) hover: Rect,
    /// The combat log, stacked above the hover box.
    pub(crate) log: Rect,
}

impl Default for Layout {
    fn default() -> Layout {
        Layout::compute(Vec2::new(1600.0, 900.0), 44.0, 44.0)
    }
}

impl Layout {
    /// `window` is in UI pixels; `top_h` and `dock_h` are the bars as drawn.
    pub(crate) fn compute(window: Vec2, top_h: f32, dock_h: f32) -> Layout {
        let top_h = top_h.clamp(0.0, window.y);
        let dock_h = dock_h.clamp(0.0, window.y - top_h);
        let top = Rect {
            x: 0.0,
            y: 0.0,
            w: window.x,
            h: top_h,
        };
        let dock = Rect {
            x: 0.0,
            y: window.y - dock_h,
            w: window.x,
            h: dock_h,
        };
        let y = top_h + MARGIN;
        let h = (dock.y - MARGIN - y).max(0.0);
        let room = (window.x - 3.0 * MARGIN).max(0.0);
        let hub_w = (room * HUB_SHARE).min(HUB_WIDTH).floor();
        let column_w = (room * COLUMN_SHARE).min(COLUMN_WIDTH).floor();
        let strip = Rect {
            x: MARGIN,
            y,
            w: STRIP_WIDTH,
            h,
        };
        let left = strip.right() + MARGIN;
        let column_x = window.x - MARGIN - column_w;
        let hover_h = HOVER_HEIGHT.min(h);
        let hover = Rect {
            x: left,
            y: dock.y - MARGIN - hover_h,
            w: HOVER_WIDTH.min(column_x - MARGIN - left).max(0.0),
            h: hover_h,
        };
        let log_h = LOG_HEIGHT
            .min((hover.y - MARGIN - y).max(0.0) / 2.0)
            .floor();
        let log = Rect {
            x: left,
            y: hover.y - MARGIN - log_h,
            w: hover.w.min(hub_w),
            h: log_h,
        };
        let hub = Rect {
            x: left,
            y,
            w: hub_w,
            h: (log.y - MARGIN - y).max(0.0),
        };
        let alerts_h = (h * ALERTS_SHARE).floor();
        let alerts = Rect {
            x: column_x,
            y,
            w: column_w,
            h: alerts_h,
        };
        let inspector = Rect {
            x: column_x,
            y: y + alerts_h + MARGIN,
            w: column_w,
            h: (h - alerts_h - MARGIN).max(0.0),
        };
        let free = column_x - MARGIN - hub.right() - MARGIN;
        let arena = Rect {
            x: hub.right() + MARGIN,
            y,
            w: free.clamp(0.0, ARENA_WIDTH),
            h: (h * 0.6).floor().min((hover.y - MARGIN - y).max(0.0)),
        };
        Layout {
            window,
            top,
            dock,
            hub,
            alerts,
            inspector,
            arena,
            strip,
            hover,
            log,
        }
    }

    /// Every region, for checking that none overlap.
    #[cfg(test)]
    pub(crate) fn regions(&self) -> [Rect; 9] {
        [
            self.strip,
            self.hover,
            self.top,
            self.dock,
            self.hub,
            self.alerts,
            self.inspector,
            self.arena,
            self.log,
        ]
    }

    /// How tall the hover box may grow: up from the dock over the log and
    /// the hub's foot.
    pub(crate) fn hover_room(&self) -> f32 {
        self.hover.bottom() - self.hub.y
    }

    /// Pixels a page in the hub's list has across: the frame less its
    /// padding and the scroll track.
    pub(crate) fn hub_room(&self) -> f32 {
        (self.hub.w - 2.0 * HUB_PAD - LIST_TRACK).max(0.0)
    }

    /// The same for the inspector's list.
    pub(crate) fn card_room(&self) -> f32 {
        (self.inspector.w - 2.0 * CARD_PAD - LIST_TRACK).max(0.0)
    }

    /// The help's list: it sits 40 px from the left and keeps the same
    /// from the right.
    pub(crate) fn help_room(&self) -> f32 {
        (self.window.x - 2.0 * HELP_MARGIN - 2.0 * HELP_PAD - LIST_TRACK).clamp(0.0, HELP_WIDTH)
    }

    /// The combat log's region: an open log grows over the hub's room
    /// while the hub is shut.
    pub(crate) fn log_room(&self, open: bool, hub_shown: bool) -> Rect {
        if !open || hub_shown {
            return self.log;
        }
        let h = (LOG_FRAME + LOG_LINES_HEIGHT).min(self.log.bottom() - self.hub.y);
        Rect {
            y: self.log.bottom() - h,
            h,
            ..self.log
        }
    }

    /// The column the alerts and the inspector share.
    pub(crate) fn column(&self) -> Rect {
        Rect {
            h: self.alerts.h + MARGIN + self.inspector.h,
            ..self.alerts
        }
    }
}

/// The three places the panels are grouped into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hub {
    People,
    Colony,
    World,
}

impl Hub {
    pub(crate) const ALL: [Hub; 3] = [Hub::People, Hub::Colony, Hub::World];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Hub::People => "People",
            Hub::Colony => "Colony",
            Hub::World => "World",
        }
    }

    /// The tabs, left to right; the first opens with the hub.
    pub(crate) fn tabs(self) -> &'static [Panel] {
        match self {
            Hub::People => &[
                Panel::Citizens,
                Panel::Work,
                Panel::Roles,
                Panel::Squads,
                Panel::Housing,
                Panel::Burrows,
                Panel::Spells,
            ],
            Hub::Colony => &[
                Panel::Stock,
                Panel::Needs,
                Panel::AutoFort,
                Panel::Posts,
                Panel::Justice,
                Panel::Trade,
                Panel::Storyteller,
                Panel::Stamps,
                Panel::Debug,
            ],
            Hub::World => &[
                Panel::World,
                Panel::Missions,
                Panel::History,
                Panel::News,
                Panel::Units,
            ],
        }
    }

    /// The hub a panel is a tab of; Settings is under the Menu instead.
    pub(crate) fn of(panel: Panel) -> Option<Hub> {
        Hub::ALL.into_iter().find(|h| h.tabs().contains(&panel))
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// The tab each hub opens on before one is picked.
    pub(crate) fn first_tabs() -> [Panel; 3] {
        Hub::ALL.map(|h| h.tabs()[0])
    }
}

/// What a tab says: the panel's name.
pub(crate) fn tab_name(panel: Panel) -> &'static str {
    match panel {
        Panel::Citizens => "Citizens",
        Panel::Stock => "Stock",
        Panel::World => "World",
        Panel::Work => "Work",
        Panel::Burrows => "Burrows",
        Panel::Squads => "Squads",
        Panel::Roles => "Roles",
        Panel::Missions => "Missions",
        Panel::Posts => "Posts",
        Panel::Justice => "Justice",
        Panel::Trade => "Trade",
        Panel::History => "History",
        Panel::News => "News",
        Panel::Settings => "Settings",
        Panel::Storyteller => "Storyteller",
        Panel::Debug => "Debug",
        Panel::AutoFort => "Auto fort",
        Panel::Needs => "Needs",
        Panel::Housing => "Housing",
        Panel::Spells => "Spells",
        Panel::Units => "Units",
        Panel::Stamps => "Stamps",
        Panel::Assign => "Assign to",
        Panel::Materials => "Material",
        Panel::StampPick => "Stamp",
    }
}

#[derive(Component)]
pub(crate) struct TopBar;
#[derive(Component)]
pub(crate) struct Dock;
/// The column at the right: alerts above the inspector.
#[derive(Component)]
pub(crate) struct RightColumn;
/// Holds the combat log at the bottom left, above the hover box.
#[derive(Component)]
pub(crate) struct CombatLogDock;
/// The combat log's lines, newest at the bottom.
#[derive(Component)]
pub(crate) struct CombatLogLines;
/// The inspector's scrolling list.
#[derive(Component)]
pub(crate) struct CardList;
/// The hub frame's title.
#[derive(Component)]
pub(crate) struct HubTitle;

/// The window in UI pixels and the bars' heights, kept as the `Layout`.
pub(crate) fn update_layout(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Res<UiScale>,
    top: Query<&ComputedNode, With<TopBar>>,
    dock: Query<&ComputedNode, With<Dock>>,
    mut layout: ResMut<Layout>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let height = |node: Option<&ComputedNode>| {
        node.map_or(0.0, |n| (n.size().y * n.inverse_scale_factor()).ceil())
    };
    let size = Vec2::new(window.width(), window.height()) / scale.0.max(0.1);
    let now = Layout::compute(size, height(top.single().ok()), height(dock.single().ok()));
    if *layout != now {
        *layout = now;
    }
}

/// Puts the hub frame, the right column, the alerts' cap, the menu and
/// the arena's tools in their regions.
#[allow(clippy::type_complexity)]
pub(crate) fn place_regions(
    layout: Res<Layout>,
    mut hub: Query<&mut Node, With<SidePanel>>,
    mut column: Query<&mut Node, (With<RightColumn>, Without<SidePanel>)>,
    mut alerts: Query<&mut Node, (With<AlertList>, Without<SidePanel>, Without<RightColumn>)>,
    mut menu: Query<
        &mut Node,
        (
            With<MenuPanel>,
            Without<SidePanel>,
            Without<RightColumn>,
            Without<AlertList>,
        ),
    >,
    mut arena: Query<
        &mut Node,
        (
            With<crate::arena::ArenaPanel>,
            Without<SidePanel>,
            Without<RightColumn>,
            Without<AlertList>,
            Without<MenuPanel>,
        ),
    >,
    mut help: Query<
        &mut Node,
        (
            With<HelpList>,
            Without<SidePanel>,
            Without<RightColumn>,
            Without<AlertList>,
            Without<MenuPanel>,
            Without<crate::arena::ArenaPanel>,
        ),
    >,
) {
    let px = Val::Px;
    for mut node in &mut hub {
        set(&mut node.left, px(layout.hub.x));
        set(&mut node.top, px(layout.hub.y));
        set(&mut node.width, px(layout.hub.w));
        set(&mut node.max_height, px(layout.hub.h));
    }
    let col = layout.column();
    for mut node in &mut column {
        set(&mut node.left, px(col.x));
        set(&mut node.top, px(col.y));
        set(&mut node.width, px(col.w));
        set(&mut node.height, px(col.h));
    }
    for mut node in &mut alerts {
        set(&mut node.max_height, px(layout.alerts.h));
    }
    for mut node in &mut menu {
        set(&mut node.top, px(layout.top.bottom()));
    }
    for mut node in &mut help {
        set(&mut node.width, px(layout.help_room()));
    }
    for mut node in &mut arena {
        set(&mut node.left, px(layout.arena.x));
        set(&mut node.top, px(layout.arena.y));
        set(&mut node.width, px(layout.arena.w));
        set(&mut node.max_height, px(layout.arena.h));
    }
}

fn set<T: PartialEq>(field: &mut T, value: T) {
    if *field != value {
        *field = value;
    }
}

/// Puts the combat log's holder above the hover box.
#[allow(clippy::type_complexity)]
pub(crate) fn place_combat_log(
    layout: Res<Layout>,
    view: Res<View>,
    mut holder: Query<&mut Node, With<CombatLogDock>>,
    mut lines: Query<&mut Node, (With<CombatLogLines>, Without<CombatLogDock>)>,
) {
    let px = Val::Px;
    let room = layout.log_room(view.combat_log_open, view.panel.is_some());
    for mut node in &mut holder {
        set(&mut node.left, px(room.x));
        set(&mut node.top, px(room.y));
        set(&mut node.width, px(room.w));
        set(&mut node.height, px(room.h));
    }
    for mut node in &mut lines {
        set(&mut node.max_height, px(log_lines_room(room)));
    }
}

/// Pixels the lines of a log in `room` may take.
pub(crate) fn log_lines_room(room: Rect) -> f32 {
    (room.h - LOG_FRAME).max(0.0)
}

/// Cuts the two scrolling lists to the room their frames have left after
/// their own headers: the hub's, and the inspector's under the alerts.
#[allow(clippy::type_complexity)]
pub(crate) fn fit_lists(
    layout: Res<Layout>,
    frames: Query<&ComputedNode, Or<(With<SidePanel>, With<CardPanel>, With<AlertList>)>>,
    hub_frame: Query<Entity, With<SidePanel>>,
    card_frame: Query<Entity, With<CardPanel>>,
    alerts: Query<Entity, With<AlertList>>,
    mut lists: Query<(Entity, &ComputedNode, &mut Node), Or<(With<SideList>, With<CardList>)>>,
    hub_list: Query<Entity, With<SideList>>,
) {
    let height = |e: Option<Entity>| {
        e.and_then(|e| frames.get(e).ok())
            .map_or(0.0, |n| n.size().y * n.inverse_scale_factor())
    };
    let alerts_h = height(alerts.single().ok());
    let hub_frame_h = height(hub_frame.single().ok());
    let card_frame_h = height(card_frame.single().ok());
    let hub_list = hub_list.single().ok();
    let inspector_room = layout.column().h - alerts_h - if alerts_h > 0.0 { MARGIN } else { 0.0 };
    for (entity, computed, mut node) in &mut lists {
        let own = computed.size().y * computed.inverse_scale_factor();
        let (frame, room) = if Some(entity) == hub_list {
            (hub_frame_h, layout.hub.h)
        } else {
            (card_frame_h, inspector_room)
        };
        let want = (room - (frame - own).max(0.0)).max(LEAST_LIST).floor();
        set(&mut node.max_height, Val::Px(want));
    }
}

/// Names the hub the open panel belongs to, or the panel itself.
pub(crate) fn hub_title(view: Res<View>, mut title: Query<&mut Text, With<HubTitle>>) {
    let name = match view.panel {
        Some(p) => Hub::of(p).map_or(tab_name(p), Hub::name),
        None => "",
    };
    for mut text in &mut title {
        if text.0 != name {
            text.0 = name.to_string();
        }
    }
}
