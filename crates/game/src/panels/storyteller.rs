//! The storyteller panel rows.

use super::*;

/// The storyteller panel: difficulty and pause rows, the budget and the
/// last decisions, newest first.
pub(crate) fn storyteller_rows(world: &World) -> Vec<PanelRow> {
    let paused = if world.threats_paused() { "on" } else { "off" };
    let mut rows: Vec<PanelRow> = vec![
        vec![(None, "Storyteller".to_string())],
        vec![(
            Some(Action::CycleDifficulty),
            format!("Difficulty: {}", world.difficulty().name()),
        )],
        vec![(
            Some(Action::TogglePauseThreats),
            format!("Pause threats: {paused}"),
        )],
        vec![(None, format!("Threat budget: {}", world.threat_budget()))],
    ];
    if world.recovery_days_left() > 0 {
        rows.push(vec![(
            None,
            format!("Recovering: {} days left", world.recovery_days_left()),
        )]);
    }
    rows.extend(world.director_log().map(|l| vec![(None, l.to_string())]));
    rows
}
