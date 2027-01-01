//! Bones, great beasts' bones and carvings on a tile: a heap that grows
//! with the pile, with a skull where there is room for one.

use super::pixel::{goods_color, scale};
use super::{Goods, Rgb};
use sim::{MaterialId, material};

const EDGE: Rgb = [20, 18, 16];
const GOLD: Rgb = [214, 170, 50];
const WOOD: Rgb = [122, 72, 38];

/// A part of a heap. In a picture `m`, `l` and `d` are the bone mid, light
/// and dark, `g` is gold, `w` wood and `k` the outline, as in the item pictures.
#[derive(Clone, Copy)]
enum Bit {
    /// A long bone from one end to the other, and half its thickness.
    Long([f32; 4], f32),
    Shown(i32, i32, &'static [&'static str]),
}

const SKULL: Bit = Bit::Shown(
    9,
    5,
    &[
        "...kkkkkk......",
        "..kllllllkk....",
        ".kllllllmmmkkk.",
        "klllllmmmmmmmmk",
        "klkkkmmmmmmmkmk",
        "klkkkmmmmmmmmdk",
        "klkkkmmmmdkkkkk",
        ".kllmmmddkdkdk.",
        "..kkkddkkdkdkk.",
        ".....kk..k.k...",
    ],
);
const HORNED: Bit = Bit::Shown(
    9,
    7,
    &[
        "kk..........kk",
        "klk........kmk",
        "kllk.kkkk.kmdk",
        ".kllkllllkmdk.",
        "..kllllmmmdk..",
        "..klkkmmkkdk..",
        "..klkkmmkkdk..",
        "...klmmmmdk...",
        "...kkmmmdkk...",
        "....klmmdk....",
        "....kmkkdk....",
        "....klmmdk....",
        ".....kkkk.....",
    ],
);
const HORSE: &[&str] = &[
    "....kkk...",
    "...klllk..",
    "..klkmmmk.",
    ".klllmmmk.",
    ".kkkkmmdk.",
    "...klmmdk.",
    "..klmmmdk.",
    ".kkkkkkkkk",
    ".kwwwwwwwk",
    ".kkkkkkkkk",
];
const DRAGON: &[&str] = &[
    "....kkk...",
    "..kkllmk.k",
    "..klkmmkkk",
    "..kkkmdkmk",
    "kk.klmkmmk",
    "klkklmmmdk",
    "kmllmmmmdk",
    ".kmmmmmddk",
    "kggggggggk",
    "kkkkkkkkkk",
];
/// Where the carvings stand, the first of a pile first.
const STANDS: [(i32, i32); 4] = [(17, 17), (4, 17), (17, 4), (4, 4)];

const SMALL: [Bit; 9] = [
    Bit::Long([13.0, 24.0, 27.0, 18.0], 1.6),
    Bit::Long([16.0, 16.0, 24.0, 27.0], 1.5),
    Bit::Long([5.0, 19.0, 16.0, 25.0], 1.6),
    Bit::Long([5.0, 28.0, 15.0, 18.0], 1.5),
    Bit::Long([7.0, 7.0, 13.0, 17.0], 1.5),
    Bit::Long([4.0, 14.0, 18.0, 9.0], 1.6),
    Bit::Long([19.0, 7.0, 27.0, 12.0], 1.6),
    Bit::Long([27.0, 4.0, 22.0, 15.0], 1.5),
    Bit::Long([8.0, 5.0, 18.0, 5.0], 1.5),
];
const LONE: Bit = Bit::Long([9.0, 26.0, 24.0, 18.0], 2.2);
const LARGE: [Bit; 5] = [
    HORNED,
    Bit::Long([7.0, 25.0, 25.0, 22.0], 2.3),
    Bit::Long([7.0, 19.0, 25.0, 27.0], 2.0),
    Bit::Long([6.0, 6.0, 26.0, 18.0], 2.0),
    Bit::Long([26.0, 6.0, 6.0, 18.0], 2.0),
];

/// The letter of a long bone at a pixel: a shaft with two knobs at each end.
fn long(ends: [f32; 4], half: f32, px: i32, py: i32) -> Option<u8> {
    let [ax, ay, bx, by] = ends;
    let (x, y) = (px as f32 + 0.5 - ax, py as f32 + 0.5 - ay);
    let length = (bx - ax).hypot(by - ay);
    let (ux, uy) = ((bx - ax) / length, (by - ay) / length);
    let along = (x * ux + y * uy).clamp(0.0, length);
    let mut out = (x - along * ux).hypot(y - along * uy) - half;
    for end in [0.0, length] {
        for side in [half, -half] {
            let knob = (x - end * ux + side * uy).hypot(y - end * uy - side * ux);
            out = out.min(knob - half * 1.15);
        }
    }
    let lit = (x * uy - y * ux) * (ux - uy);
    Some(match out {
        _ if out > 1.0 => return None,
        _ if out > 0.0 => b'k',
        _ if lit > 0.35 * half => b'l',
        _ if lit < -0.35 * half => b'd',
        _ => b'm',
    })
}

