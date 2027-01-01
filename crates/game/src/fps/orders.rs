//! Giving the fort's orders from first person: one is picked from a list,
//! then laid on the tile the eye rests on, or on all from there to where
//! the button is let go.

use super::hands::line;
use super::scene::{Cell, Grid, Kind, LEVEL};
use super::view::{Scenery, Session};
use super::walk::Eye;
use crate::Sim;
use crate::action::Action;
use crate::shell_spawn::{PANEL, button_color};
use crate::tools::{CATEGORIES, Category, Tool, tool_groups};
use crate::view::View;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sim::{Area, DigKind, Furniture, MechKind, Piece, Pos, Shape, World, material};

/// Tiles from the eye that an order reaches.
const REACH: f32 = 16.0;
const SWEPT: Color = Color::srgba(1.0, 0.85, 0.3, 0.3);

/// Zones and stockpiles as drawn in one chunk.
#[derive(Component)]
pub(super) struct Areas;

/// The tiles the order in hand would be laid on.
#[derive(Component)]
pub(super) struct Swept;

/// One button of the list.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) enum Pick {
    Tab(Category),
    Order(Tool),
    /// A number the orders of this tab use; a click moves it on.
    Step(Action),
}

pub(super) fn in_hand(view: &View) -> Option<Tool> {
    (view.tool != Tool::Select).then_some(view.tool)
}

/// What the fort's toolbar calls it, in the middle of a line.
pub(super) fn label(tool: Tool) -> String {
    let mut tools = CATEGORIES.iter().flat_map(|(.., tools)| tools.iter());
    tools
        .find(|&&(t, _)| t == tool)
        .map_or(tool.name(), |&(_, label)| label)
        .to_lowercase()
}

pub(super) fn words(tool: Tool, swept: Option<(Pos, Pos)>) -> String {
    let (wide, long) = swept.map_or((1, 1), |(a, b)| {
        ((a.x - b.x).abs() + 1, (a.y - b.y).abs() + 1)
    });
    if wide * long > 1 {
        format!("{}, {wide} x {long}", tool.name())
    } else {
        tool.name().into()
    }
}

/// Whether `tool` is for something standing in `cell`.
fn stands(tool: Tool, cell: Cell) -> bool {
    let things = cell.things;
    let planned = things.site.is_some() || things.mark.is_some();
    let built = things.piece.is_some() || things.mech.is_some();
    match tool {
        Tool::Fell(_) => things.tree.is_some(),
        Tool::Dig(DigKind::Deconstruct) => built,
        Tool::Cancel | Tool::Activate | Tool::Prioritize => planned,
        Tool::Select => planned || built || things.tree.is_some(),
        _ => false,
    }
}

/// Whether `tool` needs a tile to fill, so that looking at a wall means the
/// tile in front of it.
fn fills(tool: Tool) -> bool {
    !matches!(
        tool,
        Tool::Select
            | Tool::Dig(_)
            | Tool::Flatten
            | Tool::Cancel
            | Tool::Activate
            | Tool::Prioritize
            | Tool::Replace
            | Tool::Convert
            | Tool::Smooth(_)
            | Tool::Engrave(_)
            | Tool::Fell(_)
    )
}

/// Whether `tool` can be laid over a gap, where the eye meets no floor.
fn spans(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Build(Piece::Floor | Piece::Wall | Piece::Mechanism(MechKind::Bridge))
    )
}

/// The tile `tool` would be used on, looking along `way`.
pub(super) fn target(grid: &Grid, eye: &Eye, way: (f32, f32), tool: Tool) -> Option<Pos> {
    let mut tiles = line(grid, eye, way, REACH);
    let mut last = tiles.next()?;
    let floored = |p| {
        let kind = grid.cell(p).kind;
        matches!(kind, Kind::Floor | Kind::Stair | Kind::Ramp | Kind::Liquid)
    };
    for now in tiles {
        let cell = grid.cell(now);
        if now.z < last.z && (floored(last) || spans(tool)) {
            return Some(last);
        }
        if now.z > last.z && floored(now) {
            return matches!(tool, Tool::Select | Tool::Dig(DigKind::Deconstruct)).then_some(now);
        }
        if now.z > last.z && spans(tool) && cell.kind == Kind::Open {
            return Some(now);
        }
        if stands(tool, cell) {
            return Some(now);
        }
        if cell.solid() {
            return Some(if fills(tool) { last } else { now });
        }
        if cell.blocked {
            return Some(now);
        }
        last = now;
    }
    None
}

