//! What the player needs to know about the citizen they are: name, needs
//! and health along the bottom, and the fort's latest news at the top.

use super::view::Session;
use crate::Sim;
use crate::hud::citizen_name;
use crate::ui::theme;
use crate::view::View;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sim::{CitizenId, HEALTH, HURT_AT, Need, Stage, World};

const WIDTH: f32 = 130.0;
/// Seconds a line of news stays up while time runs.
const NEWS_STAYS: f32 = 8.0;

/// Health, then each need, in the order they are drawn.
const NAMES: [&str; 4] = ["Health", "Food", "Drink", "Sleep"];
const NEEDS: [Need; 3] = [Need::Hunger, Need::Thirst, Need::Sleep];

#[derive(Component)]
pub(super) struct Gauge(pub(super) usize);

#[derive(Component)]
pub(super) struct Name;

#[derive(Component)]
pub(super) struct News {
    line: Option<String>,
    age: f32,
}

/// How full each gauge is, from 0 to 1, and its colour.
pub(super) fn gauges(world: &World, who: CitizenId) -> [(f32, Color); 4] {
    let Some(c) = world.citizens().get(who) else {
        return [(0.0, theme::BAD); 4];
    };
    let harm = c.body.harm().min(HEALTH);
    let health = 1.0 - f32::from(harm) / f32::from(HEALTH);
    let tint = match harm {
        0 => theme::GOOD,
        h if h < HURT_AT => theme::WARN,
        _ => theme::BAD,
    };
    let [food, drink, sleep] = NEEDS.map(|need| {
        let left = 1.0 - f32::from(c.needs.get(need)) / f32::from(need.def().limit);
        let tint = match c.needs.stage(need) {
            Stage::Fine => theme::GOOD,
            Stage::Seek => theme::WARN,
            Stage::Urgent | Stage::Critical => theme::BAD,
        };
        (left, tint)
    });
    [(health, tint), food, drink, sleep]
}

fn name(world: &World, who: CitizenId) -> String {
    let Some(c) = world.citizens().get(who) else {
        return String::new();
    };
    let name = citizen_name(world, c);
    if world.asleep(who) {
        format!("{name}, asleep")
    } else {
        name
    }
}

/// Everything here hangs from the entity returned.
pub(super) fn spawn(commands: &mut Commands, camera: Entity) -> Entity {
    let label = |text: &str| {
        (
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(theme::Size::Body.px()),
                ..default()
            },
            TextLayout::no_wrap(),
        )
    };
    let panel = |place: Node| (place, BackgroundColor(crate::shell_spawn::PANEL));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(8.0)),
                ..default()
            },
            Pickable::IGNORE,
            UiTargetCamera(camera),
        ))
        .with_children(|root| {
            super::hands::spawn(root);
            root.spawn((
                panel(Node {
                    // Clear of the buttons in the top left corner.
                    margin: UiRect::top(Val::Px(32.0)),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    ..default()
                }),
                Visibility::Hidden,
                News {
                    line: None,
                    age: 0.0,
                },
            ))
            .with_child(label(""));
            root.spawn(panel(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(4.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                ..default()
            }))
            .with_children(|box_| {
                box_.spawn((label(""), Name));
                box_.spawn(Node {
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|row| {
                    for (i, name) in NAMES.into_iter().enumerate() {
                        row.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|one| {
                            one.spawn(label(name));
                            one.spawn((
                                Node {
                                    width: Val::Px(WIDTH),
                                    height: Val::Px(theme::BAR_HEIGHT),
                                    ..default()
                                },
                                BackgroundColor(theme::BAR_BACK),
                            ))
                            .with_child((
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(theme::GOOD),
                                Gauge(i),
                            ));
                        });
                    }
                });
                let font = TextFont {
                    font_size: FontSize::Px(theme::Size::Body.px()),
                    ..default()
                };
                super::slots::spawn(box_, font);
            });
        })
        .id()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn hud(
    time: Res<Time>,
    sim: Res<Sim>,
    view: Res<View>,
    session: Option<Res<Session>>,
    mut bars: Query<(&Gauge, &mut Node, &mut BackgroundColor)>,
    mut names: Query<&mut Text, With<Name>>,
    mut news: Query<(&mut News, &mut Visibility, &Children)>,
    mut texts: Query<&mut Text, Without<Name>>,
) {
    let Some(session) = session else {
        return;
    };
    let full = gauges(&sim.world, session.who);
    for (gauge, mut node, mut color) in &mut bars {
        let (part, tint) = full[gauge.0];
        let width = Val::Percent((part * 100.0).round());
        if node.width != width {
            node.width = width;
        }
        if color.0 != tint {
            color.0 = tint;
        }
    }
    let name = name(&sim.world, session.who);
    for mut text in &mut names {
        if text.0 != name {
            text.0.clone_from(&name);
        }
    }
    for (mut news, mut shown, children) in &mut news {
        if news.line != view.status {
            news.line.clone_from(&view.status);
            news.age = 0.0;
            for child in children {
                if let Ok(mut text) = texts.get_mut(*child) {
                    text.0 = news.line.clone().unwrap_or_default();
                }
            }
        } else if !sim.paused {
            news.age += time.delta_secs();
        }
        let up = news.line.is_some() && news.age < NEWS_STAYS;
        shown.set_if_neq(if up {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
