//! How wide a drawn line is, worked out from its words and column widths
//! with the same rules the renderer sizes cells by, so a test can say
//! whether a page fits the list it is drawn in without a window.

use super::page::{Cell, Col, Line, Look};
use super::theme::{self, Size};

/// Pixels between an icon and the words after it.
pub(crate) const ICON_GAP: f32 = 3.0;
/// Narrowest cell that still gets the full button padding.
const NARROW: f32 = 40.0;
/// The widest a first cell of a loose row is given before its words.
const FIRST_CELL: f32 = 190.0;
const OTHER_CELL: f32 = 38.0;
/// What a bar cell is when no width was asked for.
pub(crate) const BAR_WIDTH: f32 = 60.0;

pub(crate) fn text_width(text: &str, size: Size) -> f32 {
    text.chars().count() as f32 * theme::letter(size)
}

/// The size a line's words are drawn at.
pub(crate) fn line_size(look: Look, first: bool) -> Size {
    match look {
        _ if first => Size::Heading,
        Look::Head => Size::Small,
        _ => Size::Body,
    }
}

fn icon_room(cell: &Cell) -> f32 {
    cell.icon.map_or(0.0, |i| i.size() as f32 + ICON_GAP)
}

/// Pixels of padding either side of a cell's words.
pub(crate) fn cell_pad(cell: &Cell, width: Option<f32>, reading: bool) -> f32 {
    match (cell.action, width) {
        (None, _) => 0.0,
        _ if reading => 3.0,
        (_, Some(w)) if w < NARROW => 2.0,
        _ => theme::PAD_X,
    }
}

/// The table's column widths for a list `room` pixels wide: flexible
/// columns give up width, down to their least, when the table is too wide.
pub(crate) fn squeeze(cols: &[Col], room: f32) -> Vec<f32> {
    let avail = room - 2.0 * theme::PAD_X;
    let total: f32 = cols.iter().map(|c| c.width).sum();
    let slack: f32 = cols.iter().map(|c| c.width - c.least).sum();
    if total <= avail || slack <= 0.0 {
        return cols.iter().map(|c| c.width).collect();
    }
    let share = ((total - avail) / slack).min(1.0);
    cols.iter()
        .map(|c| (c.width - (c.width - c.least) * share).floor())
        .collect()
}

/// The width the renderer gives cell `j`, if it gives one.
pub(crate) fn cell_width(line: &Line, j: usize, first: bool, reading: bool) -> Option<f32> {
    let cell = &line.cells[j];
    let own = line.widths.get(j).copied().or(cell.width);
    let width = match own {
        Some(w) => w,
        None if line.cells.len() > 1 && !reading => {
            let size = line_size(line.look, first);
            let wide = text_width(&cell.label, size) + 16.0 + icon_room(cell);
            wide.max(if j == 0 { FIRST_CELL } else { OTHER_CELL })
        }
        None => return None,
    };
    Some(width.min(line.room))
}

/// Whether a heading cell is its picture alone, the words going to the
/// hover line, because the column is too narrow for both.
pub(crate) fn picture_only(line: &Line, j: usize, first: bool, reading: bool) -> bool {
    let cell = &line.cells[j];
    let size = line_size(line.look, first);
    line.look == Look::Head
        && cell.icon.is_some()
        && cell_width(line, j, first, reading)
            .is_some_and(|w| w < text_width(&cell.label, size) + icon_room(cell))
}

/// The words of cell `j` as drawn: cut with "..." to the cell's width, or,
/// in a cell with no width of its own, only the words too long for the line.
pub(crate) fn shown_label(line: &Line, j: usize, first: bool, reading: bool) -> String {
    if picture_only(line, j, first, reading) {
        return String::new();
    }
    let cell = &line.cells[j];
    let size = line_size(line.look, first);
    let chrome =
        2.0 * cell_pad(cell, cell_width(line, j, first, reading), reading) + icon_room(cell);
    match cell_width(line, j, first, reading) {
        Some(w) if !line.widths.is_empty() => elide(&cell.label, w - chrome, size),
        Some(w) => elide_words(&cell.label, w - chrome, size),
        None => elide_words(&cell.label, line.room - chrome, size),
    }
}

/// `words` cut with "..." to fit `width` pixels, one line.
pub(crate) fn elide(words: &str, width: f32, size: Size) -> String {
    let room = (width / theme::letter(size)).floor().max(0.0) as usize;
    if words.chars().count() <= room {
        return words.to_string();
    }
    let keep = room.saturating_sub(3);
    format!("{}...", words.chars().take(keep).collect::<String>())
}

/// `words` with each word too long for `width` pixels cut with "...".
pub(crate) fn elide_words(words: &str, width: f32, size: Size) -> String {
    if !width.is_finite() {
        return words.to_string();
    }
    let mut out = String::new();
    for (i, word) in words.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out += &elide(word, width, size);
    }
    out
}

/// The least width cell `j` can be drawn in.
#[cfg(test)]
pub(crate) fn cell_least(line: &Line, j: usize, first: bool, reading: bool) -> f32 {
    let cell = &line.cells[j];
    if cell.bar.is_some() {
        return cell
            .width
            .or(line.widths.get(j).copied())
            .unwrap_or(BAR_WIDTH);
    }
    if let Some(w) = cell_width(line, j, first, reading) {
        return w;
    }
    let size = line_size(line.look, first);
    let label = shown_label(line, j, first, reading);
    let word = label
        .split(' ')
        .map(|w| text_width(w, size))
        .fold(0.0, f32::max);
    word + 2.0 * cell_pad(cell, None, reading) + icon_room(cell)
}

/// The least width a line can be drawn in: a table row's cells side by
/// side, a loose row's widest cell (the row wraps).
#[cfg(test)]
pub(crate) fn line_least(line: &Line, first: bool, reading: bool) -> f32 {
    let cells = (0..line.cells.len()).map(|j| cell_least(line, j, first, reading));
    if line.widths.is_empty() {
        cells.fold(0.0, f32::max)
    } else {
        cells.sum::<f32>() + 2.0 * theme::PAD_X
    }
}

/// The widest line of a drawn page, at its least.
#[cfg(test)]
pub(crate) fn lines_least(lines: &[Line], reading: bool) -> f32 {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| line_least(l, i == 0, reading))
        .fold(0.0, f32::max)
}
