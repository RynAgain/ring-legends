//! Wild plants: grass tufts, shrubs, berry bushes and fruit trees, drawn
//! by the season. Grass browns and bushes go bare in winter, berries show
//! pale until ripe and red when ripe, and a fruit tree shows its fruit.

use super::pixel::PX;
use super::wood;
use super::{PlantLook, Rgb};
use sim::{PlantKind, Season};

const GRASS: Rgb = [92, 156, 64];
const GRASS_DRY: Rgb = [156, 134, 80];
const SHRUB: Rgb = [104, 132, 66];
const SHRUB_DARK: Rgb = [74, 100, 52];
const BUSH: Rgb = [46, 108, 60];
const BUSH_DARK: Rgb = [32, 78, 44];
const TWIG: Rgb = [112, 84, 58];
const BERRY_RIPE: Rgb = [196, 38, 70];
const BERRY_GREEN: Rgb = [168, 196, 104];
const ORCHARD: Rgb = [82, 142, 66];
const ORCHARD_DARK: Rgb = [58, 108, 50];
const PEAR_LEAF: Rgb = [132, 160, 58];
const PEAR_LEAF_DARK: Rgb = [88, 112, 40];
const APPLE_RIPE: Rgb = [208, 52, 44];
const PEAR_RIPE: Rgb = [214, 204, 76];
const FRUIT_GREEN: Rgb = [140, 176, 88];
const BARK: Rgb = [96, 66, 40];
const CAP: Rgb = [132, 118, 168];
const CAP_RIPE: Rgb = [178, 150, 214];
const STALK: Rgb = [214, 208, 196];

/// The pixel a plant shows at (`px`, `py`) of its tile, if any.
pub(super) fn plant_pixel(look: PlantLook, px: i32, py: i32) -> Option<Rgb> {
    if let Some(mark) = super::pixel::fell_corner(look.marked, px, py) {
        return Some(mark);
    }
    let winter = look.season == Season::Winter;
    match look.kind {
        PlantKind::Grass => grass(look, winter, px, py),
        PlantKind::Shrub => round(look, winter, (SHRUB, SHRUB_DARK), 7, px, py),
        PlantKind::Berrybush => berry_bush(look, winter, px, py),
        PlantKind::Apple | PlantKind::Pear => fruit_tree(look, winter, px, py).map(|c| {
            // The trunk shows the bark of the wood it gives.
            let kind = look.kind.wood().filter(|_| c == BARK);
            kind.and_then(|w| wood::bark(w, px, py)).unwrap_or(c)
        }),
        PlantKind::Dimcap => dimcap(look, px, py),
    }
}

/// A pale mushroom: a stalk under a domed cap, small when young.
fn dimcap(look: PlantLook, px: i32, py: i32) -> Option<Rgb> {
    let r = if look.grown { 6 } else { 3 };
    let top = PX - 1 - r - 8;
    let (dx, dy) = (px - 15, py - top);
    let cap = dy <= 0 && dx * dx + dy * dy <= r * r;
    let stalk = px.abs_diff(15) <= 1 && (top..PX - 4).contains(&py);
    if cap {
        return Some(if look.ripe { CAP_RIPE } else { CAP });
    }
    stalk.then_some(STALK)
}

/// Blades standing in the lower half of the tile, shorter when young.
fn grass(look: PlantLook, winter: bool, px: i32, py: i32) -> Option<Rgb> {
    let blades = [(5, 9), (10, 6), (15, 11), (20, 7), (25, 10), (28, 5)];
    let color = if winter { GRASS_DRY } else { GRASS };
    blades.into_iter().find_map(|(x, h)| {
        let h = if look.grown { h } else { h / 2 };
        let lean = (py - (PX - 1 - h)).max(0) / 5;
        let on = (px == x + lean || px == x + 1 + lean) && py >= PX - 1 - h && py < PX - 3;
        on.then_some(color)
    })
}

