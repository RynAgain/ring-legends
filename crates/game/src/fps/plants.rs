//! Crops and wild plants as solid shapes, made of two things only: rings
//! of points joined into a skin, and leaves. Sizes are in tiles, and every
//! plant is a little different by where it stands.

use super::atlas::{Atlas, Tex, Turns, uv};
use super::mesh::Quads;
use super::scene::LEVEL;
use crate::land::Land;
use crate::render::flora::{self, orchard_heads, orchard_look};
use crate::render::{FELL_MARK, FURROW, PlantLook, PlotStage, Rgb, SPROUT, TreeLook};
use crate::render::{crop_color, mix, scale};
use crate::year::Year;
use sim::{CropKind, PlantKind, Pos, Rng, TreePart};
use std::f32::consts::TAU;

/// How high the rows of a tilled plot stand.
pub const RIDGE: f32 = 0.09;
/// How far from the north edge of a tile the middle of each of its rows is.
pub const ROWS: [f32; 2] = [0.25, 0.75];

/// How far the top of something a tile high blows to the side.
const GIVE: f32 = 0.09;

/// Where the next plant goes, and what all of them on a tile share.
pub struct Kit<'a> {
    pub atlas: &'a mut Atlas,
    pub quads: &'a mut Quads,
    pub tint: [f32; 4],
    /// Under the sky: it blows in the wind, and its leaves are drawn from
    /// both sides without being laid down twice.
    pub open: bool,
    /// Seen from far off, so a few plain faces will do.
    far: bool,
    /// What the corners are counted from.
    from: [f32; 3],
    foot: [f32; 3],
    size: f32,
    turn: [f32; 2],
    phase: f32,
}

/// A number from 0 to 1.
fn part(rng: &mut Rng) -> f32 {
    rng.range_i32(0, 1024) as f32 / 1024.0
}

fn span(rng: &mut Rng, low: f32, high: f32) -> f32 {
    low + (high - low) * part(rng)
}

