//! The in-play chrome: its marker components, bar buttons and the spawn functions.

use super::*;
use crate::ui::shell::{
    CardList, CombatLogDock, CombatLogLines, Dock, HubTitle, RightColumn, TopBar, tab_name,
};

#[derive(Component)]
pub(crate) struct MainCamera;
#[derive(Component)]
pub(crate) struct CitizenSprite(pub(crate) CitizenId);
#[derive(Component)]
pub(crate) struct AnimalSprite(pub(crate) AnimalId);
#[derive(Component)]
pub(crate) struct RaiderSprite(pub(crate) sim::RaiderId);
#[derive(Component)]
pub(crate) struct MonsterSprite(pub(crate) u32);
/// The body of someone without a grave.
#[derive(Component)]
pub(crate) struct BodySprite(pub(crate) sim::PersonId);
#[derive(Component)]
pub(crate) struct HoverMarker;
#[derive(Component)]
pub(crate) struct DragMarker;
#[derive(Component)]
pub(crate) struct SelectMarker;
/// One cell of the stamp preview. Spawned as needed and reused.
#[derive(Component)]
pub(crate) struct StampGhost;
#[derive(Component)]
pub(crate) struct Hud;
/// The big date at the top left.
#[derive(Component)]
pub(crate) struct DateLabel;
#[derive(Component)]
pub(crate) struct HelpPanel;

/// The help overlay's scrolling list, redrawn from the live keys.
#[derive(Component)]
pub(crate) struct HelpList;
#[derive(Component)]
pub(crate) struct LossPanel;
#[derive(Component)]
pub(crate) struct AlertList;
/// The text of the box about the pointer and the selected citizen.
#[derive(Component)]
pub(crate) struct Info;
/// The open citizen list or stock panel.
#[derive(Component)]
pub(crate) struct SidePanel;
/// The scrolling list inside the side panel; its rows are rebuilt here.
#[derive(Component)]
pub(crate) struct SideList;
/// The actions of a row's buttons, so a row with none showing hides.
#[derive(Component)]
pub(crate) struct ButtonRow(pub(crate) Vec<Action>);

/// The menu under the Menu button.
#[derive(Component)]
pub(crate) struct MenuPanel;

/// The inspector's frame in the right column.
#[derive(Component)]
pub(crate) struct CardPanel;

/// The box of words that follows the pointer, and its text.
#[derive(Component)]
pub(crate) struct HoverBox;

#[derive(Component)]
pub(crate) struct HoverText;
/// The dark panel behind the lines about the pointer; the status words
/// have their own above it.
#[derive(Component)]
pub(crate) struct HoverPanel;
/// One of the lines about the pointer, top first.
#[derive(Component)]
pub(crate) struct HoverLine(pub(crate) usize);
#[derive(Component)]
pub(crate) struct UiButton(pub(crate) Action);
/// What a right click on the button does.
#[derive(Component)]
pub(crate) struct UiAlt(pub(crate) Action);
#[derive(Component)]
pub(crate) struct ButtonLabel(pub(crate) Action);

/// Pause and the three speeds, in the top bar.
pub(crate) const CLOCK_BUTTONS: [(Action, &str); 4] = [
    (Action::TogglePause, "Pause (Space)"),
    (Action::Speed(0), "1"),
    (Action::Speed(1), "2"),
    (Action::Speed(2), "3"),
];

/// Level with down and up, zoom with out and in, and Menu, at the right of the top bar.
pub(crate) const FIELD_BUTTONS: [(Action, &str); 11] = [
    (Action::LevelDown, "z - 1"),
    (Action::Edit(Field::Level), ""),
    (Action::LevelUp, "z + 1"),
    (Action::ZoomOut, "-"),
    (Action::Edit(Field::Zoom), ""),
    (Action::ZoomIn, "+"),
    (Action::Toggle25d, ""),
    (Action::ToggleIso, ""),
    (Action::TurnLeft, "<"),
    (Action::TurnRight, ">"),
    (Action::Menu, "Menu"),
];

/// Select, the tool categories, the overlay and Undo, at the left of the dock.
pub(crate) fn tool_buttons() -> Vec<(Action, &'static str)> {
    let mut bar = vec![(Action::Tool(Tool::Select), "Select")];
    bar.extend(
        CATEGORIES
            .iter()
            .map(|&(c, label, _)| (Action::Category(c), label)),
    );
    bar.push((Action::Undo, ""));
    bar
}

/// Normal and each overlay, one lit, at the right of the dock.
pub(crate) fn overlay_buttons() -> Vec<(Action, &'static str)> {
    overlay::Overlay::ALL
        .iter()
        .map(|&o| (Action::SetOverlay(o), o.label()))
        .collect()
}

/// The three hubs, at the right of the dock.
pub(crate) fn hub_buttons() -> Vec<(Action, &'static str)> {
    Hub::ALL
        .iter()
        .map(|&h| (Action::Hub(h), h.name()))
        .collect()
}

/// The tabs of one hub.
pub(crate) fn tab_buttons(hub: Hub) -> Vec<(Action, &'static str)> {
    hub.tabs()
        .iter()
        .map(|&p| (Action::Panel(p), tab_name(p)))
        .collect()
}

