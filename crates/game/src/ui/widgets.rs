//! The parts a page is made of. Each makes cells or blocks, so a test can
//! read the same words and actions whatever the drawing does with them.

use super::page::{Block, Cell, Col, Row, Tone};
use crate::Action;
use crate::render::icons::Icon;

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

/// A column wider than a number needs gives up some of its width in a
/// narrow list; a narrow one keeps it.
fn default_least(width: f32) -> f32 {
    if width <= 80.0 {
        width
    } else {
        (width * 0.4).max(60.0)
    }
}

pub(crate) fn table(cols: &[(&str, f32)], rows: Vec<Row>) -> Block {
    let cols = cols
        .iter()
        .map(|&(title, width)| Col {
            title: title.to_string(),
            width,
            least: default_least(width),
            icon: None,
        })
        .collect();
    Block::Table(cols, rows)
}

/// Lets the columns numbered `which` shrink to `least` pixels when the
/// table is wider than the list it is drawn in.
pub(crate) fn flex(block: Block, which: &[usize], least: f32) -> Block {
    match block {
        Block::Table(mut cols, rows) => {
            for &i in which {
                if let Some(col) = cols.get_mut(i) {
                    col.least = least.min(col.width);
                }
            }
            Block::Table(cols, rows)
        }
        other => other,
    }
}

/// A table with a picture before each column title that has one. The
/// words stay the same.
pub(crate) fn with_icons(block: Block, icons: &[Option<Icon>]) -> Block {
    match block {
        Block::Table(mut cols, rows) => {
            for (col, icon) in cols.iter_mut().zip(icons) {
                col.icon = *icon;
            }
            Block::Table(cols, rows)
        }
        other => other,
    }
}

/// A page with its title and blocks.
pub(crate) fn frame(title: &str, blocks: Vec<Block>) -> Vec<Block> {
    let mut page = vec![Block::Header(Cell::text(title))];
    page.extend(blocks);
    page
}

/// A table row with no click of its own.
pub(crate) fn row(cells: Vec<Cell>) -> Row {
    Row {
        action: None,
        cells,
        flat: None,
    }
}

/// A table row that is one click, reading as one old-style line.
pub(crate) fn pick_row(action: Action, label: impl Into<String>) -> Row {
    row(vec![Cell::new(Some(action), label)])
}

/// Old-style cells made into page cells.
pub(crate) fn cells(line: Vec<(Option<Action>, String)>) -> Vec<Cell> {
    line.into_iter().map(|(a, l)| Cell::new(a, l)).collect()
}