impl<'a> Kit<'a> {
    pub fn new(
        atlas: &'a mut Atlas,
        quads: &'a mut Quads,
        tint: [f32; 4],
        open: bool,
        far: bool,
        from: [f32; 3],
    ) -> Kit<'a> {
        Kit {
            atlas,
            quads,
            tint,
            open,
            far,
            from,
            foot: [0.0; 3],
            size: 1.0,
            turn: [0.0, 1.0],
            phase: 0.0,
        }
    }

    fn hue(&mut self, base: Rgb, fleck: Rgb) -> usize {
        self.atlas.slot(Tex::Hue(base, fleck))
    }

    /// As [`Kit::hue`], for what changes through the year.
    fn grown(&mut self, base: Rgb, fleck: Rgb, turns: Turns) -> usize {
        self.atlas.slot(Tex::Grown(base, fleck, turns, self.open))
    }

    fn stand(&mut self, foot: [f32; 3], size: f32, rng: &mut Rng) {
        self.foot = [0, 1, 2].map(|i| foot[i] - self.from[i]);
        self.size = size;
        self.turn = (part(rng) * TAU).sin_cos().into();
        self.phase = part(rng) * 2.0;
    }

    /// Corners clockwise from the top left as seen, as in the rest of the
    /// view.
    fn put(&mut self, slot: usize, corners: [([f32; 3], [f32; 2], f32); 4]) {
        let first = self.quads.positions.len() as u32;
        let ([sin, cos], [fx, fy, fz]) = (self.turn, self.foot);
        for ([x, y, z], [u, v], shade) in corners {
            let (x, y, z) = (x * self.size, y * self.size, z * self.size);
            self.quads
                .positions
                .push([fx + x * cos - z * sin, fy + y, fz + x * sin + z * cos]);
            self.quads.uvs.push(uv(slot, u, v));
            let [r, g, b, a] = self.tint;
            self.quads.colors.push([r * shade, g * shade, b * shade, a]);
            if self.open {
                self.quads.sway.push([GIVE * y * y.abs(), self.phase]);
            }
        }
        self.quads
            .indices
            .extend([0, 2, 1, 0, 3, 2].map(|i| first + i));
    }

    /// Rings of `n` points round an upright line from `at`, each so wide and
    /// so high above it, joined up and closed at the top; at the foot too
    /// where that can be seen.
    fn turned(&mut self, slot: usize, n: usize, at: [f32; 3], rings: &[(f32, f32)], under: bool) {
        self.leaning(slot, n, at, [0.0; 2], rings, under);
    }

    /// As [`Kit::turned`], going `lean` to the side for each step up.
    fn leaning(
        &mut self,
        slot: usize,
        mut n: usize,
        [x, y, z]: [f32; 3],
        lean: [f32; 2],
        rings: &[(f32, f32)],
        under: bool,
    ) {
        let ends = [rings[0], rings[rings.len() - 1]];
        let rings = if self.far && rings.len() == 3 {
            &ends
        } else {
            rings
        };
        if self.far {
            n = n.min(4);
        }
        let point = |i: usize, (r, h): (f32, f32)| {
            let (sin, cos) = (TAU * i as f32 / n as f32).sin_cos();
            [x + lean[0] * h + r * cos, y + h, z + lean[1] * h + r * sin]
        };
        let [sin, cos] = self.turn;
        for (k, pair) in rings.windows(2).enumerate() {
            let (low, high) = (pair[0], pair[1]);
            let (out, up) = (low.0 - high.0, high.1 - low.1);
            let up = out / (out * out + up * up).sqrt().max(1e-6);
            for i in 0..n {
                let (ms, mc) = (TAU * (i as f32 + 0.5) / n as f32).sin_cos();
                let (east, south) = (mc * cos - ms * sin, mc * sin + ms * cos);
                let side = 0.78 + 0.1 * south - 0.08 * east;
                let shade = if up > 0.0 {
                    side + (1.08 - side) * up
                } else {
                    side * (1.0 + 0.4 * up)
                };
                let (u0, u1) = ((i + 1) as f32 / n as f32, i as f32 / n as f32);
                let (v0, v1) = (0.4 - 0.2 * k as f32, 0.6 - 0.2 * k as f32);
                let face = [
                    (point(i + 1, high), [u0, v0], shade),
                    (point(i, high), [u1, v0], shade),
                    (point(i, low), [u1, v1], shade * 0.92),
                    (point(i + 1, low), [u0, v1], shade * 0.92),
                ];
                self.put(slot, face);
            }
        }
        let mut lid = |ring: (f32, f32), shade: f32, up: bool| {
            for k in (1..n - 1).step_by(2) {
                let mut at = [0, k, k + 1, (k + 2).min(n - 1)];
                if !up {
                    at.reverse();
                }
                let face = at.map(|i| {
                    let [px, _, pz] = point(i, (1.0, 0.0));
                    let spot = [(px - x + 1.0) * 0.25, (pz - z + 1.0) * 0.25];
                    (point(i, ring), spot, shade)
                });
                self.put(slot, face);
            }
        };
        if let Some(&top) = rings.last().filter(|r| r.0 > 0.0) {
            lid(top, 1.08, true);
        }
        if let Some(&low) = rings.first().filter(|_| under) {
            lid(low, 0.5, false);
        }
    }

    /// A thing of `n` sides with a point at both ends, `r` wide at `waist`:
    /// an ear, a cone, a berry. It leans like [`Kit::leaning`].
    fn spindle(
        &mut self,
        slot: usize,
        n: usize,
        [x, y, z]: [f32; 3],
        lean: [f32; 2],
        r: f32,
        [foot, waist, top]: [f32; 3],
    ) {
        let on = |h: f32| [x + lean[0] * h, y + h, z + lean[1] * h];
        if self.far {
            return self.leaf(slot, on(foot), on(top), r * 2.0);
        }
        let point = |i: usize| {
            let (sin, cos) = (TAU * i as f32 / n as f32).sin_cos();
            let [px, py, pz] = on(waist);
            [px + r * cos, py, pz + r * sin]
        };
        for i in 0..n {
            let light = if i % 2 == 0 { 0.96 } else { 0.84 };
            let (right, left) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let face = [
                (point(i + 1), [left, 0.5], light),
                (on(top), [0.5, 0.0], light * 1.12),
                (point(i), [right, 0.5], light),
                (on(foot), [0.5, 1.0], light * 0.75),
            ];
            self.put(slot, face);
        }
    }

    /// A leaf or blade, `wide` a little before its middle.
    fn leaf(&mut self, slot: usize, from: [f32; 3], to: [f32; 3], wide: f32) {
        let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
        let far = (dx * dx + dz * dz).sqrt();
        let (sx, sz) = if far > 1e-3 {
            (-dz / far * wide / 2.0, dx / far * wide / 2.0)
        } else {
            (wide / 2.0, 0.0)
        };
        let mid = [0, 1, 2].map(|i| from[i] * 0.6 + to[i] * 0.4);
        let a = (from, [0.25, 0.5], 0.72);
        let b = ([mid[0] + sx, mid[1], mid[2] + sz], [0.0, 0.25], 0.86);
        let c = (to, [0.25, 0.0], 1.06);
        let d = ([mid[0] - sx, mid[1], mid[2] - sz], [0.5, 0.25], 0.94);
        self.put(slot, [a, b, c, d]);
        if !self.open {
            self.put(slot, [a, d, c, b]);
        }
    }

    /// Leaves all round from the foot, reaching `out` and up to `high`.
    fn rosette(&mut self, slot: usize, n: usize, out: f32, high: f32, wide: f32, skew: f32) {
        for i in 0..n {
            let (sin, cos) = (TAU * i as f32 / n as f32 + skew).sin_cos();
            let from = [cos * out * 0.08, 0.0, sin * out * 0.08];
            self.leaf(slot, from, [cos * out, high, sin * out], wide);
        }
    }

    /// A heap of leaves round `at`, `r` wide and `h` high each way, with
    /// some standing out of it. Its underside is there when it is `up` in
    /// the air.
    fn clump(&mut self, slots: [usize; 2], n: usize, at: [f32; 3], r: f32, h: f32, up: bool) {
        let ring = |a: f32| (r * a.cos(), h * a.sin());
        let low = if up { -1.0 } else { -0.7 };
        let rings = [ring(low), ring(-0.15), ring(0.6), ring(1.2)];
        self.turned(slots[0], n, at, &rings, up);
        if self.far {
            return;
        }
        // They lie over one another like tiles on a roof, tips outward.
        let leaves = n * 5;
        for k in 0..leaves {
            let high = -0.45 + 1.6 * k as f32 / leaves as f32;
            let (sin, cos) = (k as f32 * 2.4).sin_cos();
            let on = |f: f32, rise: f32| {
                let out = r * high.cos() * f;
                let y = at[1] + h * (high.sin() * f + rise * high.cos());
                [at[0] + cos * out, y, at[2] + sin * out]
            };
            let tip = if k % 4 == 0 {
                on(1.3, 0.12)
            } else {
                on(1.22, -0.3)
            };
            self.leaf(slots[k % 3 % 2], on(0.92, 0.16), tip, r * 0.62);
        }
    }

    /// A stalk and a cap, whose rings are given from its rim up.
    fn mushroom(
        &mut self,
        [stalk, cap]: [usize; 2],
        (r, high): (f32, f32),
        rings: &[(f32, f32)],
        under: bool,
    ) {
        let base = [(r * 1.3, 0.0), (r, high)];
        if self.far {
            self.leaf(stalk, [0.0; 3], [0.0, high, 0.0], r * 3.0);
        } else {
            self.turned(stalk, 4, [0.0; 3], &base, false);
        }
        self.turned(cap, 6, [0.0, high, 0.0], rings, under);
    }
}

