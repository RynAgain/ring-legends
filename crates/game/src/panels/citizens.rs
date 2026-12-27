//! The citizens panel: a table, the ones needing attention first in a
//! big colony.

use super::*;
use crate::render::icons::Icon;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use sim::Mood;

/// Above this many citizens the list starts with those needing attention.
pub(crate) const ATTENTION_ABOVE: usize = 20;

/// Wide enough for a need's picture and a short bar; its name shows on hover.
const NEED_WIDTH: f32 = 38.0;
/// What the words columns are squeezed to in a narrow hub.
const WORDS_LEAST: f32 = 56.0;

const COLUMNS: [(&str, f32); 6] = [
    ("Name", 130.0),
    ("Doing", 130.0),
    ("Food", NEED_WIDTH),
    ("Drink", NEED_WIDTH),
    ("Sleep", NEED_WIDTH),
    ("Mood", 80.0),
];

/// The cell that switches citizen lists between arrival order and
/// those needing attention first.
pub(crate) fn sort_cell(attention: bool) -> PanelLine {
    let how = if attention { "attention" } else { "arrived" };
    (Some(Action::ToggleSort), format!("Sort: {how}"))
}

/// Whether the list leads with those needing attention: by default in a
/// big colony, and the sort cell turns that round.
pub(crate) fn sorts_by_attention(citizens: usize, turned: bool) -> bool {
    (citizens > ATTENTION_ABOVE) != turned
}

fn stage_tone(stage: Stage) -> Tone {
    match stage {
        Stage::Fine => Tone::Good,
        Stage::Seek | Stage::Urgent => Tone::Warn,
        Stage::Critical => Tone::Bad,
    }
}

fn mood_tone(mood: Mood) -> Tone {
    match mood {
        Mood::Happy | Mood::Content => Tone::Normal,
        Mood::Unhappy => Tone::Warn,
        Mood::Miserable | Mood::CloseToBreaking => Tone::Bad,
    }
}

pub(crate) fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn citizen_row(world: &World, id: CitizenId, c: &sim::Citizen) -> Row {
    let mut cells = vec![
        Cell::text(hud::citizen_name(world, c)),
        Cell::text(hud::doing(world, id, c)).tone(Tone::Dim),
    ];
    for need in Need::ALL {
        let left = 1.0 - f32::from(c.needs.get(need)) / f32::from(need.def().limit);
        cells.push(widgets::bar(
            left,
            stage_tone(c.needs.stage(need)),
            NEED_WIDTH,
        ));
    }
    let mood = c.mood();
    cells.push(Cell::text(capital(mood.words())).tone(mood_tone(mood)));
    Row {
        action: Some(Action::SelectCitizen(id)),
        cells,
        flat: Some((
            Some(Action::SelectCitizen(id)),
            hud::citizen_line(world, id, c),
        )),
    }
}

fn matches(row: &Row, filter: &str) -> bool {
    let filter = filter.to_lowercase();
    row.flat
        .as_ref()
        .is_some_and(|(_, line)| line.to_lowercase().contains(&filter))
}

/// The citizens panel: a sort cell, a find cell, then a table row a
/// citizen. `typing` is the find text being typed, if any.
pub(crate) fn citizens_page(
    world: &World,
    turned: bool,
    filter: &str,
    typing: Option<&str>,
) -> Page {
    let attention = sorts_by_attention(world.citizens().len(), turned);
    let shown = typing.unwrap_or(filter);
    let mut find = vec![Cell::new(
        Some(Action::Edit(Field::CitizenFilter)),
        format!("Find: {shown}{}", if typing.is_some() { "_" } else { "" }),
    )];
    if !filter.is_empty() || typing.is_some_and(|t| !t.is_empty()) {
        find.push(Cell::new(Some(Action::ClearFilter), "Clear"));
    }
    let rows: Vec<Row> = hud::sorted_citizens(world, attention)
        .into_iter()
        .map(|(id, c)| citizen_row(world, id, c))
        .filter(|row| matches(row, shown))
        .collect();
    let mut blocks = vec![
        Block::Header(Cell::text("Citizens (F2)")),
        Block::Line(vec![Cell::new(
            sort_cell(attention).0,
            sort_cell(attention).1,
        )]),
        Block::Line(find),
    ];
    if rows.is_empty() {
        blocks.push(Block::Empty("No one matches".to_string()));
    } else {
        let icons = [
            None,
            None,
            Some(Icon::Need(Need::Hunger)),
            Some(Icon::Need(Need::Thirst)),
            Some(Icon::Need(Need::Sleep)),
            None,
        ];
        let table = widgets::with_icons(widgets::table(&COLUMNS, rows), &icons);
        blocks.push(widgets::flex(table, &[0, 1, 5], WORDS_LEAST));
    }
    Page { blocks }
}
