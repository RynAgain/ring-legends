//! The ground under the sky of each land, drawn as one seamless sheet for
//! every [`Turf`]: first its colours, then what lies and grows on it.

use super::Rgb;
use super::baked::{SHEET, SHEET_TILES, patches};
use super::pixel::{PX, mix, noise, scale};
use crate::land::{Corners, Land, Turf};

/// Something small on the ground, a few pixels wide.
#[derive(Clone, Copy)]
enum Bit {
    /// Three blades, so many pixels high.
    Tuft(Rgb, i32),
    Flower(Rgb),
    Leaf(Rgb),
    Stick(Rgb),
    /// A stone of this size, lit from the north-west.
    Stone(Rgb, i32),
    /// A flat, uneven spot.
    Spot(Rgb, i32),
}
use Bit::{Flower, Leaf, Spot, Stick, Stone, Tuft};

/// How the bare ground lies.
#[derive(Clone, Copy, PartialEq)]
enum Lie {
    Even,
    /// Blown into ripples.
    Ripples,
    /// Split by drought, or a slab of rock with cracks.
    Cracks(f32),
}

struct Look {
    hues: [Rgb; 3],
    lie: Lie,
    /// Each bit and how many of it lie on ten tiles.
    bits: &'static [(Bit, i32)],
}

const WHITE: Rgb = [236, 236, 228];
const GOLD: Rgb = [236, 212, 92];
const PINK: Rgb = [222, 136, 172];