/// The first leaves over the ground, or blades.
fn shoot(kit: &mut Kit, leaf: usize, high: f32, blades: bool) {
    if kit.far {
        kit.leaf(leaf, [0.0; 3], [high * 0.3, high, 0.0], high * 0.5);
    } else if blades {
        kit.rosette(leaf, 4, high * 0.35, high * 1.3, high * 0.13, 0.0);
    } else {
        kit.rosette(leaf, 3, high * 0.75, high * 0.8, high * 0.5, 0.0);
    }
}

/// Everything that grows on plot `p`, on the rows.
pub fn crop(kit: &mut Kit, p: Pos, kind: CropKind, stage: PlotStage) {
    let green = kit.hue(scale(SPROUT, 0.74), scale(SPROUT, 0.56));
    let fresh = kit.hue(SPROUT, scale(SPROUT, 0.8));
    let own = crop_color(kind);
    let ripe = kit.hue(own, scale(own, 0.8));
    let raw = kit.hue(mix(own, SPROUT, 0.6), mix(own, SPROUT, 0.8));
    let pale = kit.hue(flora::STALK, scale(flora::STALK, 0.85));
    let cap = kit.hue(scale(own, 0.72), scale(own, 0.6));
    let wood = kit.hue(flora::TWIG, FURROW);
    let along = match kind {
        CropKind::Goldgrain => 5,
        CropKind::Flax | CropKind::Palemalt => 4,
        CropKind::Sunroot | CropKind::Dimcap | CropKind::Mirecap | CropKind::Silkcap => 3,
        CropKind::Hopvine => 2,
    };
    let done = stage == PlotStage::Ripe;
    // How tall it is against full grown, once it has its own shape.
    let tall = if done { 1.0 } else { 0.66 };
    let far = kit.far;
    // Of two stalks that stand together one is left, and stouter.
    let (pair, stout) = if far {
        (&[1.0][..], 2.0)
    } else {
        (&[-1.0, 1.0][..], 1.0)
    };
    for i in 0..along * 2 {
        let rng = &mut Rng::mixed(seed(p) ^ (i as u64 + 1) << 40);
        let apart = 1.0 / along as f32;
        let at = (i % along) as f32 + 0.5 + span(rng, -0.16, 0.16);
        let foot = [
            p.x as f32 + at * apart,
            p.z as f32 * LEVEL + RIDGE - 0.005,
            p.y as f32 + ROWS[i / along] + span(rng, -0.035, 0.035),
        ];
        kit.stand(foot, span(rng, 0.86, 1.12), rng);
        let young = match stage {
            PlotStage::Planned | PlotStage::Tilled => return,
            PlotStage::Sown => Some(0.055),
            PlotStage::Sprout => Some(0.14),
            PlotStage::Half | PlotStage::Ripe => None,
        };
        match (kind, young) {
            (CropKind::Dimcap | CropKind::Mirecap | CropKind::Silkcap, Some(high)) => {
                let (r, high) = (high * 0.26, high * 0.55);
                let button = [(r * 1.2, -r * 0.4), (r * 0.7, r)];
                kit.mushroom([pale, cap], (r * 0.5, high), &button, false);
            }
            (CropKind::Palemalt, Some(high)) => shoot(kit, raw, high, true),
            (CropKind::Goldgrain, Some(high)) => shoot(kit, fresh, high, true),
            (_, Some(high)) => shoot(kit, fresh, high, false),
            (CropKind::Sunroot, None) => {
                let wide = 0.19 * tall;
                if far {
                    kit.rosette(green, 3, wide * 0.8, 0.26 * tall, 0.13, 0.5);
                } else {
                    kit.rosette(green, 4, wide, 0.13 * tall, 0.1, 0.0);
                    kit.rosette(green, 3, wide * 0.6, 0.3 * tall, 0.08, 0.5);
                }
                if done {
                    let root = [-0.05, 0.02, 0.1];
                    kit.spindle(ripe, 5, [0.0; 3], [0.0; 2], 0.066, root);
                    if rng.range_i32(0, 5) < 2 {
                        kit.spindle(green, 3, [0.0; 3], [0.0; 2], 0.014, [0.0, 0.1, 0.43]);
                        let flower = [0.0, 0.42, 0.0];
                        if far {
                            let (west, east) = ([-0.08, 0.43, 0.0], [0.08, 0.45, 0.0]);
                            kit.leaf(ripe, west, east, 0.14);
                            continue;
                        }
                        kit.turned(ripe, 6, flower, &[(0.03, 0.0), (0.09, 0.06)], false);
                        kit.spindle(wood, 4, flower, [0.0; 2], 0.05, [0.05, 0.062, 0.095]);
                    }
                }
            }
            (CropKind::Goldgrain, None) => {
                let straw = if done { ripe } else { raw };
                for &s in pair {
                    let high = span(rng, 0.46, 0.58) * tall;
                    let (x, z) = (s * 0.02, span(rng, -0.05, 0.05));
                    let top = [x * 2.5, high, z * 2.0];
                    kit.leaf(straw, [x, 0.0, z], top, 0.022 * stout);
                    let bow = [s * 0.35, z * 3.0];
                    if done {
                        kit.spindle(ripe, 3, top, bow, 0.026 * stout, [-0.03, 0.05, 0.2]);
                    } else {
                        kit.spindle(green, 3, top, bow, 0.014 * stout, [-0.03, 0.03, 0.13]);
                    }
                    if !far {
                        let tip = [s * 0.12, high * 0.62, z + 0.06 * s];
                        kit.leaf(straw, [x, high * 0.25, z], tip, 0.03);
                    }
                }
            }
            (CropKind::Flax, None) => {
                for &s in pair {
                    let high = span(rng, 0.4, 0.54) * tall;
                    let (x, z) = (s * 0.025, span(rng, -0.06, 0.06));
                    let top = [x * 2.2, high, z * 1.5];
                    kit.leaf(green, [x * 0.5, 0.0, z * 0.5], top, 0.02 * stout);
                    for (k, up) in [0.3, 0.55].into_iter().enumerate().filter(|_| !far) {
                        let way = if k == 0 { s } else { -s };
                        let from = [x, high * up, z];
                        kit.leaf(green, from, [x + way * 0.07, high * up + 0.07, z], 0.025);
                    }
                    if done {
                        if far {
                            let [a, b] = [-0.05, 0.05].map(|d| [top[0] + d, top[1] + 0.02, top[2]]);
                            kit.leaf(ripe, a, b, 0.09);
                            continue;
                        }
                        kit.spindle(ripe, 5, top, [0.0; 2], 0.046, [-0.02, 0.018, 0.012]);
                    } else {
                        kit.spindle(green, 3, top, [0.0; 2], 0.013, [-0.02, 0.0, 0.035]);
                    }
                }
            }
            (CropKind::Hopvine, None) => {
                if far {
                    kit.leaf(wood, [0.0; 3], [0.0, 0.76, 0.0], 0.035);
                } else {
                    kit.turned(wood, 4, [0.0; 3], &[(0.014, 0.0), (0.01, 0.74)], false);
                }
                let (steps, top) = if done { (11, 0.76) } else { (7, 0.46) };
                let (steps, wide) = if far {
                    (steps / 2, 0.19)
                } else {
                    (steps, 0.11)
                };
                for k in 0..steps {
                    let up = (k as f32 + 0.5) / steps as f32;
                    let (sin, cos) = (k as f32 * 2.3).sin_cos();
                    let out = 0.15 - 0.06 * up;
                    let from = [cos * 0.01, up * top + 0.03, sin * 0.01];
                    let to = [cos * out, up * top - 0.06, sin * out];
                    kit.leaf(green, from, to, wide);
                    if done && k % 2 == 1 {
                        let (sin, cos) = (k as f32 * 2.3 + 1.1).sin_cos();
                        let at = [cos * 0.07, up * top - 0.05, sin * 0.07];
                        kit.spindle(ripe, 4, at, [0.0; 2], 0.03, [-0.055, 0.0, 0.035]);
                    }
                }
            }
            (CropKind::Palemalt, None) => {
                let straw = if done { ripe } else { raw };
                if !far {
                    kit.rosette(straw, 3, 0.1, 0.16 * tall, 0.045, 1.0);
                }
                for &s in pair {
                    let high = span(rng, 0.28, 0.4) * tall;
                    let top = [s * 0.06, high, span(rng, -0.05, 0.05)];
                    kit.leaf(straw, [s * 0.01, 0.0, 0.0], top, 0.03 * stout);
                    if done {
                        // Heavy heads hang over.
                        let at = [top[0] + s * 0.03, top[1], top[2]];
                        kit.spindle(
                            ripe,
                            4,
                            at,
                            [-s * 0.3, 0.0],
                            0.034 * stout.min(1.4),
                            [-0.12, -0.05, 0.02],
                        );
                    } else {
                        kit.spindle(raw, 3, top, [0.0; 2], 0.014, [-0.04, 0.0, 0.03]);
                    }
                }
            }
            (CropKind::Dimcap, None) => {
                let (r, high) = (0.088 * tall, span(rng, 0.12, 0.2) * tall);
                let dome = [(r, -0.01), (r * 0.9, r * 0.45), (r * 0.5, r * 0.85)];
                let cap = if done { ripe } else { cap };
                kit.mushroom([pale, cap], (0.024, high), &dome, false);
            }
            (CropKind::Mirecap, None) => {
                let (r, high) = (0.125 * tall, span(rng, 0.07, 0.15) * tall);
                let plate = [(r * 0.94, -0.012), (r, 0.018), (r * 0.72, 0.034)];
                let cap = if done { ripe } else { cap };
                kit.mushroom([pale, cap], (0.034, high), &plate, false);
            }
            (CropKind::Silkcap, None) => {
                let (r, high) = (0.062 * tall, span(rng, 0.2, 0.36) * tall);
                let bell = [(r, -0.08), (r * 0.82, 0.02), (r * 0.3, 0.1)];
                let cap = if done { ripe } else { cap };
                kit.mushroom(
                    [pale, cap],
                    (0.016, high),
                    &bell.map(|(r, h)| (r, h * tall)),
                    true,
                );
            }
        }
    }
}