/// The buttons of the dock, then every hub's tabs, in order.
#[cfg(test)]
pub(crate) fn bar_buttons() -> Vec<(Action, &'static str)> {
    let mut bar = tool_buttons();
    bar.extend(hub_buttons());
    for hub in Hub::ALL {
        bar.extend(tab_buttons(hub));
    }
    bar
}

/// What the Menu button opens.
pub(crate) fn menu_buttons() -> Vec<(Action, &'static str)> {
    vec![
        (Action::QuickSave, "Save (F5)"),
        (Action::QuickLoad, "Load (F9)"),
        (Action::Panel(Panel::Settings), "Settings (F11)"),
        (Action::ToggleHelp, "Help (F1)"),
        (Action::ToggleDebug, ""),
        (Action::ToTitle, "Title screen"),
    ]
}

/// The middle of the founders standing on `level`'s level, so a new colony
/// opens on the whole party and not on one of them.
pub(crate) fn party_centre(spots: &[Pos], level: Pos) -> Pos {
    let near: Vec<&Pos> = spots.iter().filter(|p| p.z == level.z).collect();
    let n = near.len().max(1) as i32;
    Pos::new(
        near.iter().map(|p| p.x).sum::<i32>() / n,
        near.iter().map(|p| p.y).sum::<i32>() / n,
        level.z,
    )
}

