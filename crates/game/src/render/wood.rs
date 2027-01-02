//! The colours and grain of each wood kind, and the dyeing of furniture in
//! whatever it was made of.

use sim::{MaterialId, material};

use super::Rgb;
use super::pixel::{goods_color, material_color, noise, scale};

/// The wood kind of a log or plank; plain wood and everything else has none.
fn kind(m: MaterialId) -> Option<MaterialId> {
    material::wood_kind(m)
}

/// Sawn wood of a kind.
pub(super) fn face(m: MaterialId) -> Option<Rgb> {
    Some(match kind(m)? {
        material::OAK => [156, 106, 56],
        material::BIRCH => [220, 198, 152],
        material::PINE => [212, 160, 76],
        material::WILLOW => [146, 140, 100],
        material::FUNGUS_WOOD => [142, 112, 160],
        material::APPLEWOOD => [166, 78, 62],
        _ => [200, 146, 130],
    })
}

/// How much the grain of `m` darkens or lights the pixel at `x`, `y` of a
/// board lying along x. Plain wood has none.
pub(super) fn grain(m: MaterialId, x: i32, y: i32) -> f32 {
    let Some(kind) = kind(m) else {
        return 1.0;
    };
    let (x, y) = (x.rem_euclid(32), y.rem_euclid(32));
    let n = noise(x, y, i32::from(kind));
    // A slow wave along the board.
    let wave = [0, 0, 1, 1, 1, 0, 0, -1, -1, -1][(x / 3 % 10) as usize];
    match kind {
        // Strong wavy rings with pale ray flecks.
        material::OAK => match (y + wave).rem_euclid(5) {
            0 => 0.68,
            _ if n.is_multiple_of(13) => 1.28,
            _ => 1.0,
        },
        // Smooth and pale with short dark streaks.
        material::BIRCH => {
            if noise(x / 4, y, 5).is_multiple_of(19) {
                0.66
            } else {
                1.0
            }
        }
        // Broad latewood stripes and round knots.
        material::PINE => {
            let knot = [(9, 9), (23, 22)]
                .iter()
                .map(|&(kx, ky)| (x - kx).pow(2) + 2 * (y - ky).pow(2))
                .min()
                .unwrap_or(99);
            match knot {
                ..=4 => 0.45,
                5..=14 => 0.76,
                _ if y % 8 < 2 => 0.82,
                _ => 1.06,
            }
        }
        // Long slanting fibres.
        material::WILLOW => match (y + x / 3).rem_euclid(4) {
            0 => 0.76,
            2 => 1.08,
            _ => 1.0,
        },
        // Open pores.
        material::FUNGUS_WOOD => match n % 11 {
            0 => 0.68,
            1 => 1.2,
            _ => 1.0,
        },
        // Curling rings.
        material::APPLEWOOD => {
            let d = (((x - 16).pow(2) + (y + 8).pow(2)) as f32).sqrt() as i32;
            match d % 6 {
                0 => 0.7,
                3 => 1.14,
                _ => 1.0,
            }
        }
        // Short fine flecks in broken rows.
        _ => {
            if (x + y / 4 * 3) % 6 < 2 && y % 4 != 3 {
                0.86
            } else {
                1.03
            }
        }
    }
}

/// What the leaves of a tree of form `n` turn to in autumn.
pub(super) fn turned(m: MaterialId, n: u8) -> Rgb {
    match kind(m) {
        Some(material::OAK) => [[172, 92, 36], [188, 112, 40]][usize::from(n % 2)],
        Some(material::BIRCH) => [[232, 188, 52], [220, 164, 44]][usize::from(n % 2)],
        Some(material::WILLOW) => [202, 180, 66],
        _ => [[200, 74, 36], [214, 122, 40]][usize::from(n % 2)],
    }
}

