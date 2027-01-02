//! Snow as it lies on ground, roofs and ice, and on plants and trees: in
//! patches that grow with [`Year::cover`](crate::year::Year) until they
//! meet.

use super::Rgb;
use super::baked::{SHEET, SHEET_TILES, patches};
use super::pixel::{PX, mix, noise};
use std::sync::OnceLock;

const LIT: Rgb = [234, 240, 246];
const SHADED: Rgb = [204, 216, 230];

/// Of 256, how many pixels each cover hides.
const HIDES: [u32; 5] = [0, 44, 124, 206, 256];
/// How much every other pixel whitens.
const DUST: [f32; 5] = [0.0, 0.14, 0.2, 0.24, 0.24];
/// Pixels so near the edge of a patch are thin.
const THIN: u32 = 14;

/// A pixel of snow: its colour, and of 256 how many pixels are hidden
/// before it.
type Flake = (Rgb, u8);

/// Makes the sheet on a thread of its own, as it takes longer than a frame
/// has, so that it is there before the first snow.
pub(super) fn prepare(even: bool) {
    std::thread::spawn(move || sheet(even));
}

/// The snow of one sheet of ground. With `even`, any tile of it goes on in
/// any other.
fn sheet(even: bool) -> &'static [Flake] {
    static SHEETS: [OnceLock<Vec<Flake>>; 2] = [const { OnceLock::new() }; 2];
    SHEETS[usize::from(even)].get_or_init(|| {
        let at = |i: i32| (i % SHEET, i / SHEET);
        let lump = |x, y, seed, cell| match even {
            true => meeting(x, y, seed, cell),
            false => patches(x, y, seed, cell),
        };
        let heights: Vec<f32> = (0..SHEET * SHEET)
            .map(|i| {
                let (x, y) = at(i);
                let broad = if even { 16 } else { 32 };
                let grain = (noise(x, y, 77) % 64) as f32 / 63.0;
                lump(x, y, 71, broad) * 0.55 + lump(x, y, 73, 8) * 0.37 + grain * 0.08
            })
            .collect();
        // So that each cover hides as much as it says.
        let mut order: Vec<u32> = (0..heights.len() as u32).collect();
        order.sort_unstable_by(|&a, &b| heights[a as usize].total_cmp(&heights[b as usize]));
        let mut out = vec![([0; 3], 0); heights.len()];
        for (rank, &i) in order.iter().enumerate() {
            let (x, y) = at(i as i32);
            let hollow = lump(x + 3, y + 3, 79, 16) - lump(x - 3, y - 3, 79, 16);
            let light = (0.62 - hollow * 1.1).clamp(0.0, 1.0);
            let glint = noise(x, y, 83).is_multiple_of(61);
            let c = mix(SHADED, LIT, if glint { 1.0 } else { light });
            out[i as usize] = (c, (rank * 256 / heights.len()) as u8);
        }
        out
    })
}

