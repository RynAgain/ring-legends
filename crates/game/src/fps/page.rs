//! The citizen's own page over the view: the one the inspector shows, for
//! whoever is being lived as.

use super::view::Session;
use crate::Sim;
use crate::action::{Action, dispatch};
use crate::scroll::{self, Scroll};
use crate::shell_spawn::{PANEL, UiAlt, UiButton, button_color};
use crate::ui::{inspector, render, shell};
use crate::view::View;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;

/// The frame the page is drawn in.
#[derive(Component)]
pub(super) struct OwnPage;

/// The list its lines go under.
#[derive(Component)]
pub(super) struct OwnLines;

fn open(commands: &mut Commands, camera: Entity) -> Entity {
    let lists = scroll::spawn(
        commands,
        Node::default(),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        },
        Val::Vh(70.0),
        OwnLines,
    );
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(8.0),
                top: Val::Px(44.0),
                width: Val::Px(shell::COLUMN_WIDTH),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(shell::CARD_PAD)),
                ..default()
            },
            // What is behind is lit and close, and would be read with the words.
            BackgroundColor(PANEL.with_alpha(1.0)),
            UiTargetCamera(camera),
            Hovered::default(),
            OwnPage,
        ))
        .add_child(lists.wrapper)
        .id()
}

/// Runs before the hands and the controls, and tells them by `spent` when
/// a click was for the page. It is one of the lists in `menu`, so what
/// closes those closes it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn page(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut sim: ResMut<Sim>,
    mut view: ResMut<View>,
    session: Option<ResMut<Session>>,
    frame: Query<&Hovered, With<OwnPage>>,
    mut list: Query<(Entity, &mut Scroll), With<OwnLines>>,
    mut buttons: Query<(Entity, &Hovered, &UiButton, &mut BackgroundColor)>,
    alts: Query<(Entity, &Hovered, &UiAlt)>,
    parents: Query<&ChildOf>,
    mut shown: Local<(render::Shown, Option<inspector::CardTab>)>,
) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let asked = std::mem::take(&mut session.paged) || keys.just_pressed(KeyCode::KeyC);
    let Ok((lines, mut bar)) = list.single_mut() else {
        if asked && session.shown {
            if let Some(menu) = session.menu.take() {
                commands.entity(menu).despawn();
            }
            view.selected = Some(session.who);
            session.free = true;
            session.menu = Some(open(&mut commands, session.camera));
        }
        return;
    };
    if asked {
        session.free = false;
        return;
    }
    let here = |e: Entity| parents.iter_ancestors(e).any(|a| a == lines);
    let left = mouse.just_pressed(MouseButton::Left);
    let mut clicked = None;
    for (entity, hovered, button, mut color) in &mut buttons {
        if !here(entity) {
            continue;
        }
        if left && hovered.get() {
            clicked = Some(button.0);
        }
        let lit = button_color(view.active(button.0), hovered.get());
        color.set_if_neq(BackgroundColor(lit));
    }
    if mouse.just_pressed(MouseButton::Right) {
        let under = alts.iter().find(|(e, h, _)| h.get() && here(*e));
        clicked = under.map(|(.., alt)| alt.0);
    }
    session.spent |= frame.iter().any(|h| h.get());
    match clicked {
        Some(Action::CloseCard) => {
            session.free = false;
            return;
        }
        Some(action) => dispatch(&mut view, &mut sim, action),
        None => {}
    }
    view.selected = Some(session.who);
    let Some(page) = inspector::citizen_page(&sim, &view) else {
        return;
    };
    if shown.1.replace(view.card_tab) != Some(view.card_tab) {
        bar.bar.move_to(0.0);
    }
    let room = shell::COLUMN_WIDTH - 2.0 * shell::CARD_PAD - shell::LIST_TRACK;
    let now = page.lines_in(room);
    render::sync(&mut commands, lines, &mut shown.0, now, false, None);
}
