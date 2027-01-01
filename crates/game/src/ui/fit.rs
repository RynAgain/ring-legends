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
/// Pixels a button of the bars keeps either side of its words.
pub(crate) const BUTTON_SIDES: f32 = 12.0;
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
    cell.icon.map_or(0.0, |i| i.size().0 as f32 + ICON_GAP)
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

/// Pixels a line of buttons is tall: 14 px words and 6 px padding above
/// and below, a little over what is drawn.
#[cfg(test)]
pub(crate) const BUTTON_H: f32 = 32.0;

/// Pixels `text` takes at a font of `px` pixels.
#[cfg(test)]
pub(crate) fn px_width(text: &str, px: f32) -> f32 {
    text.chars().count() as f32 * theme::LETTER * px / theme::Size::Body.px()
}

/// How a wrapping row of items lays out in `room` pixels.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Flow {
    pub(crate) rows: usize,
    /// The widest item, which must fit a row alone.
    pub(crate) widest: f32,
}

/// Items of the given widths put left to right with `gap` between them,
/// starting a new row when the next does not fit.
#[cfg(test)]
pub(crate) fn flow(widths: &[f32], gap: f32, room: f32) -> Flow {
    let mut rows = 0;
    let mut used = 0.0;
    let mut widest: f32 = 0.0;
    for &w in widths {
        widest = widest.max(w);
        if rows > 0 && used + gap + w <= room {
            used += gap + w;
        } else {
            rows += 1;
            used = w;
        }
    }
    Flow { rows, widest }
}

/// `rows` rows each `each` tall with `gap` between.
#[cfg(test)]
pub(crate) fn stack(rows: usize, each: f32, gap: f32) -> f32 {
    match rows {
        0 => 0.0,
        n => n as f32 * each + (n - 1) as f32 * gap,
    }
}

/// Lines `text` takes at `px` in `room` pixels, breaking at spaces.
#[cfg(test)]
pub(crate) fn text_lines(text: &str, px: f32, room: f32) -> usize {
    let mut lines = 0;
    for line in text.split('\n') {
        let words: Vec<f32> = line.split(' ').map(|w| px_width(w, px)).collect();
        lines += flow(&words, px_width(" ", px), room).rows.max(1);
    }
    lines
}

/// Pixels `lines` lines of `px` words are tall.
#[cfg(test)]
pub(crate) fn text_height(lines: usize, px: f32) -> f32 {
    lines as f32 * (px * 1.3).ceil()
}

