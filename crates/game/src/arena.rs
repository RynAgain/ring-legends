//! The arena: the sandbox world from the title screen. A panel spawns
//! citizens, animals, items and goods where a click lands, steps the world
//! tick by tick and sets its speed. Building works as in a colony, from the
//! stock the arena starts with and the Goods button.

use crate::{Screen, Sim, View, advance, button_color, pointer, ui_buttons};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{Command, ItemKind, Pos, Species, material};

const GOODS_AMOUNT: u16 = 200;
const MAGIC_ITEMS: [ItemKind; 3] = [ItemKind::MagicRing, ItemKind::Amulet, ItemKind::Book];
pub(crate) const ANIMALS: [Species; 14] = [
    Species::Fernstag,
    Species::Burrowhop,
    Species::Tuskhog,
    Species::Pallidhop,
    Species::Delvehog,
    Species::Gloomback,
    Species::GiantElk,
    Species::Mammoth,
    Species::GreatBoar,
    Species::DireWolf,
    Species::CaveBear,
    Species::GiantEagle,
    Species::GiantSpider,
    Species::RiverBehemoth,
];

/// What a click on the map puts down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Citizen,
    Animal(Species),
    Item(ItemKind),
    Goods,
}

/// Which list of tools shows under the buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Animals,
    Items,
    Magic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Page(Page),
    Tool(Tool),
    Pause,
    Step(u32),
    Speed(usize),
}

/// Present only while the arena runs.
#[derive(Resource, Default)]
pub struct Arena {
    tool: Option<Tool>,
    page: Option<Page>,
}

#[derive(Component)]
struct ArenaButton(Press);

/// The arena's tool panel, which the shell layout places.
#[derive(Component)]
pub(crate) struct ArenaPanel;

/// A group of buttons that show only while its page is open.
#[derive(Component)]
struct Shelf(Page);

pub fn plugin(app: &mut App) {
    app.add_systems(
        OnEnter(Screen::Playing),
        open.run_if(resource_exists::<Arena>),
    )
    .add_systems(OnEnter(Screen::Title), close)
    .add_systems(
        Update,
        click
            .after(ui_buttons)
            .before(pointer)
            .run_if(in_state(Screen::Playing))
            .run_if(resource_exists::<Arena>),
    );
}

fn close(mut commands: Commands) {
    commands.remove_resource::<Arena>();
}

/// What a click at `at` makes, for the tool.
pub fn commands(tool: Tool, at: Pos) -> Vec<Command> {
    match tool {
        Tool::Citizen => vec![Command::SpawnCitizen { at }],
        Tool::Animal(species) => vec![Command::SpawnAnimal { at, species }],
        Tool::Item(kind) => vec![Command::AddItem {
            at,
            kind,
            material: material::IRON_BAR,
        }],
        Tool::Goods => [
            material::BLOCK,
            material::PLANKS,
            material::WOOD,
            material::IRON_BAR,
        ]
        .into_iter()
        .map(|material| Command::AddGoods {
            at,
            material,
            amount: GOODS_AMOUNT,
        })
        .collect(),
    }
}

fn label(tool: Tool) -> String {
    match tool {
        Tool::Citizen => "Citizen".to_owned(),
        Tool::Animal(species) => species.name().to_owned(),
        Tool::Item(kind) => kind.name().to_owned(),
        Tool::Goods => "Goods".to_owned(),
    }
}

