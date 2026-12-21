//! The storyteller panel: a form of difficulty and the pause switch, then
//! the budget and the last decisions.

use super::*;
use crate::ui::{Block, Cell, Tone, widgets};

const DIFFICULTIES: [sim::Difficulty; 3] = [
    sim::Difficulty::Gentle,
    sim::Difficulty::Standard,
    sim::Difficulty::Harsh,
];

/// The storyteller panel: difficulty and pause rows, the budget and the
/// last decisions, newest first.
pub(crate) fn storyteller_page(world: &World) -> Page {
    let paused = if world.threats_paused() { "on" } else { "off" };
    let now = world.difficulty();
    let choices: Vec<(&str, Action, bool)> = DIFFICULTIES
        .iter()
        .map(|&d| (d.name(), Action::SetDifficulty(d), d == now))
        .collect();
    let dig_now = world.siege_dig();
    let dig_choices: Vec<(&str, Action, bool)> = sim::SiegeDig::ALL
        .iter()
        .map(|&m| (m.name(), Action::SetSiegeDig(Some(m)), m == dig_now))
        .collect();
    let mut blocks = widgets::frame(
        "Storyteller",
        vec![
            Block::Line(vec![Cell::new(
                Some(Action::CycleDifficulty),
                format!("Difficulty: {}", now.name()),
            )]),
            widgets::radio(&choices),
            Block::Line(vec![Cell::new(
                None,
                format!(
                    "Siege digging: {}{}",
                    world.siege_dig().name(),
                    if world.siege_dig_picked() {
                        ""
                    } else {
                        " (storyteller)"
                    }
                ),
            )]),
            widgets::radio(&dig_choices),
            Block::Line(vec![Cell::new(
                Some(Action::SetSiegeDig(None)),
                "Siege digging: follow storyteller".to_string(),
            )]),
            Block::Line(vec![widgets::toggle(
                &format!("Pause threats: {paused}"),
                world.threats_paused(),
                Action::TogglePauseThreats,
            )]),
            Block::Note(
                format!("Threat budget: {}", world.threat_budget()),
                Tone::Normal,
            ),
        ],
    );
    if world.recovery_days_left() > 0 {
        blocks.push(Block::Note(
            format!("Recovering: {} days left", world.recovery_days_left()),
            Tone::Warn,
        ));
    }
    blocks.extend(
        world
            .director_log()
            .map(|l| Block::Note(l.to_string(), Tone::Dim)),
    );
    Page { blocks }
}

pub(crate) fn storyteller_rows(world: &World) -> Vec<PanelRow> {
    storyteller_page(world).flatten()
}
