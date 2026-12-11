//! Stamps: saved plans for an area, placed in one order.
//!
//! A stamp is a grid of cells relative to its anchor, the top-left tile of
//! its top level. Levels below have negative `dz`. Each cell can ask for a
//! dig and a stockpile. Stamps are stored as plain text grids:
//!
//! ```text
//! stamp Store room
//! level 0
//! .m.
//! MMM
//! ```
//!
//! `m u h r e` are mine, stairs, channel, ramp and remove, as on the
//! keyboard. Upper case adds a stockpile once the dig is done, `s` is a
//! stockpile alone and `.` is nothing.

use crate::{DigKind, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub dx: i32,
    pub dy: i32,
    /// Zero on the top level, negative below it.
    pub dz: i32,
    pub dig: Option<DigKind>,
    pub stockpile: bool,
}

impl Cell {
    fn empty(self) -> bool {
        self.dig.is_none() && !self.stockpile
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stamp {
    name: String,
    /// Sorted top level first, then by row and column.
    cells: Vec<Cell>,
}

impl Stamp {
    /// A stamp from cells at any offsets, shifted so the anchor is the
    /// top-left of the top level. `None` when no cell asks for anything.
    pub fn new(name: impl Into<String>, cells: impl IntoIterator<Item = Cell>) -> Option<Stamp> {
        let mut cells: Vec<Cell> = cells.into_iter().filter(|c| !c.empty()).collect();
        let x0 = cells.iter().map(|c| c.dx).min()?;
        let y0 = cells.iter().map(|c| c.dy).min()?;
        let z0 = cells.iter().map(|c| c.dz).max()?;
        for c in &mut cells {
            c.dx -= x0;
            c.dy -= y0;
            c.dz -= z0;
        }
        cells.sort_by_key(|c| (-c.dz, c.dy, c.dx));
        cells.dedup_by_key(|c| (c.dx, c.dy, c.dz));
        Some(Stamp {
            name: name.into(),
            cells,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Width, height and levels.
    pub fn size(&self) -> (i32, i32, i32) {
        let max = |f: fn(&Cell) -> i32| self.cells.iter().map(f).max().unwrap_or(0);
        (max(|c| c.dx) + 1, max(|c| c.dy) + 1, max(|c| -c.dz) + 1)
    }

    /// Each cell's map position with the anchor at `at`.
    pub fn place(&self, at: Pos) -> impl Iterator<Item = (Pos, Cell)> + '_ {
        self.cells
            .iter()
            .map(move |&c| (at.offset(c.dx, c.dy, c.dz), c))
    }

    /// Turned a quarter clockwise as seen on screen, where y grows down.
    pub fn rotated(&self) -> Stamp {
        let h = self.size().1;
        self.remap(|c| Cell {
            dx: h - 1 - c.dy,
            dy: c.dx,
            ..c
        })
    }

    /// Flipped left to right.
    pub fn mirrored(&self) -> Stamp {
        let w = self.size().0;
        self.remap(|c| Cell {
            dx: w - 1 - c.dx,
            ..c
        })
    }

    fn remap(&self, f: impl Fn(Cell) -> Cell) -> Stamp {
        Stamp::new(self.name.clone(), self.cells.iter().map(|&c| f(c)))
            .expect("remapping keeps the cells")
    }

    pub fn to_text(&self) -> String {
        let (w, h, d) = self.size();
        let mut grid = vec![b'.'; (w * h * d) as usize];
        for c in &self.cells {
            grid[((-c.dz * h + c.dy) * w + c.dx) as usize] = cell_char(c.dig, c.stockpile);
        }
        let mut out = format!("stamp {}\n", self.name);
        for level in 0..d {
            out += &format!("level {}\n", -level);
            for row in
                grid[(level * h * w) as usize..((level + 1) * h * w) as usize].chunks(w as usize)
            {
                out += std::str::from_utf8(row).expect("cell chars are ascii");
                out.push('\n');
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Result<Stamp, String> {
        let mut lines = text.lines().enumerate();
        let name = match lines.next() {
            Some((_, l)) => l
                .strip_prefix("stamp ")
                .ok_or("line 1: expected \"stamp <name>\"")?,
            None => return Err("empty stamp".into()),
        };
        let mut cells = Vec::new();
        let mut level = None;
        let mut row = 0;
        for (i, line) in lines {
            if let Some(z) = line.strip_prefix("level ") {
                level = Some(
                    z.trim()
                        .parse::<i32>()
                        .map_err(|_| format!("line {}: bad level", i + 1))?,
                );
                row = 0;
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let dz = level.ok_or(format!("line {}: cells before a level line", i + 1))?;
            for (dx, ch) in line.chars().enumerate() {
                let (dig, stockpile) =
                    parse_cell(ch).ok_or(format!("line {}: unknown cell {ch:?}", i + 1))?;
                cells.push(Cell {
                    dx: dx as i32,
                    dy: row,
                    dz,
                    dig,
                    stockpile,
                });
            }
            row += 1;
        }
        Stamp::new(name.trim(), cells).ok_or_else(|| "stamp has no cells".into())
    }
}

const DIG_CHARS: [(DigKind, u8); 5] = [
    (DigKind::Floor, b'm'),
    (DigKind::Stair, b'u'),
    (DigKind::Channel, b'h'),
    (DigKind::Ramp, b'r'),
    (DigKind::Remove, b'e'),
];

fn cell_char(dig: Option<DigKind>, stockpile: bool) -> u8 {
    match dig {
        None if stockpile => b's',
        None => b'.',
        Some(kind) => {
            let c = DIG_CHARS
                .iter()
                .find(|(k, _)| *k == kind)
                .expect("all kinds")
                .1;
            if stockpile { c.to_ascii_uppercase() } else { c }
        }
    }
}

fn parse_cell(ch: char) -> Option<(Option<DigKind>, bool)> {
    match ch {
        '.' | ' ' => Some((None, false)),
        's' => Some((None, true)),
        _ => {
            let lower = ch.to_ascii_lowercase() as u8;
            let kind = DIG_CHARS.iter().find(|(_, c)| *c == lower)?.0;
            Some((Some(kind), ch.is_ascii_uppercase()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Stamp {
        Stamp::from_text("stamp Room\nlevel 0\nmm.\nMMs\nlevel -1\n..u\n").unwrap()
    }

    #[test]
    fn text_round_trips() {
        let stamp = room();
        assert_eq!(stamp.name(), "Room");
        assert_eq!(stamp.size(), (3, 2, 2), "the box around the cells");
        assert_eq!(Stamp::from_text(&stamp.to_text()), Ok(stamp));
    }

    #[test]
    fn cells_are_anchored_at_the_top_left_of_the_top_level() {
        let stamp = Stamp::new(
            "x",
            [Cell {
                dx: 5,
                dy: -3,
                dz: 7,
                dig: Some(DigKind::Floor),
                stockpile: false,
            }],
        )
        .unwrap();
        assert_eq!(
            (
                stamp.cells()[0].dx,
                stamp.cells()[0].dy,
                stamp.cells()[0].dz
            ),
            (0, 0, 0)
        );
        assert_eq!(Stamp::new("empty", []), None);
    }

    #[test]
    fn four_turns_or_two_mirrors_change_nothing() {
        let stamp = room();
        let turned = stamp.rotated();
        assert_eq!(turned.size(), (2, 3, 2));
        assert_ne!(turned, stamp);
        assert_eq!(turned.rotated().rotated().rotated(), stamp);
        assert_eq!(stamp.mirrored().mirrored(), stamp);
    }

    #[test]
    fn a_turn_moves_the_top_left_to_the_top_right() {
        let wide = Stamp::from_text("stamp L\nlevel 0\nmh\n").unwrap();
        assert_eq!(wide.rotated().to_text(), "stamp L\nlevel 0\nm\nh\n");
        let tall = Stamp::from_text("stamp L\nlevel 0\nm\n.\nh\n").unwrap();
        assert_eq!(tall.rotated().to_text(), "stamp L\nlevel 0\nh.m\n");
    }

    #[test]
    fn bad_text_says_where() {
        assert!(
            Stamp::from_text("stamp A\nlevel 0\nmx\n")
                .unwrap_err()
                .contains("line 3")
        );
        assert!(Stamp::from_text("stamp A\nmm\n").is_err());
        assert!(Stamp::from_text("stamp A\nlevel 0\n...\n").is_err());
    }
}
