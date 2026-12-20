//! The "next thing" row of the right column: the top need the colony does
//! not meet, with its Fix. It is gone when nothing is unmet.

use crate::*;

/// The row's frame; its children are the words and the Fix button.
#[derive(Component)]
pub(crate) struct NextThing;

/// What the row says: the need's line and the Fix it leads to.
pub(crate) type Next = (String, alerts::FixKind);

/// Rereads the needs report once a refresh and rebuilds the row when its
/// words change. `Local` holds the last read and what is drawn.
pub(crate) fn next_thing(
    mut commands: Commands,
    sim: Res<Sim>,
    mut seen: Local<(Option<planner::Snapshot>, Option<Next>)>,
    mut row: Query<(Entity, &mut Node), With<NextThing>>,
) {
    let Ok((entity, mut node)) = row.single_mut() else {
        return;
    };
    let tick = sim.world.tick();
    if seen.0.as_ref().is_none_or(|s| s.stale(tick)) {
        seen.0 = Some(planner::Snapshot::take(&sim.world));
    }
    let now = seen.0.as_ref().and_then(planner::next_need);
    let drawn = node.display == Display::Flex;
    if drawn == now.is_some() && seen.1 == now {
        return;
    }
    commands.entity(entity).despawn_related::<Children>();
    node.display = if now.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Some((text, fix)) = &now {
        let words = commands
            .spawn((
                Text::new(format!("Next: {text}")),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        let button = commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                UiButton(Action::Fix(*fix)),
            ))
            .with_child((
                Text::new("Fix"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
            ))
            .id();
        commands.entity(entity).add_children(&[words, button]);
    }
    seen.1 = now;
}

/// The row, hidden until a need is unmet.
pub(crate) fn spawn(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            Node {
                display: Display::None,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(Color::srgb_u8(110, 80, 20)),
            NextThing,
        ))
        .id()
}
