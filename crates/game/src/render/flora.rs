//! Wild plants: grass, shrubs, berry bushes and fruit trees, drawn by the
//! time of the year and, all but the trees, by the land they grow in. Grass
//! browns and bushes go bare in the cold, berries show pale until ripe and
//! red when ripe, and a fruit tree shows its fruit.

use super::pixel::{PX, leaf_hue, mix, noise, scale};
use super::{PlantLook, Rgb};
use super::{snow, wood};
use crate::land::Land;
use crate::year::Year;
use sim::PlantKind;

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
pub(crate) const BLOSSOM: Rgb = [250, 218, 228];
const BARK: Rgb = [96, 66, 40];
pub(crate) const FERN: Rgb = [96, 158, 66];
const REED: Rgb = [136, 158, 84];
pub(crate) const REED_HEAD: Rgb = [110, 68, 40];
const SEDGE: Rgb = [118, 138, 78];
const STRAW: Rgb = [204, 180, 100];
const STRAW_EAR: Rgb = [226, 204, 138];
const COTTON: Rgb = [240, 240, 232];
pub(crate) const BRUSH: Rgb = [132, 98, 62];
const HEATHER: Rgb = [176, 112, 178];
pub(crate) const CAP: Rgb = [132, 118, 168];
pub(crate) const CAP_RIPE: Rgb = [178, 150, 214];
pub(crate) const STALK: Rgb = [214, 208, 196];

/// The pixel a plant shows at (`px`, `py`) of its tile, if any.
pub(super) fn plant_pixel(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
    if let Some(mark) = super::pixel::fell_corner(look.marked, px, py) {
        return Some(mark);
    }
    // Half of them stand the other way round.
    let turned = look.form == 1 && look.kind.wood().is_none();
    let px = if turned { PX - 1 - px } else { px };
    let at = |px, py| match look.kind {
        PlantKind::Grass => grass(look, year, px, py),
        PlantKind::Shrub => shrub(look, year, px, py),
        PlantKind::Berrybush => berry_bush(look, year, px, py),
        PlantKind::Apple | PlantKind::Pear => fruit_tree(look, year, px, py).map(|c| {
            // The trunk shows the bark of the wood it gives.
            let kind = look.kind.wood().filter(|_| c == BARK);
            kind.and_then(|w| wood::bark(w, px, py)).unwrap_or(c)
        }),
        PlantKind::Dimcap => dimcap(look, px, py),
    };
    // No snow falls where mushrooms grow, and ripe fruit shows through it.
    let ripe = at(px, py)?;
    if look.kind == PlantKind::Dimcap || [BERRY_RIPE, APPLE_RIPE, PEAR_RIPE].contains(&ripe) {
        return Some(ripe);
    }
    snow::upon(year.cover, (px, py), look.kind.wood().is_none(), at)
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

/// A stroke from one point to another, and how many pixels wide.
pub(super) type Stroke = ((f32, f32), (f32, f32), f32);

fn on(stroke: Stroke, px: i32, py: i32) -> bool {
    near(stroke, px as f32, py as f32)
}

pub(super) fn near((a, b, wide): Stroke, px: f32, py: f32) -> bool {
    let (px, py) = (px - a.0, py - a.1);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - dx * along).hypot(py - dy * along) <= wide / 2.0
}

/// The blades of a land: their colour, that of their tips if it differs, and
/// where each stands and how high.
pub(crate) fn blades(land: Land, wet: bool) -> (Rgb, Option<Rgb>, &'static [(i32, i32)]) {
    const MEADOW: [(i32, i32); 6] = [(5, 9), (10, 6), (15, 11), (20, 7), (25, 10), (28, 5)];
    match land {
        Land::Wetland if wet => (
            REED,
            Some(REED_HEAD),
            &[(3, 17), (8, 24), (14, 20), (19, 26), (25, 21), (29, 14)],
        ),
        Land::Wetland => (
            SEDGE,
            None,
            &[(3, 10), (7, 14), (12, 16), (17, 13), (22, 15), (27, 11)],
        ),
        Land::Steppe => (
            STRAW,
            Some(STRAW_EAR),
            &[(3, 13), (8, 18), (13, 15), (18, 20), (23, 16), (28, 12)],
        ),
        Land::Desert => (STRAW, None, &[(12, 6), (15, 9), (19, 7)]),
        Land::Tundra => (
            [124, 132, 88],
            Some(COTTON),
            &[(6, 8), (12, 12), (18, 9), (24, 11)],
        ),
        Land::Hills => (
            [136, 150, 72],
            None,
            &[(4, 7), (8, 9), (13, 6), (17, 10), (22, 7), (27, 8)],
        ),
        Land::Mountains => ([132, 146, 92], None, &[(11, 7), (15, 9), (19, 6)]),
        Land::Meadow | Land::Forest => (GRASS, None, &MEADOW),
    }
}

