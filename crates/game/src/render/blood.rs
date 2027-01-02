//! Blood on a floor: a drop, drops, a splash or a pool, and what runs out
//! of beasts that have none.

use sim::{BloodKind, BloodLook};

use super::pixel::PX;
use super::{Rgb, noise};

/// Paintings of each amount, so that a trail does not repeat.
const VARIANTS: u32 = 4;

/// Which painting the tile at `p` has.
pub(crate) fn variant(p: sim::Pos) -> u8 {
    (noise(p.x, p.y, p.z) >> 6 & (VARIANTS - 1)) as u8
}

/// How much drying changes each colour, and how much of it still hides the
/// floor, of 255.
pub(crate) fn dried(look: BloodLook) -> ([f32; 3], u8) {
    let dry = usize::from(look.dry);
    let tints = match look.kind {
        BloodKind::Blood => [
            [1.0, 1.0, 1.0],
            [0.84, 0.95, 0.95],
            [0.7, 1.05, 1.0],
            [0.64, 1.5, 1.3],
        ],
        BloodKind::Embers => [
            [1.0, 1.0, 1.0],
            [0.62, 0.55, 0.7],
            [0.44, 0.52, 0.9],
            [0.44, 0.6, 1.1],
        ],
        _ => [[1.0; 3], [0.95; 3], [0.9; 3], [0.86; 3]],
    };
    (tints[dry], [240, 225, 200, 130][dry])
}

fn colour(kind: BloodKind) -> Rgb {
    match kind {
        BloodKind::Blood => [124, 22, 22],
        BloodKind::Embers => [204, 96, 40],
        BloodKind::Dust => [206, 190, 156],
        BloodKind::Metal => [156, 154, 150],
        BloodKind::Glass => [58, 50, 74],
        BloodKind::Ice => [176, 208, 224],
    }
}

/// The round patches a painting is made of: middle and half width, in
/// pixels of a tile of 32.
fn patches(size: u8, variant: u8) -> Vec<(f32, f32, f32)> {
    let roll = |i: i32, span: f32| {
        let n = noise(i, i32::from(variant) * 7 + i32::from(size), 23);
        (n >> 5 & 255) as f32 / 255.0 * span
    };
    let about = |i: i32, near: f32, far: f32| {
        let angle = roll(i, std::f32::consts::TAU);
        let off = near + roll(i + 50, far - near);
        (16.0 + off * angle.cos(), 16.0 + off * angle.sin())
    };
    let mut out = Vec::new();
    let mut add = |(x, y): (f32, f32), r: f32| out.push((x, y, r));
    match size {
        0 => {
            add(about(1, 0.0, 6.0), 2.3 + roll(2, 0.8));
            add(about(3, 7.0, 11.0), 1.3);
        }
        1 => {
            for i in 0..3 {
                add(about(i * 3, 2.0, 9.0), 2.2 + roll(i * 3 + 1, 1.2));
            }
            for i in 0..3 {
                add(about(i * 3 + 20, 8.0, 13.0), 1.3);
            }
        }
        2 => {
            add(about(1, 0.0, 2.5), 6.0 + roll(2, 1.4));
            add(about(3, 5.0, 8.0), 4.0 + roll(4, 1.2));
            add(about(5, 6.0, 9.0), 3.0);
            for i in 0..5 {
                add(about(i * 3 + 20, 9.0, 14.0), 1.0 + roll(i + 40, 1.0));
            }
        }
        _ => {
            add(about(1, 0.0, 1.5), 10.5 + roll(2, 1.2));
            add(about(3, 5.0, 7.0), 7.0 + roll(4, 1.0));
            add(about(5, 6.0, 8.0), 6.0);
            for i in 0..3 {
                add(about(i * 3 + 20, 13.0, 15.0), 1.2 + roll(i + 40, 0.8));
            }
        }
    }
    out
}

/// The wet colour at a pixel, if any lies there.
pub(crate) fn pixel(kind: BloodKind, size: u8, variant: u8, x: i32, y: i32) -> Option<Rgb> {
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let sharp = matches!(kind, BloodKind::Glass | BloodKind::Ice);
    let edge = |(cx, cy, r): (f32, f32, f32)| {
        let (dx, dy) = (fx - cx, fy - cy);
        if sharp {
            return (dx.abs() + dy.abs() * 1.3) / r;
        }
        let turn = dy.atan2(dx);
        let seed = cx * 0.7 + cy * 1.3;
        let wave = (turn * 3.0 + seed).sin() * 0.08 + (turn * 5.0 + seed * 2.0).sin() * 0.05;
        dx.hypot(dy) / (r * (1.0 + wave))
    };
    let all = patches(size, variant);
    let near = all.iter().map(|&p| edge(p)).fold(f32::MAX, f32::min);
    if near > 1.0 {
        return None;
    }
    let roll = noise(x, y, 31 + i32::from(variant));
    let tone = match kind {
        BloodKind::Embers if roll.is_multiple_of(5) => 1.25,
        BloodKind::Embers => 0.45 + (roll >> 8 & 7) as f32 * 0.05,
        BloodKind::Dust if near > 0.6 && roll.is_multiple_of(3) => return None,
        BloodKind::Dust => 0.92 + (roll >> 8 & 7) as f32 * 0.02,
        _ if near > 0.82 && size > 1 => 0.84,
        _ => 1.0,
    };
    // The light on it, where it lies thick.
    let (gx, gy, r) = all[0];
    let (gx, gy) = (fx - gx + r * 0.35, fy - gy + r * 0.4);
    let wet = matches!(kind, BloodKind::Blood | BloodKind::Metal);
    let gleam = wet && size > 1 && gx.abs() / (r * 0.34) + gy.abs() / (r * 0.16) < 1.0;
    let tone = if gleam { tone * 1.22 } else { tone };
    Some(super::scale(colour(kind), tone))
}

/// What blood changes of a tile's pixels: where, to what, and how much.
pub(super) fn over(look: BloodLook, variant: u8) -> Vec<(u16, Rgb, u8)> {
    let (tint, cover) = dried(look);
    let mut out = Vec::new();
    for i in 0..PX * PX {
        if let Some(c) = pixel(look.kind, look.size, variant, i % PX, i / PX) {
            let c = [0, 1, 2].map(|k| (f32::from(c[k]) * tint[k]).min(255.0) as u8);
            out.push((i as u16, c, cover));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_blood_covers_more_and_drying_darkens_it() {
        for variant in 0..VARIANTS as u8 {
            let look = |size, dry| BloodLook {
                kind: BloodKind::Blood,
                size,
                dry,
            };
            let covers = [0, 1, 2, 3].map(|s| over(look(s, 0), variant).len());
            assert!(covers.is_sorted(), "{covers:?}");
            assert!(covers[1] * 3 < covers[3], "{covers:?}");
            let red = [0, 1, 2].map(|dry| over(look(3, dry), variant)[0].1[0]);
            assert!(red[0] > red[1] && red[1] > red[2], "{red:?}");
        }
    }
}