fn look(turf: Turf) -> Look {
    let of = |hues, lie, bits| Look { hues, lie, bits };
    match (turf.land, turf.patch) {
        (Land::Meadow, 0) => of(
            [[70, 120, 46], [86, 140, 54], [106, 156, 62]],
            Lie::Even,
            &[
                (Tuft([142, 186, 84], 4), 60),
                (Tuft([62, 106, 42], 3), 30),
                (Flower(GOLD), 7),
                (Flower(WHITE), 6),
                (Flower(PINK), 3),
            ],
        ),
        // Lush.
        (Land::Meadow, 1) => of(
            [[58, 112, 44], [72, 130, 50], [90, 148, 58]],
            Lie::Even,
            &[
                (Tuft([126, 178, 76], 5), 90),
                (Tuft([46, 94, 38], 4), 40),
                (Flower(WHITE), 22),
                (Flower(GOLD), 12),
                (Flower(PINK), 10),
            ],
        ),
        // Worn.
        (Land::Meadow, _) => of(
            [[112, 132, 62], [128, 144, 70], [142, 154, 80]],
            Lie::Even,
            &[
                (Tuft([98, 142, 58], 3), 50),
                (Spot([136, 118, 76], 4), 14),
                (Stone([150, 144, 128], 2), 3),
                (Flower(GOLD), 4),
            ],
        ),
        (Land::Forest, 0) => of(
            [[38, 64, 36], [48, 78, 40], [60, 90, 46]],
            Lie::Even,
            &[
                (Tuft([78, 114, 54], 3), 35),
                (Leaf([122, 82, 42]), 16),
                (Leaf([148, 108, 46]), 9),
                (Leaf([96, 62, 38]), 12),
                (Stick([92, 70, 50]), 2),
            ],
        ),
        // Moss.
        (Land::Forest, 1) => of(
            [[60, 94, 38], [76, 114, 44], [94, 134, 52]],
            Lie::Even,
            &[
                (Spot([112, 152, 62], 3), 40),
                (Spot([54, 84, 36], 2), 30),
                (Leaf([122, 82, 42]), 5),
            ],
        ),
        // Fallen leaves.
        (Land::Forest, _) => of(
            [[62, 50, 34], [76, 60, 38], [90, 72, 44]],
            Lie::Even,
            &[
                (Leaf([134, 90, 44]), 45),
                (Leaf([160, 118, 52]), 24),
                (Leaf([104, 64, 38]), 45),
                (Leaf([92, 98, 46]), 16),
                (Stick([112, 88, 62]), 5),
                (Tuft([66, 98, 46], 3), 8),
            ],
        ),
        (Land::Wetland, 0) => of(
            [[68, 84, 56], [80, 98, 62], [94, 110, 70]],
            Lie::Even,
            &[
                (Tuft([122, 136, 82], 7), 45),
                (Tuft([54, 74, 50], 6), 45),
                (Spot([74, 64, 48], 4), 18),
            ],
        ),
        // Mud.
        (Land::Wetland, 1) => of(
            [[62, 50, 38], [74, 60, 45], [88, 73, 55]],
            Lie::Even,
            &[
                (Spot([102, 110, 112], 5), 9),
                (Spot([52, 42, 33], 4), 26),
                (Tuft([86, 104, 62], 6), 12),
            ],
        ),
        // Bog moss.
        (Land::Wetland, _) => of(
            [[50, 74, 58], [60, 86, 64], [72, 98, 72]],
            Lie::Even,
            &[
                (Tuft([98, 122, 78], 7), 60),
                (Tuft([40, 60, 48], 6), 50),
                (Spot([118, 128, 74], 3), 16),
            ],
        ),
        (Land::Steppe, 0) => of(
            [[156, 138, 74], [174, 155, 84], [190, 171, 98]],
            Lie::Even,
            &[
                (Tuft([214, 196, 124], 7), 75),
                (Tuft([130, 112, 60], 6), 50),
                (Tuft([148, 150, 78], 5), 12),
            ],
        ),
        // Worn to the earth.
        (Land::Steppe, 1) => of(
            [[146, 114, 74], [161, 128, 84], [175, 142, 97]],
            Lie::Cracks(0.84),
            &[
                (Tuft([198, 174, 106], 5), 28),
                (Stone([150, 138, 118], 2), 4),
                (Spot([184, 158, 92], 4), 12),
            ],
        ),
        // Where some green is left.
        (Land::Steppe, _) => of(
            [[136, 134, 68], [151, 149, 77], [166, 163, 88]],
            Lie::Even,
            &[
                (Tuft([196, 188, 112], 7), 55),
                (Tuft([110, 118, 58], 6), 60),
            ],
        ),
        (Land::Desert, 0) => of(
            [[204, 174, 116], [217, 188, 130], [228, 201, 146]],
            Lie::Ripples,
            &[(Stone([176, 150, 112], 1), 4)],
        ),
        // Stony.
        (Land::Desert, 1) => of(
            [[186, 154, 104], [200, 168, 116], [212, 182, 130]],
            Lie::Even,
            &[
                (Stone([164, 136, 104], 2), 40),
                (Stone([190, 168, 136], 2), 24),
                (Stone([146, 118, 94], 3), 7),
                (Spot([176, 142, 96], 4), 14),
            ],
        ),
        // Baked hard.
        (Land::Desert, _) => of(
            [[206, 166, 112], [216, 178, 122], [224, 189, 134]],
            Lie::Cracks(0.76),
            &[(Spot([230, 204, 156], 5), 10)],
        ),
        (Land::Tundra, 0) => of(
            [[122, 134, 116], [138, 150, 130], [154, 164, 144]],
            Lie::Even,
            &[
                (Spot([184, 190, 168], 3), 32),
                (Spot([112, 128, 98], 4), 26),
                (Spot([168, 124, 92], 2), 10),
                (Stone([158, 160, 158], 2), 5),
            ],
        ),
        // Snow that stays.
        (Land::Tundra, 1) => of(
            [[212, 221, 230], [224, 231, 239], [236, 241, 247]],
            Lie::Even,
            &[
                (Spot([198, 210, 224], 5), 22),
                (Spot([150, 160, 140], 2), 7),
                (Stone([150, 152, 154], 2), 2),
            ],
        ),
        // Red lichen.
        (Land::Tundra, _) => of(
            [[136, 118, 98], [150, 130, 108], [162, 144, 122]],
            Lie::Even,
            &[
                (Spot([170, 112, 82], 3), 34),
                (Spot([186, 188, 160], 3), 24),
                (Spot([122, 130, 102], 3), 24),
                (Stone([150, 150, 146], 2), 6),
            ],
        ),
        (Land::Hills, 0) => of(
            [[98, 112, 60], [114, 128, 68], [130, 143, 80]],
            Lie::Even,
            &[
                (Tuft([158, 164, 98], 3), 50),
                (Stone([156, 152, 142], 2), 9),
                (Stone([140, 138, 130], 3), 4),
                (Spot([142, 140, 122], 4), 8),
            ],
        ),
        // Worn through to the stone.
        (Land::Hills, 1) => of(
            [[126, 122, 112], [141, 137, 126], [156, 152, 141]],
            Lie::Cracks(0.74),
            &[
                (Spot([112, 124, 70], 4), 34),
                (Tuft([130, 142, 82], 3), 30),
                (Stone([172, 168, 158], 3), 6),
            ],
        ),
        // Heather.
        (Land::Hills, _) => of(
            [[96, 92, 74], [110, 102, 84], [122, 114, 94]],
            Lie::Even,
            &[
                (Tuft([158, 108, 156], 4), 62),
                (Tuft([128, 84, 128], 3), 50),
                (Tuft([104, 118, 66], 4), 40),
                (Stone([156, 152, 142], 2), 4),
            ],
        ),
        (Land::Mountains, 0) => of(
            [[112, 110, 108], [126, 124, 121], [140, 138, 134]],
            Lie::Even,
            &[
                (Stone([164, 162, 158], 2), 60),
                (Stone([116, 114, 114], 2), 40),
                (Stone([150, 142, 130], 3), 20),
                (Stone([104, 104, 108], 3), 10),
            ],
        ),
        // Bare rock.
        (Land::Mountains, 1) => of(
            [[104, 107, 114], [118, 121, 128], [132, 135, 142]],
            Lie::Cracks(0.62),
            &[
                (Spot([142, 146, 130], 3), 10),
                (Stone([152, 152, 154], 2), 8),
            ],
        ),
        // Sparse grass.
        (Land::Mountains, _) => of(
            [[106, 112, 90], [119, 126, 99], [132, 139, 110]],
            Lie::Even,
            &[
                (Tuft([146, 158, 104], 3), 40),
                (Stone([160, 158, 154], 2), 26),
                (Stone([134, 130, 124], 3), 8),
            ],
        ),
    }
}

