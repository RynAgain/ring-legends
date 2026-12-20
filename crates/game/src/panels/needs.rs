//! The needs panel: what the colony lacks, each with its Go and Fix.

use super::*;

/// The title, then a row a need, as the planner reads them.
pub(crate) fn needs_page(
    snap: Option<&planner::Snapshot>,
    marked: Option<alerts::FixKind>,
) -> Page {
    Page::from_rows(planner::rows(snap, marked))
}
