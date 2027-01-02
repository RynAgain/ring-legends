//! The ground under the sky of each land, drawn as one seamless sheet for
//! every [`Turf`]: first its colours, then what lies and grows on it.

use super::Rgb;
use super::baked::{SHEET, SHEET_TILES, patches};
use super::pixel::{PX, mix, noise, scale};
use crate::land::{Corners, Land, Turf};
use crate::year::Year;
use std::f32::consts::TAU;
use std::sync::OnceLock;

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
    /// Split by drought, or slabs of rock: how dark the cracks are, and how
    /// many pixels lie between them.
    Cracks(f32, i32),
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

fn look(turf: Turf, year: Year) -> Look {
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
            [[56, 54, 34], [69, 65, 39], [83, 77, 45]],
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
            [[54, 76, 52], [64, 88, 58], [76, 100, 66]],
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
            Lie::Cracks(0.84, 32),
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
            Lie::Cracks(0.8, 32),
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
        // Snow that stays longest: what is left of it in summer.
        (Land::Tundra, 1) if year.bare == 0 && year.turn < 2 => of(
            [[126, 134, 126], [142, 150, 141], [158, 165, 155]],
            Lie::Even,
            &[
                (Spot([216, 223, 228], 5), 13),
                (Spot([226, 232, 237], 4), 15),
                (Spot([112, 128, 98], 4), 8),
                (Stone([150, 152, 154], 2), 8),
            ],
        ),
        (Land::Tundra, 1) => of(
            [[196, 206, 212], [210, 218, 224], [224, 231, 236]],
            Lie::Even,
            &[
                (Spot([198, 210, 224], 5), 22),
                (Spot([150, 160, 140], 2), 7),
                (Stone([150, 152, 154], 2), 2),
            ],
        ),
        // Red lichen.
        (Land::Tundra, _) => of(
            [[130, 124, 104], [145, 137, 116], [158, 151, 130]],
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
            Lie::Cracks(0.74, 32),
            &[
                (Spot([112, 124, 70], 4), 34),
                (Tuft([130, 142, 82], 3), 30),
                (Stone([172, 168, 158], 3), 6),
            ],
        ),
        // Heather.
        (Land::Hills, _) => of(
            [[98, 102, 66], [112, 114, 76], [125, 127, 87]],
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
            Lie::Cracks(0.66, 64),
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

/// What a land's grass turns to when new, turned, dead and parched.
fn moods(land: Land) -> [Rgb; 4] {
    match land {
        Land::Meadow => [
            [100, 170, 54],
            [152, 144, 62],
            [134, 130, 76],
            [178, 162, 82],
        ],
        Land::Forest => [[80, 130, 46], [132, 92, 42], [84, 70, 46], [112, 104, 56]],
        Land::Wetland => [[98, 130, 56], [134, 110, 56], [106, 90, 60], [132, 122, 74]],
        Land::Steppe => [
            [132, 156, 62],
            [186, 150, 76],
            [182, 164, 120],
            [208, 184, 106],
        ],
        Land::Desert => [
            [150, 160, 84],
            [190, 160, 104],
            [180, 156, 112],
            [204, 176, 112],
        ],
        Land::Tundra => [
            [134, 158, 94],
            [170, 102, 60],
            [128, 114, 98],
            [160, 150, 110],
        ],
        Land::Hills => [
            [122, 152, 58],
            [162, 116, 60],
            [136, 110, 72],
            [170, 152, 82],
        ],
        Land::Mountains => [
            [116, 142, 82],
            [142, 124, 82],
            [116, 116, 110],
            [146, 138, 104],
        ],
    }
}

/// What comes up in spring and how many of it to ten tiles, and the leaves
/// that lie in autumn.
type Comes = (&'static [(Bit, i32)], &'static [(Bit, i32)]);

fn comes(land: Land, patch: u8) -> Comes {
    const RUST: Rgb = [196, 98, 36];
    const AMBER: Rgb = [224, 168, 52];
    const BROWN: Rgb = [134, 84, 42];
    match (land, patch) {
        (Land::Meadow, 2) => (
            &[(Flower(GOLD), 8), (Flower(WHITE), 5)],
            &[(Leaf(AMBER), 2)],
        ),
        (Land::Meadow, _) => (
            &[
                (Flower(WHITE), 24),
                (Flower(GOLD), 22),
                (Flower(PINK), 16),
                (Flower([150, 130, 214]), 12),
            ],
            &[(Leaf(AMBER), 4), (Leaf(RUST), 3)],
        ),
        (Land::Forest, _) => (
            &[(Flower([244, 244, 240]), 14), (Flower([150, 138, 216]), 9)],
            &[
                (Leaf(RUST), 52),
                (Leaf(AMBER), 40),
                (Leaf(BROWN), 44),
                (Leaf([176, 58, 36]), 16),
            ],
        ),
        (Land::Wetland, 0 | 2) => (
            &[(Flower([246, 206, 50]), 13), (Flower([224, 220, 236]), 5)],
            &[(Leaf(BROWN), 8), (Leaf(AMBER), 4)],
        ),
        (Land::Steppe, 0 | 2) => (&[(Flower([206, 62, 48]), 11), (Flower(GOLD), 7)], &[]),
        (Land::Desert, 0) => (&[(Flower([214, 120, 170]), 3), (Flower(GOLD), 3)], &[]),
        (Land::Tundra, 0 | 2) => (&[(Flower([218, 122, 166]), 13), (Flower(WHITE), 8)], &[]),
        (Land::Hills, 0 | 2) => (
            &[(Flower([244, 208, 60]), 15), (Flower(WHITE), 5)],
            &[(Leaf(BROWN), 4)],
        ),
        (Land::Mountains, 0 | 2) => (&[(Flower([94, 110, 214]), 9), (Flower(WHITE), 6)], &[]),
        _ => (&[], &[]),
    }
}

/// How much of a colour is grass, by how green it is, of 1. All that
/// grows on the steppe is, though it is yellow, and no sand is.
fn grassy(land: Land, c: Rgb) -> f32 {
    let green = f32::from(c[1]) - (f32::from(c[0]) + f32::from(c[2])) / 2.0;
    match land {
        Land::Desert => 0.0,
        Land::Steppe => (green / 22.0).clamp(0.0, 1.0),
        _ => (green / 26.0).clamp(0.0, 1.0),
    }
}

/// `c`, of which `grass` is grass, at this time of the year. It stays as
/// light beside `mid` as it was.
fn season(land: Land, year: Year, c: Rgb, mid: Rgb, grass: f32) -> Rgb {
    let [new, turned, dead, parched] = moods(land);
    let sum = |c: Rgb| c.iter().map(|&v| f32::from(v)).sum::<f32>();
    let light = (sum(c) / sum(mid)).clamp(0.6, 1.5);
    let toward = |c: Rgb, to: Rgb, share: f32| mix(c, scale(to, light), share * grass);
    let c = toward(c, parched, year.dry() * 0.7);
    let c = toward(c, new, year.fresh() * 0.6);
    let c = toward(c, turned, year.turn() * 0.55);
    // New blades hide the dead ones.
    toward(c, dead, year.bare() * (0.78 - year.fresh() * 0.5))
}

/// The ground at the edge of open water: wet, and dry.
pub(super) fn bank(land: Land) -> [Rgb; 2] {
    match land {
        Land::Meadow | Land::Forest => [[75, 93, 84], [145, 157, 123]],
        Land::Wetland => [[48, 42, 34], [82, 68, 50]],
        Land::Steppe => [[112, 98, 68], [176, 158, 110]],
        Land::Desert => [[168, 140, 94], [222, 196, 144]],
        Land::Tundra => [[92, 104, 104], [178, 186, 182]],
        Land::Hills | Land::Mountains => [[84, 88, 90], [150, 149, 144]],
    }
}

/// A seamless sheet of ground.
pub(super) struct Sheet {
    pub(super) pixels: Vec<Rgb>,
    /// What stands out of deep snow: a few of the tufts and stones.
    pub(super) tall: Vec<bool>,
}

/// With `even`, no broad light or dark runs from one tile into the next.
pub(super) fn sheet(turf: Turf, even: bool, year: Year) -> Sheet {
    let Look { hues, lie, bits } = look(turf, year);
    let land = turf.land;
    let seed = land as i32 * 8 + i32::from(turf.patch);
    let mid = hues[1];
    let hues = hues.map(|c| season(land, year, c, mid, grassy(land, c)));
    let mut pixels: Vec<Rgb> = (0..SHEET)
        .flat_map(|y| (0..SHEET).map(move |x| (x, y)))
        .map(|(x, y)| lie.lay(hues, seed, even, x, y))
        .collect();
    let mut tall = vec![false; pixels.len()];
    let (spring, autumn) = comes(land, turf.patch);
    let part = |often: i32, share: f32| (often as f32 * share).round() as i32;
    let blooms = (1.0 - year.turn()) * (1.0 - year.bare()).max(year.fresh());
    let bits = bits.iter().map(|&(bit, often)| match bit {
        Flower(_) => (bit, part(often, blooms)),
        Tuft(c, high) => (Tuft(season(land, year, c, mid, 1.0), high), often),
        Spot(c, size) => (
            Spot(season(land, year, c, mid, grassy(land, c)), size),
            often,
        ),
        _ => (bit, often),
    });
    let fallen = year.turn().max(year.bare());
    let bits = bits
        .chain(
            spring
                .iter()
                .map(|&(bit, often)| (bit, part(often, year.fresh()))),
        )
        .chain(
            autumn
                .iter()
                .map(|&(bit, often)| (bit, part(often, fallen))),
        );
    for (kind, (bit, often)) in bits.enumerate() {
        let salt = seed * 16 + kind as i32;
        for i in 0..often * SHEET_TILES * SHEET_TILES / 10 {
            let roll = noise(i, salt, 91);
            let at = ((roll & 0xffff) as i32 % SHEET, (roll >> 16) as i32 % SHEET);
            let turned = noise(i, salt, 92);
            let stands = match bit {
                Tuft(_, high) => high > 2 && (turned >> 9) % 8 < high as u32 - 1,
                Stone(_, size) => size > 1 && (turned >> 9).is_multiple_of(3),
                _ => false,
            };
            bit.draw(at, turned, &mut |x, y, c, cover| {
                let i = (y.rem_euclid(SHEET) * SHEET + x.rem_euclid(SHEET)) as usize;
                pixels[i] = mix(pixels[i], c, cover);
                tall[i] = stands && cover > 0.4;
            });
        }
    }
    Sheet { pixels, tall }
}

/// Whether a crack runs through a pixel: as far from two of the points
/// strewn over the ground, one in each `cell`. Some of them close up.
fn split(x: i32, y: i32, seed: i32, cell: i32) -> bool {
    let many = SHEET / cell;
    let (mut first, mut second) = (f32::MAX, f32::MAX);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (gx, gy) = (x / cell + dx, y / cell + dy);
            let roll = noise(gx.rem_euclid(many), gy.rem_euclid(many), seed ^ 11);
            let (px, py) = ((roll & 0xff) as i32, (roll >> 8 & 0xff) as i32);
            let at = (gx * cell + px * cell / 256, gy * cell + py * cell / 256);
            let far = ((x - at.0) as f32).hypot((y - at.1) as f32);
            if far < first {
                (first, second) = (far, first);
            } else {
                second = second.min(far);
            }
        }
    }
    second - first < patches(x, y, seed ^ 13, 64) * 4.0 - 0.9
}