/// Grass of the land's own hue at this time of the year: dry in winter.
pub(crate) fn dried(c: Rgb, year: Year) -> Rgb {
    let c = mix(c, [206, 182, 100], year.dry() * 0.5);
    let c = mix(c, [112, 184, 62], year.fresh() * 0.35);
    let c = mix(c, [172, 142, 70], year.turn() * 0.5);
    mix(c, GRASS_DRY, year.bare() * 0.85)
}

/// Whether the leaf at a pixel has fallen.
fn fallen(year: Year, px: i32, py: i32) -> bool {
    year.bare > 0 && noise(px / 2, py / 2, 57) % 4 < u32::from(year.bare)
}

/// The leaves of a bush and their shade at this time of the year.
pub(crate) fn bush_leaves((leaf, dark): (Rgb, Rgb), land: Land, year: Year) -> (Rgb, Rgb) {
    let turned = match land {
        Land::Tundra => [186, 70, 38],
        Land::Steppe | Land::Desert => [170, 142, 84],
        Land::Wetland => [196, 168, 74],
        Land::Mountains | Land::Hills => return (leaf, dark),
        _ => [186, 108, 42],
    };
    let of = |c: Rgb, shade: f32| leaf_hue(c, scale(turned, shade), year, 0.3);
    (of(leaf, 1.0), of(dark, 0.68))
}

/// Blades standing in the lower part of the tile, shorter when young.
fn grass(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
    if look.land == Land::Forest {
        return fern(look, year, px, py);
    }
    let (color, tip, blades) = blades(look.land, look.wet);
    let color = dried(color, year);
    blades.iter().find_map(|&(x, h)| {
        // Not all in one row, or the rows show over a whole field.
        let foot = PX - 1 - (x * 5 + i32::from(look.form) * 4) % 9;
        let h = if look.grown { h } else { h / 2 };
        let lean = (py - (foot - h)).max(0) / 5;
        if let Some(tip) = tip.filter(|_| look.grown) {
            let (wide, long) = match look.land {
                Land::Wetland => (1, 6),
                Land::Tundra => (1, 3),
                _ => (0, 5),
            };
            let above = py - (foot - h);
            if (0..long).contains(&above) && (x - wide..=x + 1).contains(&px) {
                return Some(tip);
            }
        }
        let on = (px == x + lean || px == x + 1 + lean) && py >= foot - h && py < foot - 2;
        // Darker at the foot where many stand, or they are lost in a pale
        // ground.
        let deep = h > 11 && py > foot - h / 3;
        on.then(|| if deep { scale(color, 0.72) } else { color })
    })
}

/// Fronds from one foot, with leaflets down both sides.
fn fern(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
    let size = if look.grown { 1.0 } else { 0.5 };
    let foot = (15.0, 27.0);
    let tips = [
        (-12.0, -7.0),
        (-8.0, -15.0),
        (0.0, -19.0),
        (8.0, -14.0),
        (12.0, -6.0),
    ];
    let hue = dried(FERN, year);
    tips.into_iter().enumerate().find_map(|(i, (tx, ty))| {
        let tip = (foot.0 + tx * size, foot.1 + ty * size);
        let (dx, dy) = ((tip.0 - foot.0) / 7.0, (tip.1 - foot.1) / 7.0);
        let shade = if i % 2 == 0 { 1.0 } else { 0.82 };
        (1..7)
            .find_map(|k| {
                let at = (foot.0 + dx * k as f32, foot.1 + dy * k as f32);
                let long = 0.95 * (7 - k) as f32 / 6.0 + 0.35;
                [-1.0, 1.0].into_iter().find_map(|side| {
                    let end = (
                        at.0 + (dx * 0.7 - dy * side) * long,
                        at.1 + (dy * 0.7 + dx * side) * long,
                    );
                    on((at, end, 1.3), px, py).then(|| scale(hue, shade))
                })
            })
            .or_else(|| on((foot, tip, 1.2), px, py).then(|| scale(hue, shade * 0.7)))
    })
}

