//! The page model: what a panel says, apart from how it is drawn.

use super::{fit, theme};
use crate::panels::{PanelLine, PanelRow};
use crate::render::icons::Icon;
use crate::{Action, Color};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Tone {
    #[default]
    Normal,
    Dim,
    Good,
    Warn,
    Bad,
    Link,
}

/// One word or number on a page, and what clicking it does.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Cell {
    pub(crate) action: Option<Action>,
    /// What a right click does, when it does something else.
    pub(crate) alt: Option<Action>,
    pub(crate) label: String,
    pub(crate) tone: Tone,
    /// Overrides the tone's colour.
    pub(crate) tint: Option<Color>,
    /// Pixels wide; none means as wide as the words.
    pub(crate) width: Option<f32>,
    /// A bar filled this far (0 to 1) instead of words.
    pub(crate) bar: Option<f32>,
    /// A picture drawn before the words.
    pub(crate) icon: Option<Icon>,
}

impl Cell {
    pub(crate) fn new(action: Option<Action>, label: impl Into<String>) -> Cell {
        Cell {
            action,
            alt: None,
            label: label.into(),
            tone: Tone::Normal,
            tint: None,
            width: None,
            bar: None,
            icon: None,
        }
    }

    pub(crate) fn text(label: impl Into<String>) -> Cell {
        Cell::new(None, label)
    }

    pub(crate) fn tone(mut self, tone: Tone) -> Cell {
        self.tone = tone;
        self
    }

    pub(crate) fn icon(mut self, icon: Icon) -> Cell {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn width(mut self, width: f32) -> Cell {
        self.width = Some(width);
        self
    }

    pub(crate) fn line(&self) -> PanelLine {
        (self.action, self.label.clone())
    }

    pub(crate) fn color(&self) -> Color {
        self.tint.unwrap_or_else(|| theme::tone_color(self.tone))
    }
}

/// A table column: its heading and width in pixels.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Col {
    pub(crate) title: String,
    pub(crate) width: f32,
    /// The least a column is squeezed to when the table is wider than its
    /// room; the same as `width` for a column that never shrinks.
    pub(crate) least: f32,
    /// A picture drawn before the title.
    pub(crate) icon: Option<Icon>,
}

impl Col {
    fn head(&self) -> Cell {
        Cell {
            icon: self.icon,
            ..Cell::text(self.title.clone())
        }
    }
}

/// A table row. Clicking anywhere on it does `action`; `flat` is the one
/// old-style line the row reads as in `flatten`, when it has one.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Row {
    pub(crate) action: Option<Action>,
    pub(crate) cells: Vec<Cell>,
    pub(crate) flat: Option<PanelLine>,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Block {
    /// The page title.
    Header(Cell),
    /// A heading over what follows.
    Section(String),
    /// A line of words.
    Note(String, Tone),
    /// One row of cells, as the old panels had.
    Line(Vec<Cell>),
    /// A row of buttons (also a tab strip).
    Buttons(Vec<Cell>),
    Table(Vec<Col>, Vec<Row>),
    Empty(String),
}

/// What a line is drawn as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Look {
    Plain,
    Head,
    Section,
}

/// One drawn row: the unit the renderer diffs.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Line {
    pub(crate) look: Look,
    pub(crate) action: Option<Action>,
    pub(crate) cells: Vec<Cell>,
    pub(crate) widths: Vec<f32>,
    /// The width the list gives the line; nothing is drawn wider.
    pub(crate) room: f32,
}

impl Line {
    fn plain(cells: Vec<Cell>, room: f32) -> Line {
        Line {
            look: Look::Plain,
            action: None,
            cells,
            widths: Vec::new(),
            room,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Page {
    pub(crate) blocks: Vec<Block>,
}

impl Page {
    /// Old rows drawn as they always were, one line block a row.
    pub(crate) fn from_rows(rows: Vec<PanelRow>) -> Page {
        let blocks = rows
            .into_iter()
            .map(|row| Block::Line(row.into_iter().map(|(a, l)| Cell::new(a, l)).collect()))
            .collect();
        Page { blocks }
    }

    /// Colours cells by row and cell number, for lists that tint some.
    pub(crate) fn tinted(mut self, tints: &[Vec<Option<Color>>]) -> Page {
        for (block, row) in self.blocks.iter_mut().zip(tints) {
            if let Block::Line(cells) = block {
                for (cell, tint) in cells.iter_mut().zip(row) {
                    cell.tint = *tint;
                }
            }
        }
        self
    }

    /// The rows tests read: one a block, a table row a row, cells in
    /// column order; table headings are not rows.
    pub(crate) fn flatten(&self) -> Vec<PanelRow> {
        let mut rows = Vec::new();
        for block in &self.blocks {
            match block {
                Block::Header(c) => rows.push(vec![c.line()]),
                Block::Section(t) | Block::Empty(t) | Block::Note(t, _) => {
                    rows.push(vec![(None, t.clone())]);
                }
                Block::Line(cells) | Block::Buttons(cells) => {
                    rows.push(cells.iter().map(Cell::line).collect());
                }
                Block::Table(_, table) => {
                    for row in table {
                        rows.push(row.flat.clone().map_or_else(
                            || row.cells.iter().map(Cell::line).collect(),
                            |one| vec![one],
                        ));
                    }
                }
            }
        }
        rows
    }

    /// The drawn lines, in order, with no limit on their width.
    #[cfg(test)]
    pub(crate) fn lines(&self) -> Vec<Line> {
        self.lines_in(f32::INFINITY)
    }

    /// The drawn lines for a list `room` pixels wide: tables squeeze their
    /// flexible columns, and no cell is drawn wider than the list.
    pub(crate) fn lines_in(&self, room: f32) -> Vec<Line> {
        let mut lines = Vec::new();
        for block in &self.blocks {
            match block {
                Block::Header(c) => lines.push(Line::plain(vec![c.clone()], room)),
                Block::Section(t) => lines.push(Line {
                    look: Look::Section,
                    ..Line::plain(vec![Cell::text(t.clone())], room)
                }),
                Block::Note(t, tone) => {
                    lines.push(Line::plain(vec![Cell::text(t.clone()).tone(*tone)], room));
                }
                Block::Empty(t) => {
                    lines.push(Line::plain(
                        vec![Cell::text(t.clone()).tone(Tone::Dim)],
                        room,
                    ));
                }
                Block::Line(cells) | Block::Buttons(cells) => {
                    lines.push(Line::plain(cells.clone(), room))
                }
                Block::Table(cols, rows) => {
                    let widths = fit::squeeze(cols, room);
                    if cols.iter().any(|c| !c.title.is_empty()) {
                        lines.push(Line {
                            look: Look::Head,
                            action: None,
                            cells: cols.iter().map(Col::head).collect(),
                            widths: widths.clone(),
                            room,
                        });
                    }
                    for row in rows {
                        lines.push(Line {
                            look: Look::Plain,
                            action: row.action,
                            cells: row.cells.clone(),
                            widths: widths.clone(),
                            room,
                        });
                    }
                }
            }
        }
        lines
    }

    /// The first words of the page, which change when another page opens.
    pub(crate) fn title(&self) -> Option<String> {
        match self.blocks.first()? {
            Block::Header(c) => Some(c.label.clone()),
            Block::Line(cells) | Block::Buttons(cells) => cells.first().map(|c| c.label.clone()),
            Block::Section(t) | Block::Empty(t) | Block::Note(t, _) => Some(t.clone()),
            Block::Table(..) => None,
        }
    }
}
