//! The needs panel: what the colony lacks, worst first, each with its Go
//! and Fix.

use super::*;
use crate::ui::{Block, Cell, widgets};

const COLUMNS: [(&str, f32); 1] = [("", 300.0)];

/// The title, then a row a need, as the planner reads them.
pub(crate) fn needs_page(
    snap: Option<&planner::Snapshot>,
    marked: Option<alerts::FixKind>,
) -> Page {
    let mut blocks = vec![Block::Header(Cell::text("Needs (0)"))];
    if let Some(s) = snap {
        blocks.push(widgets::table(&COLUMNS, planner::table(s, marked)));
    }
    Page { blocks }
}