/// Bare stems fanning out of one foot, forked at the ends.
fn brush(look: PlantLook, hue: Rgb, px: i32, py: i32) -> Option<Rgb> {
    let size = if look.grown { 1.0 } else { 0.5 };
    let foot = (15.0, 27.0);
    (0..9).find_map(|k| {
        let lean = k as f32 / 4.0 - 1.0;
        let high = (15.0 - 5.0 * lean * lean - (k % 3) as f32 * 2.0) * size;
        let tip = (foot.0 + lean * 12.0 * size, foot.1 - high);
        let fork = (foot.0 + (tip.0 - foot.0) * 0.6, foot.1 - high * 0.6);
        let side = (fork.0 + (2.5 - lean * 2.0) * size, fork.1 - 4.5 * size);
        let shade = [1.0, 0.72, 0.86][k % 3];
        (on((foot, tip, 1.3), px, py) || on((fork, side, 1.1), px, py)).then(|| scale(hue, shade))
    })
}

/// The leaves of a shrub and their shade, and how wide and high it is; the
/// last is what flowers on it.
pub(crate) fn shrub_look(land: Land) -> (Rgb, Rgb, (i32, i32), Option<Rgb>) {
    match land {
        Land::Meadow => (SHRUB, SHRUB_DARK, (7, 7), None),
        Land::Forest => ([98, 126, 58], [66, 90, 44], (8, 7), None),
        Land::Wetland => ([132, 148, 104], [92, 108, 76], (8, 9), None),
        Land::Steppe => ([148, 156, 122], [112, 120, 94], (7, 6), None),
        Land::Desert => (BRUSH, scale(BRUSH, 0.72), (8, 7), None),
        Land::Tundra => ([128, 124, 66], [96, 104, 58], (9, 5), None),
        Land::Hills => ([96, 100, 64], [74, 78, 52], (9, 5), Some(HEATHER)),
        Land::Mountains => ([74, 102, 80], [52, 76, 62], (9, 5), None),
    }
}

/// Flowers stay on, brown, in winter.
pub(crate) fn bloom(c: Rgb, year: Year) -> Rgb {
    mix(c, TWIG, year.bare() * 0.7)
}

fn shrub(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
    if look.land == Land::Desert {
        return brush(look, BRUSH, px, py);
    }
    let (leaf, dark, size, bloom) = shrub_look(look.land);
    let size = if look.grown {
        size
    } else {
        (size.0 / 2, size.1 / 2)
    };
    // Juniper keeps its needles, and heather its dry heads.
    let keeps = matches!(look.land, Land::Mountains | Land::Hills);
    let bare = !keeps && fallen(year, px, py);
    let base = mound(
        size,
        bare,
        bush_leaves((leaf, dark), look.land, year),
        px,
        py,
    );
    let Some(bloom) = bloom else {
        return base;
    };
    let bloom = self::bloom(bloom, year);
    // Spikes of it stand over the whole mound.
    let (x, high) = (px - 15, size.1 * 2);
    let top = PX - 5 - high + x * x * high / (size.0 * size.0).max(1) / 2;
    let spike = px % 3 == 0 && x.abs() < size.0 && (top - 3 - px % 2..PX - 8).contains(&py);
    if spike && (py - top) % 5 != 3 {
        return Some(if py % 2 == 0 {
            bloom
        } else {
            scale(bloom, 0.84)
        });
    }
    base
}