/// Whether what sheds its leaves is drawn without any.
pub fn leafless(year: Year) -> bool {
    year.bare > 2
}

/// The plant growing wild on `p`, with `room` over its floor.
pub fn wild(kit: &mut Kit, p: Pos, room: f32, look: PlantLook) {
    let rng = &mut Rng::mixed(seed(p));
    let floor = p.z as f32 * LEVEL;
    let middle = [p.x as f32 + 0.5, floor, p.y as f32 + 0.5];
    let bare = leafless(kit.atlas.year);
    match look.kind {
        PlantKind::Grass if look.land == Land::Forest => {
            let size = if look.grown { 1.0 } else { 0.5 };
            kit.stand(middle, size * span(rng, 0.85, 1.1), rng);
            fern(kit, flora::FERN);
        }
        PlantKind::Grass => grass(kit, middle, rng, look),
        PlantKind::Shrub => {
            let size = if look.grown { 1.0 } else { 0.5 };
            kit.stand(middle, size * span(rng, 0.9, 1.1), rng);
            shrub(kit, look.land, bare);
        }
        PlantKind::Berrybush => {
            let size = if look.grown { 1.0 } else { 0.5 };
            kit.stand(middle, size * span(rng, 0.92, 1.08), rng);
            if bare {
                return twigs(kit, flora::TWIG, 0.52);
            }
            let (leaf, dark) = flora::bush_hues(look.land);
            // All of a kind turn alike, whatever bush of the land it is.
            let turns = Turns::Bush(Land::Meadow);
            let leaves = [(leaf, dark), (dark, leaf)].map(|(a, b)| kit.grown(a, b, turns));
            let lumps = [
                ([0.0, 0.23, 0.0], 0.24, 0.31),
                ([-0.19, 0.12, -0.08], 0.16, 0.19),
                ([0.12, 0.12, 0.18], 0.17, 0.18),
            ];
            for (i, (at, r, h)) in lumps.into_iter().enumerate() {
                kit.clump(leaves, 7 - i.min(1), at, r, h, false);
            }
            if look.grown && (look.ripe || kit.atlas.year.sets_fruit()) {
                let [base, dark] = if look.ripe {
                    [flora::BERRY_RIPE, scale(flora::BERRY_RIPE, 0.8)]
                } else {
                    [flora::BERRY_GREEN, scale(flora::BERRY_GREEN, 0.85)]
                };
                let berry = kit.hue(base, dark);
                for (at, r, h) in lumps {
                    hang(kit, berry, 6, (at, r, h), (0.026, 0.045), (-0.35, 0.8));
                }
            }
        }
        PlantKind::Apple | PlantKind::Pear => {
            kit.stand(middle, (room / 2.0).min(1.0), rng);
            orchard(kit, look, bare);
        }
        PlantKind::Dimcap => {
            let colour = if look.ripe {
                flora::CAP_RIPE
            } else {
                flora::CAP
            };
            let cap = kit.hue(colour, scale(colour, 0.84));
            let stalk = kit.hue(flora::STALK, scale(flora::STALK, 0.85));
            let size = if look.grown { 1.0 } else { 0.5 };
            let places = [[0.0, 0.03, 1.0], [0.21, -0.12, 0.62], [-0.18, -0.14, 0.5]];
            for [x, z, s] in places {
                let at = [middle[0] + x, floor, middle[2] + z];
                kit.stand(at, size * s * span(rng, 0.9, 1.15), rng);
                let dome = [(0.16, -0.02), (0.15, 0.07), (0.08, 0.14)];
                kit.mushroom([stalk, cap], (0.04, 0.3), &dome, false);
            }
        }
    }
}