pub(super) fn sheet(turf: Turf) -> Vec<Rgb> {
    let Look { hues, lie, bits } = look(turf);
    let seed = turf.land as i32 * 8 + i32::from(turf.patch);
    let mut out: Vec<Rgb> = (0..SHEET)
        .flat_map(|y| (0..SHEET).map(move |x| (x, y)))
        .map(|(x, y)| lie.lay(hues, seed, x, y))
        .collect();
    for (kind, &(bit, often)) in bits.iter().enumerate() {
        let salt = seed * 16 + kind as i32;
        for i in 0..often * SHEET_TILES * SHEET_TILES / 10 {
            let roll = noise(i, salt, 91);
            let at = ((roll & 0xffff) as i32 % SHEET, (roll >> 16) as i32 % SHEET);
            bit.draw(at, noise(i, salt, 92), &mut |x, y, c, cover| {
                let i = y.rem_euclid(SHEET) * SHEET + x.rem_euclid(SHEET);
                out[i as usize] = mix(out[i as usize], c, cover);
            });
        }
    }
    out
}

impl Lie {
    fn lay(self, hues: [Rgb; 3], seed: i32, x: i32, y: i32) -> Rgb {
        let broad = patches(x, y, seed, 64) * 0.6 + patches(x, y, seed ^ 7, 16) * 0.4;
        let t = match self {
            Lie::Ripples => {
                let bent = y as f32 + patches(x, y, seed ^ 9, 64) * 22.0 + x as f32 * 0.25;
                let wave = (bent / 16.0).rem_euclid(1.0);
                // A long slope to windward and a short one in the lee.
                let wave = if wave < 0.7 {
                    wave / 0.7
                } else {
                    (1.0 - wave) / 0.3
                };
                broad * 0.45 + wave * 0.55
            }
            _ => broad,
        };
        let base = if t < 0.5 {
            mix(hues[0], hues[1], t * 2.0)
        } else {
            mix(hues[1], hues[2], t * 2.0 - 1.0)
        };
        let cracked = match self {
            Lie::Cracks(dark)
                if (patches(x, y, seed ^ 11, 32) - 0.5).abs() < 0.02
                    || (patches(x, y, seed ^ 13, 32) - 0.5).abs() < 0.016 =>
            {
                dark
            }
            _ => 1.0,
        };
        let grain = 0.96 + (noise(x, y, seed) % 9) as f32 / 100.0;
        scale(base, grain * cracked)
    }
}

