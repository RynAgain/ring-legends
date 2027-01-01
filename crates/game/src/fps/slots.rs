//! The nine slots along the bottom: what the player's citizen carries and
//! which of it is in hand.

use super::atlas::{Tex, image};
use super::view::Session;
use crate::Sim;
use crate::hud::item_text;
use crate::render::{Goods, ItemLook, goods_name};
use crate::shell_spawn::button_color;
use crate::systems::scroll_notches;
use crate::ui::theme;
use crate::view::View;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{BAG_SLOTS, Command, Deed, Load, World};

pub(super) const DIGITS: [KeyCode; BAG_SLOTS] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];
const SIDE: f32 = 44.0;
const PICTURE: f32 = 32.0;
/// Trackpad pixels to a slot.
const PIXELS: f32 = 30.0;

#[derive(Component)]
pub(super) struct Slot(pub(super) usize);

#[derive(Component)]
pub(super) struct Picture(usize);

/// How many units are in the slot.
#[derive(Component)]
pub(super) struct Count(pub(super) usize);

/// The name of what is in hand.
#[derive(Component)]
pub(super) struct InHand;

pub(super) fn load_text(world: &World, load: Load) -> String {
    match load {
        Load::Item(id) => world
            .items()
            .get(id)
            .map_or_else(String::new, |item| item_text(world, item)),
        Load::Goods { material, amount } => format!("{amount} {}", goods_name(world, material)),
    }
}

fn look(world: &World, load: Load) -> Option<Tex> {
    match load {
        Load::Item(id) => world.items().get(id).map(|item| {
            Tex::Item(ItemLook {
                kind: item.kind,
                material: item.material,
                quality: item.quality,
                below: [None; 2],
                more: false,
            })
        }),
        // A few units are a speck in the corner of a tile.
        Load::Goods { material, .. } => Goods::new(material, u16::MAX).map(Tex::Goods),
    }
}

pub(super) fn spawn(panel: &mut ChildSpawnerCommands, font: TextFont) {
    panel.spawn((
        Text::new(""),
        font.clone(),
        TextLayout::no_wrap(),
        Node {
            min_height: Val::Px(theme::Size::Body.px() * 1.2),
            ..default()
        },
        InHand,
    ));
    panel
        .spawn(Node {
            column_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for n in 0..BAG_SLOTS {
                row.spawn((
                    Hovered::default(),
                    Node {
                        width: Val::Px(SIDE),
                        height: Val::Px(SIDE),
                        border: UiRect::all(Val::Px(2.0)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    BorderColor::all(Color::NONE),
                    Slot(n),
                ))
                .with_children(|slot| {
                    slot.spawn((
                        Node {
                            width: Val::Px(PICTURE),
                            height: Val::Px(PICTURE),
                            ..default()
                        },
                        ImageNode::default(),
                        Visibility::Hidden,
                        Picture(n),
                    ));
                    slot.spawn((
                        Text::new(""),
                        font.clone(),
                        TextShadow::default(),
                        Node {
                            position_type: PositionType::Absolute,
                            right: Val::Px(2.0),
                            bottom: Val::Px(0.0),
                            ..default()
                        },
                        Count(n),
                    ));
                });
            }
        });
}

/// Which slot is asked for: by its number, by the wheel going round them,
/// or by a click on it.
pub(super) fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    wheel: Option<Res<AccumulatedMouseScroll>>,
    mut sim: ResMut<Sim>,
    session: Option<ResMut<Session>>,
    slots: Query<(&Hovered, &Slot)>,
) {
    let Some(mut session) = session else {
        return;
    };
    let Some(bag) = sim.world.bag() else {
        return;
    };
    let hand = bag.hand;
    let mut wanted = DIGITS
        .iter()
        .position(|&key| keys.just_pressed(key))
        .map(|n| n as u8);
    if session.looking() {
        if let Some(wheel) = wheel {
            session.wheel += scroll_notches(wheel.delta.y, wheel.unit, PIXELS);
        }
        let notches = session.wheel.trunc();
        if notches != 0.0 {
            session.wheel -= notches;
            let n = (i32::from(hand) - notches as i32).rem_euclid(BAG_SLOTS as i32);
            wanted = wanted.or(Some(n as u8));
        }
    } else if mouse.just_pressed(MouseButton::Left) {
        let clicked = slots.iter().find(|(hovered, _)| hovered.get());
        wanted = wanted.or(clicked.map(|(_, slot)| slot.0 as u8));
    }
    if let Some(slot) = wanted.filter(|&n| n != hand) {
        sim.world.submit(Command::HoldSlot { slot });
    }
    if keys.just_pressed(KeyCode::KeyQ) && session.looking() {
        let here = sim.world.citizens().get(session.who).map(|c| c.pos);
        if let Some(at) = here {
            sim.world.submit(Command::Do {
                at,
                deed: Deed::Drop,
            });
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn show(
    sim: Res<Sim>,
    view: Res<View>,
    session: Option<ResMut<Session>>,
    mut images: ResMut<Assets<Image>>,
    mut slots: Query<(&Slot, &Hovered, &mut BackgroundColor, &mut BorderColor)>,
    mut pictures: Query<(&Picture, &mut ImageNode, &mut Visibility)>,
    mut counts: Query<(&Count, &mut Text), Without<InHand>>,
    mut names: Query<&mut Text, With<InHand>>,
) {
    let Some(mut session) = session.filter(|_| view.first_person.is_some()) else {
        return;
    };
    let session = &mut *session;
    let world = &sim.world;
    let (loads, hand) = world
        .bag()
        .map_or(([None; BAG_SLOTS], 0), |b| (b.slots, usize::from(b.hand)));
    for (slot, hovered, mut back, mut edge) in &mut slots {
        let hovered = hovered.get() && !session.looking();
        back.set_if_neq(BackgroundColor(button_color(false, hovered)));
        let held = if slot.0 == hand {
            Color::WHITE
        } else {
            Color::NONE
        };
        edge.set_if_neq(BorderColor::all(held));
    }
    for (picture, mut node, mut shown) in &mut pictures {
        let tex = loads[picture.0].and_then(|load| look(world, load));
        if let Some(tex) = tex {
            let drawn = session
                .icons
                .entry(tex)
                .or_insert_with(|| images.add(image(session.art.as_ref(), tex)));
            if node.image != *drawn {
                node.image = drawn.clone();
            }
        }
        shown.set_if_neq(if tex.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let set = |mut text: Mut<Text>, wanted: String| {
        if text.0 != wanted {
            text.0 = wanted;
        }
    };
    for (count, text) in &mut counts {
        let amount = match loads[count.0] {
            Some(Load::Goods { amount, .. }) => amount.to_string(),
            _ => String::new(),
        };
        set(text, amount);
    }
    for text in &mut names {
        let name = loads[hand].map_or_else(String::new, |load| load_text(world, load));
        set(text, name);
    }
}