/// Blades in tufts, with what stands on top of them.
fn grass(kit: &mut Kit, middle: [f32; 3], rng: &mut Rng, look: PlantLook) {
    let (base, tip, _) = flora::blades(look.land, look.wet);
    // How many tufts and blades, how high they are and how far they lean.
    let (tufts, blades, high, lean) = match look.land {
        Land::Wetland if look.wet => (3, 4, 0.78, 0.7),
        Land::Wetland => (3, 5, 0.5, 1.6),
        Land::Steppe => (3, 3, 0.56, 1.3),
        Land::Desert => (1, 5, 0.24, 1.4),
        Land::Tundra => (2, 4, 0.3, 1.0),
        Land::Hills => (3, 4, 0.26, 1.0),
        Land::Mountains => (2, 4, 0.22, 1.2),
        Land::Meadow | Land::Forest => (3, 5, 0.33, 1.0),
    };
    let blade = Turns::Blade;
    let hues = [0.82, 1.0].map(|f| kit.grown(scale(base, f), scale(base, f * 0.86), blade));
    let top = tip.map(|c| kit.grown(c, scale(c, 0.84), blade));
    let wide = if look.wet && look.land == Land::Wetland {
        1.4
    } else {
        1.0
    };
    for tuft in 0..tufts {
        let at = [
            middle[0] + span(rng, -0.34, 0.34),
            middle[1],
            middle[2] + span(rng, -0.34, 0.34),
        ];
        let size = span(rng, 0.75, 1.25) * if look.grown { 1.0 } else { 0.5 };
        kit.stand(at, size, rng);
        let (blades, wide) = if kit.far {
            (2, 0.06)
        } else {
            (blades, 0.032 * wide)
        };
        let ears = match look.land {
            _ if kit.far => 1,
            Land::Steppe | Land::Tundra => 2,
            _ => 3,
        };
        for k in 0..blades {
            let (sin, cos) = (k as f32 * 1.3).sin_cos();
            let out = (0.04 + 0.028 * k as f32) * lean;
            let from = [cos * 0.02, -0.01, sin * 0.02];
            let to = [cos * out, high * (1.0 - 0.106 * k as f32), sin * out];
            kit.leaf(hues[(tuft + k) % 2], from, to, wide);
            let Some(top) = top.filter(|_| look.grown && k < ears) else {
                continue;
            };
            let side = [cos * 0.2, sin * 0.2];
            match look.land {
                Land::Wetland => kit.spindle(top, 3, to, side, 0.022, [-0.1, 0.0, 0.07]),
                Land::Tundra => kit.spindle(top, 4, to, side, 0.034, [-0.03, 0.01, 0.045]),
                _ => {
                    let end = [to[0] + side[0] * 0.5, to[1] + 0.15, to[2] + side[1] * 0.5];
                    kit.leaf(top, to, end, wide * 0.5);
                }
            }
        }
    }
}