/// The orders that make sense for what is at `at`.
pub(super) fn fitting(world: &World, at: Pos) -> Vec<Tool> {
    let Some(tile) = world.map().get(at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if tile.designated() || world.sites().contains_key(&at) {
        return vec![Tool::Cancel];
    }
    if let Some(tree) = world.tree_base_at(at).and_then(|b| world.trees().get(&b)) {
        return vec![Tool::Fell(!tree.marked)];
    }
    let stands = world.furniture().contains_key(&at) || world.mechanisms().contains_key(&at);
    let shape = tile.shape();
    if !tile.revealed() {
        return vec![Tool::Dig(DigKind::Floor)];
    }
    if stands || tile.built() {
        out.push(Tool::Dig(DigKind::Deconstruct));
    } else {
        match shape {
            Shape::Wall => out.extend([DigKind::Floor, DigKind::Ramp].map(Tool::Dig)),
            Shape::Floor => out.push(Tool::Dig(DigKind::Channel)),
            Shape::Stair | Shape::Ramp => out.push(Tool::Dig(DigKind::Remove)),
            Shape::Open | Shape::Liquid => {}
        }
    }
    if !stands && shape == Shape::Floor {
        out.push(Tool::Build(Piece::Stair));
    }
    let stone = matches!(shape, Shape::Wall | Shape::Floor) && material::is_rock(tile.material());
    if stone && !world.smoothed_tiles().contains(&at) {
        out.push(Tool::Smooth(true));
    }
    if stone && world.engraving(at).is_none() {
        out.push(Tool::Engrave(true));
    }
    out
}

/// Orders `tool` over everything between the two tiles, on the level of the
/// first.
pub(super) fn give(view: &mut View, sim: &mut Sim, tool: Tool, (from, to): (Pos, Pos)) {
    let held = std::mem::replace(&mut view.tool, tool);
    let command = view.command_in(Some(&sim.world), Area::new(from, Pos { z: from.z, ..to }));
    view.tool = held;
    if let Some(command) = command {
        view.undo.submit(&mut sim.world, sim.era, command, false);
    }
}

/// A belt runs the way the eye looks: 0 is east, then west, south, north.
fn belt(yaw: f32) -> Tool {
    let (x, y) = (-yaw.sin(), -yaw.cos());
    let way = match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
        (true, true, _) => 0,
        (true, false, _) => 1,
        (false, _, true) => 2,
        (false, _, false) => 3,
    };
    Tool::Build(Piece::Furniture(Furniture::Belt(way)))
}

/// Burrows are picked in their own panel, which is in the fort only.
fn offered(tool: Tool) -> bool {
    !matches!(tool, Tool::Burrow(_))
}

fn step_words(view: &View, action: Action) -> String {
    match action {
        Action::PriorityCycle => format!("Priority {}", view.priority.level()),
        Action::WellUp => format!("Levels up: {}", view.well_up),
        _ => format!("Levels down: {}", view.well_down),
    }
}

fn open(commands: &mut Commands, view: &View, camera: Entity, tab: Category) -> Entity {
    let wrap = || Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(2.0),
        row_gap: Val::Px(2.0),
        ..default()
    };
    let button = |row: &mut ChildSpawnerCommands, pick: Pick, lit: bool, text: &str| {
        row.spawn((
            Hovered::default(),
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(button_color(lit, false)),
            pick,
        ))
        .with_child(super::hands::label(text.into()));
    };
    let (_, _, tools) = CATEGORIES.iter().find(|c| c.0 == tab).expect("listed");
    let steps: &[Action] = match tab {
        Category::Dig | Category::Orders => &[Action::PriorityCycle],
        Category::Build => &[Action::WellUp, Action::WellDown],
        _ => &[],
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(44.0),
                width: Val::Px(760.0),
                margin: UiRect::left(Val::Px(-380.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            UiTargetCamera(camera),
        ))
        .with_children(|panel| {
            panel.spawn(wrap()).with_children(|row| {
                for &(category, name, _) in &CATEGORIES {
                    // Stamps are made and placed from above.
                    if category != Category::Stamps {
                        button(row, Pick::Tab(category), category == tab, name);
                    }
                }
            });
            for (heading, tools) in tool_groups(tools) {
                let tools: Vec<_> = tools.into_iter().filter(|t| offered(t.0)).collect();
                if tools.is_empty() {
                    continue;
                }
                panel.spawn(wrap()).with_children(|row| {
                    if !heading.is_empty() {
                        row.spawn(Node {
                            width: Val::Px(90.0),
                            padding: UiRect::vertical(Val::Px(5.0)),
                            ..default()
                        })
                        .with_child(super::hands::label(heading.into()));
                    }
                    row.spawn(Node {
                        flex_basis: Val::Px(0.0),
                        flex_grow: 1.0,
                        ..wrap()
                    })
                    .with_children(|row| {
                        for (tool, name) in tools {
                            button(row, Pick::Order(tool), tool == view.tool, name);
                        }
                    });
                });
            }
            if !steps.is_empty() {
                panel.spawn(wrap()).with_children(|row| {
                    for &step in steps {
                        button(row, Pick::Step(step), false, &step_words(view, step));
                    }
                });
            }
        })
        .id()
}