pub(crate) fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut atlases: ResMut<Assets<TextureAtlasLayout>>,
    sim: Res<Sim>,
    first: Option<Res<crate::founding::FirstRun>>,
) {
    if first.is_some() {
        commands.remove_resource::<crate::founding::FirstRun>();
    }
    let (sx, sy, _) = sim.world.map().size();
    commands.spawn((Camera2d, MainCamera));

    let size = sim.world.map().size();
    let art: Box<dyn render::Art> = Box::new(render::Baked::new());
    let side = (CHUNK * art.px()) as u32;
    let mut chunks = Vec::new();
    for cy in 0..sy / CHUNK {
        for cx in 0..sx / CHUNK {
            let mut image = Image::new_fill(
                Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::nearest();
            let image = images.add(image);
            let (x, y) = render::chunk_center(size, cx, cy);
            commands.spawn((
                Sprite {
                    image: image.clone(),
                    custom_size: Some(Vec2::splat((CHUNK * TILE) as f32)),
                    ..default()
                },
                Transform::from_xyz(x, y, 0.0),
                TopDown,
            ));
            chunks.push(image);
        }
    }
    let mut tint = Image::new_fill(
        Extent3d {
            width: sx as u32,
            height: sy as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    tint.sampler = ImageSampler::nearest();
    let tint = images.add(tint);
    commands.spawn((
        Sprite {
            image: tint.clone(),
            custom_size: Some(Vec2::new((sx * TILE) as f32, (sy * TILE) as f32)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.5),
        Visibility::Hidden,
        OverlaySprite,
    ));
    commands.insert_resource(OverlayArt { tint, drawn: None });
    let side = art.sprite_px() as u32;
    let stages = [
        LifeStage::Baby,
        LifeStage::Child,
        LifeStage::Adult,
        LifeStage::Elder,
    ]
    .into_iter()
    .map(|stage| {
        let frames = render::Pose::strip_len(stage) as u32;
        let layout = TextureAtlasLayout::from_grid(UVec2::splat(side), frames, 1, None, None);
        (stage, atlases.add(layout))
    })
    .collect();
    let strip = |side: u32, frames: usize| {
        TextureAtlasLayout::from_grid(UVec2::splat(side), frames as u32, 1, None, None)
    };
    let layouts = FrameLayouts {
        stages,
        animal: atlases.add(strip(side, render::CreaturePose::strip_len(false))),
        raider: atlases.add(strip(side, render::raider_strip_len())),
        small: atlases.add(strip(side, render::CreaturePose::strip_len(true))),
        beast: atlases.add(strip(
            render::BEAST_SIDE as u32,
            render::CreaturePose::strip_len(true),
        )),
    };
    let animals = Species::EVERY
        .iter()
        .map(|&s| {
            [false, true].map(|tame| {
                sprite_strip(
                    &mut images,
                    art.sprite_px(),
                    render::CreaturePose::strip_len(false),
                    render::animal_strip(&*art, s, tame),
                )
            })
        })
        .collect();
    let monsters = render::MonsterLook::every()
        .into_iter()
        .map(|look| {
            (
                look,
                sprite_strip(
                    &mut images,
                    look.side(),
                    render::CreaturePose::strip_len(true),
                    render::monster_strip(&*art, look),
                ),
            )
        })
        .collect();
    commands.insert_resource(Looks {
        people: people_art::PeopleArt::new(Box::new(render::Baked::new())),
        animals,
        monsters,
        layouts,
    });
    commands.insert_resource(IsoArt::default());
    commands.insert_resource(Canopy::default());
    commands.insert_resource(Flat(images.add(iso_view::flat_image())));
    commands.insert_resource(MapArt {
        art,
        chunks,
        chunks_wide: sx / CHUNK,
        cache: render::LevelCache::default(),
        drawn: None,
        turning: Turning::default(),
    });
    let spots: Vec<Pos> = sim.world.citizens().iter().map(|(_, c)| c.pos).collect();
    let start = match (first.is_some(), spots.first()) {
        (true, Some(&at)) => party_centre(&spots, at),
        (false, Some(&at)) => at,
        (_, None) => Pos::new(sx / 2, sy / 2, sim.surface),
    };
    commands.insert_resource(View {
        help: false,
        look_at: Some(start),
        z: start.z,
        tool: Tool::Select,
        hover: None,
        drag_start: None,
        choice: Default::default(),
        stamp_material: None,
        well_up: 0,
        well_down: 0,
        cheats: Default::default(),
        selected: None,
        first_person: None,
        follow: false,
        pointer_on_ui: false,
        priority: Priority::DEFAULT,
        select: Select::All,
        blueprint: false,
        brush: false,
        painted: None,
        burrow: None,
        auto_part: None,
        squad: None,
        roles: roles::State::default(),
        mission: missions::Draft::default(),
        post: None,
        crime: None,
        editing: None,
        typed: String::new(),
        keys_taken: false,
        zoom: 1.0,
        zoom_request: None,
        zoom_notches: 0.0,
        feel: feel::user_dir()
            .map(|d| feel::Feel::load(&d))
            .unwrap_or_default(),
        binds: feel::user_dir().map_or_else(|| KEYS.to_vec(), |d| keys::load(&d)),
        rebinding: None,
        keys_page: false,
        feel_dir: feel::user_dir(),
        stamps: {
            let mut library = stamps::starter();
            if let Some(dir) = stamps::user_dir() {
                library.extend(stamps::load_dir(&dir));
            }
            library
        },
        stamp: 0,
        fill: stamps::Fill::default(),
        suggest: {
            let mut hints = suggest::Suggest::default();
            if let Some(dir) = feel::user_dir() {
                hints.load(&dir);
            }
            hints
        },
        fix: None,
        fort: Default::default(),
        pending: None,
        fix_row: None,
        status: None,
        undo: undo::Undo::default(),
        site_page: None,
        store_at: None,
        engine_pick: None,
        card_tab: ui::inspector::CardTab::default(),
        shop_tab: ui::inspector::ShopTab::Orders,
        linking: None,
        write_medium: sim::Medium::Scroll,
        choose_workers: false,
        order_metals: Default::default(),
        order_kinds: Default::default(),
        lever_link: false,
        category: None,
        menu: false,
        more_shops: false,
        build_group: None,
        build_find: String::new(),
        debug: false,
        deep: false,
        iso: false,
        rot: 0,
        seen: None,
        overlay: overlay::Overlay::Off,
        panel: first.is_some().then_some(Panel::Needs),
        legends: legends::State::default(),
        needs: None,
        attention_sort: false,
        citizen_filter: String::new(),
        units: units::State::default(),
        news_filters: false,
        help_filter: String::new(),
        world_page: None,
        offer: TreatyKind::Trade,
        envoy: None,
        combat_log_open: false,
        last_tab: opening_tabs(first.is_some()),
    });

    let t = TILE as f32;
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 1.0, 1.0, 0.18), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 5.0),
        Visibility::Hidden,
        HoverMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 0.85, 0.3, 0.25), Vec2::splat(t)),
        Transform::from_xyz(0.0, 0.0, 6.0),
        Visibility::Hidden,
        DragMarker,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(1.0, 1.0, 1.0), Vec2::splat(t * 0.85)),
        Transform::from_xyz(0.0, 0.0, 9.0),
        Visibility::Hidden,
        SelectMarker,
    ));

    let clock = button_row(
        &mut commands,
        &Node {
            column_gap: Val::Px(4.0),
            ..default()
        },
        &CLOCK_BUTTONS,
    );
    let fields = button_row(
        &mut commands,
        &Node {
            column_gap: Val::Px(6.0),
            ..default()
        },
        &FIELD_BUTTONS,
    );
    let meter = button_row(
        &mut commands,
        &Node::default(),
        &[(Action::WealthMeter, "")],
    );
    let chips = button_row(
        &mut commands,
        &Node {
            column_gap: Val::Px(4.0),
            ..default()
        },
        &Chip::ALL.map(|c| (Action::Chip(c), "")),
    );
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)),
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(4.0),
                column_gap: Val::Px(12.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(PANEL),
            TopBar,
        ))
        .with_children(|bar| {
            bar.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.9, 0.55)),
                DateLabel,
            ));
            bar.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                Node {
                    max_width: Val::Percent(100.0),
                    ..default()
                },
                Hud,
            ));
        })
        .add_child(chips)
        .add_child(meter)
        .add_child(clock)
        .add_child(fields);

    spawn_panels(&mut commands);
    ui::float::spawn(&mut commands);

    let alerts = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(4.0),
                overflow: Overflow::clip_y(),
                flex_shrink: 0.0,
                ..default()
            },
            AlertList,
        ))
        .id();
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::FlexEnd,
            overflow: Overflow::clip(),
            ..default()
        },
        GlobalZIndex(5),
        CombatLogDock,
    ));
    let next_thing = ui::next::spawn(&mut commands);
    let inspector = spawn_card(&mut commands);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(BELOW_TOP),
                right: Val::Px(8.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(ui::shell::MARGIN),
                ..default()
            },
            RightColumn,
        ))
        .add_children(&[alerts, next_thing, inspector]);

    let loss = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(30.0),
                left: Val::Percent(30.0),
                right: Val::Percent(30.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(18.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.10, 0.03, 0.03, 0.94)),
            GlobalZIndex(11),
            Visibility::Hidden,
            LossPanel,
        ))
        .with_child((
            Text::new(
                "The colony has fallen\n\nNo one is left alive. What was built and stored is still here.",
            ),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextLayout::justify(Justify::Center),
        ))
        .id();
    let row = button_row(
        &mut commands,
        &Node::default(),
        &[(Action::Reclaim, "Send settlers to reclaim it")],
    );
    commands.entity(loss).add_child(row);

    spawn_dock(&mut commands);
    spawn_menu(&mut commands);
    spawn_hover_box(&mut commands);
    ui::map::spawn_strip(&mut commands);
}