/// Fronds bowing out from one foot.
fn fern(kit: &mut Kit, base: Rgb) {
    let hues = [0.84, 1.0].map(|f| {
        let fleck = scale(base, f * 0.84);
        kit.grown(scale(base, f), fleck, Turns::Blade)
    });
    let fronds = if kit.far { 4 } else { 6 };
    for i in 0..fronds {
        let (sin, cos) = (TAU * i as f32 / fronds as f32 + 0.3 * (i % 2) as f32).sin_cos();
        let (long, high) = [(0.42, 0.3), (0.34, 0.42)][i % 2];
        let on = |t: f32| {
            let up = high * (1.0 - (1.5 * t - 1.0) * (1.5 * t - 1.0));
            [cos * long * t, up, sin * long * t]
        };
        if kit.far {
            kit.leaf(hues[i % 2], [0.0; 3], on(0.9), 0.14);
            continue;
        }
        kit.leaf(hues[i % 2], [0.0; 3], on(0.6), 0.025);
        kit.leaf(hues[i % 2], on(0.55), on(1.0), 0.07);
        for k in 0..3 {
            let t = 0.3 + 0.17 * k as f32;
            let half = 0.11 - 0.022 * k as f32;
            let at = on(t);
            let [a, b] = [-half, half].map(|s| [at[0] - sin * s, at[1] - 0.01, at[2] + cos * s]);
            kit.leaf(hues[(i + k) % 2], a, b, 0.07);
        }
    }
}

fn shrub(kit: &mut Kit, land: Land, bare: bool) {
    let (leaf, dark, _, bloom) = flora::shrub_look(land);
    // Each heap of leaves: where it is, how wide and how high.
    let lumps = match land {
        Land::Desert => return twigs(kit, flora::BRUSH, 0.44),
        Land::Meadow => [
            ([0.02, 0.16, 0.0], 0.19, 0.24),
            ([-0.15, 0.1, 0.08], 0.14, 0.15),
            ([0.13, 0.09, -0.11], 0.13, 0.14),
        ],
        Land::Forest => [
            ([0.02, 0.22, 0.0], 0.21, 0.3),
            ([-0.16, 0.14, 0.1], 0.16, 0.2),
            ([0.15, 0.12, -0.12], 0.15, 0.18),
        ],
        Land::Wetland => [
            ([0.0, 0.3, 0.0], 0.16, 0.36),
            ([-0.15, 0.2, 0.1], 0.12, 0.26),
            ([0.14, 0.18, -0.1], 0.12, 0.24),
        ],
        Land::Steppe => [
            ([0.03, 0.14, 0.0], 0.17, 0.16),
            ([-0.17, 0.1, 0.1], 0.13, 0.12),
            ([0.13, 0.08, -0.15], 0.12, 0.11),
        ],
        Land::Tundra | Land::Hills | Land::Mountains => [
            ([0.06, 0.07, 0.0], 0.24, 0.13),
            ([-0.18, 0.05, 0.12], 0.17, 0.1),
            ([0.12, 0.05, -0.19], 0.16, 0.09),
        ],
    };
    if bare && !matches!(land, Land::Hills | Land::Mountains) {
        let high = 1.05 * (lumps[0].0[1] + lumps[0].2);
        return twigs(kit, flora::TWIG, high);
    }
    let turns = Turns::Bush(land);
    let leaves = [(leaf, dark), (dark, leaf)].map(|(a, b)| kit.grown(a, b, turns));
    for (i, (at, r, h)) in lumps.into_iter().enumerate() {
        kit.clump(leaves, 6 - i.min(1), at, r, h, false);
    }
    let Some(bloom) = bloom else {
        return;
    };
    let hues = [0.84, 1.0].map(|f| {
        let fleck = scale(bloom, f * 0.82);
        kit.grown(scale(bloom, f), fleck, Turns::Bloom)
    });
    for ([x, y, z], r, h) in lumps {
        let spikes = if kit.far { 3 } else { 9 };
        for k in 0..spikes {
            let (sin, cos) = (k as f32 * 2.4).sin_cos();
            let out = r * (k as f32 / spikes as f32).sqrt();
            let foot = [x + cos * out, y + h * 0.5, z + sin * out];
            let to = [foot[0] + cos * 0.03, y + h + 0.13, foot[2] + sin * 0.03];
            kit.leaf(hues[k % 2], foot, to, if kit.far { 0.12 } else { 0.05 });
        }
    }
}