/// Runs before the hands and the controls, and tells them by `spent` when
/// a click was for the orders.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn orders(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut sim: ResMut<Sim>,
    mut view: ResMut<View>,
    session: Option<ResMut<Session>>,
    mut picks: Query<(&Hovered, &Pick, &mut BackgroundColor)>,
    mut swept: Query<(&mut Transform, &mut Visibility), With<Swept>>,
) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    session.spent = false;
    let clicked = mouse.just_pressed(MouseButton::Left);
    let mut show = std::mem::take(&mut session.asked);
    let open_now = !picks.is_empty();
    for (hovered, &pick, mut color) in &mut picks {
        let lit = match pick {
            Pick::Tab(tab) => tab == session.tab,
            Pick::Order(tool) => tool == view.tool,
            Pick::Step(_) => false,
        };
        color.set_if_neq(BackgroundColor(button_color(lit, hovered.get())));
        if !(clicked && hovered.get()) {
            continue;
        }
        match pick {
            Pick::Order(tool) => view.tool = tool,
            Pick::Tab(tab) => {
                session.tab = tab;
                (show, session.spent) = (true, true);
            }
            Pick::Step(action) => {
                view.act(action);
                (show, session.spent) = (true, true);
            }
        }
    }
    if keys.just_pressed(KeyCode::KeyB) {
        if open_now {
            session.free = false;
        } else {
            show = true;
        }
    }
    if show && session.shown {
        if let Some(menu) = session.menu.take() {
            commands.entity(menu).despawn();
        }
        session.free = true;
        session.menu = Some(open(&mut commands, &view, session.camera, session.tab));
    }

    if view.tool.is_belt() {
        view.tool = belt(session.yaw);
    }
    let order = in_hand(&view).filter(|_| session.looking());
    if order.is_some() && mouse.just_pressed(MouseButton::Right) {
        view.tool = Tool::Select;
        session.spent = true;
    }
    let order = order.filter(|_| !session.spent);
    let way = (session.yaw, session.pitch);
    session.aimed = order.and_then(|tool| target(&session.grid, &session.eye, way, tool));
    let held = clicked || mouse.pressed(MouseButton::Left);
    session.swept = match (session.swept, session.aimed) {
        _ if order.is_none() => None,
        (None, Some(at)) if clicked => Some((at, at)),
        (Some((from, _)), Some(at)) => Some((from, at)),
        (swept, _) => swept,
    };
    if let (Some(tool), Some(span), false) = (order, session.swept, held) {
        session.swept = None;
        give(&mut view, &mut sim, tool, span);
    }
    let span = session.swept.or(session.aimed.map(|at| (at, at)));
    for (mut place, mut shown) in &mut swept {
        let Some((tool, (from, to))) = order.zip(span) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        *place = cover(&session.grid, tool, from, to);
        shown.set_if_neq(Visibility::Inherited);
    }
}

/// Where the box over all an order takes in goes: round a wall, or flat on
/// the floor.
fn cover(grid: &Grid, tool: Tool, from: Pos, to: Pos) -> Transform {
    let round = |p: Pos| match tool {
        Tool::Build(Piece::Furniture(f)) => f.footprint(p),
        _ => vec![p],
    };
    let tiles = || round(from).into_iter().chain(round(to));
    let low = tiles().fold(IVec2::MAX, |v, p| v.min(IVec2::new(p.x, p.y)));
    let high = tiles().fold(IVec2::MIN, |v, p| v.max(IVec2::new(p.x, p.y)));
    let tall = if grid.cell(from).solid() {
        LEVEL + 0.06
    } else {
        0.06
    };
    let size = (high - low + 1).as_vec2() + 0.06;
    let middle = (low + high + 1).as_vec2() / 2.0;
    let y = from.z as f32 * LEVEL - 0.03 + tall / 2.0;
    Transform::from_xyz(middle.x, y, middle.y).with_scale(Vec3::new(size.x, tall, size.y))
}

pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: SWEPT,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        Swept,
        Scenery,
    ));
}

/// Zones and stockpiles show while an order is in hand.
pub(super) fn areas(view: Res<View>, mut drawn: Query<&mut Visibility, With<Areas>>) {
    let wanted = if in_hand(&view).is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut shown in &mut drawn {
        shown.set_if_neq(wanted);
    }
}