pub(crate) const AMBER: Color = Color::srgb(1.0, 0.75, 0.35);

/// A small heading in the trays and the citizen card.
pub(crate) fn heading(text: &str) -> impl Bundle {
    (
        Text::new(text.to_uppercase()),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(AMBER),
        TextLayout::no_wrap(),
    )
}

/// The bottom of the window: one bar of tool categories and panels, the
/// tool tray of the open category above it, and the status box above that.
pub(crate) fn spawn_dock(commands: &mut Commands) {
    let dock = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(0.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            flex_direction: FlexDirection::ColumnReverse,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .insert(Dock)
        .id();

    let tools = button_row(commands, &wrapping_row(), &tool_buttons());
    let hubs = button_row(commands, &wrapping_row(), &hub_buttons());
    let views = button_row(commands, &wrapping_row(), &overlay_buttons());
    let bar = commands
        .spawn((
            Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(6.0),
                column_gap: Val::Px(12.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .add_child(tools)
        .add_child(hubs)
        .add_child(views)
        .id();
    commands.entity(dock).add_child(bar);

    let tray = spawn_tray(commands);
    commands.entity(dock).add_child(tray);

    let legend = ui::map::spawn_legend(commands);
    commands.entity(dock).insert_children(0, &[legend]);
}

/// The Build tray's group buttons, its find field and Clear.
pub(crate) fn build_strip() -> Vec<(Action, &'static str)> {
    let mut strip = vec![(Action::BuildGroup(None), "All")];
    strip.extend(
        BuildGroup::ALL
            .iter()
            .map(|&g| (Action::BuildGroup(Some(g)), g.name())),
    );
    strip.push((Action::Edit(Field::BuildFind), ""));
    strip.push((Action::ClearBuildFind, "Clear"));
    strip
}

/// The most of the window height the tray's tool groups take before they
/// scroll, in percent.
pub(crate) const TRAY_HEIGHT: f32 = 22.0;

/// One heading's buttons in the tool tray.
pub(crate) struct TrayGroup {
    pub(crate) name: &'static str,
    /// The only group of its category, so it needs no heading.
    pub(crate) lone: bool,
    pub(crate) buttons: Vec<(Action, &'static str)>,
}

/// Every category's tools under their headings, as the tray draws them.
pub(crate) fn tray_groups() -> Vec<TrayGroup> {
    let mut all = Vec::new();
    for (_, _, tools) in &CATEGORIES {
        let sets = tool_groups(tools);
        let lone = sets.len() == 1;
        for (name, list) in sets {
            let mut buttons: Vec<(Action, &str)> =
                list.iter().map(|&(t, l)| (Action::Pick(t), l)).collect();
            if name == "Workshops" {
                buttons.push((Action::MoreShops, ""));
            }
            all.push(TrayGroup {
                name,
                lone,
                buttons,
            });
        }
    }
    all.push(TrayGroup {
        name: "Fort plan",
        lone: false,
        buttons: crate::fort::names()
            .into_iter()
            .enumerate()
            .map(|(i, name)| (Action::FortPhase(i as u8), name))
            .chain([(Action::FortReset, "Reset plan")])
            .collect(),
    });
    for (name, list) in stamps::STARTER_SECTIONS {
        all.push(TrayGroup {
            name,
            lone: false,
            buttons: list
                .iter()
                .map(|&i| {
                    (
                        Action::Stamp(crate::suggest::Act::Room(i)),
                        stamps::STARTER_NAMES[i],
                    )
                })
                .collect(),
        });
    }
    all
}

/// The thin line of options under the tray; each shows only with its tool.
pub(crate) const TRAY_OPTIONS: [(Action, &str); 18] = [
    (Action::PriorityCycle, ""),
    (Action::CycleSelect, ""),
    (Action::ToggleBlueprint, ""),
    (Action::OpenMaterials, ""),
    (Action::WellUp, ""),
    (Action::WellDown, ""),
    (Action::ToggleBrush, ""),
    (Action::Stamp(crate::suggest::Act::Menu), ""),
    (Action::RotateStamp, "Rotate (R)"),
    (Action::MirrorStamp, "Mirror (F)"),
    (Action::FillMore, ""),
    (Action::FillFewer, "Fewer"),
    (Action::FillMost, "Max"),
    (Action::FillAccept, "Accept"),
    (Action::FillCancel, "Cancel"),
    (Action::FixAccept, "Accept"),
    (Action::FixCancel, "Cancel"),
    (Action::CycleHousing, ""),
];

/// Every category's tools under their headings, then the one thin line
/// of options. Each group shows only while its category is open.
pub(crate) fn spawn_tray(commands: &mut Commands) -> Entity {
    let lists = scroll::spawn(
        commands,
        Node::default(),
        Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(18.0),
            row_gap: Val::Px(8.0),
            align_items: AlignItems::FlexStart,
            ..default()
        },
        Val::Vh(TRAY_HEIGHT),
        (),
    );
    let groups = lists.viewport;
    let mut every: Vec<Action> = Vec::new();
    for set in tray_groups() {
        every.extend(set.buttons.iter().map(|b| b.0));
        let row = button_row(commands, &wrapping_row(), &set.buttons);
        let group = commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    ..default()
                },
                ButtonRow(set.buttons.iter().map(|b| b.0).collect()),
            ))
            .id();
        if !set.lone {
            commands.entity(group).with_child(heading(set.name));
        }
        commands.entity(group).add_child(row);
        commands.entity(groups).add_child(group);
    }
    let strip = build_strip();
    every.extend(strip.iter().map(|b| b.0));
    let wide = Node {
        width: Val::Percent(100.0),
        ..wrapping_row()
    };
    let strip = button_row(commands, &wide, &strip);
    commands.entity(groups).insert_child(0, strip);
    every.extend(TRAY_OPTIONS.iter().map(|o| o.0));
    let line = button_row(commands, &wrapping_row(), &TRAY_OPTIONS);
    commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_self: AlignSelf::FlexStart,
                margin: UiRect::left(Val::Px(8.0)),
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(6.0),
                max_width: Val::Percent(98.0),
                ..default()
            },
            BackgroundColor(PANEL),
            ButtonRow(every),
        ))
        .add_child(lists.wrapper)
        .add_child(line)
        .id()
}

