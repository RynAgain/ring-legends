//! Wild plants: grass tufts, shrubs, berry bushes and fruit trees, drawn
//! by the season. Grass browns and bushes go bare in winter, berries show
//! pale until ripe and red when ripe, and a fruit tree shows its fruit.

use super::pixel::{PX, scale};
use super::wood;
use super::{PlantLook, Rgb};
use sim::{PlantKind, Season};

pub(crate) const GRASS: Rgb = [92, 156, 64];
pub(crate) const GRASS_DRY: Rgb = [156, 134, 80];
pub(crate) const SHRUB: Rgb = [104, 132, 66];
pub(crate) const SHRUB_DARK: Rgb = [74, 100, 52];
pub(crate) const BUSH: Rgb = [46, 108, 60];
pub(crate) const BUSH_DARK: Rgb = [32, 78, 44];
pub(crate) const TWIG: Rgb = [112, 84, 58];
pub(crate) const BERRY_RIPE: Rgb = [196, 38, 70];
pub(crate) const BERRY_GREEN: Rgb = [168, 196, 104];
pub(crate) const ORCHARD: Rgb = [82, 142, 66];
pub(crate) const ORCHARD_DARK: Rgb = [58, 108, 50];
pub(crate) const PEAR_LEAF: Rgb = [132, 160, 58];
pub(crate) const PEAR_LEAF_DARK: Rgb = [88, 112, 40];
pub(crate) const APPLE_RIPE: Rgb = [208, 52, 44];
pub(crate) const PEAR_RIPE: Rgb = [214, 204, 76];
pub(crate) const FRUIT_GREEN: Rgb = [140, 176, 88];
const BARK: Rgb = [96, 66, 40];
pub(crate) const CAP: Rgb = [132, 118, 168];
pub(crate) const CAP_RIPE: Rgb = [178, 150, 214];
pub(crate) const STALK: Rgb = [214, 208, 196];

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

/// The two heads of a fruit tree's crown, in one of four outlines: a ball,
/// tall, spread, or parted. Each is its middle and how far it reaches
/// across and down.
pub(crate) fn orchard_heads(shape: u8) -> [(f32, f32, f32, f32); 2] {
    [
        [(0.0, 0.0, 26.0, 26.0), (0.0, 0.0, 26.0, 26.0)],
        [(0.0, -2.0, 21.0, 28.0), (0.0, 8.0, 24.0, 18.0)],
        [(0.0, 4.0, 28.0, 21.0), (-4.0, -4.0, 21.0, 20.0)],
        [(-6.0, 3.0, 22.0, 23.0), (7.0, -3.0, 21.0, 22.0)],
    ][usize::from(shape % 4)]
}

/// The size of a fruit tree of form `n`, how far it leans and how light its
/// leaves are: half the looks stand smaller, each leans its own way.
pub(crate) fn orchard_look(n: u8) -> (f32, i32, f32) {
    let n = usize::from(n % super::TREE_FORMS);
    (
        [1.0, 0.9, 0.96, 0.84, 1.02, 0.86, 1.0, 0.92][n],
        [0, 2, -2, 1, -3, 3, -1, -2][n],
        [1.0, 1.12, 0.86, 1.05, 0.93, 1.18, 0.97, 1.08][n],
    )
}

/// How deep in the crown (`dx`, `dy`) lies.
fn orchard_crown(shape: u8, dx: f32, dy: f32) -> f32 {
    orchard_heads(shape)
        .into_iter()
        .map(|(x, y, rx, ry)| 1.0 - ((dx - x) / rx).powi(2) - ((dy - y) / ry).powi(2))
        .fold(-1.0, f32::max)
}

fn fruit_tree(look: PlantLook, winter: bool, px: i32, py: i32) -> Option<Rgb> {
    let n = look.form % super::TREE_FORMS;
    let (size, lean, tone) = orchard_look(n);
    let side = if n >= super::TREE_FORMS / 2 { -1 } else { 1 };
    let bent = if look.grown {
        lean * (31 - py).clamp(0, 8) / 8
    } else {
        0
    };
    let trunk = (14..=17 - i32::from(n % 2)).contains(&(px - bent)) && py >= 22;
    let mut dx = px * 2 - (PX - 1) - if look.grown { lean * 2 } else { 0 };
    let dy = py * 2 - (PX - 1);
    // A pear stands tall and narrows to the top; an apple is round.
    let pear = look.kind == PlantKind::Pear;
    if pear && look.grown {
        dx = dx * (115 + (-dy).max(0) * 4) / 100;
    }
    if !look.grown {
        let r = 7 + i32::from(n % 4);
        return if dx * dx + dy * dy <= r * r {
            Some(ORCHARD)
        } else {
            ((15..=16).contains(&px) && (21..=25).contains(&py)).then_some(BARK)
        };
    }
    let depth = orchard_crown(
        n,
        (dx * side) as f32 / size,
        (dy as f32 - (1.0 - size) * 16.0) / size,
    );
    if depth < 0.0 {
        return trunk.then_some(BARK);
    }
    let rim = depth < 0.28;
    if winter {
        return (rim || trunk || (px + py + i32::from(n)) % 6 == 0).then_some(TWIG);
    }
    let spot = (px * 7 + py * 5 + i32::from(n) * 3) % 13 == 0 && (px + py) % 2 == 0;
    if spot && !rim && look.season != Season::Spring {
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
    // Lit from the top left.
    let light = if dx + dy < -16 { 1.1 } else { 1.0 };
    Some(scale(if rim { shade } else { leaf }, tone * light))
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
            form: 0,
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