/// A bare bush.
fn twigs(kit: &mut Kit, bark: Rgb, high: f32) {
    let bark = kit.grown(bark, scale(bark, 0.8), Turns::Limb);
    for k in 0..7 {
        let (sin, cos) = (k as f32 * 2.4).sin_cos();
        let (out, up) = (0.35 + 0.1 * (k % 3) as f32, high * (1.0 - 0.07 * k as f32));
        let lean = [cos * out, sin * out];
        kit.leaning(bark, 3, [0.0; 3], lean, &[(0.016, 0.0), (0.005, up)], false);
        let from = [lean[0] * up * 0.5, up * 0.5, lean[1] * up * 0.5];
        let to = [from[0] - sin * 0.12, up * 0.85, from[2] + cos * 0.12];
        kit.leaf(bark, from, to, 0.018);
    }
}

/// `n` fruits over the skin of a clump, from `low` to `high` on it, where 1
/// is its top.
fn hang(
    kit: &mut Kit,
    slot: usize,
    n: usize,
    (at, r, h): ([f32; 3], f32, f32),
    (wide, long): (f32, f32),
    (low, high): (f32, f32),
) {
    for k in 0..n {
        let up = low + (high - low) * (k as f32 + 0.5) / n as f32;
        let (sin, cos) = (k as f32 * 2.4 + at[0] * 9.0).sin_cos();
        let out = r * (1.0 - up * up).sqrt();
        let spot = [at[0] + cos * out, at[1] + h * up, at[2] + sin * out];
        let ends = [-long * 0.7, 0.0, long * 0.55];
        kit.spindle(slot, 5, spot, [0.0; 2], wide * 1.1, ends);
    }
}

/// Where the crown of a grown fruit tree has its middle.
const CROWN: f32 = 1.34;

fn orchard(kit: &mut Kit, look: PlantLook, bare: bool) {
    let (size, lean, tone) = orchard_look(look.form);
    let pear = look.kind == PlantKind::Pear;
    let bark = kit.atlas.slot(Tex::Bark(TreeLook {
        part: TreePart::Trunk,
        wood: look.kind.wood().expect("a fruit tree has wood"),
        marked: false,
        cave: false,
        form: look.form,
    }));
    let (leaf, dark) = if pear {
        (flora::PEAR_LEAF, flora::PEAR_LEAF_DARK)
    } else {
        (flora::ORCHARD, flora::ORCHARD_DARK)
    };
    let [leaf, dark] = [leaf, dark].map(|c| scale(c, tone));
    let turns = if pear { Turns::Pear } else { Turns::Apple };
    let leaves = [(leaf, dark), (dark, leaf)].map(|(a, b)| kit.grown(a, b, turns));
    let (top, girth) = if look.grown {
        (1.0, 0.062)
    } else {
        (0.5, 0.022)
    };
    let lean = [lean as f32 / 32.0, 0.0];
    let trunk = [(girth * 1.35, 0.0), (girth, 0.16 * top), (girth * 0.8, top)];
    kit.leaning(bark, 6, [0.0; 3], lean, &trunk, false);
    if look.marked {
        let band = kit.hue(FELL_MARK, FELL_MARK);
        let at = [lean[0] * 0.55, 0.55, 0.0];
        let wide = girth * 1.25;
        kit.leaning(band, 6, at, lean, &[(wide, 0.0), (wide, 0.12)], true);
    }
    if !look.grown {
        if bare {
            return;
        }
        return kit.clump(
            leaves,
            5,
            [lean[0] * top, top + 0.06, 0.0],
            0.14,
            0.17,
            true,
        );
    }
    if bare {
        let twig = kit.grown(flora::TWIG, scale(flora::TWIG, 0.8), Turns::Limb);
        for k in 0..9 {
            let (sin, cos) = (k as f32 * 2.4).sin_cos();
            let out = 0.5 + 0.08 * (k % 4) as f32;
            let at = [lean[0] * 0.8, 0.72 + 0.03 * k as f32, 0.0];
            let way = [cos * out, sin * out];
            let long = 0.72 - 0.03 * k as f32;
            kit.leaning(twig, 3, at, way, &[(0.026, 0.0), (0.006, long)], false);
            let from = [
                at[0] + way[0] * long * 0.5,
                at[1] + long * 0.5,
                way[1] * long * 0.5,
            ];
            let to = [from[0] - sin * 0.2, from[1] + 0.3, from[2] + cos * 0.2];
            kit.leaf(twig, from, to, 0.022);
        }
        return;
    }
    let fruit = (look.ripe || kit.atlas.year.sets_fruit()).then(|| {
        let base = match (look.ripe, pear) {
            (false, _) => flora::FRUIT_GREEN,
            (true, false) => flora::APPLE_RIPE,
            (true, true) => flora::PEAR_RIPE,
        };
        kit.hue(base, scale(base, 0.86))
    });
    // The fort's crown, one tile across, is a picture 62 steps wide.
    let scaled = |v: f32| v / 54.0 * size;
    for (i, (x, y, rx, ry)) in orchard_heads(look.form).into_iter().enumerate() {
        let (r, mut h) = (scaled(rx), scaled(ry) * 0.9);
        let at = [
            lean[0] + scaled(x) * 1.3,
            CROWN - scaled(y),
            (i as f32 - 0.5) * 0.12,
        ];
        if pear {
            h *= 1.12;
            let egg = [(0.55, -0.85), (0.92, -0.35), (0.72, 0.25), (0.26, 0.95)];
            kit.turned(leaves[0], 7, at, &egg.map(|(a, b)| (r * a, h * b)), true);
        } else {
            kit.clump(leaves, 7, at, r, h, true);
        }
        if let Some(fruit) = fruit {
            let (n, room) = (9, if pear { 0.9 } else { 1.0 });
            let sizes = if pear { (0.036, 0.1) } else { (0.045, 0.075) };
            hang(kit, fruit, n, (at, r * room, h), sizes, (-0.8, 0.45));
        }
    }
}

