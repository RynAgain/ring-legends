//! The citizens panel rows.

use super::*;

/// The cell that switches citizen lists between arrival order and
/// those needing attention first.
pub(crate) fn sort_cell(attention: bool) -> PanelLine {
    let how = if attention { "attention" } else { "arrived" };
    (Some(Action::ToggleSort), format!("Sort: {how}"))
}

/// The citizens panel: a sort cell, then a row a citizen.
pub(crate) fn citizen_rows(world: &World, attention: bool) -> Vec<PanelRow> {
    let mut rows = vec![vec![(None, "Citizens (F2)".to_string())]];
    rows.push(vec![sort_cell(attention)]);
    rows.extend(
        hud::citizen_lines(world, attention)
            .into_iter()
            .map(|(id, line)| vec![(Some(Action::SelectCitizen(id)), line)]),
    );
    rows
}