/// [`patches`] whose every tile ends as all others begin.
fn meeting(x: i32, y: i32, seed: i32, cell: i32) -> f32 {
    let n = PX / cell;
    let (gx, gy) = (x.div_euclid(cell), y.div_euclid(cell));
    let corner = |x: i32, y: i32| {
        let edge = x.rem_euclid(n) == 0 || y.rem_euclid(n) == 0;
        let wrap = if edge { n } else { SHEET_TILES * n };
        let roll = noise(x.rem_euclid(wrap), y.rem_euclid(wrap), seed ^ 0x3c1);
        let height = (roll % 1024) as f32 / 1023.0;
        // What every tile shares would show as rows, if it stood out.
        if edge { 0.35 + height * 0.3 } else { height }
    };
    let smooth = |v: i32| {
        let t = v.rem_euclid(cell) as f32 / cell as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let (sx, sy) = (smooth(x), smooth(y));
    let top = corner(gx, gy) * (1.0 - sx) + corner(gx + 1, gy) * sx;
    let bottom = corner(gx, gy + 1) * (1.0 - sx) + corner(gx + 1, gy + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

/// Lays snow on the tile `out` whose rows start at `rows` of a sheet.
/// `most` of 256 is hidden at full cover, and none of what stands out of
/// it by `tall`.
pub(super) fn lay(
    out: &mut [Rgb],
    rows: impl Iterator<Item = usize>,
    cover: u8,
    even: bool,
    most: u32,
    tall: impl Fn(usize) -> bool,
) {
    let cover = usize::from(cover.min(4));
    if cover == 0 {
        return;
    }
    let (sheet, limit) = (sheet(even), HIDES[cover] * most / 256);
    for (row, from) in out
        .as_chunks_mut::<{ PX as usize }>()
        .0
        .iter_mut()
        .zip(rows)
    {
        for (x, c) in row.iter_mut().enumerate() {
            let (snow, before) = sheet[from + x];
            let over = limit.saturating_sub(u32::from(before));
            let share = match over {
                0 => DUST[cover],
                1..THIN if limit < 256 => 0.62,
                _ => 0.95,
            };
            *c = mix(*c, snow, if tall(from + x) { share * 0.2 } else { share });
        }
    }
}

/// Lays snow on a tile `out` that any other may lie beside.
pub(crate) fn lay_anywhere(out: &mut [Rgb], cover: u8, most: u32) {
    let rows = (0..PX).map(|row| (row * SHEET) as usize);
    lay(out, rows, cover, true, most, |_| false);
}

/// A leaf or blade with flakes on it, for a pixel of something that is
/// painted in one colour.
pub(crate) fn flecked(c: Rgb, cover: u8, roll: u32) -> Rgb {
    match roll % 9 < u32::from(cover) * 2 {
        true => mix(c, LIT, 0.9),
        false => c,
    }
}

/// The colour of snow lying at a pixel of something that stands, whose
/// nearest free pixel above is `under` pixels up, or none within reach. Some
/// lies in its midst too, where it is of `leaves`.
fn on(cover: u8, x: i32, y: i32, under: Option<i32>, leaves: bool) -> Option<Rgb> {
    let roll = noise(x / 2, y / 2, 87) % 16;
    let deep = i32::from(cover) + (roll % 3) as i32 - 1;
    let lies = match under {
        Some(up) => up <= deep,
        None => leaves && roll < u32::from(cover) * 2 && (x + y * 2) % 5 < 3,
    };
    lies.then(|| if under == Some(deep) { SHADED } else { LIT })
}

/// Snow banked against what stands, at a pixel `up` pixels over the ground.
pub(crate) fn banked(cover: u8, x: i32, up: i32) -> Option<Rgb> {
    let deep = i32::from(cover) * 2 + (noise(x / 3, 0, 91) % 3) as i32 - 1;
    (cover > 0 && up <= deep).then_some(if up == deep { SHADED } else { LIT })
}

/// Bark as bright as this would be lost before snow but for an [`EDGE`].
const PALE: u8 = 150;
const EDGE: Rgb = [92, 98, 110];

/// How far up [`on`] asks for a free pixel.
const REACH: i32 = 5;

/// Snow on a picture of something that stands: `at` is what it shows, by
/// pixel, and `leaves` whether that pixel is of leaves.
pub(crate) fn upon(
    cover: u8,
    (x, y): (i32, i32),
    leaves: bool,
    at: impl Fn(i32, i32) -> Option<Rgb>,
) -> Option<Rgb> {
    let c = at(x, y)?;
    // A limb stays dark below its snow, or it would be lost before a white
    // ground.
    let edge = !leaves && (1..=2).any(|down| at(x, y + down).is_none());
    if cover == 0 || edge {
        return Some(c);
    }
    let side = !leaves && (at(x - 1, y).is_none() || at(x + 1, y).is_none());
    if side && c[1] > PALE {
        return Some(mix(c, EDGE, 0.7));
    }
    let under = (1..=REACH).find(|up| y >= *up && at(x, y - up).is_none());
    // The top of the picture is no end of what goes on above it.
    Some(on(cover, x, y, under.map(|up| up - 1), leaves).unwrap_or(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cover_hides_more_and_the_last_all_of_it() {
        for even in [false, true] {
            let mut last = 0;
            for (cover, most) in (1..=4).zip(&HIDES[1..]) {
                let mut hidden = 0;
                for tile in 0..SHEET_TILES * SHEET_TILES {
                    let mut out = vec![[0; 3]; (PX * PX) as usize];
                    let (x, y) = (tile % SHEET_TILES * PX, tile / SHEET_TILES * PX);
                    let rows = (0..PX).map(|row| ((y + row) * SHEET + x) as usize);
                    lay(&mut out, rows, cover, even, 256, |_| false);
                    hidden += out.iter().filter(|c| c[0] > 110).count();
                }
                assert!(hidden > last);
                let share = hidden * 256 / (SHEET * SHEET) as usize;
                assert!(share.abs_diff(*most as usize) < 4, "{cover}: {share}");
                last = hidden;
            }
            assert_eq!(last, (SHEET * SHEET) as usize);
        }
    }

    #[test]
    fn tiles_laid_in_any_order_meet() {
        let height = |tile: i32, y: i32, x: i32| meeting(tile * PX + x, y, 71, 16);
        for y in 0..PX {
            for (a, b) in [(0, 5), (3, 2), (9, 9)] {
                let gap = height(a, y, PX - 1) - height(b, y, 0);
                assert!(gap.abs() < 0.1, "{a} {b} {y}: {gap}");
            }
        }
    }
}