/// Items of `(width, height)` put left to right in `room` pixels with the
/// gaps between, a new row when the next does not fit: the height used and
/// the widest item.
#[cfg(test)]
pub(crate) fn pack(items: &[(f32, f32)], gap_x: f32, gap_y: f32, room: f32) -> (f32, f32) {
    let mut total = 0.0;
    let mut used = 0.0;
    let mut row_h: f32 = 0.0;
    let mut widest: f32 = 0.0;
    let mut started = false;
    for &(w, h) in items {
        widest = widest.max(w);
        if started && used + gap_x + w <= room {
            used += gap_x + w;
            row_h = row_h.max(h);
        } else {
            if started {
                total += row_h + gap_y;
            }
            started = true;
            used = w;
            row_h = h;
        }
    }
    (total + row_h, widest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::icons::Icon;
    use crate::ui::{Block, Page, Tone, widgets};
    use crate::{Action, Panel};

    fn head_line(label: &str, width: f32) -> Line {
        let mut cell = Cell::text(label);
        cell.icon = Some(Icon::Labor(0));
        Line {
            look: Look::Head,
            action: None,
            cells: vec![cell],
            widths: vec![width],
            room: 500.0,
        }
    }

    #[test]
    fn elide_keeps_what_fits_and_cuts_the_rest_with_dots() {
        let nine = 9.0 * theme::letter(Size::Body);
        assert_eq!(elide("abcdefghi", nine, Size::Body), "abcdefghi");
        assert_eq!(elide("abcdefghij", nine, Size::Body), "abcdef...");
        assert_eq!(elide("abcd", 0.0, Size::Body), "...");
        assert_eq!(elide("", 0.0, Size::Body), "");
        let small = 9.0 * theme::letter(Size::Small);
        assert_eq!(elide("abcdefghij", small, Size::Small), "abcdef...");
    }

    #[test]
    fn elide_words_cuts_only_the_words_too_long_for_the_width() {
        let six = 6.0 * theme::letter(Size::Body);
        assert_eq!(
            elide_words("a extraordinary tiny", six, Size::Body),
            "a ext... tiny"
        );
        assert_eq!(
            elide_words("one two three", f32::INFINITY, Size::Body),
            "one two three"
        );
        assert_eq!(elide_words("", six, Size::Body), "");
    }

    fn col(width: f32) -> Col {
        let Block::Table(cols, _) = widgets::table(&[("c", width)], Vec::new()) else {
            unreachable!()
        };
        cols[0].clone()
    }

    #[test]
    fn a_column_of_80_or_less_never_shrinks_and_a_wider_one_goes_to_40_percent_but_not_under_60() {
        assert_eq!(col(50.0).least, 50.0);
        assert_eq!(col(80.0).least, 80.0);
        assert_eq!(col(81.0).least, 60.0);
        assert_eq!(col(120.0).least, 60.0);
        assert_eq!(col(200.0).least, 80.0);
        assert_eq!(col(400.0).least, 160.0);
    }

    #[test]
    fn squeeze_gives_up_slack_only_when_the_table_is_wider_than_its_room() {
        let cols = [col(80.0), col(200.0), col(120.0)];
        let wide = squeeze(&cols, 1000.0);
        assert_eq!(wide, vec![80.0, 200.0, 120.0]);
        let exact = squeeze(&cols, 400.0 + 2.0 * theme::PAD_X);
        assert_eq!(exact, wide);
        let half = squeeze(&cols, 310.0 + 2.0 * theme::PAD_X);
        assert_eq!(half, vec![80.0, 140.0, 90.0]);
        let tight = squeeze(&cols, 10.0);
        assert_eq!(tight, vec![80.0, 80.0, 60.0]);
        let rigid = [col(50.0), col(70.0)];
        assert_eq!(squeeze(&rigid, 20.0), vec![50.0, 70.0]);
    }

    #[test]
    fn a_column_head_is_its_picture_alone_only_when_the_words_do_not_fit_beside_it() {
        let label = "Cooking";
        let words = text_width(label, Size::Small) + 16.0 + ICON_GAP;
        let narrow = head_line(label, 30.0);
        assert!(picture_only(&narrow, 0, false, false));
        assert_eq!(shown_label(&narrow, 0, false, false), "");
        let roomy = head_line(label, words + 1.0);
        assert!(!picture_only(&roomy, 0, false, false));
        assert_eq!(shown_label(&roomy, 0, false, false), label);
        let mut plain = head_line(label, 30.0);
        plain.cells[0].icon = None;
        assert!(!picture_only(&plain, 0, false, false));
        let mut body = head_line(label, 30.0);
        body.look = Look::Plain;
        assert!(!picture_only(&body, 0, false, false));
    }

    fn sample() -> Page {
        let go = Cell::new(Some(Action::Panel(Panel::Work)), "Go to Work");
        let table = widgets::table(
            &[("Name", 200.0), ("Mood", 90.0)],
            vec![
                widgets::row(vec![
                    Cell::text("A very long citizen name indeed"),
                    Cell::text("fine"),
                ]),
                widgets::pick_row(Action::Back, "One whole line"),
            ],
        );
        Page {
            blocks: vec![
                Block::Header(Cell::text("Title")),
                Block::Section("Heading".into()),
                Block::Note("A note that goes on and on".into(), Tone::Dim),
                Block::Line(vec![go.clone(), Cell::text("beside")]),
                Block::Buttons(vec![go]),
                table,
                Block::Empty("Nothing here".into()),
            ],
        }
    }

    #[test]
    fn flatten_reads_the_words_and_actions_whatever_room_the_page_is_drawn_in() {
        let page = sample();
        let go = Some(Action::Panel(Panel::Work));
        let want = vec![
            vec![(None, "Title".to_string())],
            vec![(None, "Heading".to_string())],
            vec![(None, "A note that goes on and on".to_string())],
            vec![(go, "Go to Work".to_string()), (None, "beside".to_string())],
            vec![(go, "Go to Work".to_string())],
            vec![
                (None, "A very long citizen name indeed".to_string()),
                (None, "fine".to_string()),
            ],
            vec![(Some(Action::Back), "One whole line".to_string())],
            vec![(None, "Nothing here".to_string())],
        ];
        assert_eq!(page.flatten(), want);
        for room in [60.0, 150.0, 300.0, f32::INFINITY] {
            let _ = page.lines_in(room);
            assert_eq!(page.flatten(), want, "drawn in {room}");
        }
    }

    #[test]
    fn a_long_cell_is_cut_when_drawn_but_not_when_read() {
        let page = sample();
        let lines = page.lines_in(120.0);
        let row = lines
            .iter()
            .find(|l| l.cells[0].label.starts_with("A very long"))
            .unwrap();
        let shown = shown_label(row, 0, false, false);
        assert!(shown.ends_with("..."), "{shown}");
        assert!(shown.len() < row.cells[0].label.len());
    }
}
