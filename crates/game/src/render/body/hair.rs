//! Hair and beards, by style, from each of the three sides.

use super::{ANTLER, Facing, Frame, OUTLINE, Part, Person, Rgb, dim, mix};
use sim::{Beard, Folk, HairStyle, Sex};

const BAND: Rgb = [215, 178, 92];
const LIPS: Rgb = [120, 60, 60];

/// The skull's box: left, right, top and bottom.
#[derive(Clone, Copy)]
pub(super) struct Skull {
    pub x0: i32,
    pub x1: i32,
    pub top: i32,
    pub bottom: i32,
}

impl Person {
    pub(super) fn style(&self) -> HairStyle {
        use HairStyle::*;
        match self.look.looks.style {
            Topknot | Crest | Tuft if self.helm().is_some() => Bald,
            Bun | Tousled if self.helm().is_some() => Short,
            style => style,
        }
    }

    /// Hair covers the whole crown, not a strip or a tuft of it.
    pub(super) fn capped(&self) -> bool {
        use HairStyle::*;
        match self.style() {
            Bald | Topknot | Crest | Tuft => false,
            Bunches => self.look.folk != Folk::Goblin,
            _ => true,
        }
    }

    fn braid(&self, f: &mut Frame, x: i32, y0: i32, y1: i32) {
        self.braid_in(f, x, (y0, y1), (self.c.hair, self.c.hair_light));
    }

    fn braid_in(&self, f: &mut Frame, x: i32, (y0, y1): (i32, i32), (dark, light): (Rgb, Rgb)) {
        let mut braid = Part::default();
        for y in y0..=y1 {
            let knot = (y - y0) % 2 == 0;
            braid.put(x, y, if knot { light } else { dark });
            braid.put(x + 1, y, if knot { dark } else { light });
        }
        braid.rect(x, x + 1, y1 - 1, y1 - 1, BAND);
        braid.stamp(f, OUTLINE);
    }

    /// Hair that hangs behind the shoulders, seen from the front.
    pub(super) fn hair_behind(&self, f: &mut Frame, bob: i32) {
        let k = self.skull_front(bob);
        let dark = dim(self.c.hair, 0.8);
        let mut h = Part::default();
        match self.style() {
            HairStyle::Long => h.round(k.x0 - 1, k.x1 + 1, k.top + 4, k.bottom + 5, (0, 2), dark),
            HairStyle::Tail => {
                // The end swings out past the neck.
                h.round(k.x1 - 2, k.x1 + 2, k.bottom - 4, k.bottom + 4, (1, 2), dark);
            }
            _ => return,
        }
        h.stamp(f, OUTLINE);
    }