fn seed(p: Pos) -> u64 {
    const SALT: u64 = 0x6f1d_35b2_9ac4_e807;
    SALT ^ u64::from(p.x as u32) << 32 ^ u64::from(p.y as u32) << 8 ^ u64::from(p.z as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Baked, PlotLook, TREE_FORMS};
    use std::collections::BTreeSet;

    const P: Pos = Pos { x: 5, y: 6, z: 0 };
    const GROWING: [PlotStage; 4] = [
        PlotStage::Sown,
        PlotStage::Sprout,
        PlotStage::Half,
        PlotStage::Ripe,
    ];

    fn drawn(open: bool, far: bool, grow: impl FnOnce(&mut Kit)) -> Quads {
        let (mut quads, mut atlas) = (Quads::default(), Atlas::default());
        let kit = &mut Kit::new(&mut atlas, &mut quads, [1.0; 4], open, far, [0.0; 3]);
        grow(kit);
        quads
    }

    /// The highest point, and how far anything reaches past its tile.
    fn reach(quads: &Quads) -> (f32, f32) {
        let (mut high, mut past) = (0.0f32, 0.0f32);
        for &[x, y, z] in &quads.positions {
            assert!(x.is_finite() && y.is_finite() && z.is_finite());
            high = high.max(y);
            for (v, low) in [(x, P.x as f32), (z, P.y as f32)] {
                past = past.max(low - v).max(v - low - 1.0);
            }
        }
        (high, past)
    }

    /// A crop that is new to the sim has to be given a shape here, and one
    /// of its own.
    #[test]
    fn every_crop_has_its_own_shape_at_every_stage() {
        for (open, far) in [(true, false), (false, false), (true, true)] {
            let mut shapes = BTreeSet::new();
            for kind in CropKind::ALL {
                let mut last = 0.0;
                for stage in GROWING {
                    let quads = drawn(open, far, |kit| crop(kit, P, kind, stage));
                    let (high, past) = reach(&quads);
                    // A hop pole stands at its height before the vine is up it.
                    let grows = high > last || stage == PlotStage::Ripe && high == last;
                    assert!(grows, "{kind:?} does not grow by {stage:?}");
                    assert!(high < 0.95, "{kind:?} is {high} high, over the eye");
                    assert!(past < 0.15, "{kind:?} reaches {past} past its tile");
                    assert_eq!(!quads.sway.is_empty(), open);
                    last = high;
                    if matches!(stage, PlotStage::Half | PlotStage::Ripe) {
                        let corners = quads.positions.as_flattened();
                        let shape: Vec<_> = corners.iter().map(|v| v.to_bits()).collect();
                        assert!(shapes.insert(shape), "{kind:?} looks like another");
                    }
                }
            }
        }
    }

    #[test]
    fn every_wild_plant_has_a_shape_in_every_season() {
        let lands = Land::ALL.into_iter().flat_map(|l| [(l, false), (l, true)]);
        let kinds = lands.flat_map(|at| PlantKind::ALL.map(|kind| (kind, at)));
        for (kind, (land, wet)) in kinds {
            for bare in [0, 4] {
                let high = [false, true].map(|grown| {
                    let look = PlantLook {
                        kind,
                        grown,
                        ripe: grown,
                        marked: false,
                        form: 0,
                        land,
                        wet,
                    };
                    let [quads, far] = [false, true].map(|far| {
                        drawn(true, far, |kit| {
                            kit.atlas.year.bare = bare;
                            wild(kit, P, f32::MAX, look);
                        })
                    });
                    assert!(!far.positions.is_empty() && far.triangles() <= quads.triangles());
                    let (high, past) = reach(&quads);
                    assert!(past < 0.3, "{kind:?} reaches {past} past its tile");
                    high
                });
                assert!(
                    high[0] > 0.05 && high[1] > high[0],
                    "{kind:?} {land:?} {bare}"
                );
            }
        }
    }

    #[test]
    fn a_fruit_tree_under_a_roof_stays_below_it() {
        let room = 1.1;
        for form in 0..TREE_FORMS {
            let look = PlantLook {
                kind: PlantKind::Pear,
                grown: true,
                ripe: true,
                marked: true,
                form,
                land: Land::Meadow,
                wet: false,
            };
            let quads = drawn(true, false, |kit| wild(kit, P, room, look));
            let (high, _) = reach(&quads);
            assert!(high < room, "form {form} is {high} high");
        }
    }

    #[test]
    fn a_crop_passes_every_stage_as_the_sim_grows_it() {
        for kind in CropKind::ALL {
            let mut seen: Vec<_> = (0..=kind.ripe_at())
                .map(|growth| PlotStage::of(Some(sim::Crop { kind, growth })))
                .collect();
            seen.dedup();
            assert_eq!(seen, GROWING, "{kind:?}");
        }
        assert_eq!(PlotStage::of(None), PlotStage::Tilled);
    }

    #[test]
    fn the_fort_tells_ripe_crops_from_the_rest_and_no_more() {
        let art = Baked::new();
        for kind in CropKind::ALL {
            let [sown, sprout, half, ripe] = GROWING.map(|stage| {
                let plot = Tex::Plot(PlotLook {
                    crop: Some(kind),
                    stage,
                    fed: false,
                    soil: false,
                });
                super::super::atlas::image(&art, plot).data
            });
            assert_eq!(sown, sprout);
            assert_eq!(sown, half);
            assert_ne!(sown, ripe, "{kind:?}");
        }
    }
}
