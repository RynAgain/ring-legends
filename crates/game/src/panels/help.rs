//! The key help: a table a section, narrowed by a find field.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

const COLUMNS: [(&str, f32); 2] = [("Key", 190.0), ("Does", 640.0)];

fn matches(key: &str, what: &str, filter: &str) -> bool {
    let filter = filter.to_lowercase();
    key.to_lowercase().contains(&filter) || what.to_lowercase().contains(&filter)
}

fn row(key: String, what: &str) -> Row {
    Row {
        action: None,
        cells: vec![Cell::text(key), Cell::text(what)],
        flat: None,
    }
}

/// The help overlay's page, built from the bindings themselves. `typing`
/// is the find text being typed, if any.
pub(crate) fn help_page(binds: &[Bind], filter: &str, typing: Option<&str>) -> Page {
    let shown = typing.unwrap_or(filter);
    let mut find = vec![Cell::new(
        Some(Action::Edit(Field::HelpFilter)),
        format!("Find: {shown}{}", if typing.is_some() { "_" } else { "" }),
    )];
    if !shown.is_empty() {
        find.push(widgets::button("Clear", Action::ClearHelpFilter));
    }
    find.push(widgets::button("Close", Action::ToggleHelp));
    let mut blocks = widgets::frame("Keys (F1)", vec![Block::Line(find)]);
    let mut any = false;
    for (when, title) in [
        (When::Always, "Tools and options"),
        (When::Shift, "With Shift held"),
        (When::Ctrl, "With Ctrl held"),
        (When::Stamping, "With the stamp tool"),
    ] {
        let rows: Vec<Row> = binds
            .iter()
            .filter(|k| k.0 == when)
            .filter(|k| matches(&key_name(k.1), k.3, shown))
            .map(|k| row(key_name(k.1), k.3))
            .collect();
        if !rows.is_empty() {
            any = true;
            blocks.push(Block::Section(title.to_string()));
            blocks.push(widgets::table(&COLUMNS, rows));
        }
    }
    let mouse: Vec<Row> = OTHER_KEYS
        .iter()
        .filter(|(key, what)| matches(key, what, shown))
        .map(|&(key, what)| row(key.to_string(), what))
        .collect();
    if !mouse.is_empty() {
        any = true;
        blocks.push(Block::Section("Mouse".to_string()));
        blocks.push(widgets::table(&COLUMNS, mouse));
    }
    if !any {
        blocks.push(Block::Note("No key matches".to_string(), Tone::Dim));
    }
    Page { blocks }
}