/// The bark of a kind at a pixel of a standing trunk.
pub(super) fn bark(m: MaterialId, x: i32, y: i32) -> Option<Rgb> {
    let (base, shade): (Rgb, f32) = match kind(m)? {
        // Deep upright furrows.
        material::OAK => ([96, 70, 46], if (x + y / 6) % 3 == 0 { 0.64 } else { 1.0 }),
        // White, banded with black dashes.
        material::BIRCH => {
            if y % 5 == 1 && !noise(x / 3, y / 5, 3).is_multiple_of(3) {
                return Some([52, 48, 44]);
            }
            ([218, 216, 204], 1.0)
        }
        // Reddish scaled plates.
        material::PINE => (
            [138, 74, 44],
            if y % 5 == 0 || (x + y / 5 * 2) % 4 == 0 {
                0.6
            } else {
                1.0
            },
        ),
        // Grey-brown with wandering ridges.
        material::WILLOW => (
            [122, 114, 88],
            if (x + [0, 1, 2, 1][(y / 3 % 4) as usize]) % 3 == 0 {
                0.66
            } else {
                1.0
            },
        ),
        material::APPLEWOOD => (
            [116, 76, 64],
            [0.72, 1.0, 1.0, 1.22][(noise(x / 2, y / 2, 7) % 4) as usize],
        ),
        material::PEARWOOD => (
            [96, 90, 84],
            if y % 4 == 0 || x % 3 == 0 { 0.64 } else { 1.0 },
        ),
        _ => ([200, 190, 165], 1.0),
    };
    Some(scale(base, shade))
}

/// The leaves of a surface kind, in the light and in shade.
pub(super) fn leaves(m: MaterialId) -> Option<(Rgb, Rgb)> {
    let lit = match kind(m)? {
        material::OAK => [58, 108, 40],
        material::BIRCH => [138, 172, 62],
        material::PINE => [30, 88, 70],
        material::WILLOW => [126, 162, 116],
        _ => return None,
    };
    Some((lit, scale(lit, 0.64)))
}

fn lum(c: Rgb) -> f32 {
    0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2])
}

/// The body colour of furniture made of `m`, none for plain wood.
fn body(m: MaterialId) -> Option<Rgb> {
    match m {
        material::AIR | material::WOOD | material::PLANKS => None,
        m if kind(m).is_some() => face(m),
        // Darker and bluer than the item, so it does not pass for stone.
        material::METAL => Some([120, 142, 176]),
        m if material::is_bar(m) => Some(goods_color(m)),
        material::BLOCK => Some([138, 134, 126]),
        m => Some(material_color(material::block_stone(m).unwrap_or(m))),
    }
}

/// The tones furniture and doors draw wood in, and a middle one of them.
const WOOD_TONES: [Rgb; 5] = [
    [92, 60, 38],
    [140, 104, 66],
    [70, 50, 34],
    [128, 92, 56],
    [112, 80, 48],
];
/// The tone that comes out in the material's own colour.
const TRUE_TONE: Rgb = [128, 92, 56];

fn is_wood_tone(c: Rgb) -> bool {
    WOOD_TONES.iter().any(|&tone| {
        let f = f32::from(c[0]) / f32::from(tone[0]);
        (0.55..1.45).contains(&f)
            && (1..3).all(|i| c[i].abs_diff((f32::from(tone[i]) * f) as u8) <= 3)
    })
}

/// The pixel `c` of a piece of furniture or a door made of `m`: its wooden
/// parts in that material, the rest as they are.
pub(super) fn furnish(c: Rgb, m: MaterialId, x: i32, y: i32) -> Rgb {
    if is_wood_tone(c) {
        dye(c, TRUE_TONE, m, x, y)
    } else {
        c
    }
}

