//! Gems in heaps: rough ones as dull lumps in their stone, cut ones with
//! facets that catch the light.

use super::{goods_color, mix, scale};
use crate::render::{Goods, Rgb};
use sim::{MaterialId, material};

const ROCK: Rgb = [104, 98, 96];
const GLINT: Rgb = [255, 255, 255];
const EDGE: Rgb = [18, 16, 22];

/// A plain cut: a low block with its corners off.
const BLOCK: [&str; 9] = [
    "..........",
    "..........",
    "..kkkkkk..",
    ".kllllmdk.",
    ".klmmmmdk.",
    ".klmmmmdk.",
    ".kmddddkk.",
    "..kkkkkk..",
    "..........",
];
/// A finely cut stone on its point: table, girdle and the facets under it.
const BRILLIANT: [&str; 9] = [
    "..kkkkkk..",
    ".klwwllmk.",
    "klwwlmmddk",
    "kddmmmdddk",
    ".kllmmddk.",
    "..klmmdk..",
    "...klmk...",
    "....kk....",
    "..........",
];
/// The star a flawless stone throws, past its own edge.
const STAR: [&str; 9] = [
    "...l......",
    "...w......",
    ".lwwwl....",
    "...w......",
    "...l......",
    "..........",
    "..........",
    "..........",
    "..........",
];
/// Rough lumps, crystal showing through rock.
const LUMPS: [[&str; 9]; 2] = [
    [
        "....kkk...",
        "...klmmk..",
        "..klmmdrk.",
        ".krmmdrrrk",
        "krrlmdrmrk",
        "krmmddmmdk",
        "krrrdrrddk",
        ".kkrrrrkk.",
        "...kkkk...",
    ],
    [
        "..........",
        "..kkkk....",
        ".krrlmkkk.",
        "krrlmmdrrk",
        "krmmddrlmk",
        "krrddrmmdk",
        ".krrrrddk.",
        "..kkkkkk..",
        "..........",
    ],
];

/// Corners of the stones on a tile by how full it is, the front one first.
type Places = &'static [(i32, i32)];
const PLACES: [Places; 4] = [
    &[(15, 20), (5, 16)],
    &[(5, 21), (17, 20), (10, 13), (20, 11)],
    &[(1, 22), (11, 22), (21, 22), (6, 15), (16, 15), (11, 8)],
    &[
        (1, 23),
        (11, 23),
        (21, 23),
        (6, 17),
        (16, 17),
        (1, 11),
        (21, 11),
        (11, 11),
        (6, 5),
        (16, 5),
        (11, 0),
    ],
];

/// Rows between two stones of a heap that the dark fills.
const GAP: i32 = 7;
/// How far a stone may be to the side for that.
const WIDE: i32 = 11;

pub(super) fn is_gems(m: MaterialId) -> bool {
    material::is_rough_gem(m) || material::cut_gem(m).is_some()
}

/// A cut gem is clearer than the rough one.
pub(super) fn cut_color(rough: MaterialId) -> Rgb {
    match rough {
        material::AMETHYST => [184, 92, 240],
        material::GARNET => [172, 52, 20],
        material::SAPPHIRE => [40, 104, 255],
        material::RUBY => [255, 26, 100],
        _ => [206, 240, 255],
    }
}

/// A gem of the heap, or the dark between stones that lie on each other.
pub(super) fn gem_pixel(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let stone = |dx, dy| stone_at(goods, px + dx, py + dy).is_some();
    stone_at(goods, px, py).or_else(|| {
        let heaped = goods.fill >= 3
            && (1..GAP).any(|d| stone(0, -d))
            && (1..GAP).any(|d| stone(0, d))
            && (1..WIDE).any(|d| stone(-d, 0))
            && (1..WIDE).any(|d| stone(d, 0));
        heaped.then(|| scale(goods_color(goods.material), 0.3))
    })
}