impl Bit {
    fn at(self, px: i32, py: i32) -> Option<u8> {
        match self {
            Bit::Long(ends, half) => long(ends, half, px, py),
            Bit::Shown(x, y, rows) => {
                let row = rows.get(usize::try_from(py - y).ok()?)?.as_bytes();
                let c = *row.get(usize::try_from(px - x).ok()?)?;
                (c != b'.').then_some(c)
            }
        }
    }
}

/// Whether a good is drawn here and not as the blocks of other goods.
pub(super) fn is_bony(m: MaterialId) -> bool {
    matches!(
        material::class(m),
        material::BONE | material::BEAST_BONE | material::BONE_CARVING | material::BEAST_CARVING
    )
}

pub(super) fn bone_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let fill = usize::from(goods.fill);
    let top = |bits: &[Bit]| bits.iter().find_map(|b| b.at(px, py));
    let carved = |rows| {
        let mut stands = STANDS[..fill].iter();
        stands.find_map(|&(x, y)| Bit::Shown(x, y, rows).at(px, py))
    };
    let letter = match material::class(goods.material) {
        material::BONE_CARVING => carved(HORSE),
        material::BEAST_CARVING => carved(DRAGON),
        material::BEAST_BONE => match fill {
            1 => LONE.at(px, py),
            2 => top(&LARGE[..2]),
            3 => top(&LARGE[..3]),
            _ => top(&LARGE),
        },
        _ if fill < 4 => top(&SMALL[..2 * fill]),
        _ => SKULL.at(px, py).or_else(|| top(&SMALL)),
    }?;
    let bone = goods_color(goods.material);
    Some(match letter {
        b'k' => EDGE,
        b'g' => GOLD,
        b'w' => WOOD,
        b'l' => scale(bone, 1.1),
        b'd' => scale(bone, 0.7),
        _ => scale(bone, 0.95),
    })
}

#[cfg(test)]
mod tests {
    use super::super::pixel::goods_pixel;
    use super::*;

    fn tile(m: MaterialId, amount: u16) -> Vec<Option<Rgb>> {
        let goods = Goods::new(m, amount).unwrap();
        (0..32 * 32)
            .map(|i| goods_pixel(goods, i % 32, i / 32))
            .collect()
    }

    fn drawn(t: &[Option<Rgb>]) -> usize {
        t.iter().flatten().count()
    }

    #[test]
    fn a_heap_of_bones_grows_with_the_pile_and_stays_on_its_tile() {
        let mut kinds = vec![material::BONE, material::BONE_CARVING];
        kinds.extend(material::BEAST_BONES);
        kinds.push(material::BEAST_CARVING);
        for m in kinds {
            let fills = [5, 15, 25, 100].map(|n| drawn(&tile(m, n)));
            assert!(fills.is_sorted_by(|a, b| a < b), "{m}: {fills:?}");
            assert!(fills[0] > 60, "{m}: {fills:?}");
            let edge = |i: usize| [0, 31].contains(&(i % 32)) || i < 32;
            let full = tile(m, 100);
            assert!(!full.iter().enumerate().any(|(i, c)| edge(i) && c.is_some()));
        }
    }

    /// Of the pixels either picture draws, the share that look alike.
    fn alike(a: &[Option<Rgb>], b: &[Option<Rgb>]) -> f32 {
        let near = |a: Rgb, b: Rgb| {
            let d = a.iter().zip(b).map(|(a, b)| i32::from(*a) - i32::from(b));
            d.map(|d| d * d).sum::<i32>() < 40 * 40
        };
        let either = a.iter().zip(b).filter(|(a, b)| a.is_some() || b.is_some());
        let (mut all, mut same) = (0, 0);
        for (a, b) in either {
            all += 1;
            same += i32::from(a.zip(*b).is_some_and(|(a, b)| near(a, b)));
        }
        same as f32 / all as f32
    }

    #[test]
    fn bones_look_like_no_other_goods() {
        let bones = [material::BONE, material::WYRM_BONE, material::BONE_CARVING];
        for amount in [5, 15, 25, 100] {
            for m in bones {
                for other in [
                    material::WOOD,
                    material::PLANKS,
                    material::STONE,
                    material::BLOCK,
                    material::FOOD,
                    material::MEAL,
                    material::EGGS,
                    material::FLOUR,
                    material::CARCASS,
                ] {
                    let near = alike(&tile(m, amount), &tile(other, amount));
                    assert!(near < 0.35, "{m} and {other}, {amount}: {near}");
                }
            }
            let near = alike(&tile(bones[0], amount), &tile(bones[1], amount));
            assert!(near < 0.6, "a beast's and an animal's, {amount}: {near}");
        }
    }

    #[test]
    fn each_beasts_bones_have_a_colour_of_their_own() {
        let mut seen = vec![goods_color(material::BONE)];
        for m in material::BEAST_BONES {
            let c = goods_color(m);
            assert!(!seen.contains(&c), "{m}");
            seen.push(c);
        }
    }
}