/// A round bush `r` pixels across the middle of the lower tile.
fn round(look: PlantLook, winter: bool, hues: (Rgb, Rgb), r: i32, px: i32, py: i32) -> Option<Rgb> {
    let r = if look.grown { r } else { r / 2 };
    let (dx, dy) = (px - 15, py - (PX - 1 - r - 4));
    let d2 = dx * dx + dy * dy;
    if d2 > r * r {
        return None;
    }
    if winter {
        return ((px + py) % 3 == 0 || (px - py) % 5 == 0).then_some(TWIG);
    }
    Some(if d2 > (r - 2) * (r - 2) {
        hues.1
    } else {
        hues.0
    })
}

fn berry_bush(look: PlantLook, winter: bool, px: i32, py: i32) -> Option<Rgb> {
    let base = round(look, winter, (BUSH, BUSH_DARK), 9, px, py)?;
    if winter || !look.grown || look.season == Season::Spring {
        return Some(base);
    }
    let spot = (px * 5 + py * 3) % 11 == 0 && (px + py) % 2 == 0;
    Some(match (spot, look.ripe) {
        (true, true) => BERRY_RIPE,
        (true, false) => BERRY_GREEN,
        _ => base,
    })
}

fn fruit_tree(look: PlantLook, winter: bool, px: i32, py: i32) -> Option<Rgb> {
    let (mut dx, dy) = (px * 2 - (PX - 1), py * 2 - (PX - 1));
    // A pear stands tall and narrows to the top; an apple is round.
    let pear = look.kind == PlantKind::Pear;
    if pear && look.grown {
        dx = dx * (115 + (-dy).max(0) * 4) / 100;
    }
    let d2 = dx * dx + dy * dy;
    let trunk = (14..=17).contains(&px) && py >= 26;
    if !look.grown {
        return if d2 <= 10 * 10 {
            Some(ORCHARD)
        } else {
            ((15..=16).contains(&px) && (21..=25).contains(&py)).then_some(BARK)
        };
    }
    if d2 > 26 * 26 {
        return trunk.then_some(BARK);
    }
    if winter {
        return (d2 > 22 * 22 || trunk || (px + py) % 6 == 0).then_some(TWIG);
    }
    let spot = (px * 7 + py * 5) % 13 == 0 && (px + py) % 2 == 0;
    if spot && d2 < 22 * 22 && look.season != Season::Spring {
        return Some(match (look.ripe, look.kind) {
            (false, _) => FRUIT_GREEN,
            (true, PlantKind::Apple) => APPLE_RIPE,
            (true, _) => PEAR_RIPE,
        });
    }
    let (leaf, shade) = if pear {
        (PEAR_LEAF, PEAR_LEAF_DARK)
    } else {
        (ORCHARD, ORCHARD_DARK)
    };
    Some(if d2 > 22 * 22 { shade } else { leaf })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(kind: PlantKind, season: Season, ripe: bool) -> PlantLook {
        PlantLook {
            kind,
            grown: true,
            ripe,
            season,
            marked: false,
        }
    }

    fn seen(look: PlantLook) -> Vec<Option<Rgb>> {
        (0..PX)
            .flat_map(|y| (0..PX).map(move |x| (x, y)))
            .map(|(x, y)| plant_pixel(look, x, y))
            .collect()
    }

    #[test]
    fn ripe_berries_look_different_from_green_ones() {
        let (ripe, green) = (
            seen(look(PlantKind::Berrybush, Season::Summer, true)),
            seen(look(PlantKind::Berrybush, Season::Summer, false)),
        );
        assert_ne!(ripe, green);
        assert!(ripe.contains(&Some(BERRY_RIPE)));
        assert!(!green.contains(&Some(BERRY_RIPE)));
    }

    #[test]
    fn grass_browns_and_bushes_go_bare_in_winter() {
        let grass = seen(look(PlantKind::Grass, Season::Winter, false));
        assert!(grass.contains(&Some(GRASS_DRY)) && !grass.contains(&Some(GRASS)));
        let bush = seen(look(PlantKind::Berrybush, Season::Winter, false));
        assert!(bush.contains(&Some(TWIG)) && !bush.contains(&Some(BUSH)));
    }

    #[test]
    fn ripe_fruit_shows_on_trees() {
        let apple = seen(look(PlantKind::Apple, Season::Autumn, true));
        assert!(apple.contains(&Some(APPLE_RIPE)));
        let pear = seen(look(PlantKind::Pear, Season::Summer, true));
        assert!(pear.contains(&Some(PEAR_RIPE)));
    }
}