fn stone_at(goods: Goods, px: i32, py: i32) -> Option<Rgb> {
    let places = PLACES[usize::from(goods.fill.clamp(1, 4)) - 1];
    let cut = material::cut_gem(goods.material).map(|c| c.1);
    let color = match (goods.material, cut) {
        // In a heap the vein's dark red is a ruby's.
        (material::GARNET, None) => [150, 70, 30],
        // A plain cut is duller than a fine one.
        (m, Some(0)) => scale(goods_color(m), 0.84),
        (m, _) => goods_color(m),
    };
    places.iter().enumerate().find_map(|(i, &(x, y))| {
        let (dx, dy) = (px - x, py - y);
        match at(&STAR, dx, dy).filter(|_| cut == Some(2)) {
            Some(b'w') => return Some(GLINT),
            Some(b'l') => return Some(mix(color, GLINT, 0.5)),
            _ => {}
        }
        let art = match cut {
            Some(0) => &BLOCK,
            Some(_) => &BRILLIANT,
            None => &LUMPS[i % 2],
        };
        let c = at(art, dx, dy)?;
        // Every other finely cut stone has a glint.
        if cut == Some(1) && i % 2 == 0 && matches!((dx, dy), (3, 1) | (2, 2) | (3, 2)) {
            return Some(GLINT);
        }
        stone_pixel(c, color, cut.is_some())
    })
}

fn at(art: &[&str; 9], dx: i32, dy: i32) -> Option<u8> {
    let row = art.get(usize::try_from(dy).ok()?)?;
    row.as_bytes().get(usize::try_from(dx).ok()?).copied()
}

fn stone_pixel(c: u8, color: Rgb, cut: bool) -> Option<Rgb> {
    let dull = if cut { color } else { mix(color, ROCK, 0.2) };
    Some(match c {
        b'k' => EDGE,
        b'w' => mix(color, GLINT, 0.65),
        b'l' if cut => mix(color, GLINT, 0.3),
        b'l' => scale(dull, 1.15),
        b'm' => scale(dull, if cut { 1.0 } else { 0.85 }),
        b'd' => scale(dull, 0.55),
        b'r' => ROCK,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::pixel::goods_pixel;
    use sim::material as m;

    fn drawn(material: MaterialId, amount: u16) -> Vec<Option<Rgb>> {
        let goods = Goods::new(material, amount).expect("some");
        (0..32 * 32)
            .map(|i| goods_pixel(goods, i % 32, i / 32))
            .collect()
    }

    fn outlines_differ(a: &[Option<Rgb>], b: &[Option<Rgb>]) -> usize {
        a.iter()
            .zip(b)
            .filter(|(a, b)| a.is_some() != b.is_some())
            .count()
    }

    #[test]
    fn cut_gems_look_unlike_rough_ones_coins_and_ore() {
        for gem in m::GEMS {
            let full = drawn(m::cut_of(gem, 0), 40);
            for other in [gem, m::GOLD_COINS, m::COPPER_ORE, m::GOLD] {
                let n = outlines_differ(&full, &drawn(other, 40));
                assert!(n > 60, "{gem} cut beside {other}: {n}");
            }
        }
    }

    #[test]
    fn gems_tell_apart_by_color_and_a_better_cut_sparkles_more() {
        let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i])).max() > Some(40);
        for (i, &a) in m::GEMS.iter().enumerate() {
            for &b in &m::GEMS[i + 1..] {
                assert!(far(cut_color(a), cut_color(b)), "{a} and {b}");
            }
            let glints = |cut| {
                let full = drawn(m::cut_of(a, cut), 40);
                full.iter().filter(|&&p| p == Some(GLINT)).count()
            };
            assert!(glints(0) < glints(1) && glints(1) < glints(2));
        }
    }

    #[test]
    fn more_gems_cover_more_of_the_tile() {
        for gem in [m::RUBY, m::cut_of(m::RUBY, 0)] {
            let ink = |n| drawn(gem, n).iter().flatten().count();
            let grow: Vec<usize> = [5, 20, 30, 40].map(ink).to_vec();
            assert!(grow.is_sorted_by(|a, b| a < b), "{grow:?}");
        }
    }
}
