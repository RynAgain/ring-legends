//! Demon ash: a soft heap of powder that grows with the pile. Each kind has
//! its own colour and something of what the demon was: grains that shine,
//! sharp pieces, coals that still glow, or a wisp that rises from it.

use super::scale;
use crate::render::{Goods, Rgb};
use sim::{MaterialId, material};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Grains,
    Shards,
    Coals,
    Wisps,
}

struct Ash {
    name: &'static str,
    powder: Rgb,
    mark: Rgb,
    with: Mark,
}

const fn ash(name: &'static str, powder: Rgb, mark: Rgb, with: Mark) -> Ash {
    Ash {
        name,
        powder,
        mark,
        with,
    }
}

/// In the order of `material::ash_of`.
const LOOKS: [Ash; material::ASHES as usize] = [
    ash(
        "iron demon ash",
        [118, 124, 140],
        [214, 222, 236],
        Mark::Grains,
    ),
    ash(
        "gold demon ash",
        [204, 156, 46],
        [255, 236, 150],
        Mark::Grains,
    ),
    ash(
        "obsidian demon ash",
        [84, 64, 120],
        [204, 184, 250],
        Mark::Shards,
    ),
    ash(
        "ice demon ash",
        [136, 198, 236],
        [244, 252, 255],
        Mark::Shards,
    ),
    ash(
        "salt demon ash",
        [232, 226, 214],
        [255, 255, 255],
        Mark::Shards,
    ),
    ash(
        "mist demon ash",
        [166, 196, 178],
        [226, 242, 232],
        Mark::Wisps,
    ),
    ash(
        "smoke demon ash",
        [94, 88, 84],
        [172, 166, 160],
        Mark::Wisps,
    ),
    ash("fire demon ash", [176, 70, 30], [255, 204, 72], Mark::Coals),
    ash(
        "shadow demon ash",
        [36, 28, 50],
        [132, 72, 196],
        Mark::Wisps,
    ),
    ash(
        "blood demon ash",
        [128, 16, 30],
        [232, 78, 74],
        Mark::Grains,
    ),
];

fn look(m: MaterialId) -> Option<&'static Ash> {
    Some(&LOOKS[usize::from(material::ash_kind(m)?)])
}

pub(in crate::render) fn ash_name(m: MaterialId) -> Option<&'static str> {
    look(m).map(|a| a.name)
}

pub(super) fn ash_color(m: MaterialId) -> Option<Rgb> {
    look(m).map(|a| a.powder)
}

/// Half the width of a heap and its height, by how full the tile is.
const HEAPS: [(f32, f32); 4] = [(7.5, 7.0), (10.5, 11.0), (13.0, 15.5), (15.0, 20.0)];
const MIDDLE: f32 = 15.5;
/// The row a heap stands on.
const FOOT: f32 = 26.0;
/// Shards and grains on the heap: from the middle, and up from the foot, in
/// parts of its width and height.
const MARKS: [(f32, f32); 9] = [
    (-0.15, 0.6),
    (0.35, 0.3),
    (-0.5, 0.2),
    (0.05, 0.1),
    (0.15, 0.8),
    (0.6, 0.08),
    (-0.3, 0.38),
    (-0.72, 0.02),
    (0.28, 0.52),
];

fn speck(x: i32, y: i32) -> u32 {
    let n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    (n ^ n >> 13).wrapping_mul(0xc2b2_ae3d) >> 24
}

pub(super) fn ash_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let ash = look(goods.material)?;
    let (half, high) = HEAPS[usize::from(goods.fill.clamp(1, 4)) - 1];
    // How deep in the heap a pixel lies, below 0 outside it.
    let depth = |px: i32, py: i32| {
        let t = (px as f32 - MIDDLE) / half;
        let round = 1.0 - t * t;
        let top = FOOT - high * round.max(0.0) * (1.0 - 0.35 * t.abs());
        let foot = FOOT + 2.5 * round.max(0.0).sqrt();
        if round < 0.0 {
            return -1.0;
        }
        (py as f32 - top).min(foot - py as f32)
    };
    let inside = depth(px, py);
    if inside < 0.0 {
        let wisp = ash.with == Mark::Wisps && rises(half, high, px, py);
        return wisp.then_some(ash.mark);
    }
    let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    if edge.iter().any(|&(dx, dy)| depth(px + dx, py + dy) < 0.0) {
        return Some(scale(ash.powder, 0.42));
    }
    for (i, &(x, up)) in MARKS[..3 + 2 * usize::from(goods.fill.min(3))]
        .iter()
        .enumerate()
    {
        let (x, y) = (
            (MIDDLE + x * half) as i32,
            (FOOT - up * high * (1.0 - x.abs() * 0.8)) as i32,
        );
        let (dx, dy) = (px - x, py - y);
        let lit = match ash.with {
            Mark::Grains => dx == 0 && dy == 0 || i % 2 == 0 && dy == 0 && dx == 1,
            Mark::Shards => dx.abs() <= 1 && (-2..=1).contains(&dy) && dx == (dy + 1) / 2,
            Mark::Coals => (0..2).contains(&dx) && (0..2).contains(&dy),
            Mark::Wisps => false,
        };
        if lit {
            return Some(ash.mark);
        }
    }
    let side = (px as f32 - MIDDLE) / half;
    let light = match side {
        s if s < -0.15 => 1.16,
        s if s < 0.3 => 1.0,
        _ => 0.78,
    };
    let grain = match speck(px, py) {
        0..40 => 0.86,
        216.. => 1.12,
        _ => 1.0,
    };
    Some(scale(ash.powder, light * grain))
}

/// Whether a wisp over the heap passes through a pixel.
fn rises(half: f32, high: f32, px: i32, py: i32) -> bool {
    let crown = (FOOT - high) as i32;
    let over = crown - py;
    let wisps = [(0.0, 7), (-0.45, 3), (0.4, 4)];
    wisps.iter().any(|&(x, tall)| {
        let low = (high * 0.5 * f32::abs(x)) as i32 * 2;
        let bend = [0, 1, 1, 0, -1, -1, 0, 1][(over + low).rem_euclid(8) as usize];
        (1 - low..=tall - low).contains(&over) && px == (MIDDLE + x * half) as i32 + bend
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::pixel::goods_pixel;

    fn drawn(m: MaterialId, amount: u16) -> Vec<Option<Rgb>> {
        let goods = Goods::new(m, amount).expect("some");
        (0..32 * 32)
            .map(|i| goods_pixel(goods, i % 32, i / 32))
            .collect()
    }

    #[test]
    fn each_ash_has_a_colour_and_a_look_of_its_own() {
        let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i])).max() > Some(30);
        for a in 0..material::ASHES {
            let m = material::ash_of(a);
            let heap = drawn(m, 3);
            assert!(heap.contains(&Some(LOOKS[usize::from(a)].mark)), "{m}");
            for b in a + 1..material::ASHES {
                let other = material::ash_of(b);
                let (x, y) = (ash_color(m).unwrap(), ash_color(other).unwrap());
                assert!(far(x, y), "{m} and {other}");
                assert_ne!(ash_name(m), ash_name(other));
            }
        }
    }

    #[test]
    fn more_ash_is_a_bigger_heap() {
        for a in 0..material::ASHES {
            let ink = |n| drawn(material::ash_of(a), n).iter().flatten().count();
            let grow: Vec<usize> = [3, 20, 30, 40].map(ink).to_vec();
            assert!(grow.is_sorted_by(|a, b| a < b), "{grow:?}");
        }
    }
}