fn open(mut commands: Commands) {
    let button = |commands: &mut Commands, press: Press, text: String| {
        commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                ArenaButton(press),
            ))
            .with_child((
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id()
    };
    let row = || Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(4.0),
        row_gap: Val::Px(4.0),
        ..default()
    };
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.0),
                top: Val::Px(120.0),
                width: Val::Px(320.0),
                overflow: Overflow::clip_y(),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.1, 0.1, 0.13, 0.9)),
            ArenaPanel,
            DespawnOnExit(Screen::Playing),
        ))
        .id();
    let groups: [Vec<(Press, String)>; 2] = [
        vec![
            (Press::Tool(Tool::Citizen), label(Tool::Citizen)),
            (Press::Tool(Tool::Goods), label(Tool::Goods)),
            (Press::Page(Page::Animals), "Animals".to_owned()),
            (Press::Page(Page::Items), "Items".to_owned()),
            (Press::Page(Page::Magic), "Magic".to_owned()),
        ],
        vec![
            (Press::Pause, "Pause".to_owned()),
            (Press::Step(1), "Step".to_owned()),
            (Press::Step(10), "Step 10".to_owned()),
            (Press::Step(100), "Step 100".to_owned()),
            (Press::Speed(0), "Slow".to_owned()),
            (Press::Speed(1), "Fast".to_owned()),
            (Press::Speed(2), "Faster".to_owned()),
        ],
    ];
    for group in groups {
        let strip = commands.spawn(row()).id();
        for (press, text) in group {
            let b = button(&mut commands, press, text);
            commands.entity(strip).add_child(b);
        }
        commands.entity(panel).add_child(strip);
    }
    let shelves = [
        (Page::Animals, ANIMALS.map(Tool::Animal).to_vec()),
        (
            Page::Items,
            ItemKind::ALL
                .into_iter()
                .filter(|k| !MAGIC_ITEMS.contains(k))
                .map(Tool::Item)
                .collect(),
        ),
        (Page::Magic, MAGIC_ITEMS.map(Tool::Item).to_vec()),
    ];
    for (page, tools) in shelves {
        let shelf = commands
            .spawn((
                Node {
                    display: Display::None,
                    ..row()
                },
                Shelf(page),
            ))
            .id();
        for tool in tools {
            let b = button(&mut commands, Press::Tool(tool), label(tool));
            commands.entity(shelf).add_child(b);
        }
        commands.entity(panel).add_child(shelf);
    }
}

fn click(
    mouse: Res<ButtonInput<MouseButton>>,
    mut arena: ResMut<Arena>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    mut buttons: Query<(&Hovered, &ArenaButton, &mut BackgroundColor)>,
    mut shelves: Query<(&Shelf, &mut Node)>,
) {
    let pressed = mouse.just_pressed(MouseButton::Left);
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = match button.0 {
            Press::Tool(tool) => arena.tool == Some(tool),
            Press::Page(page) => arena.page == Some(page),
            Press::Pause => sim.paused,
            Press::Speed(i) => !sim.paused && sim.speed == i,
            Press::Step(_) => false,
        };
        *color = BackgroundColor(button_color(active, hovered.get()));
        if hovered.get() {
            view.pointer_on_ui = true;
            if pressed {
                chosen = Some(button.0);
            }
        }
    }
    match chosen {
        Some(Press::Page(page)) => {
            arena.page = (arena.page != Some(page)).then_some(page);
            for (shelf, mut node) in &mut shelves {
                node.display = if arena.page == Some(shelf.0) {
                    Display::Flex
                } else {
                    Display::None
                };
            }
        }
        Some(Press::Tool(tool)) => arena.tool = (arena.tool != Some(tool)).then_some(tool),
        Some(Press::Pause) => sim.paused = !sim.paused,
        Some(Press::Speed(i)) => {
            sim.speed = i;
            sim.paused = false;
        }
        Some(Press::Step(n)) => {
            sim.paused = true;
            sim.world.apply_pending();
            for _ in 0..n {
                advance(&mut sim, &mut view);
            }
        }
        None => place(&arena, &view, &mut sim, pressed),
    }
}