/// A bush `size` pixels from its middle to its sides and its top.
fn mound((rx, ry): (i32, i32), bare: bool, hues: (Rgb, Rgb), px: i32, py: i32) -> Option<Rgb> {
    let (dx, dy) = (px - 15, py - (PX - 1 - ry - 4));
    let within = |rx: i32, ry: i32| dx * dx * ry * ry + dy * dy * rx * rx <= rx * rx * ry * ry;
    if !within(rx, ry) {
        return None;
    }
    if bare {
        return ((px + py) % 3 == 0 || (px - py) % 5 == 0).then_some(TWIG);
    }
    Some(if within((rx - 2).max(0), (ry - 2).max(0)) {
        hues.0
    } else {
        hues.1
    })
}

/// The leaves of a berry bush: always a plain green that its berries show
/// on, a little drier where the land is.
pub(crate) fn bush_hues(land: Land) -> (Rgb, Rgb) {
    let dry = match land {
        Land::Steppe | Land::Desert => 0.35,
        Land::Tundra | Land::Mountains | Land::Hills => 0.2,
        _ => 0.0,
    };
    (
        mix(BUSH, [110, 122, 62], dry),
        mix(BUSH_DARK, [78, 88, 46], dry),
    )
}

/// What a wild plant is called where it grows.
pub(crate) fn name(kind: PlantKind, land: Land, wet: bool) -> &'static str {
    match (kind, land) {
        (PlantKind::Grass, Land::Forest) => "fern",
        (PlantKind::Grass, Land::Wetland) if wet => "reeds",
        (PlantKind::Grass, Land::Wetland) => "sedge",
        (PlantKind::Grass, Land::Steppe) => "tall grass",
        (PlantKind::Grass, Land::Tundra) => "cotton grass",
        (PlantKind::Shrub, Land::Wetland) => "willow shrub",
        (PlantKind::Shrub, Land::Steppe) => "sagebrush",
        (PlantKind::Shrub, Land::Desert) => "dry brush",
        (PlantKind::Shrub, Land::Tundra) => "dwarf birch",
        (PlantKind::Shrub, Land::Hills) => "heather",
        (PlantKind::Shrub, Land::Mountains) => "juniper",
        _ => kind.name(),
    }
}

