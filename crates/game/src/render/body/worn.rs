//! What is put on over the clothes, and what a fight leaves: helms, mail,
//! greaves, a shield on the back, blood and bandages.

use super::hair::Skull;
use super::{BOOTS, Facing, Frame, OUTLINE, Part, Person, Rgb, SOLE, dim, mix};
use crate::render::pixel::goods_color;
use crate::render::{Hurt, Outfit};
use sim::{BodyPart, MaterialId};

const LINEN: Rgb = [232, 226, 210];
const LINEN_DARK: Rgb = [186, 176, 158];
const BLOOD: Rgb = [176, 30, 34];
const BURN: Rgb = [110, 46, 30];
const BRUISE: Rgb = [112, 74, 128];

/// Dark, middle and light of a metal or a hide.
pub(super) fn metal(m: MaterialId) -> (Rgb, Rgb, Rgb) {
    let c = goods_color(m);
    (dim(c, 0.58), c, mix(c, [255; 3], 0.5))
}

fn hurt_colour(hurt: Hurt) -> Option<Rgb> {
    Some(match hurt {
        Hurt::None => return None,
        Hurt::Cut => BLOOD,
        Hurt::Burn => BURN,
        Hurt::Break => BRUISE,
        Hurt::Dressed => LINEN,
    })
}

impl Person {
    fn hurt(&self, part: BodyPart) -> Hurt {
        self.look.hurts[part as usize]
    }

    /// The colours of the helm they wear.
    pub(super) fn helm(&self) -> Option<(Rgb, Rgb, Rgb)> {
        if let Some(m) = self.look.kit.helm {
            return Some(metal(m));
        }
        (self.adult() && self.look.outfit == Outfit::Plate)
            .then(|| super::armour_colours(Outfit::Plate))
    }

    pub(super) fn helmet(&self, f: &mut Frame, facing: Facing, k: Skull) {
        let Some((dark, mid, light)) = self.helm() else {
            return;
        };
        let Skull { x0, x1, top, .. } = k;
        let mut h = Part::default();
        match facing {
            Facing::Side => {
                h.round(x0, x1, top, top + 4, (3, 0), mid);
                h.rect(x0, x0 + 3, top + 5, top + 6, mid);
                h.rect(x0, x1, top + 4, top + 4, dark);
                h.rect(x0 + 3, x1 - 2, top, top, light);
            }
            _ => {
                let low = if facing == Facing::Back {
                    top + 6
                } else {
                    top + 4
                };
                h.round(x0, x1, top, low, (3, 0), mid);
                h.rect(x0, x1, low, low, dark);
                h.rect(15, 16, top, low - 1, light);
            }
        }
        h.stamp(f, OUTLINE);
    }

    /// A crown round the brow, hidden by a helm.
    pub(super) fn crown(&self, f: &mut Frame, facing: Facing, k: Skull) {
        let Some(j) = self.look.kit.jewels.crown.filter(|_| self.helm().is_none()) else {
            return;
        };
        let (dark, mid, light) = metal(j.metal);
        let Skull { x0, x1, top, .. } = k;
        let m = (x0 + x1) / 2;
        let mut c = Part::default();
        c.rect(x0, x1, top + 1, top + 3, mid);
        for x in [x0, m, x1 - 1] {
            c.rect(x, x + 1, top - 2, top, mid);
            c.rect(x, x, top - 2, top + 2, light);
        }
        c.rect(x0, x1, top + 3, top + 3, dark);
        if let Some(gem) = j.gem.filter(|_| facing != Facing::Back) {
            let x = if facing == Facing::Side { x1 - 3 } else { m };
            c.rect(x, x + 1, top + 1, top + 2, goods_color(gem));
        }
        c.stamp(f, OUTLINE);
    }

    /// An amulet on the chest, its chain from the collar. `x` is the left
    /// of its two middle columns.
    pub(super) fn amulet(&self, f: &mut Frame, facing: Facing, (x, top): (i32, i32)) {
        let Some(j) = self.look.kit.jewels.amulet else {
            return;
        };
        let (dark, mid, light) = metal(j.metal);
        let mut c = Part::default();
        let chain = [(-2, 0), (-1, 1), (2, 1), (3, 0)];
        // From the side the far half is behind the chest.
        let seen = if facing == Facing::Side { 2 } else { 4 };
        for &(dx, dy) in &chain[..seen] {
            c.put(x + dx, top + dy, light);
        }
        c.paint(f);
        let mut p = Part::default();
        p.rect(x, x + 1, top + 2, top + 4, mid);
        p.put(x, top + 2, light);
        if let Some(gem) = j.gem {
            p.rect(x, x + 1, top + 3, top + 4, goods_color(gem));
        }
        p.stamp(f, dim(dark, 0.6));
    }