impl Bit {
    /// Draws it at `at`, turned and sized by `roll`, as pixels with a colour
    /// and how much of it.
    fn draw(self, (x, y): (i32, i32), roll: u32, put: &mut impl FnMut(i32, i32, Rgb, f32)) {
        let side = if roll & 1 == 0 { 1 } else { -1 };
        let some = (roll >> 1 & 3) as i32;
        match self {
            Tuft(c, high) => {
                for (k, out) in [(0, 0), (-2, -1), (2, 1)] {
                    let high = high - (k + some).rem_euclid(3).min(high / 2);
                    for up in 0..high {
                        let bend = if up * 3 >= high * 2 { out + side } else { 0 };
                        put(x + k + bend, y - up, c, 0.45 + 0.1 * up.min(4) as f32);
                    }
                }
            }
            Flower(c) => {
                for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    put(x + dx, y + dy, c, 0.95);
                }
                let heart = if c == GOLD { [176, 120, 40] } else { GOLD };
                put(x, y, heart, 1.0);
            }
            Leaf(c) => {
                let c = scale(c, 0.85 + 0.1 * some as f32);
                for (dx, dy, cover) in [
                    (0, 0, 1.0),
                    (1, 0, 0.95),
                    (0, 1, 0.9),
                    (1, 1, 0.8),
                    (2, 1, 0.7),
                    (-1, -1, 0.6),
                ] {
                    put(x + dx * side, y + dy, c, cover);
                }
            }
            Stick(c) => {
                for k in 0..9 + some {
                    let down = k * (some + 1) / 5 * side;
                    put(x + k, y + down, c, 0.9);
                    put(x + k, y + down + 1, scale(c, 0.6), 0.6);
                }
            }
            Stone(c, size) => {
                let c = scale(c, 0.92 + 0.05 * some as f32);
                let (wide, high) = (size + (roll >> 4 & 1) as i32, size);
                for dy in -high..=high + 1 {
                    for dx in -wide..=wide {
                        let far = (dx * dx) as f32 / (wide as f32 + 0.3).powi(2);
                        let on =
                            |dy: i32| far + (dy * dy) as f32 / (high as f32 + 0.3).powi(2) <= 1.0;
                        if on(dy) {
                            let lit = 1.06 - 0.07 * (dx + dy) as f32 / size as f32;
                            put(x + dx, y + dy, scale(c, lit), 1.0);
                        } else if on(dy - 1) {
                            put(x + dx, y + dy, [30, 28, 26], 0.38);
                        }
                    }
                }
            }
            Spot(c, size) => {
                let size = size + some - 1;
                for dy in -size..=size {
                    for dx in -size - 1..=size + 1 {
                        let far = ((dx * dx) as f32 * 0.7 + (dy * dy) as f32).sqrt();
                        let edge = size as f32 - (noise(x + dx, y + dy, 93) % 3) as f32 * 0.7;
                        if far <= edge {
                            put(x + dx, y + dy, c, 0.6);
                        }
                    }
                }
            }
        }
    }
}