/// Save, Load, Settings and Help, under the Menu button.
pub(crate) fn spawn_menu(commands: &mut Commands) {
    let rows = button_row(
        commands,
        &Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        },
        &menu_buttons(),
    );
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(BELOW_TOP),
                right: Val::Px(8.0),
                padding: UiRect::all(Val::Px(8.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(5),
            MenuPanel,
        ))
        .add_child(rows);
}

/// The inspector's frame: one scrolling list the open page is drawn into.
pub(crate) fn spawn_card(commands: &mut Commands) -> Entity {
    let lists = scroll::spawn(
        commands,
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(12.0)),
            // The same for the column: the alerts and Fix row take their room.
            min_height: Val::Px(0.0),
            display: Display::None,
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        },
        Val::Vh(70.0),
        CardList,
    );
    commands
        .entity(lists.wrapper)
        .insert((BackgroundColor(PANEL), Hovered::default(), CardPanel));
    lists.wrapper
}

/// The boxes above the dock at the left: the status words, then up to four
/// lines about what is under the pointer, each on a panel of its own.
pub(crate) fn spawn_hover_box(commands: &mut Commands) {
    let font = || TextFont {
        font_size: FontSize::Px(14.0),
        ..default()
    };
    let panel = Color::srgba(0.05, 0.05, 0.07, 0.95);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                max_width: Val::Px(ui::shell::HOVER_WIDTH),
                row_gap: Val::Px(4.0),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(6),
            HoverBox,
        ))
        .with_children(|b| {
            b.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(panel),
            ))
            .with_child((Text::new(""), font(), Info));
            b.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(panel),
                HoverPanel,
            ))
            .with_children(|p| {
                p.spawn((Text::new(""), font(), HoverText, HoverLine(0)));
                for i in 1..ui::map::HOVER_LINES {
                    p.spawn((Text::new(""), font(), HoverLine(i)));
                }
            });
        });
}

/// The banner of an urgent alert: bright red with a pale edge, so it
/// stands out from the dark red and amber of ordinary ones.
pub(crate) const LOUD_ALERT: Color = Color::srgb(0.8, 0.08, 0.08);
pub(crate) const LOUD_EDGE: Color = Color::srgb(1.0, 0.85, 0.8);