    /// A ring on the hand at its left end.
    pub(super) fn ring(&self, hand: &mut Part, (x, y): (i32, i32)) {
        let Some(j) = self.look.kit.jewels.ring else {
            return;
        };
        let (_, mid, light) = metal(j.metal);
        hand.put(x, y, light);
        hand.put(x + 1, y, j.gem.map_or(mid, goods_color));
    }

    /// Plates down the shins, from `top` to the boot at `sole`.
    pub(super) fn greaves(&self, l: &mut Part, (a, z): (i32, i32), top: i32, sole: i32) {
        let Some(m) = self.look.kit.greaves else {
            return;
        };
        let (dark, mid, light) = metal(m);
        l.rect(a, z, top, sole, mid);
        l.rect(a, a, top, sole, light);
        l.rect(a, z, sole, sole, BOOTS);
        l.rect(a, z, top, top, dark);
    }

    /// The shield is carried on the back.
    pub(super) fn shield(&self, f: &mut Frame, facing: Facing, (x0, x1): (i32, i32), top: i32) {
        let Some(m) = self.look.kit.shield else {
            return;
        };
        let (dark, mid, light) = metal(m);
        let bottom = (top + self.b.th + 1).min(SOLE - 1);
        let mut s = Part::default();
        match facing {
            Facing::Front => {
                // Its rim past the shoulders.
                s.round(x0 - 4, x1 + 4, top - 2, bottom, (3, 3), dark);
            }
            Facing::Side => {
                s.round(x0 - 3, x0 - 1, top, bottom, (1, 1), mid);
                s.rect(x0 - 3, x0 - 3, top + 2, bottom - 2, light);
            }
            Facing::Back => {
                let (a, z) = (x0 - 1, x1 + 1);
                s.round(a, z, top, bottom + 1, (3, 3), dark);
                for (y, cut) in (top + 1..=bottom).zip([2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]) {
                    let cut = cut.max(2 - (bottom - y));
                    s.rect(a + 1 + cut, z - 1 - cut, y, y, mid);
                }
                let y = (top + bottom + 1) / 2;
                s.rect(15, 16, y, y + 1, light);
                s.rect(a + 3, a + 4, top + 2, top + 2, light);
            }
        }
        s.stamp(f, OUTLINE);
    }

    pub(super) fn head_wound(&self, f: &mut Frame, facing: Facing, k: Skull, ey: i32) {
        let hurt = self.hurt(BodyPart::Head);
        let Some(c) = hurt_colour(hurt) else {
            return;
        };
        let Skull { x0, x1, top, .. } = k;
        let mut w = Part::default();
        if hurt == Hurt::Dressed {
            // Wound round the brow, above the eyes.
            let y = (ey - 3).max(top + 2);
            w.rect(x0, x1, y, y + 1, LINEN);
            w.rect(x0, x1, y + 1, y + 1, LINEN_DARK);
            w.rect(x0 + 3, x0 + 4, y, y, BLOOD);
            if facing == Facing::Back {
                w.rect(x1 - 2, x1 - 1, y + 2, y + 4, LINEN);
            }
        } else {
            let x = if facing == Facing::Side {
                x1 - 5
            } else {
                x0 + 2
            };
            w.rect(x, x + 1, top + 3, top + 4, c);
            w.rect(x, x, top + 5, ey + 2, c);
            w.put(x + 2, top + 3, c);
        }
        w.paint(f);
    }

    /// On the trunk between the columns given.
    pub(super) fn torso_wound(&self, f: &mut Frame, (x0, x1): (i32, i32), top: i32, waist: i32) {
        let hurt = self.hurt(BodyPart::Torso);
        let Some(c) = hurt_colour(hurt) else {
            return;
        };
        let mut w = Part::default();
        let y = (top + waist) / 2;
        if hurt == Hurt::Dressed {
            w.rect(x0, x1, y - 1, y + 1, LINEN);
            w.rect(x0, x1, y + 1, y + 1, LINEN_DARK);
            w.rect(x0 + 2, x0 + 3, y, y, BLOOD);
        } else {
            w.rect(x0 + 1, x0 + 3, y - 1, y + 1, c);
            w.rect(x0 + 2, x0 + 2, y + 2, y + 2, c);
            w.put(x0 + 4, y, c);
        }
        w.paint(f);
    }

    /// Across an arm or a leg, over the columns given.
    pub(super) fn limb_wound(&self, l: &mut Part, part: BodyPart, (a, z): (i32, i32), y: i32) {
        let hurt = self.hurt(part);
        let Some(c) = hurt_colour(hurt) else {
            return;
        };
        l.rect(a, z, y, y + 1, c);
        if hurt == Hurt::Dressed {
            l.rect(a, z, y + 1, y + 1, LINEN_DARK);
            l.put(a, y, BLOOD);
        }
    }
}