impl Lie {
    fn lay(self, hues: [Rgb; 3], seed: i32, even: bool, x: i32, y: i32) -> Rgb {
        let wide = if even { 0.5 } else { patches(x, y, seed, 64) };
        let broad = wide * 0.6 + patches(x, y, seed ^ 7, 16) * 0.4;
        let t = match self {
            Lie::Ripples => {
                let bend = if even {
                    (x as f32 * TAU / PX as f32).sin() * 4.0
                } else {
                    patches(x, y, seed ^ 9, 64) * 22.0 + x as f32 * 0.25
                };
                let bent = y as f32 + bend;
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
            Lie::Cracks(dark, cell) if split(x, y, seed, cell) => dark,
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

/// Which pixels of a sheet a turf has that holds some corners of each tile:
/// a bit for each pixel of a row of a tile, the rows of the sheet in turn,
/// for each set of corners. Worked out once, as every tile asks for it.
pub(super) fn edges() -> &'static [Vec<u32>; 16] {
    static EDGES: OnceLock<[Vec<u32>; 16]> = OnceLock::new();
    EDGES.get_or_init(|| {
        let strays = strays();
        std::array::from_fn(|held| {
            let corners = [0, 1, 2, 3].map(|i| (held >> i & 1) as f32);
            let shares: Vec<f32> = (0..PX * PX)
                .map(|i| share(corners, i % PX, i / PX) - 0.5)
                .collect();
            let row = |(i, strays): (usize, &[f32; PX as usize])| {
                let y = i / SHEET_TILES as usize % PX as usize;
                let shares = &shares[y * PX as usize..];
                let pixels = strays.iter().zip(shares).enumerate();
                pixels.fold(0, |bits, (x, (stray, share))| {
                    bits | u32::from(share > stray) << x
                })
            };
            strays
                .as_chunks::<{ PX as usize }>()
                .0
                .iter()
                .enumerate()
                .map(row)
                .collect()
        })
    })
}

/// How far the edge of a turf strays at each pixel of a sheet.
fn strays() -> Vec<f32> {
    (0..SHEET)
        .flat_map(|y| (0..SHEET).map(move |x| (x, y)))
        .map(|(x, y)| {
            let broad = patches(x, y, 31, 16) * 0.6 + patches(x, y, 37, 8) * 0.4 - 0.5;
            let fine = (noise(x / 2, y / 2, 41) % 64) as f32 / 63.0 - 0.5;
            broad * 0.8 + fine * 0.5
        })
        .collect()
}

/// The kinds in a tile beyond its first, lowest first, each with a bit for
/// each corner it holds.
pub(super) fn others(corners: Corners) -> (Turf, impl Iterator<Item = (Turf, usize)>) {
    let mut kinds = corners;
    kinds.sort_unstable();
    let rest = (1..4).filter(move |&i| kinds[i] != kinds[i - 1]);
    (
        kinds[0],
        rest.map(move |i| {
            let held = (0..4).filter(|&k| corners[k] == kinds[i]);
            (kinds[i], held.fold(0, |bits, k| bits | 1 << k))
        }),
    )
}

/// How much of pixel (`x`, `y`) of a tile belongs to the corners `held`.
fn share([nw, ne, sw, se]: [f32; 4], x: i32, y: i32) -> f32 {
    let (fx, fy) = ((x as f32 + 0.5) / PX as f32, (y as f32 + 0.5) / PX as f32);
    (nw * (1.0 - fx) + ne * fx) * (1.0 - fy) + (sw * (1.0 - fx) + se * fx) * fy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Art, Baked, Decor, Ghost, Mark, PlantLook, PlotLook, PlotStage};
    use sim::{DigKind, Map, Pos, Priority, Shape, Tile, ZoneKind, material};

    /// A tile of soil as it is drawn, under the sky or a roof.
    fn tile(art: &Baked, decor: Decor, sky: bool) -> Vec<Rgb> {
        let p = Pos::new(8, 8, 8);
        let of = |m, shape| Tile::new(m, shape).with_revealed(true);
        let mut map = Map::new(1, 1, 1, of(material::AIR, Shape::Open));
        map.set(p, of(material::SOIL, Shape::Floor));
        if !sky {
            map.set(p.offset(0, 0, 4), of(material::STONE, Shape::Floor));
        }
        let mut out = vec![[0; 3]; (PX * PX) as usize];
        art.paint(&map, decor, p, &mut out);
        out
    }

    fn on(land: Land, patch: u8) -> Decor {
        Decor {
            turf: [Turf { land, patch }; 4],
            ..Decor::default()
        }
    }

    fn at(year: Year) -> Baked {
        let art = Baked::new();
        assert_eq!(art.year(year), year);
        art
    }

    const DEEP: Year = Year {
        bare: 4,
        turn: 4,
        fresh: 0,
        dry: 0,
        cover: 4,
    };

    #[test]
    fn snow_lies_under_the_open_sky_alone_and_not_where_it_was_taken() {
        let (deep, none) = (at(DEEP), at(DEEP.tone()));
        for land in Land::ALL {
            let ground = on(land, 0);
            assert_ne!(tile(&deep, ground, true), tile(&none, ground, true));
            assert_eq!(tile(&deep, ground, false), tile(&none, ground, false));
            let taken = Decor {
                snow: Some(0),
                ..ground
            };
            assert_eq!(tile(&deep, taken, true), tile(&none, ground, true));
        }
    }

    #[test]
    fn marks_and_plans_show_as_well_on_deep_snow() {
        let changed = |art: &Baked, marked: Decor, plain: Decor| {
            let (a, b) = (tile(art, marked, true), tile(art, plain, true));
            let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i]) as u32).sum::<u32>();
            a.iter().zip(&b).filter(|&(&a, &b)| far(a, b) > 90).count()
        };
        let (deep, none) = (at(DEEP), at(DEEP.tone()));
        let plain = on(Land::Meadow, 0);
        let mark = |kind| Decor {
            mark: Some(Mark {
                kind,
                priority: Priority::DEFAULT,
                blueprint: false,
                unreachable: false,
            }),
            ..plain
        };
        for marked in [
            mark(DigKind::Floor),
            mark(DigKind::Channel),
            mark(DigKind::Ramp),
            Decor {
                stockpile: true,
                ..plain
            },
        ] {
            let [snow, bare] = [&deep, &none].map(|art| changed(art, marked, plain));
            assert!(snow * 2 > bare && snow > 20, "{marked:?}: {snow} of {bare}");
        }
    }

    #[test]
    fn tiles_of_even_ground_are_of_one_tone_wherever_they_lie() {
        for land in Land::ALL {
            for patch in 0..3 {
                let sheet = sheet(Turf { land, patch }, true, Year::default()).pixels;
                let tones: Vec<u32> = (0..4)
                    .map(|i| {
                        let (x0, y0) = (i % 2 * PX, i / 2 * PX);
                        let tile = (0..PX * PX).map(|i| (x0 + i % PX, y0 + i / PX));
                        let sum = |c: Rgb| c.iter().map(|&v| u32::from(v)).sum::<u32>();
                        let all: u32 = tile
                            .map(|(x, y)| sum(sheet[(y * SHEET + x) as usize]))
                            .sum();
                        all / (PX * PX * 3) as u32
                    })
                    .collect();
                let spread = tones.iter().max().unwrap() - tones.iter().min().unwrap();
                assert!(spread <= 12, "{land:?} {patch}: {tones:?}");
            }
        }
    }

    #[test]
    fn a_roof_over_soil_leaves_the_same_earth_in_every_land() {
        let art = Baked::new();
        let roofed = tile(&art, Decor::default(), false);
        for land in Land::ALL {
            assert_eq!(tile(&art, on(land, 0), false), roofed, "{land:?}");
            assert_ne!(tile(&art, on(land, 0), true), roofed, "{land:?}");
        }
    }

    /// `RL_LANDS=round1`: every ground down the side and everything that is
    /// drawn over ground along the top.
    #[test]
    #[ignore = "a picture to look at"]
    fn dump_the_marks() {
        let art = Baked::new();
        let plot = |crop, stage, fed, soil| Decor {
            plot: Some(PlotLook {
                crop,
                stage,
                fed,
                soil,
            }),
            ..Decor::default()
        };
        let grain = Some(sim::CropKind::Goldgrain);
        let none = Decor::default();
        let mut over = vec![
            none,
            plot(None, PlotStage::Tilled, false, false),
            plot(None, PlotStage::Tilled, true, false),
            plot(grain, PlotStage::Sprout, false, false),
            plot(grain, PlotStage::Ripe, false, false),
            plot(None, PlotStage::Planned, false, true),
            Decor {
                stockpile: true,
                ..none
            },
            Decor {
                burrow: true,
                ..none
            },
            Decor {
                gather: true,
                ..none
            },
            Decor {
                ghost: Some(Ghost::Wall),
                ..none
            },
            Decor {
                ghost: Some(Ghost::Plan),
                ..none
            },
            Decor { up: true, ..none },
            Decor { down: true, ..none },
        ];
        for zone in [
            ZoneKind::Pasture,
            ZoneKind::Temple,
            ZoneKind::Jail,
            ZoneKind::Office,
        ] {
            over.push(Decor {
                zone: Some(zone),
                ..none
            });
        }
        for kind in [DigKind::Floor, DigKind::Channel, DigKind::Ramp] {
            over.push(Decor {
                mark: Some(Mark {
                    kind,
                    priority: Priority::DEFAULT,
                    blueprint: false,
                    unreachable: false,
                }),
                ..none
            });
        }
        let plants = [
            (sim::PlantKind::Grass, false),
            (sim::PlantKind::Grass, true),
            (sim::PlantKind::Shrub, false),
            (sim::PlantKind::Berrybush, false),
        ];
        let winter = Year {
            bare: 4,
            turn: 4,
            ..Year::default()
        };
        let times = [0, 2, 3, 4].map(|cover| Year {
            cover,
            ..if cover == 0 { Year::default() } else { winter }
        });
        let (px, grounds) = (PX as usize, Land::ALL.len() * 3);
        let each = over.len() + plants.len();
        let wide = each * times.len();
        let mut sheet = crate::render::preview::Canvas::new(wide * px, grounds * px);
        for row in 0..grounds {
            let (land, patch) = (Land::ALL[row / 3], (row % 3) as u8);
            let grown = plants.map(|(kind, wet)| Decor {
                plant: Some(PlantLook {
                    kind,
                    grown: true,
                    ripe: false,
                    marked: false,
                    form: 0,
                    land,
                    wet,
                }),
                ..none
            });
            let all: Vec<Decor> = over.iter().copied().chain(grown).collect();
            for column in 0..wide {
                let (decor, time) = (all[column % each], times[column / each]);
                while art.year(time) != time {
                    std::thread::yield_now();
                }
                let turf = on(land, patch).turf;
                let tile = tile(&art, Decor { turf, ..decor }, true);
                let rgba: Vec<u8> = tile.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect();
                sheet.blit((column * px, row * px), &rgba, px, 1, false);
            }
        }
        let home = std::env::var("HOME").expect("home");
        let round = std::env::var("RL_LANDS").expect("RL_LANDS");
        let dir = format!("{home}/.aki/reports/ring-legends-seasons/{round}");
        std::fs::create_dir_all(&dir).expect("a folder");
        sheet.save(std::path::Path::new(&format!("{dir}/marks.png")));
    }

    fn mean(turf: Turf) -> [f32; 3] {
        let sheet = sheet(turf, false, Year::default()).pixels;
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
        let corners = [a, b, a, b];
        let (first, others) = others(corners);
        assert_eq!(first, a);
        let [(kind, held)] = others.collect::<Vec<_>>()[..] else {
            panic!("two kinds");
        };
        assert_eq!(kind, b);
        let edges: Vec<u32> = (0..PX)
            .map(|y| super::edges()[held][(y * SHEET_TILES) as usize].count_zeros())
            .collect();
        let (least, most) = (edges.iter().min().unwrap(), edges.iter().max().unwrap());
        assert!(most - least >= 6, "{edges:?}");
        assert_eq!(super::others([b; 4]).1.count(), 0);
    }
}