/// Rebuilds the alert stack when what it says changes. An alert with a
/// place is a button that looks there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn alert_list(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    layout: Res<ui::shell::Layout>,
    mut shown: Local<(Option<Entity>, Vec<alerts::Alert>, Vec<String>)>,
    mut join: Local<Option<JoinCard>>,
    list: Query<(Entity, Option<&Children>), With<AlertList>>,
    log: Query<Entity, With<CombatLogDock>>,
) {
    let (Ok((list, kids)), Ok(log)) = (list.single(), log.single()) else {
        return;
    };
    let now = sim.watch.stacked(&sim.world);
    let families: Vec<FamilyRow> = hud::joiners(&sim.world)
        .map(|p| {
            (
                p.party.id,
                hud::petition_text(&sim.world, p),
                hud::turn_away_label(&sim.world, p),
            )
        })
        .collect();
    let guest_asks: Vec<(&sim::Petition, String)> = sim
        .world
        .petitions()
        .iter()
        .filter(|p| p.asked() && !p.family())
        .map(|p| (p, hud::petition_text(&sim.world, p)))
        .collect();
    let mut asked: Vec<String> = guest_asks.iter().map(|(_, t)| t.clone()).collect();
    if !families.is_empty() {
        for (_, text, label) in &families {
            asked.push(text.clone());
            asked.push(label.clone());
        }
        asked.push(hud::turn_away_all_label(&sim.world));
        asked.push(layout.alerts.h.to_string());
    }
    let ring_ask = hud::ring_demand_text(&sim.world);
    asked.extend(ring_ask.clone());
    let guests = hud::stay_text(&sim.world);
    asked.extend(guests.clone());
    asked.extend(hud::offer_labels(&sim.world));
    let offer = suggest::offer_text(&view);
    asked.extend(offer.clone());
    let fights = hud::combat_log_lines(&sim.world, view.combat_log_open);
    asked.extend(fights.clone());
    // A new game brings a new, empty list, which needs filling.
    if shown.0 == Some(list) && shown.1 == now && shown.2 == asked {
        return;
    }
    // The join card outlives a rebuild, so its list keeps its place.
    let keep = join.filter(|j| !families.is_empty() && kids.is_some_and(|k| k.contains(&j.card)));
    for &child in kids.into_iter().flatten() {
        if keep.is_none_or(|j| j.card != child) {
            commands.entity(child).despawn();
        }
    }
    *join = None;
    if !families.is_empty() {
        let card = keep.unwrap_or_else(|| {
            let card = spawn_join_card(&mut commands);
            commands.entity(list).add_child(card.card);
            card
        });
        fill_join_card(&mut commands, &sim.world, card, layout.alerts.h, &families);
        *join = Some(card);
    }
    commands.entity(log).despawn_related::<Children>();
    for (petition, text) in &guest_asks {
        let card = petition_card(&mut commands, &sim.world, petition, petition.party.id, text);
        commands.entity(list).add_child(card);
    }
    if let Some(text) = ring_ask {
        let card = ring_card(&mut commands, &sim.world, &text);
        commands.entity(list).add_child(card);
    }
    if let Some(text) = guests {
        let mut card = commands.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ));
        if let Some(at) = sim.world.stay_spot() {
            card.insert((Hovered::default(), UiButton(Action::Goto(at))));
        }
        let card = card
            .with_child((
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        for (i, label) in hud::offer_labels(&sim.world).into_iter().enumerate() {
            let button = commands
                .spawn((
                    Hovered::default(),
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(Action::TakeBook(i as u8)),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                ))
                .id();
            commands.entity(card).add_child(button);
        }
        commands.entity(list).add_child(card);
    }
    if let Some(text) = offer {
        let card = suggest::offer_card(&mut commands, &view, &text);
        commands.entity(list).add_child(card);
    }
    for alert in &now {
        let color = if alert.loud() {
            LOUD_ALERT
        } else if alert.urgent {
            Color::srgb_u8(120, 30, 30)
        } else {
            Color::srgb_u8(110, 80, 20)
        };
        let border = if alert.loud() { 3.0 } else { 0.0 };
        let mut entry = commands.spawn((
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(border)),
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(color),
            BorderColor::from(LOUD_EDGE),
        ));
        if let Some(go) = alert.go() {
            entry.insert((Hovered::default(), UiButton(go)));
        }
        let entry = entry
            .with_child((
                Text::new(alert.text.clone()),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        let fix = alert.fix.map(|fix| (Action::Fix(fix), "Fix"));
        let clear = (Action::ClearAlert(alert.mark()), "x");
        for (action, label) in fix.into_iter().chain([clear]) {
            let button = commands
                .spawn((
                    Hovered::default(),
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(action),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                ))
                .id();
            commands.entity(entry).add_child(button);
        }
        commands.entity(list).add_child(entry);
    }
    if !fights.is_empty() {
        let room = layout.log_room(view.combat_log_open, view.panel.is_some());
        let room = ui::shell::log_lines_room(room);
        show_combat_log(&mut commands, log, &view, fights, room);
    }
    *shown = (Some(list), now, asked);
}

/// Hangs the combat log on its holder at the bottom left, so it never
/// takes room from the alerts in the right column.
pub(crate) fn show_combat_log(
    commands: &mut Commands,
    dock: Entity,
    view: &View,
    lines: Vec<String>,
    room: f32,
) {
    let card = combat_log_card(commands, view, lines, room);
    commands.entity(dock).add_child(card);
}

/// The combat log: a button that opens it, and the latest blows below,
/// in `room` pixels.
pub(crate) fn combat_log_card(
    commands: &mut Commands,
    view: &View,
    lines: Vec<String>,
    room: f32,
) -> Entity {
    let text = |label: String, color: Color| {
        (
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(color),
        )
    };
    let card = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL.with_alpha(0.97)),
        ))
        .id();
    let verb = if view.combat_log_open { "Hide" } else { "Show" };
    let button = commands
        .spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            UiButton(Action::ToggleCombatLog),
        ))
        .with_child(text(format!("Combat log ({verb})"), ui::theme::TEXT))
        .id();
    commands.entity(card).add_child(button);
    if view.combat_log_open {
        // Newest first from the bottom. A line without room for all of it
        // wraps into a second column, which is cut off, so none shows in part.
        let list = commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::ColumnReverse,
                    flex_wrap: FlexWrap::Wrap,
                    align_content: AlignContent::FlexStart,
                    overflow: Overflow::clip(),
                    max_height: Val::Px(room),
                    ..default()
                },
                CombatLogLines,
            ))
            .id();
        for line in lines.into_iter().rev() {
            let color = if hud::idle_blow(&line) {
                ui::theme::DIM
            } else {
                ui::theme::TEXT
            };
            let row = commands
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_child(text(line, color))
                .id();
            commands.entity(list).add_child(row);
        }
        commands.entity(card).add_child(list);
    }
    card
}

