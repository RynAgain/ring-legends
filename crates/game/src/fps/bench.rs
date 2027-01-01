//! The list of what the citizen can make at the bench they look at.

use super::hands::{Choice, What, label, text_of};
use crate::names::{cost_word, input_text, product_text};
use crate::pages::title_of;
use crate::shell_spawn::{PANEL, button_color};
use crate::ui::theme;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sim::{Deed, Lack, Pos, World, material};

/// More recipes than this go in two columns.
const ONE_COLUMN: usize = 13;

fn lack_text(lack: Lack) -> String {
    match lack {
        Lack::Goods(m, n) => format!("Needs {n} {}", cost_word(m)),
        Lack::Kinds(1) => "Needs 1 more kind of food".into(),
        Lack::Kinds(n) => format!("Needs {n} more kinds of food"),
        Lack::Barrel => "Needs an empty barrel".into(),
        Lack::Item(kind) => format!("Needs 1 {}", crate::names::item_name(kind)),
        Lack::Cast => "Needs magma and water".into(),
        Lack::Arcane => "Needs arcane skill".into(),
        Lack::Power => "Runs on power".into(),
        Lack::Magma => "Needs magma in reach".into(),
    }
}

fn dim(text: String) -> impl Bundle {
    (label(text), TextColor(theme::DIM))
}

fn button(row: &mut ChildSpawnerCommands, choice: Choice, text: String) {
    row.spawn((
        Hovered::default(),
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(button_color(false, false)),
        choice,
    ))
    .with_child(label(text));
}

/// `others` is what else there is to do where the eye rests.
pub(super) fn open(
    commands: &mut Commands,
    world: &World,
    camera: Entity,
    bench: Pos,
    others: &[(Pos, What)],
) -> Entity {
    let shop = &world.workshops()[&bench];
    let recipes = shop.kind.base_recipes();
    let count = recipes.len();
    let columns = if count > ONE_COLUMN { 2 } else { 1 };
    let width = [620.0, 1240.0][columns - 1];
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Px(44.0),
                width: Val::Px(width),
                margin: UiRect::left(Val::Px(-width / 2.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            UiTargetCamera(camera),
        ))
        .with_children(|panel| {
            panel.spawn(label(title_of(shop.kind)));
            panel
                .spawn(Node {
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|sides| {
                    for part in recipes.chunks(count.div_ceil(columns)) {
                        let column = Node {
                            flex_direction: FlexDirection::Column,
                            flex_basis: Val::Px(0.0),
                            flex_grow: 1.0,
                            row_gap: Val::Px(2.0),
                            ..default()
                        };
                        sides.spawn(column).with_children(|rows| {
                            for &recipe in part {
                                row(rows, world, bench, recipe as u8);
                            }
                        });
                    }
                });
            if !others.is_empty() {
                let wrap = Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(2.0),
                    row_gap: Val::Px(2.0),
                    ..default()
                };
                panel.spawn(wrap).with_children(|row| {
                    for &(at, what) in others {
                        button(row, Choice(at, what), text_of(world, at, what));
                    }
                });
            }
        })
        .id()
}

fn row(rows: &mut ChildSpawnerCommands, world: &World, bench: Pos, recipe: u8) {
    let made = world.workshops()[&bench].kind.recipes()[usize::from(recipe)];
    let from = if made.input == material::WATER {
        "magma and water".to_string()
    } else {
        input_text(made)
    };
    let node = Node {
        align_items: AlignItems::Center,
        column_gap: Val::Px(2.0),
        ..default()
    };
    rows.spawn(node).with_children(|row| {
        let name = Node {
            flex_grow: 1.0,
            padding: UiRect::right(Val::Px(8.0)),
            ..default()
        };
        row.spawn(name)
            .with_child(label(format!("{} <- {from}", product_text(made))));
        match world.can_make(bench, recipe) {
            Ok(()) => {
                let make = |on| What::Do(Deed::Make { recipe, on });
                button(row, Choice(bench, make(false)), "Make".into());
                button(row, Choice(bench, make(true)), "Keep making".into());
            }
            Err(lack) => {
                let node = Node {
                    padding: UiRect::right(Val::Px(8.0)),
                    ..default()
                };
                row.spawn(node).with_child(dim(lack_text(lack)));
            }
        }
        button(row, Choice(bench, What::Queue(recipe)), "Order".into());
    });
}