/// The pixel `c` of furniture drawn in the tones round `reference`, redrawn
/// in what it was made of: as light or dark as before, with that
/// material's grain.
pub(super) fn dye(c: Rgb, reference: Rgb, m: MaterialId, x: i32, y: i32) -> Rgb {
    let Some(base) = body(m) else {
        return c;
    };
    let light = (lum(c) / lum(reference)).clamp(0.55, 1.15);
    let grain = if kind(m).is_some() {
        grain(m, x, y)
    } else if m == material::METAL || material::is_bar(m) {
        // A polished streak.
        if (x + y) % 14 < 2 { 1.3 } else { 1.0 }
    } else {
        // Speckled stone.
        [0.84, 1.0, 1.0, 1.0, 1.12][(noise(x / 2, y / 2, 11) % 5) as usize]
    };
    scale(base, light * grain)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::year::Year;

    use sim::{TreePart, material};

    use super::super::pixel::{goods_pixel, tree_pixel};
    use super::super::{Goods, Rgb, TreeLook, iso};
    use super::*;

    #[test]
    fn needles_stay_green_in_winter_and_leaves_fall() {
        let winter = Year {
            bare: 4,
            turn: 4,
            ..Year::default()
        };
        for part in [TreePart::Whole, TreePart::Crown] {
            for (wood, sheds) in [(material::PINE, false), (material::OAK, true)] {
                let look = TreeLook {
                    part,
                    wood,
                    form: 1,
                    cave: false,
                    marked: false,
                };
                let [summer, winter] =
                    [Year::default(), winter].map(|year| iso::tree_sprite(look, year, 32));
                assert_eq!(summer != winter, sheds, "{part:?}");
            }
        }
    }

    fn tile(f: impl Fn(i32, i32) -> Option<Rgb>) -> Vec<Option<Rgb>> {
        (0..32 * 32).map(|i| f(i % 32, i / 32)).collect()
    }

    /// `of` gives a different picture for every one of `kinds`.
    fn all_differ<T: Ord>(kinds: &[MaterialId], of: impl Fn(MaterialId) -> T) {
        let seen: BTreeSet<T> = kinds.iter().map(|&m| of(m)).collect();
        assert_eq!(seen.len(), kinds.len());
    }

    #[test]
    fn each_kind_of_wood_has_its_own_tree_log_and_planks() {
        let kinds = material::WOOD_KINDS;
        for kind in kinds {
            assert_ne!(Some(goods_color(kind)), Some(goods_color(material::WOOD)));
        }
        for m in [kinds, kinds.map(material::planks_of)] {
            all_differ(&m, |m| {
                let pile = Goods::new(m, 100).unwrap();
                tile(|x, y| goods_pixel(pile, x, y))
            });
        }
        // Fruit trees are drawn as plants and mushrooms as their own thing.
        let surface = [
            material::WOOD,
            material::OAK,
            material::BIRCH,
            material::PINE,
            material::WILLOW,
        ];
        let parts = [TreePart::Whole, TreePart::Crown];
        for (part, form) in parts
            .into_iter()
            .flat_map(|p| (0..super::super::TREE_FORMS).map(move |f| (p, f)))
        {
            let look = |wood| TreeLook {
                part,
                wood,
                marked: false,
                cave: false,
                form,
            };
            all_differ(&surface, |m| tile(|x, y| tree_pixel(look(m), x, y)));
            all_differ(&surface, |m| {
                iso::tree_sprite(look(m), crate::year::Year::default(), 32)
            });
        }
    }

    #[test]
    fn furniture_is_dyed_in_its_material_and_cloth_is_left_alone() {
        let mut stuff = material::WOOD_KINDS.to_vec();
        stuff.extend([material::BLOCK, material::METAL, material::WOOD]);
        all_differ(&stuff, |m| {
            tile(|x, y| Some(furnish(WOOD_TONES[3], m, x, y)))
        });
        let cloth = [170, 52, 58];
        for &m in &stuff {
            assert_eq!(furnish(cloth, m, 3, 3), cloth);
        }
        for tone in WOOD_TONES {
            assert_eq!(furnish(tone, material::WOOD, 3, 3), tone);
            assert_eq!(furnish(tone, material::AIR, 3, 3), tone);
        }
    }
}