/// A petition: who waits, why, and Accept and Turn away with what each
/// costs.
pub(crate) fn petition_card(
    commands: &mut Commands,
    world: &World,
    petition: &sim::Petition,
    id: sim::PartyId,
    text: &str,
) -> Entity {
    let buttons = [
        (Action::Answer(id, true), "Accept".to_string()),
        (
            Action::Answer(id, false),
            hud::turn_away_label(world, petition),
        ),
    ];
    answer_card(commands, text, buttons)
}

/// A family's id, what the card says of it and its Turn away label.
pub(crate) type FamilyRow = (sim::PartyId, String, String);

/// The one card asking about every family that waits to join.
#[derive(Clone, Copy)]
pub(crate) struct JoinCard {
    pub(crate) card: Entity,
    header: Entity,
    pub(crate) rows: Entity,
}

pub(crate) fn spawn_join_card(commands: &mut Commands) -> JoinCard {
    let column = || Node {
        flex_direction: FlexDirection::Column,
        ..default()
    };
    let header = commands.spawn(column()).id();
    let list = scroll::spawn(commands, Node::default(), column(), Val::Px(0.0), ());
    let card = commands
        .spawn((
            Node {
                flex_shrink: 0.0,
                max_width: Val::Px(460.0),
                ..column()
            },
            BackgroundColor(PANEL),
        ))
        .add_children(&[header, list.wrapper])
        .id();
    JoinCard {
        card,
        header,
        rows: list.viewport,
    }
}

/// Accept all and Turn away all over a row for each family. The rows
/// scroll past the room the alerts have.
pub(crate) fn fill_join_card(
    commands: &mut Commands,
    world: &World,
    card: JoinCard,
    room: f32,
    families: &[FamilyRow],
) {
    commands.entity(card.header).despawn_related::<Children>();
    let all = answer_card(
        commands,
        &hud::join_title(families.len()),
        [
            (Action::AnswerAll(true), "Accept all".to_string()),
            (Action::AnswerAll(false), hud::turn_away_all_label(world)),
        ],
    );
    commands.entity(card.header).add_child(all);
    let height = (room - JOIN_HEADER).max(room / 2.0).floor();
    commands
        .entity(card.rows)
        .entry::<Node>()
        .and_modify(move |mut n| n.max_height = Val::Px(height));
    commands.entity(card.rows).despawn_related::<Children>();
    for (id, text, turn_away) in families {
        let row = answer_card(
            commands,
            text,
            [
                (Action::Answer(*id, true), "Accept".to_string()),
                (Action::Answer(*id, false), turn_away.clone()),
            ],
        );
        commands.entity(card.rows).add_child(row);
    }
}

/// Room the join card leaves for its own header and another alert.
const JOIN_HEADER: f32 = 130.0;

/// The envoy asking for the First Star: give it, or refuse and bear the cost.
pub(crate) fn ring_card(commands: &mut Commands, world: &World, text: &str) -> Entity {
    let buttons = [
        (Action::RingAnswer(true), hud::ring_give_label()),
        (Action::RingAnswer(false), hud::ring_refuse_label(world)),
    ];
    answer_card(commands, text, buttons)
}