/// How far the edge of a turf strays at each pixel of a sheet.
pub(super) fn strays() -> Vec<f32> {
    (0..SHEET)
        .flat_map(|y| (0..SHEET).map(move |x| (x, y)))
        .map(|(x, y)| {
            let broad = patches(x, y, 31, 16) * 0.6 + patches(x, y, 37, 8) * 0.4 - 0.5;
            let fine = (noise(x, y, 41) % 64) as f32 / 63.0 - 0.5;
            broad * 0.8 + fine * 0.16
        })
        .collect()
}

/// The kinds in a tile beyond its first, lowest first, each with the share
/// of a pixel it has from the corners it holds.
pub(super) fn others(corners: Corners) -> (Turf, impl Iterator<Item = (Turf, [f32; 4])>) {
    let mut kinds = corners;
    kinds.sort();
    let rest = (1..4).filter(move |&i| kinds[i] != kinds[i - 1]);
    (
        kinds[0],
        rest.map(move |i| {
            let held = corners.map(|c| if c == kinds[i] { 1.0 } else { 0.0 });
            (kinds[i], held)
        }),
    )
}

/// How much of pixel (`x`, `y`) of a tile belongs to the corners `held`.
pub(super) fn share([nw, ne, sw, se]: [f32; 4], x: i32, y: i32) -> f32 {
    let (fx, fy) = ((x as f32 + 0.5) / PX as f32, (y as f32 + 0.5) / PX as f32);
    (nw * (1.0 - fx) + ne * fx) * (1.0 - fy) + (sw * (1.0 - fx) + se * fx) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(turf: Turf) -> [f32; 3] {
        let sheet = sheet(turf);
        let count = sheet.len() as f32;
        [0, 1, 2].map(|i| sheet.iter().map(|c| f32::from(c[i])).sum::<f32>() / count)
    }

    fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    }

    #[test]
    fn every_land_has_its_own_ground_and_every_patch_its_own_look() {
        let looks = Land::ALL.map(|land| [0, 1, 2].map(|patch| mean(Turf { land, patch })));
        for (i, a) in looks.iter().enumerate() {
            for (j, b) in looks.iter().enumerate().skip(i + 1) {
                let far = apart(a[0], b[0]);
                assert!(
                    far > 26.0,
                    "{:?} and {:?}: {far}",
                    Land::ALL[i],
                    Land::ALL[j]
                );
            }
            for (j, k) in [(0, 1), (0, 2), (1, 2)] {
                let far = apart(a[j], a[k]);
                assert!(far > 10.0, "{:?} {j} and {k}: {far}", Land::ALL[i]);
            }
        }
    }

    #[test]
    fn two_grounds_meet_along_a_ragged_line_and_go_on_in_the_next_tile() {
        let (a, b) = (
            Turf::default(),
            Turf {
                land: Land::Desert,
                patch: 0,
            },
        );
        let strays = strays();
        let corners = [a, b, a, b];
        let (first, others) = others(corners);
        assert_eq!(first, a);
        let [(kind, held)] = others.collect::<Vec<_>>()[..] else {
            panic!("two kinds");
        };
        assert_eq!(kind, b);
        let edges: Vec<i32> = (0..PX)
            .map(|y| {
                let row = (0..PX)
                    .filter(|&x| share(held, x, y) <= 0.5 + strays[(y * SHEET + x) as usize]);
                row.count() as i32
            })
            .collect();
        let (least, most) = (edges.iter().min().unwrap(), edges.iter().max().unwrap());
        assert!(most - least >= 6, "{edges:?}");
        assert_eq!(super::others([b; 4]).1.count(), 0);
    }
}
