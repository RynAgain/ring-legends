//! The name on a coffin, cut into a brass plate on its foot. Each stroke is
//! a flat face of its own, so a name needs no picture in the atlas.

/// The plate on the foot: across, down from the lid's rim and how far out it
/// hangs, in the units of the shapes.
pub const PLATE: ([f32; 2], [f32; 2], f32) = ([10.7, 21.3], [0.8, 6.4], 30.1);
/// The height of the rim the plate hangs below.
pub const HUNG: f32 = 9.0;
/// The bare brass around the letters.
const RIM: f32 = 0.6;
/// The most letters a line holds before they would be too small to read.
const WIDEST: usize = 14;
/// A letter's height in dots, its width with the gap after it, and the
/// gap between the lines.
const TALL: f32 = 5.0;
const WIDE: f32 = 4.0;
const GAP: f32 = 1.5;

/// Three dots a row, five rows down, the first in the highest bit.
const LETTERS: [u16; 26] = [
    0b010_101_111_101_101,
    0b110_101_110_101_110,
    0b011_100_100_100_011,
    0b110_101_101_101_110,
    0b111_100_110_100_111,
    0b111_100_110_100_100,
    0b011_100_101_101_011,
    0b101_101_111_101_101,
    0b111_010_010_010_111,
    0b001_001_001_101_010,
    0b101_101_110_101_101,
    0b100_100_100_100_111,
    0b101_111_111_101_101,
    0b110_101_101_101_101,
    0b010_101_101_101_010,
    0b110_101_110_100_100,
    0b010_101_101_110_011,
    0b110_101_110_101_101,
    0b011_100_010_001_110,
    0b111_010_010_010_010,
    0b101_101_101_101_111,
    0b101_101_101_101_010,
    0b101_101_111_111_101,
    0b101_101_010_101_101,
    0b101_101_010_010_010,
    0b111_001_010_100_111,
];

fn letter(c: char) -> u16 {
    match c.to_ascii_uppercase() {
        c @ 'A'..='Z' => LETTERS[c as usize - 'A' as usize],
        '\'' => 0b010_010_000_000_000,
        '-' => 0b000_000_111_000_000,
        _ => 0,
    }
}

/// The name in lines: the given name, then the family's.
fn lines(name: &str) -> Vec<String> {
    let (given, family) = name.split_once(' ').unwrap_or((name, ""));
    [given, family]
        .into_iter()
        .filter(|l| !l.is_empty())
        .map(|l| l.chars().take(WIDEST).collect())
        .collect()
}

/// Every stroke of `name` on the plate, as its two corners.
pub fn strokes(name: &str) -> Vec<[[f32; 2]; 2]> {
    let ([x0, x1], [y0, y1], _) = PLATE;
    let lines = lines(name);
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let wide = longest.max(6) as f32 * WIDE - 1.0;
    let rows = lines.len() as f32 * (TALL + GAP) - GAP;
    let dot = ((x1 - x0 - 2.0 * RIM) / wide).min((y1 - y0 - 2.0 * RIM) / rows.max(TALL));
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let wide = line.chars().count() as f32 * WIDE - 1.0;
        let left = (x0 + x1 - wide * dot) / 2.0;
        let top = (y0 + y1 - rows * dot) / 2.0 + i as f32 * (TALL + GAP) * dot;
        for (n, c) in line.chars().enumerate() {
            let bits = letter(c);
            let at = |col: u32, row: u32| {
                [
                    left + (n as f32 * WIDE + col as f32) * dot,
                    top + row as f32 * dot,
                ]
            };
            for row in 0..5 {
                let on = |col: u32| col < 3 && bits >> (14 - row * 3 - col) & 1 == 1;
                let mut col = 0;
                while col < 3 {
                    let end = (col..4).find(|&c| !on(c)).expect("3 is off");
                    if end > col {
                        out.push([at(col, row), at(end, row + 1)]);
                    }
                    col = end + 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_any_length_stays_on_the_plate() {
        let ([x0, x1], [y0, y1], _) = PLATE;
        for name in [
            "Ida Fen",
            "Bo",
            "Maximilianofred Thunderhollowmere",
            "O'Da x-Y",
        ] {
            let all = strokes(name);
            assert!(!all.is_empty());
            for [a, b] in all {
                assert!(a[0] < b[0] && a[1] < b[1]);
                assert!(a[0] > x0 && b[0] < x1, "{name} {a:?} {b:?}");
                assert!(a[1] > y0 && b[1] < y1, "{name} {a:?} {b:?}");
            }
        }
        assert!(strokes("").is_empty());
    }

    #[test]
    fn letters_differ() {
        let all: std::collections::BTreeSet<u16> = ('A'..='Z').map(letter).collect();
        assert_eq!(all.len(), 26);
        assert!(!all.contains(&0));
        assert_eq!(letter('a'), letter('A'));
    }
}
