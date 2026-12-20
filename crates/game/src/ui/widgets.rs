//! The parts a page is made of. Each makes cells or blocks, so a test can
//! read the same words and actions whatever the drawing does with them.

use super::page::{Block, Cell, Col, Row, Tone};
use crate::Action;

pub(crate) fn button(label: &str, action: Action) -> Cell {
    Cell::new(Some(action), label)
}

/// A short fact, such as "Food 12".
pub(crate) fn chip(label: &str, tone: Tone) -> Cell {
    Cell::text(label).tone(tone)
}

/// Words that open something.
pub(crate) fn link(label: &str, action: Action) -> Cell {
    Cell::new(Some(action), label).tone(Tone::Link)
}

/// A bar filled `full` of the way (0 to 1).
pub(crate) fn bar(full: f32, tone: Tone, width: f32) -> Cell {
    Cell {
        bar: Some(full.clamp(0.0, 1.0)),
        ..Cell::text("").tone(tone).width(width)
    }
}

/// A name, then "-" and "+".
pub(crate) fn stepper(label: &str, down: Action, up: Action) -> Block {
    Block::Line(vec![
        Cell::text(label),
        Cell::new(Some(down), "-"),
        Cell::new(Some(up), "+"),
    ])
}

/// An on/off setting; the label names it, the tone says which it is.
pub(crate) fn toggle(label: &str, on: bool, action: Action) -> Cell {
    Cell::new(Some(action), label).tone(if on { Tone::Good } else { Tone::Normal })
}

/// One of several choices, the chosen one lit.
pub(crate) fn radio(choices: &[(&str, Action, bool)]) -> Block {
    Block::Buttons(
        choices
            .iter()
            .map(|&(label, action, chosen)| toggle(label, chosen, action))
            .collect(),
    )
}

/// Sibling pages, the open one lit.
pub(crate) fn tab_strip(tabs: &[(&str, Action, bool)]) -> Block {
    radio(tabs)
}

pub(crate) fn table(cols: &[(&str, f32)], rows: Vec<Row>) -> Block {
    let cols = cols
        .iter()
        .map(|&(title, width)| Col {
            title: title.to_string(),
            width,
        })
        .collect();
    Block::Table(cols, rows)
}

/// A page with its title and blocks.
pub(crate) fn frame(title: &str, blocks: Vec<Block>) -> Vec<Block> {
    let mut page = vec![Block::Header(Cell::text(title))];
    page.extend(blocks);
    page
}