pub(crate) fn answer_card(
    commands: &mut Commands,
    text: &str,
    buttons: [(Action, String); 2],
) -> Entity {
    let card = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Px(460.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_child((
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
        ))
        .id();
    let row = commands
        .spawn(Node {
            column_gap: Val::Px(6.0),
            ..default()
        })
        .id();
    for (action, label) in buttons {
        let button = commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                UiButton(action),
            ))
            .with_child((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        commands.entity(row).add_child(button);
    }
    commands.entity(card).add_child(row);
    card
}

pub(crate) fn loss_panel(sim: Res<Sim>, mut panel: Query<&mut Visibility, With<LossPanel>>) {
    let shown = if sim.world.lost() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut panel {
        if *v != shown {
            *v = shown;
        }
    }
}

pub(crate) fn help_panel(
    mut commands: Commands,
    view: Res<View>,
    layout: Res<ui::shell::Layout>,
    mut shown: Local<ui::render::Shown>,
    mut panel: Query<&mut Visibility, With<HelpPanel>>,
    list: Query<Entity, With<HelpList>>,
) {
    if !view.is_changed() && !layout.is_changed() {
        return;
    }
    if view.help
        && let Ok(list) = list.single()
    {
        let typing = (view.editing == Some(Field::HelpFilter)).then_some(view.typed.as_str());
        let page = help_page(&view.binds, &view.help_filter, typing);
        let lines = page.lines_in(layout.help_room());
        ui::render::sync(&mut commands, list, &mut shown, lines, false, None);
    }
    for mut v in &mut panel {
        *v = if view.help {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

pub(crate) fn wrapping_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(6.0),
        row_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A row of buttons laid out by `node`.
pub(crate) fn button_row(
    commands: &mut Commands,
    node: &Node,
    buttons: &[(Action, &str)],
) -> Entity {
    commands
        .spawn((
            node.clone(),
            ButtonRow(buttons.iter().map(|&(a, _)| a).collect()),
        ))
        .with_children(|row| {
            for &(action, label) in buttons {
                row.spawn((
                    Hovered::default(),
                    Node {
                        width: Val::Px(button_width(action, label)),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    UiButton(action),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextLayout::no_wrap(),
                        ButtonLabel(action),
                    ));
                });
            }
        })
        .id()
}

/// Buttons keep one width, so a changing label never moves its
/// neighbours or wraps. Labels set later are given room by action.
pub(crate) fn button_width(action: Action, label: &str) -> f32 {
    match action {
        Action::PriorityCycle | Action::ToggleBlueprint | Action::ToggleBrush => 180.0,
        Action::OpenMaterials => 300.0,
        Action::CycleSelect => 130.0,
        Action::Undo => 150.0,
        Action::Chip(Chip::Drink) => 190.0,
        Action::Chip(Chip::Citizens) => 130.0,
        Action::Chip(_) => 120.0,
        Action::WellUp | Action::WellDown => 150.0,
        Action::Stamp(crate::suggest::Act::Menu) => 220.0,
        Action::FillMore => 150.0,
        Action::FillFewer | Action::FillMost => 90.0,
        Action::FillAccept | Action::FillCancel | Action::FixCancel => 100.0,
        Action::FixAccept => 360.0,
        Action::CycleHousing => 200.0,
        Action::Edit(Field::Level) => 130.0,
        Action::Edit(Field::Zoom) => 150.0,
        Action::Toggle25d => 180.0,
        Action::ToggleIso => 170.0,
        Action::CycleOverlay => 190.0,
        Action::TogglePause => 140.0,
        Action::WealthMeter => 330.0,
        Action::MoreShops => 90.0,
        Action::Edit(Field::BuildFind) => 190.0,
        Action::ToggleDoctor | Action::WearRing => 176.0,
        Action::QuickSave
        | Action::QuickLoad
        | Action::Panel(Panel::Settings)
        | Action::Panel(Panel::Storyteller)
        | Action::Panel(Panel::AutoFort)
        | Action::ToggleHelp
        | Action::ToggleDebug
        | Action::ToTitle => 200.0,
        _ => label.chars().count() as f32 * 9.0 + 14.0,
    }
}

/// Backing of the top bar, the info box and the side panels.
pub(crate) const PANEL: Color = Color::srgba(0.05, 0.05, 0.07, 0.88);
/// Width of the side panels, so they never resize with their lines.
pub(crate) const PANEL_WIDTH: f32 = 520.0;
/// Top edge of things that sit under the top bar.
pub(crate) const BELOW_TOP: f32 = 44.0;

pub(crate) fn button_color(active: bool, hovered: bool) -> Color {
    match (active, hovered) {
        (true, _) => Color::srgb_u8(150, 110, 40),
        (false, true) => Color::srgb_u8(70, 70, 82),
        (false, false) => Color::srgb_u8(40, 40, 50),
    }
}

/// The hub frame (a header with Back, the tabs, the page's list) and the
/// help, both scrolling lists.
pub(crate) fn spawn_panels(commands: &mut Commands) {
    let side = scroll::spawn(
        commands,
        Node {
            width: Val::Percent(100.0),
            // Lets the frame's cap squeeze the list, else it hangs out below.
            min_height: Val::Px(ui::shell::LEAST_LIST),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        },
        Val::Vh(70.0),
        SideList,
    );
    let back = button_row(commands, &Node::default(), &[(Action::Back, "<")]);
    let header = commands
        .spawn(Node {
            column_gap: Val::Px(10.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_child(back)
        .with_child((
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.9, 0.55)),
            TextLayout::no_wrap(),
            HubTitle,
        ))
        .id();
    let frame = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(BELOW_TOP),
                left: Val::Px(8.0),
                width: Val::Px(PANEL_WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(10.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(PANEL),
            Hovered::default(),
            SidePanel,
        ))
        .add_child(header)
        .id();
    for hub in Hub::ALL {
        let tabs = button_row(commands, &wrapping_row(), &tab_buttons(hub));
        commands.entity(frame).add_child(tabs);
    }
    commands.entity(frame).add_child(side.wrapper);

    let help = scroll::spawn(
        commands,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(ui::shell::HELP_MARGIN),
            left: Val::Px(ui::shell::HELP_MARGIN),
            padding: UiRect::all(Val::Px(ui::shell::HELP_PAD)),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            width: Val::Px(ui::shell::HELP_WIDTH),
            ..default()
        },
        Val::Vh(85.0),
        HelpList,
    );
    commands.entity(help.wrapper).insert((
        BackgroundColor(Color::srgba(0.04, 0.04, 0.06, 0.94)),
        GlobalZIndex(10),
        Visibility::Hidden,
        HelpPanel,
    ));
}

/// The tab each hub opens on; the Colony hub opens on Needs on a new colony.
pub(crate) fn opening_tabs(first_run: bool) -> [Panel; 3] {
    let mut tabs = Hub::first_tabs();
    if first_run {
        tabs[Hub::Colony.index()] = Panel::Needs;
    }
    tabs
}