fn place(arena: &Arena, view: &View, sim: &mut Sim, pressed: bool) {
    let (Some(tool), Some(at)) = (arena.tool, view.hover) else {
        return;
    };
    if !pressed || view.pointer_on_ui {
        return;
    }
    for command in commands(tool, at) {
        sim.world.submit(command);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{test_view, world_sim};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<Screen>()
            .insert_resource(Arena::default())
            .insert_resource(test_view())
            .insert_resource(Sim::running(sim::arena_world(3)))
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Startup, open)
            .add_systems(Update, click);
        app.update();
        app
    }

    fn press(app: &mut App, what: Press) {
        let found: Vec<(Entity, Press)> = app
            .world_mut()
            .query::<(Entity, &ArenaButton)>()
            .iter(app.world())
            .map(|(e, b)| (e, b.0))
            .collect();
        assert!(found.iter().any(|f| f.1 == what), "{what:?} not drawn");
        for (entity, button) in found {
            app.world_mut()
                .entity_mut(entity)
                .insert(Hovered(button == what));
        }
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        mouse.press(MouseButton::Left);
        app.update();
    }

    fn shown(app: &mut App) -> Vec<Page> {
        app.world_mut()
            .query::<(&Shelf, &Node)>()
            .iter(app.world())
            .filter(|(_, n)| n.display != Display::None)
            .map(|(s, _)| s.0)
            .collect()
    }

    #[test]
    fn every_tool_is_one_command_but_goods_is_four() {
        let at = Pos::new(3, 4, 5);
        assert_eq!(commands(Tool::Citizen, at).len(), 1);
        assert_eq!(commands(Tool::Animal(Species::Fernstag), at).len(), 1);
        assert_eq!(commands(Tool::Item(ItemKind::Pick), at).len(), 1);
        let goods = commands(Tool::Goods, at);
        assert_eq!(goods.len(), 4);
        assert!(
            goods
                .iter()
                .all(|c| matches!(c, Command::AddGoods { amount: 200, .. }))
        );
    }

    #[test]
    fn every_arena_button_is_drawn_and_the_pages_toggle_their_shelf() {
        let mut app = app();
        let n = app
            .world_mut()
            .query::<&ArenaButton>()
            .iter(app.world())
            .count();
        assert!(n > 20, "{n} buttons");
        assert!(shown(&mut app).is_empty());
        for page in [Page::Animals, Page::Items, Page::Magic] {
            press(&mut app, Press::Page(page));
            assert_eq!(shown(&mut app), vec![page]);
            press(&mut app, Press::Page(page));
            assert!(shown(&mut app).is_empty(), "a second click closes {page:?}");
        }
    }

    #[test]
    fn tools_toggle_and_a_map_click_places_only_with_a_tool_off_the_ui() {
        let mut app = app();
        let at = Pos::new(6, 6, sim::ARENA_SURFACE);
        app.world_mut().resource_mut::<View>().hover = Some(at);
        let count = |app: &mut App| {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            sim.world.apply_pending();
            sim.world.citizens().iter().count()
        };
        let start = count(&mut app);
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        mouse.press(MouseButton::Left);
        app.update();
        assert_eq!(count(&mut app), start, "no tool, nothing placed");
        press(&mut app, Press::Tool(Tool::Citizen));
        assert_eq!(app.world().resource::<Arena>().tool, Some(Tool::Citizen));
        assert_eq!(count(&mut app), start, "the button press places nothing");
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        mouse.press(MouseButton::Left);
        let ids: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<ArenaButton>>()
            .iter(app.world())
            .collect();
        for id in ids {
            app.world_mut().entity_mut(id).insert(Hovered(false));
        }
        app.world_mut().resource_mut::<View>().pointer_on_ui = false;
        app.update();
        assert_eq!(count(&mut app), start + 1);
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        app.world_mut().resource_mut::<View>().pointer_on_ui = false;
        app.update();
        assert_eq!(
            count(&mut app),
            start + 1,
            "holding the pointer still places nothing"
        );
        app.world_mut().resource_mut::<View>().pointer_on_ui = true;
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        mouse.press(MouseButton::Left);
        app.update();
        assert_eq!(
            count(&mut app),
            start + 1,
            "a click on the UI places nothing"
        );
        press(&mut app, Press::Tool(Tool::Citizen));
        assert_eq!(
            app.world().resource::<Arena>().tool,
            None,
            "again turns it off"
        );
    }

    #[test]
    fn step_pause_and_speed_buttons_drive_the_clock() {
        let mut app = app();
        let tick = |app: &App| app.world().resource::<Sim>().world.tick();
        let t0 = tick(&app);
        press(&mut app, Press::Step(10));
        assert_eq!(tick(&app), t0 + 10);
        assert!(app.world().resource::<Sim>().paused, "Step pauses");
        press(&mut app, Press::Speed(2));
        let sim = app.world().resource::<Sim>();
        assert!(!sim.paused && sim.speed == 2);
        press(&mut app, Press::Pause);
        assert!(app.world().resource::<Sim>().paused);
        press(&mut app, Press::Pause);
        assert!(!app.world().resource::<Sim>().paused);
        press(&mut app, Press::Step(1));
        assert_eq!(tick(&app), t0 + 11);
        assert!(
            app.world()
                .resource::<View>()
                .status
                .as_deref()
                .is_none_or(|s| !s.contains("Autosave")),
            "the arena has no save folder, so it never autosaves"
        );
        let _ = world_sim;
    }
}
