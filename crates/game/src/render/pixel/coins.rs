//! Coins in stacks, one look for each metal.

use super::{goods_color, scale};
use crate::render::{Goods, Rgb};

/// A coin lying flat: its width, and the columns each row of it leaves
/// free at either end.
const WIDE: i32 = 9;
const FACE: [i32; 5] = [3, 1, 0, 1, 3];
/// Rows a coin is thick, the last of them the gap to the next.
const THICK: i32 = 3;

/// The stacks of a tile by how full it is, the front one first: the place
/// of the lowest coin and how many lie on it.
type Stacks = &'static [(i32, i32, i32)];
const STACKS: [Stacks; 4] = [
    &[(18, 24, 1), (6, 22, 2)],
    &[(19, 25, 1), (4, 24, 3), (15, 16, 3)],
    &[(3, 25, 2), (17, 26, 3), (6, 14, 3), (19, 15, 4)],
    &[
        (1, 26, 3),
        (11, 26, 2),
        (22, 26, 3),
        (6, 15, 4),
        (17, 14, 3),
    ],
];

pub(super) fn coin_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let metal = goods_color(goods.material);
    let stacks = STACKS[usize::from(goods.fill.clamp(1, 4)) - 1];
    stacks.iter().find_map(|&(x, y, n)| {
        let (dx, dy) = (px - x, py - y + n * THICK);
        stack_pixel(metal, n, dx, dy).or_else(|| {
            let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)];
            let edge = beside.iter().any(|(i, j)| solid(n, dx + i, dy + j));
            edge.then(|| scale(metal, 0.2))
        })
    })
}

/// The last row of a coin's face in column `dx`.
fn face_foot(dx: i32) -> i32 {
    match dx {
        0 | 8 => 2,
        1 | 2 | 6 | 7 => 3,
        _ => 4,
    }
}

fn solid(n: i32, dx: i32, dy: i32) -> bool {
    (0..WIDE).contains(&dx) && (4 - face_foot(dx)..=face_foot(dx) + n * THICK).contains(&dy)
}

/// A stack of `n` coins seen from in front and above, from the corner of
/// the top one's face.
fn stack_pixel(metal: Rgb, n: i32, dx: i32, dy: i32) -> Option<Rgb> {
    if !solid(n, dx, dy) {
        return None;
    }
    let down = dy - face_foot(dx);
    if down > 0 {
        let round = [1.0, 1.15, 1.2, 1.1, 1.0, 0.9, 0.8, 0.7, 0.6][dx as usize];
        // One step in the gaps: a rounder curve breaks up into bricks.
        let line = dy - if (3..=5).contains(&dx) { 4 } else { 3 };
        let row = [0.5, 1.05, 0.95][line.rem_euclid(THICK) as usize];
        return Some(scale(metal, round * row));
    }
    let free = FACE[dy as usize];
    let rim = dy == 0 || dy == 4 || dx == free || dx == WIDE - 1 - free;
    let mark = dy == 2 && (3..=5).contains(&dx);
    Some(scale(
        metal,
        if mark {
            0.7
        } else if rim {
            1.25
        } else {
            0.95
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::pixel::goods_pixel;
    use sim::material as m;

    fn drawn(material: sim::MaterialId, amount: u16) -> Vec<Option<Rgb>> {
        let goods = Goods::new(material, amount).expect("some");
        (0..32 * 32)
            .map(|i| goods_pixel(goods, i % 32, i / 32))
            .collect()
    }

    #[test]
    fn coins_look_unlike_other_goods_and_each_metal_unlike_the_others() {
        let others = [
            m::COPPER_ORE,
            m::COPPER_BAR,
            m::SILVER,
            m::GOLD,
            m::SYLUVEL,
            m::FOOD,
        ];
        let kinds = [
            m::COPPER_COINS,
            m::SILVER_COINS,
            m::GOLD_COINS,
            m::SYLUVEL_COINS,
        ];
        for (i, &coins) in kinds.iter().enumerate() {
            let full = drawn(coins, 40);
            let shape = |p: &[Option<Rgb>]| p.iter().map(Option::is_some).collect::<Vec<_>>();
            for other in others {
                let differ = shape(&full)
                    .iter()
                    .zip(shape(&drawn(other, 40)))
                    .filter(|&(&a, b)| a != b)
                    .count();
                assert!(differ > 250, "{coins} has the outline of {other}");
            }
            for &other in &kinds[i + 1..] {
                let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i])).max() > Some(40);
                assert!(far(goods_color(coins), goods_color(other)));
            }
        }
    }

    #[test]
    fn more_coins_cover_more_of_the_tile_and_every_stamp_looks_the_same() {
        let ink = |n| drawn(m::GOLD_COINS, n).iter().flatten().count();
        let grow: Vec<usize> = [5, 20, 30, 40].map(ink).to_vec();
        assert!(grow.is_sorted_by(|a, b| a < b), "{grow:?}");
        assert_eq!(
            drawn(m::stamped(m::GOLD_COINS, 7), 40),
            drawn(m::GOLD_COINS, 40)
        );
    }
}
