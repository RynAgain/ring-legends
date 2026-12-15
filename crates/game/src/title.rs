//! The title screen: start a colony, carry on from the newest save, load
//! another one, or quit.

use crate::{Screen, Sim, button_color, new_sim, saves};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    New,
    Continue(String),
    Saves,
    Load(String),
    Back,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Saves,
}

/// The buttons on a page, top to bottom. Continue and Load only show when
/// there is a save to carry on from.
pub fn entries(page: Page, saved: &[saves::Saved], now: SystemTime) -> Vec<(Choice, String)> {
    let when = |s: &saves::Saved| format!("{}, {}", label(&s.name), saves::age(now, s.written));
    match page {
        Page::Main => {
            let mut out = vec![(Choice::New, "New colony".to_owned())];
            if let Some(newest) = saved.first() {
                out.push((
                    Choice::Continue(newest.name.clone()),
                    format!("Continue ({})", when(newest)),
                ));
                out.push((Choice::Saves, "Load".to_owned()));
            }
            out.push((Choice::Quit, "Quit".to_owned()));
            out
        }
        Page::Saves => saved
            .iter()
            .map(|s| (Choice::Load(s.name.clone()), when(s)))
            .chain([(Choice::Back, "Back".to_owned())])
            .collect(),
    }
}

fn label(name: &str) -> &str {
    match name {
        saves::AUTO => "Autosave",
        saves::QUICK => "Quicksave",
        other => other,
    }
}

#[derive(Component)]
struct TitleButton(Choice);

#[derive(Component)]
struct Menu;

#[derive(Component)]
struct Status;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Title), open)
        .add_systems(Update, click.run_if(in_state(Screen::Title)));
}

fn open(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(Screen::Title)));
    let text = |s: &str, size: f32| {
        (
            Text::new(s),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
        )
    };
    let menu = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: Val::Px(8.0),
                min_width: Val::Px(280.0),
                ..default()
            },
            Menu,
        ))
        .id();
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(24.0),
                ..default()
            },
            DespawnOnExit(Screen::Title),
        ))
        .with_child(text("Ring Legends", 44.0))
        .add_child(menu)
        .with_child((text("", 14.0), Status));
    fill(&mut commands, menu, Page::Main);
}

fn fill(commands: &mut Commands, menu: Entity, page: Page) {
    let saved = saves::user_dir().map_or_else(Vec::new, |d| saves::list(&d));
    commands.entity(menu).despawn_related::<Children>();
    for (choice, label) in entries(page, &saved, SystemTime::now()) {
        let button = commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                TitleButton(choice),
            ))
            .with_child((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(17.0),
                    ..default()
                },
            ))
            .id();
        commands.entity(menu).add_child(button);
    }
}

fn seed_from_clock() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    mut buttons: Query<(&Hovered, &TitleButton, &mut BackgroundColor)>,
    menu: Query<Entity, With<Menu>>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        *color = BackgroundColor(button_color(false, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            chosen = Some(button.0.clone());
        }
    }
    let (Some(choice), Ok(menu)) = (chosen, menu.single()) else {
        return;
    };
    match choice {
        Choice::New => {
            commands.insert_resource(new_sim(seed_from_clock()));
            next.set(Screen::Playing);
        }
        Choice::Continue(name) | Choice::Load(name) => {
            let loaded = saves::user_dir()
                .ok_or_else(|| "No home folder to keep saves in".to_owned())
                .and_then(|dir| saves::read(&dir, &name));
            match loaded {
                Ok(world) => {
                    commands.insert_resource(Sim::running(world));
                    next.set(Screen::Playing);
                }
                Err(e) => {
                    for mut text in &mut status {
                        text.0 = format!("Could not load: {e}");
                    }
                }
            }
        }
        Choice::Saves => fill(&mut commands, menu, Page::Saves),
        Choice::Back => fill(&mut commands, menu, Page::Main),
        Choice::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn continue_and_load_show_only_with_a_save_and_continue_takes_the_newest() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
        let choices = |page, saved: &[saves::Saved]| -> Vec<Choice> {
            entries(page, saved, now).into_iter().map(|e| e.0).collect()
        };
        assert_eq!(choices(Page::Main, &[]), [Choice::New, Choice::Quit]);
        let saved = [
            saves::Saved {
                name: saves::AUTO.into(),
                written: now - Duration::from_secs(120),
            },
            saves::Saved {
                name: saves::QUICK.into(),
                written: now - Duration::from_secs(7_200),
            },
        ];
        let main = entries(Page::Main, &saved, now);
        assert_eq!(main[1].0, Choice::Continue(saves::AUTO.into()));
        assert_eq!(main[1].1, "Continue (Autosave, 2 minutes ago)");
        assert_eq!(main[2].0, Choice::Saves);
        assert_eq!(
            choices(Page::Saves, &saved),
            [
                Choice::Load(saves::AUTO.into()),
                Choice::Load(saves::QUICK.into()),
                Choice::Back
            ]
        );
        assert_eq!(
            entries(Page::Saves, &saved, now)[1].1,
            "Quicksave, 2 hours ago"
        );
    }
}