    pub(super) fn hair_front(&self, f: &mut Frame, k: Skull, ey: i32) {
        let c = self.c;
        let Skull {
            x0,
            x1,
            top,
            bottom,
        } = k;
        let mut h = Part::default();
        match self.style() {
            HairStyle::Bald => {
                // A shine on the crown.
                h.rect(x0 + 4, x0 + 5, top + 1, top + 1, mix(c.skin, [255; 3], 0.4));
                h.put(x0 + 3, top + 2, mix(c.skin, [255; 3], 0.4));
                h.paint(f);
                return;
            }
            HairStyle::Topknot => {
                h.rect(14, 17, top - 1, top + 1, c.hair);
                h.rect(15, 16, top - 2, top - 2, c.hair);
                h.rect(x0 + 3, x1 - 3, top, top, c.hair);
                if self.look.sex == Sex::Female {
                    h.rect(x0, x0 + 1, top + 3, bottom + 1, c.hair);
                    h.rect(x1 - 1, x1, top + 3, bottom + 1, c.hair);
                }
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Crest => {
                h.rect(14, 17, top - 1, top + 2, c.hair);
                h.rect(14, 16, top - 2, top - 2, c.hair);
                h.rect(15, 15, top - 2, top + 1, c.hair_light);
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Tuft => {
                h.rect(15, 16, top - 1, top + 1, c.hair);
                h.put(17, top - 1, c.hair);
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Bunches if !self.capped() => {
                h.rect(x0 + 2, x1 - 2, top, top, c.hair);
                h.rect(x0 + 1, x1 - 1, top + 1, top + 1, c.hair);
                h.rect(15, 16, top + 2, top + 2, c.hair);
                h.put(x0 + 4, top, c.hair_light);
                self.goblin_bunches(&mut h, k);
                h.grow(f, OUTLINE, (x0 + 1, x1 - 1, top, bottom));
                return;
            }
            _ => {}
        }
        // How low the sides come, how wide they are, and the fringe's row.
        let (down, wide, low) = match self.style() {
            HairStyle::Cropped => (ey - 2, 0, 2),
            HairStyle::Short => (ey, 1, 3),
            HairStyle::Tousled => (ey + 1, 1, 3),
            HairStyle::Long => (bottom + 2, 1, 3),
            HairStyle::Braid => (bottom, 1, 3),
            HairStyle::TwoBraids => (bottom - 1, 1, 3),
            _ => (ey - 1, 1, 3),
        };
        h.round(x0, x1, top, top + low, (3, 0), c.hair);
        for (a, z) in [(x0, x0 + wide), (x1 - wide, x1)] {
            h.rect(a, z, top + 3, down, c.hair);
        }
        let middle = (x0 + x1).div_euclid(2);
        match self.style() {
            HairStyle::Cropped | HairStyle::Bun => {}
            HairStyle::TwoBraids | HairStyle::Bunches => {
                // Parted in the middle.
                h.rect(x0 + 2, middle - 2, top + 4, top + 4, c.hair);
                h.rect(middle + 3, x1 - 2, top + 4, top + 4, c.hair);
                h.rect(middle, middle, top, top + 2, dim(c.hair, 0.72));
            }
            HairStyle::Tousled => {
                for (i, x) in (x0 + 2..x1 - 1).enumerate() {
                    if i % 3 != 2 {
                        h.put(x, top + 4, c.hair);
                    }
                }
            }
            _ if top + 4 < ey => {
                h.rect(x0 + 2, x0 + self.b.hw / 2 - 1, top + 4, top + 4, c.hair);
            }
            _ => {}
        }
        for x in [x0 + 4, x0 + 5, x1 - 5] {
            h.put(x, top + 1, c.hair_light);
        }
        h.put(x0 + 3, top + 2, c.hair_light);
        h.paint(f);

        match self.style() {
            HairStyle::Tousled => self.tufts(f, k),
            HairStyle::Bun => {
                let mut bun = Part::default();
                bun.round(13, 18, top - 3, top, (1, 0), c.hair);
                bun.rect(14, 15, top - 2, top - 2, c.hair_light);
                bun.stamp(f, OUTLINE);
            }
            HairStyle::Bunches => {
                for a in [x0 - 3, x1 + 1] {
                    let mut b = Part::default();
                    b.round(a, a + 2, ey - 2, ey + 3, (1, 1), c.hair);
                    b.put(a + 1, ey - 1, c.hair_light);
                    b.stamp(f, OUTLINE);
                }
            }
            _ => {}
        }
    }

    /// A goblin woman's hair, tied up to either side over the ears.
    fn goblin_bunches(&self, h: &mut Part, k: Skull) {
        for (x, out) in [(k.x0 + 2, -1), (k.x1 - 2, 1)] {
            for (dx, dy) in [(0, -1), (1, -1), (1, -2), (2, -2), (2, -1)] {
                h.put(x + out * dx, k.top + dy, self.c.hair);
            }
        }
    }

    /// Locks standing up from the crown.
    fn tufts(&self, f: &mut Frame, k: Skull) {
        let Skull { x0, x1, top, .. } = k;
        let mut t = Part::default();
        for (x, y) in [
            (x0 + 3, top - 1),
            (x0 + 4, top - 1),
            (x0 + 4, top - 2),
            (x0 + 7, top - 1),
            (x0 + 8, top - 1),
            (x0 + 9, top - 2),
            (x1 - 3, top - 1),
            (x1 - 2, top),
            (x1, top + 2),
            (x0, top + 2),
        ] {
            t.put(x, y, self.c.hair);
        }
        t.rect(x0 + 3, x1 - 3, top, top, self.c.hair);
        t.grow(f, OUTLINE, (x0 + 1, x1 - 1, top, k.bottom));
    }

    /// Hair that falls before the shoulder, over everything else.
    pub(super) fn hair_over(&self, f: &mut Frame, k: Skull) {
        match self.style() {
            HairStyle::Braid => self.braid(f, k.x1 - 2, k.bottom - 1, k.bottom + 7),
            HairStyle::TwoBraids => {
                self.braid(f, k.x0, k.bottom - 1, k.bottom + 6);
                self.braid(f, k.x1 - 1, k.bottom - 1, k.bottom + 6);
            }
            _ => {}
        }
    }

    pub(super) fn hair_back(&self, f: &mut Frame, k: Skull, ey: i32) {
        let c = self.c;
        let Skull {
            x0,
            x1,
            top,
            bottom,
        } = k;
        let female = self.look.sex == Sex::Female;
        let mut h = Part::default();
        let mut nape = Part::default();
        nape.rect(x0 + 3, x0 + 4, bottom - 2, bottom - 2, c.skin_dark);
        nape.rect(x1 - 4, x1 - 3, bottom - 2, bottom - 2, c.skin_dark);
        match self.style() {
            HairStyle::Bald => {
                h.rect(x0 + 4, x0 + 5, top + 1, top + 1, mix(c.skin, [255; 3], 0.4));
                h.paint(f);
            }
            HairStyle::Topknot => {
                let tail = if female { bottom + 4 } else { ey };
                h.rect(14, 17, top - 1, top + 2, c.hair);
                h.rect(15, 16, top - 2, tail, c.hair);
                h.stamp(f, OUTLINE);
            }
            HairStyle::Crest => {
                h.rect(14, 17, top - 1, bottom - 2, c.hair);
                h.rect(15, 16, top - 2, bottom, c.hair);
                h.rect(15, 15, top, bottom - 3, c.hair_light);
                h.stamp(f, OUTLINE);
            }
            HairStyle::Tuft => {
                h.rect(15, 16, top - 1, top + 3, c.hair);
                h.put(17, top - 1, c.hair);
                h.stamp(f, OUTLINE);
            }
            HairStyle::Bunches if !self.capped() => {
                h.round(x0 + 1, x1 - 1, top, top + 4, (1, 2), c.hair);
                h.rect(15, 15, top, top + 3, dim(c.hair, 0.72));
                self.goblin_bunches(&mut h, k);
                h.grow(f, OUTLINE, (x0 + 1, x1 - 1, top, bottom));
            }
            _ => {
                let (down, round) = match self.style() {
                    HairStyle::Cropped => (bottom - 4, 2),
                    HairStyle::Short | HairStyle::Bun => (bottom - 2, 1),
                    _ => (bottom - 1, 1),
                };
                h.round(x0, x1, top, down, (3, round), c.hair);
                for x in [x0 + 4, x0 + 5, x1 - 5] {
                    h.put(x, top + 1, c.hair_light);
                }
                let parted = matches!(self.style(), HairStyle::TwoBraids | HairStyle::Bunches);
                for y in top + 1..down {
                    let x = if parted { 15 } else { 15 + (y - top) / 4 };
                    h.put(x, y, dim(c.hair, 0.72));
                }
                h.paint(f);
                self.hair_back_hang(f, k, ey);
                return;
            }
        }
        nape.paint(f);
    }

    fn hair_back_hang(&self, f: &mut Frame, k: Skull, ey: i32) {
        let c = self.c;
        let Skull {
            x0,
            x1,
            top,
            bottom,
        } = k;
        let mut h = Part::default();
        match self.style() {
            HairStyle::Tousled => self.tufts(f, k),
            HairStyle::Long => {
                h.round(x0, x1, ey, bottom + 5, (0, 2), c.hair);
                h.stamp(f, OUTLINE);
                let mut d = Part::default();
                d.rect(x0, x1, ey - 1, ey, c.hair);
                for (i, x) in (x0 + 2..x1 - 1).step_by(3).enumerate() {
                    let c = if i % 2 == 0 {
                        c.hair_light
                    } else {
                        dim(c.hair, 0.72)
                    };
                    d.rect(x, x, ey + 1 + (i as i32 % 3), bottom + 3, c);
                }
                d.paint(f);
            }
            HairStyle::Tail => {
                h.round(14, 17, ey - 1, bottom + 5, (0, 1), c.hair);
                h.rect(15, 15, ey + 2, bottom + 3, c.hair_light);
                h.rect(14, 17, ey, ey, BAND);
                h.stamp(f, OUTLINE);
            }
            HairStyle::Bun => {
                h.round(13, 18, top - 3, top + 2, (1, 1), c.hair);
                h.rect(14, 15, top - 2, top - 2, c.hair_light);
                h.stamp(f, OUTLINE);
            }
            HairStyle::Braid => {
                for y in bottom - 2..=bottom + 7 {
                    let (a, z) = if y > bottom + 5 { (15, 16) } else { (14, 17) };
                    for x in a..=z {
                        let knot = (x + y) % 3 == 0;
                        h.put(x, y, if knot { c.hair_light } else { c.hair });
                    }
                }
                h.rect(15, 16, bottom + 6, bottom + 6, BAND);
                h.stamp(f, OUTLINE);
            }
            HairStyle::TwoBraids => {
                self.braid(f, x0 + 2, bottom - 2, bottom + 6);
                self.braid(f, x1 - 3, bottom - 2, bottom + 6);
            }
            HairStyle::Bunches => {
                for a in [x0 - 3, x1 + 1] {
                    let mut b = Part::default();
                    b.round(a, a + 2, ey - 2, ey + 3, (1, 1), c.hair);
                    b.put(a + 1, ey - 1, c.hair_light);
                    b.stamp(f, OUTLINE);
                }
            }
            _ => {}
        }
    }

    /// What hangs or swings behind the skull, drawn before it.
    pub(super) fn hair_side_behind(&self, f: &mut Frame, k: Skull, ey: i32) {
        let c = self.c;
        let Skull {
            x0, top, bottom, ..
        } = k;
        let mut h = Part::default();
        match self.style() {
            HairStyle::Long => {
                h.round(x0 - 1, x0 + 4, top + 3, bottom + 5, (0, 2), c.hair);
            }
            HairStyle::Tail => {
                for (i, y) in (ey - 2..=bottom + 3).enumerate() {
                    let out = match i {
                        0 => 1,
                        1 | 2 => 3,
                        _ => 2,
                    };
                    h.rect(x0 - 1 - out, x0 + 1 - out.min(2), y, y, c.hair);
                }
                h.rect(x0 - 1, x0, ey - 2, ey - 1, BAND);
            }
            HairStyle::Bun => {
                h.round(x0 - 2, x0 + 3, top - 2, top + 3, (1, 1), c.hair);
                h.rect(x0 - 1, x0, top - 1, top - 1, c.hair_light);
            }
            _ => return,
        }
        h.stamp(f, OUTLINE);
    }

    pub(super) fn hair_side(&self, f: &mut Frame, k: Skull, ey: i32) {
        let c = self.c;
        let Skull {
            x0,
            x1,
            top,
            bottom,
        } = k;
        let w = x1 - x0 + 1;
        let female = self.look.sex == Sex::Female;
        let mut h = Part::default();
        match self.style() {
            HairStyle::Bald => {
                h.rect(x0 + 4, x0 + 5, top + 1, top + 1, mix(c.skin, [255; 3], 0.4));
                h.paint(f);
                return;
            }
            HairStyle::Topknot => {
                let down = if female { bottom + 3 } else { top + 2 };
                h.rect(x0 + 1, x0 + 4, top - 1, top + 1, c.hair);
                h.rect(x0 + 1, x0 + 2, top - 2, top - 2, c.hair);
                h.rect(x0 - 1, x0, top, down, c.hair);
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Crest => {
                for (i, x) in (x0 + 1..=x1 - 2).enumerate() {
                    let up = if i % 3 == 1 { 2 } else { 1 };
                    h.rect(x, x, top - up, top + 1, c.hair);
                }
                h.rect(x0 - 1, x0, top + 1, bottom - 2, c.hair);
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Tuft => {
                h.rect(x0 + 1, x0 + 3, top - 1, top + 1, c.hair);
                h.stamp(f, OUTLINE);
                return;
            }
            HairStyle::Bunches if !self.capped() => {
                h.rect(x0 + 2, x1 - 3, top, top, c.hair);
                h.rect(x0 + 1, x0 + 4, top + 1, top + 2, c.hair);
                h.rect(x0 + 1, x0 + 3, top - 1, top - 1, c.hair);
                h.rect(x0, x0 + 2, top - 2, top - 2, c.hair);
                h.grow(f, OUTLINE, (x0 + 1, x1 - 1, top, bottom));
                return;
            }
            _ => {}
        }
        let (low, down, back) = match self.style() {
            HairStyle::Cropped => (2, bottom - 5, w / 3),
            HairStyle::Short => (3, bottom - 3, w * 2 / 5),
            HairStyle::Tousled => (3, bottom - 2, w / 2),
            HairStyle::Long => (3, bottom + 1, w * 2 / 5),
            HairStyle::Braid | HairStyle::TwoBraids => (3, bottom, w * 2 / 5),
            _ => (3, bottom - 4, w * 2 / 5),
        };
        h.round(x0, x1, top, top + low, (3, 0), c.hair);
        h.round(x0, x0 + back, top + 3, down, (0, 2), c.hair);
        if top + 4 < ey - 1 && !matches!(self.style(), HairStyle::Cropped | HairStyle::Bun) {
            h.rect(x1 - 3, x1, top + 4, top + 4, c.hair);
        }
        h.put(x0 + 4, top + 1, c.hair_light);
        h.put(x0 + 5, top + 1, c.hair_light);
        h.paint(f);
        if self.style() == HairStyle::Tousled {
            self.tufts(f, k);
        }
    }

    /// Hair on the near side that hangs over the trunk.
    pub(super) fn hair_side_over(&self, f: &mut Frame, k: Skull, ey: i32) {
        match self.style() {
            HairStyle::Braid => self.braid(f, k.x0 - 1, k.bottom - 2, k.bottom + 7),
            HairStyle::TwoBraids => self.braid(f, k.x0 + 3, k.bottom - 2, k.bottom + 6),
            HairStyle::Bunches if self.capped() => {
                let mut b = Part::default();
                b.round(k.x0 - 1, k.x0 + 2, ey - 1, ey + 4, (1, 1), self.c.hair);
                b.put(k.x0 + 1, ey, self.c.hair_light);
                b.stamp(f, OUTLINE);
            }
            _ => {}
        }
    }

    /// The beard from `facing`; `k` is that side's skull.
    pub(super) fn beard(&self, f: &mut Frame, facing: Facing, k: Skull, ey: i32) {
        let c = self.c;
        let Skull { x0, x1, bottom, .. } = k;
        let start = ey + 3;
        let style = self.look.looks.beard;
        let dwarf = self.look.folk == Folk::Dwarf;
        let goblin = self.look.folk == Folk::Goblin;
        let wide = i32::from(dwarf);
        let great = !matches!(
            style,
            Beard::None | Beard::Moustache | Beard::Chin | Beard::Short
        );
        let mut b = Part::default();
        let mut d = Part::default();
        match facing {
            Facing::Back => {
                // A great beard's edges show past the jaw.
                if !dwarf || !great {
                    return;
                }
                b.rect(x0 - 1, x0, ey + 2, bottom + 2, c.hair);
                b.rect(x1, x1 + 1, ey + 2, bottom + 2, c.hair);
            }
            Facing::Front => {
                let mouth = |d: &mut Part| {
                    d.rect(13, 18, start, start, c.hair_light);
                    d.rect(15, 16, start + 1, start + 1, LIPS);
                };
                match style {
                    Beard::None => return,
                    Beard::Moustache => {
                        d.rect(12, 19, start, start, c.hair);
                        d.rect(11, 12, start + 1, start + 1, c.hair);
                        d.rect(19, 20, start + 1, start + 1, c.hair);
                        d.paint(f);
                        return;
                    }
                    Beard::Chin if goblin => b.rect(15, 16, bottom, bottom + 1, c.hair),
                    Beard::Chin => b.round(14, 17, bottom - 1, bottom + 2, (0, 1), c.hair),
                    Beard::Short => {
                        // Along the jaw, inside the face.
                        for y in start - 1..=bottom {
                            let cut = (3 - (bottom - y)).max(0);
                            d.rect(x0 + cut, x1 - cut, y, y, c.hair);
                        }
                        d.rect(x0 + 2, x1 - 2, start - 1, start - 1, c.skin);
                        d.rect(14, 17, start, start, c.skin);
                        d.rect(15, 16, start + 1, start + 1, LIPS);
                        d.paint(f);
                        return;
                    }
                    Beard::Locks => {
                        for (a, z) in [(x0, x0 + 2), (x1 - 2, x1)] {
                            b.rect(a, z, start, bottom + 3, c.hair);
                            b.rect(a + 1, a + 1, bottom + 4, bottom + 5, c.hair);
                        }
                        mouth(&mut d);
                    }
                    Beard::Full | Beard::Long | Beard::Forked | Beard::Braided => {
                        let drop = match style {
                            Beard::Full => 3,
                            Beard::Long => 7,
                            _ => 2,
                        } + wide;
                        let taper = if style == Beard::Long { 6 } else { 5 };
                        b.round(
                            x0 - wide,
                            x1 + wide,
                            start,
                            bottom + drop,
                            (0, taper),
                            c.hair,
                        );
                        if style == Beard::Forked {
                            for (a, lean) in [(12, -1), (18, 1)] {
                                for i in 0..5 {
                                    let x = a + lean * i / 2;
                                    b.rect(
                                        x,
                                        x + 1,
                                        bottom + drop - 1 + i,
                                        bottom + drop - 1 + i,
                                        c.hair,
                                    );
                                }
                            }
                        }
                        for x in (x0 + 1..x1).step_by(3) {
                            d.rect(x, x, start + 2, bottom + 1, dim(c.hair, 0.75));
                        }
                        mouth(&mut d);
                    }
                }
            }
            Facing::Side => match style {
                Beard::None => return,
                Beard::Moustache => {
                    d.rect(x1 - 2, x1 + 1, start, start, c.hair);
                    d.put(x1 - 2, start + 1, c.hair);
                    d.paint(f);
                    return;
                }
                Beard::Chin if goblin => b.rect(x1 - 1, x1, bottom, bottom + 1, c.hair),
                Beard::Chin => b.round(x1 - 2, x1 + 1, bottom - 1, bottom + 2, (0, 1), c.hair),
                Beard::Short => {
                    b.rect(x1 - 3, x1, start + 1, bottom + 1, c.hair);
                    b.rect(x1 - 6, x1 - 4, ey + 2, bottom, c.hair);
                    b.paint(f);
                    return;
                }
                Beard::Locks => {
                    b.rect(x1 - 5, x1, start, start, c.hair);
                    b.round(x1 - 5, x1 + 2, start + 1, bottom + 3, (0, 4), c.hair);
                    b.rect(x1 - 7, x1 - 5, ey + 2, bottom, c.hair);
                    d.rect(x1 - 2, x1, start, start, c.hair_light);
                }
                Beard::Full | Beard::Long | Beard::Forked | Beard::Braided => {
                    let drop = match style {
                        Beard::Full => 4,
                        Beard::Long => 8,
                        Beard::Forked => 6,
                        _ => 3,
                    } + wide;
                    b.rect(x1 - 5, x1 + wide, start, start, c.hair);
                    let out = if style == Beard::Braided { 1 } else { 2 };
                    b.round(
                        x1 - 5,
                        x1 + out + wide,
                        start + 1,
                        bottom + drop,
                        (0, 4),
                        c.hair,
                    );
                    b.rect(x1 - 7, x1 - 5, ey + 2, bottom, c.hair);
                    d.rect(x1 - 2, x1 + wide, start, start, c.hair_light);
                }
            },
        }
        b.grow(f, OUTLINE, (x0, x1 + 3, ey, bottom.min(start + 2)));
        d.paint(f);
        if style == Beard::Braided && facing != Facing::Back {
            let at = if facing == Facing::Front { 15 } else { x1 - 1 };
            self.braid_in(
                f,
                at,
                (bottom + 1 + wide, bottom + 8),
                (dim(c.hair, 0.68), c.hair),
            );
        }
    }

    /// An antler or a hare's ear seen side on, rooted at `x`.
    pub(super) fn crown_side(&self, f: &mut Frame, x: i32, top: i32, far: bool) {
        let c = self.c;
        let mut p = Part::default();
        match self.look.folk {
            Folk::StagWildblood => {
                for (dx, dy) in [
                    (0, 0),
                    (0, -1),
                    (-1, -1),
                    (-1, -2),
                    (-2, -2),
                    (-2, -3),
                    (-3, -3),
                    (-3, -4),
                    (1, -2),
                    (1, -3),
                    (2, -3),
                ] {
                    p.put(x + dx, top + dy, ANTLER);
                }
            }
            Folk::HareWildblood => {
                let colour = if far { c.skin_dark } else { c.skin };
                // Laid back a little.
                for y in top - 4..=top + 1 {
                    let lean = (top + 1 - y) / 2;
                    p.rect(x - lean - 1, x - lean + 1, y, y, colour);
                }
                if !far {
                    p.rect(x - 2, x - 2, top - 2, top - 1, super::PINK);
                }
            }
            _ => return,
        }
        p.stamp(f, OUTLINE);
    }
}