fn berry_bush(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
    let r = if look.grown { 9 } else { 4 };
    // All of a kind, whatever bush of the land it is, turn alike.
    let hues = bush_leaves(bush_hues(look.land), Land::Meadow, year);
    let base = mound((r, r), fallen(year, px, py), hues, px, py)?;
    if !look.grown || !(look.ripe || year.sets_fruit()) {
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

fn fruit_tree(look: PlantLook, year: Year, px: i32, py: i32) -> Option<Rgb> {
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
            if fallen(year, px, py) {
                return ((px + py) % 3 == 0).then_some(TWIG);
            }
            Some(orchard_leaf(ORCHARD, false, year))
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
    let spot = (px * 7 + py * 5 + i32::from(n) * 3) % 13 == 0 && (px + py) % 2 == 0;
    let ripe = spot && !rim && look.ripe;
    if !ripe && fallen(year, px, py) {
        return (rim || trunk || (px + py + i32::from(n)) % 6 == 0).then_some(TWIG);
    }
    if noise(px / 2 + i32::from(n), py / 2, 59) % 6 < u32::from(year.fresh) {
        return Some(if (px + py) % 3 == 0 {
            scale(BLOSSOM, 0.86)
        } else {
            BLOSSOM
        });
    }
    if spot && !rim && (look.ripe || year.sets_fruit()) {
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
    let leaf = if rim { shade } else { leaf };
    Some(scale(orchard_leaf(leaf, pear, year), tone * light))
}

/// A leaf of a fruit tree at this time of the year.
pub(crate) fn orchard_leaf(c: Rgb, pear: bool, year: Year) -> Rgb {
    let turned = if pear { [206, 86, 46] } else { [216, 168, 60] };
    leaf_hue(c, turned, year, 0.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMER: Year = Year {
        bare: 0,
        turn: 0,
        fresh: 0,
        dry: 0,
        cover: 0,
    };
    const WINTER: Year = Year {
        bare: 4,
        turn: 4,
        ..SUMMER
    };

    fn look(kind: PlantKind, ripe: bool) -> PlantLook {
        PlantLook {
            kind,
            grown: true,
            ripe,
            marked: false,
            form: 0,
            land: Land::Meadow,
            wet: false,
        }
    }

    fn seen(look: PlantLook, year: Year) -> Vec<Option<Rgb>> {
        (0..PX)
            .flat_map(|y| (0..PX).map(move |x| (x, y)))
            .map(|(x, y)| plant_pixel(look, year, x, y))
            .collect()
    }

    #[test]
    fn ripe_berries_look_different_from_green_ones() {
        let (ripe, green) = (
            seen(look(PlantKind::Berrybush, true), SUMMER),
            seen(look(PlantKind::Berrybush, false), SUMMER),
        );
        assert_ne!(ripe, green);
        assert!(ripe.contains(&Some(BERRY_RIPE)));
        assert!(!green.contains(&Some(BERRY_RIPE)));
    }

    #[test]
    fn grass_browns_and_bushes_go_bare_in_winter() {
        let grass = seen(look(PlantKind::Grass, false), WINTER);
        assert!(grass.iter().flatten().all(|c| c[0] > c[1]));
        let bush = seen(look(PlantKind::Berrybush, false), WINTER);
        assert!(bush.contains(&Some(TWIG)) && !bush.contains(&Some(BUSH)));
    }

    #[test]
    fn ripe_fruit_shows_on_trees() {
        let apple = seen(look(PlantKind::Apple, true), SUMMER);
        assert!(apple.contains(&Some(APPLE_RIPE)));
        let pear = seen(look(PlantKind::Pear, true), SUMMER);
        assert!(pear.contains(&Some(PEAR_RIPE)));
    }

    /// Where a plant grows, with a wetland's shore apart.
    fn places() -> impl Iterator<Item = (Land, bool)> {
        let dry = Land::ALL.into_iter().map(|land| (land, false));
        dry.chain([(Land::Wetland, true)])
    }

    #[test]
    fn grass_and_shrubs_look_their_own_in_every_land() {
        for season in [SUMMER, WINTER] {
            for kind in [PlantKind::Grass, PlantKind::Shrub] {
                let mut seen_by = Vec::new();
                for (land, wet) in places() {
                    let look = PlantLook {
                        land,
                        wet,
                        ..look(kind, false)
                    };
                    let picture = seen(look, season);
                    assert!(
                        picture.iter().flatten().count() > 12,
                        "{kind:?} in {land:?}"
                    );
                    seen_by.push(picture);
                }
                if kind == PlantKind::Shrub {
                    seen_by.pop();
                }
                let count = seen_by.len();
                seen_by.sort();
                seen_by.dedup();
                // Bushes of one size are bare alike in winter.
                let alike = if season == WINTER { 2 } else { 0 };
                assert!(seen_by.len() + alike >= count, "{kind:?} {season:?}");
            }
        }
    }

    #[test]
    fn ripe_berries_stand_out_in_every_land_and_nothing_else_has_them() {
        let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i]) as u32).sum::<u32>();
        for (land, wet) in places() {
            let of = |kind| PlantLook {
                land,
                wet,
                ..look(kind, true)
            };
            let bush = seen(of(PlantKind::Berrybush), SUMMER);
            let ripe = bush.iter().filter(|&&c| c == Some(BERRY_RIPE)).count();
            assert!(ripe >= 10, "{ripe} in {land:?}");
            let (leaf, dark) = bush_hues(land);
            assert!(
                far(leaf, BERRY_RIPE) > 150 && far(dark, BERRY_RIPE) > 130,
                "{land:?}"
            );
            for kind in [PlantKind::Grass, PlantKind::Shrub] {
                let close = seen(of(kind), SUMMER).into_iter().flatten();
                let close = close.filter(|&c| far(c, BERRY_RIPE) < 60).count();
                assert_eq!(close, 0, "{kind:?} in {land:?}");
            }
        }
    }
}
