//! The history panel rows.

use super::*;

/// The history reader's rows, each cell clicking through to its action.
pub(crate) fn history_rows(world: &World, view: &View) -> Vec<PanelRow> {
    let names = legends::names_of_world(world);
    view.legends
        .rows(&names, true)
        .into_iter()
        .map(|row| {
            let first = |i| i == 0;
            row.iter()
                .enumerate()
                .map(|(i, c)| (c.act.map(Action::History), c.spaced(first(i))))
                .collect()
        })
        .collect()
}

/// The colour of each cell of the history reader's rows.
pub(crate) fn history_tints(world: &World, view: &View) -> Vec<Vec<Option<Color>>> {
    let names = legends::names_of_world(world);
    view.legends
        .rows(&names, true)
        .iter()
        .map(|row| row.iter().map(|c| legends::tint(c.look)).collect())
        .collect()
}
