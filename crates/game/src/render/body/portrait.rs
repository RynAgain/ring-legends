//! The large drawing at the top of a person's page: head and shoulders
//! close to, and the whole figure beside them. It reads the same look as
//! the small figure and shows what is too small to draw there: the colour
//! of the eyes, the nose, freckles, a mole, a gap in the teeth.

use super::{
    ANTLER, BUCKLE, Colours, Facing, IVORY, OUTLINE, PINK, Rgb, Stance, armour_colours, colours,
    dim, figure, fur, mix, worn,
};
use crate::render::{CitizenLook, Hurt, Outfit};
use sim::{Beard, BodyPart, Eyes, Face, FaceMark, Folk, HairStyle, LifeStage, Nose, Sex};

/// Dots across and down.
pub(crate) const WIDE: usize = 96;
pub(crate) const HIGH: usize = 64;
/// The close drawing fills this many dots from the left.
const CLOSE: i32 = 64;
const MID: f32 = 32.0;
const FLOOR: i32 = 57;
/// Where the small figure's corner is set down.
const FIGURE: (i32, i32) = (63, 31);

const WALL: Rgb = [66, 68, 84];
const WALL_LOW: Rgb = [44, 44, 58];
const GROUND: Rgb = [52, 46, 46];
const WHITE: Rgb = [240, 236, 226];
const LINEN: Rgb = [232, 226, 210];
const LINEN_DARK: Rgb = [186, 176, 158];
const BLOOD: Rgb = [176, 30, 34];
const BAND: Rgb = [215, 178, 92];

struct Canvas {
    px: Vec<Rgb>,
    /// How much smaller than a grown person they are drawn.
    scale: f32,
}

impl Canvas {
    fn at(&self, x: i32, y: i32) -> (f32, f32) {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        (
            (x - MID) / self.scale + MID,
            (y - HIGH as f32) / self.scale + HIGH as f32,
        )
    }

    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if (0..WIDE as i32).contains(&x) && (0..HIGH as i32).contains(&y) {
            self.px[y as usize * WIDE + x as usize] = c;
        }
    }

    fn each(&mut self, line: Option<Rgb>, shape: impl Fn(f32, f32) -> Option<Rgb>) {
        let mut inside = vec![None; (CLOSE * HIGH as i32) as usize];
        for y in 0..HIGH as i32 {
            for x in 0..CLOSE {
                let (u, v) = self.at(x, y);
                inside[(y * CLOSE + x) as usize] = shape(u, v);
            }
        }
        let get = |x: i32, y: i32| {
            (0..CLOSE).contains(&x)
                && (0..HIGH as i32).contains(&y)
                && inside[(y * CLOSE + x) as usize].is_some()
        };
        for y in 0..HIGH as i32 {
            for x in 0..CLOSE {
                if let Some(c) = inside[(y * CLOSE + x) as usize] {
                    self.put(x, y, c);
                } else if let Some(line) = line
                    && (get(x - 1, y) || get(x + 1, y) || get(x, y - 1) || get(x, y + 1))
                {
                    self.put(x, y, line);
                }
            }
        }
    }

    /// A piece with a line round it.
    fn piece(&mut self, shape: impl Fn(f32, f32) -> Option<Rgb>) {
        self.each(Some(OUTLINE), shape);
    }

    /// Paint on what is there.
    fn paint(&mut self, shape: impl Fn(f32, f32) -> Option<Rgb>) {
        self.each(None, shape);
    }

    /// Single dots, sized as the page shows them whatever the scale.
    fn dot(&mut self, x: f32, y: f32, (w, h): (i32, i32), c: Rgb) {
        let px = ((x - MID) * self.scale + MID).floor() as i32;
        let py = ((y - HIGH as f32) * self.scale + HIGH as f32).floor() as i32;
        for dy in 0..h {
            for dx in 0..w {
                self.put(px + dx, py + dy, c);
            }
        }
    }
}

/// Dark, middle and light by how far down and right of the centre a point
/// is, from -1 to 1.
fn shade(base: Rgb, at: f32) -> Rgb {
    if at > 0.62 {
        dim(base, 0.72)
    } else if at > 0.34 {
        dim(base, 0.87)
    } else if at < -0.5 {
        mix(base, [255; 3], 0.2)
    } else {
        base
    }
}

fn oval(x: f32, y: f32, (cx, cy): (f32, f32), (rx, ry): (f32, f32)) -> bool {
    ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0
}

/// On the line from `a` to `b`, `wide` at the start and `end` at its end.
fn limb(x: f32, y: f32, a: (f32, f32), b: (f32, f32), (wide, end): (f32, f32)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (px, py) = (a.0 + dx * t, a.1 + dy * t);
    (x - px).hypot(y - py) <= (wide + (end - wide) * t) / 2.0
}

fn eye_colour(eyes: Eyes) -> Rgb {
    match eyes {
        Eyes::Brown => [112, 66, 36],
        Eyes::Hazel => [150, 112, 48],
        Eyes::Green => [64, 142, 74],
        Eyes::Blue => [58, 118, 200],
        Eyes::Grey => [128, 140, 154],
        Eyes::Amber => [226, 156, 40],
        Eyes::Red => [196, 48, 40],
    }
}

/// The head's measures.
#[derive(Clone, Copy)]
struct Head {
    y: f32,
    wide: f32,
    up: f32,
    down: f32,
    /// How square the jaw is: 2 is an oval.
    jaw: f32,
}

impl Head {
    fn of(look: CitizenLook) -> Head {
        let l = look.looks;
        let (wide, up, down, jaw) = match look.folk {
            Folk::Men => (11.5, 12.5, 13.5, 2.2),
            Folk::HalfElf => (10.8, 12.5, 13.5, 1.9),
            Folk::Elf => (10.2, 12.5, 14.5, 1.7),
            Folk::Dwarf => (13.5, 11.5, 11.5, 2.5),
            Folk::Orc => (12.5, 11.5, 13.0, 3.2),
            Folk::Goblin => (11.5, 9.5, 11.5, 1.6),
            Folk::StagWildblood => (11.0, 12.0, 13.5, 1.9),
            Folk::HareWildblood => (11.5, 11.0, 12.0, 2.1),
            Folk::BoarWildblood => (13.0, 11.0, 12.5, 2.6),
        };
        let (dw, dd, dj) = match l.face {
            Face::Round => (0.6, -0.8, 0.0),
            Face::Square => (0.4, -0.4, 1.6),
            Face::Long => (-1.2, 1.8, 0.0),
        };
        let child = look.stage <= LifeStage::Child;
        let lower = match look.folk {
            Folk::Goblin => 4.0,
            Folk::Dwarf => 3.0,
            Folk::StagWildblood | Folk::HareWildblood => 3.0,
            _ => 0.0,
        };
        Head {
            y: 27.0 + lower - 1.5 * f32::from(l.presence) - 1.5 * f32::from(l.height)
                + if child { 2.0 } else { 0.0 },
            wide: wide + dw + 0.9 * f32::from(l.girth) + if child { 1.0 } else { 0.0 },
            up,
            down: down + dd - if child { 2.0 } else { 0.0 },
            jaw: if child {
                2.0
            } else {
                jaw + dj + 0.4 * f32::from(l.toughness)
            },
        }
    }

    /// Inside the head made larger by `by` dots.
    fn holds(self, x: f32, y: f32, by: f32) -> bool {
        let nx = ((x - MID) / (self.wide + by)).abs();
        if y < self.y {
            let ny = (self.y - y) / (self.up + by);
            nx.powf(2.3) + ny.powf(2.3) <= 1.0
        } else {
            let ny = (y - self.y) / (self.down + by);
            nx.powf(self.jaw) + ny.powf(self.jaw) <= 1.0
        }
    }

    fn light(self, x: f32, y: f32) -> f32 {
        ((x - MID) / self.wide) * 0.62 + ((y - self.y) / self.down) * 0.42
    }

    fn eye(self) -> f32 {
        self.y + 0.5
    }

    fn chin(self) -> f32 {
        self.y + self.down
    }

    fn top(self) -> f32 {
        self.y - self.up
    }

    fn eye_out(self) -> f32 {
        self.wide * 0.44
    }

    fn mouth(self) -> f32 {
        self.y + self.down * 0.66
    }
}

struct Sitter {
    look: CitizenLook,
    c: Colours,
    h: Head,
    /// Half the breadth of the shoulders, and the row they start on.
    broad: f32,
    neck: f32,
}

/// The colours of every dot, row by row from the top.
pub(crate) fn portrait(look: CitizenLook) -> Vec<Rgb> {
    let look = CitizenLook {
        facing: Facing::Front,
        ..look
    };
    let mut f = Canvas {
        px: vec![WALL; WIDE * HIGH],
        scale: match look.stage {
            LifeStage::Baby => 0.72,
            LifeStage::Child => 0.84,
            _ => 1.0,
        },
    };
    for y in 0..HIGH as i32 {
        for x in 0..WIDE as i32 {
            let glow = oval(x as f32, y as f32, (30.0, 24.0), (34.0, 30.0));
            let c = if y >= FLOOR && x >= CLOSE {
                GROUND
            } else if glow {
                WALL
            } else {
                mix(WALL, WALL_LOW, 0.55)
            };
            f.put(x, y, c);
        }
    }
    let l = look.looks;
    let h = Head::of(look);
    let folk = match look.folk {
        Folk::Orc => 4.0,
        Folk::Dwarf => 1.5,
        Folk::Elf => -3.5,
        Folk::HalfElf => -2.0,
        Folk::Goblin => -5.0,
        _ => 0.0,
    };
    let sex = if look.sex == Sex::Female { -2.0 } else { 0.0 };
    let who = Sitter {
        look,
        c: colours(look),
        h,
        broad: 20.5
            + folk
            + sex
            + 2.6 * f32::from(l.strength)
            + 2.2 * f32::from(l.girth)
            + if look.winter { 2.0 } else { 0.0 },
        neck: h.chin() + 3.5 - 1.5 * f32::from(l.strength.max(0)),
    };
    who.draw(&mut f);
    let small = figure(look, &Stance::default());
    // A baby is drawn in the middle of its square; here it lies on the floor.
    let low = if look.stage == LifeStage::Baby { 7 } else { 0 };
    for dx in -10..=10i32 {
        for dy in -2..=2i32 {
            if dx * dx + dy * dy * 24 <= 100 {
                f.put(FIGURE.0 + 16 + dx, FIGURE.1 + 28 + dy, dim(GROUND, 0.7));
            }
        }
    }
    for y in 0..32 {
        for x in 0..32 {
            let p = small.get(x, y);
            if p[3] != 0 {
                f.put(FIGURE.0 + x, FIGURE.1 + low + y, [p[0], p[1], p[2]]);
            }
        }
    }
    f.px
}

impl Sitter {
    fn hurt(&self, part: BodyPart) -> Hurt {
        self.look.hurts[part as usize]
    }

    fn female(&self) -> bool {
        self.look.sex == Sex::Female
    }

    fn grown(&self) -> bool {
        self.look.stage >= LifeStage::Adult
    }

    fn marked(&self, mark: FaceMark) -> bool {
        self.look.looks.marks.contains(&Some(mark))
    }

    fn beastly(&self) -> bool {
        matches!(
            self.look.folk,
            Folk::StagWildblood | Folk::HareWildblood | Folk::BoarWildblood
        )
    }

    fn helm(&self) -> Option<(Rgb, Rgb, Rgb)> {
        if let Some(m) = self.look.kit.helm {
            return Some(worn::metal(m));
        }
        (self.grown() && self.look.outfit == Outfit::Plate).then(|| armour_colours(Outfit::Plate))
    }

    fn style(&self) -> HairStyle {
        use HairStyle::*;
        match self.look.looks.style {
            _ if self.look.stage == LifeStage::Baby => Tuft,
            Topknot | Crest | Tuft if self.helm().is_some() => Bald,
            Bun | Tousled | Bunches if self.helm().is_some() => Short,
            style => style,
        }
    }

    fn draw(&self, f: &mut Canvas) {
        self.shield(f);
        self.hair_behind(f);
        self.ears(f);
        if self.look.stage == LifeStage::Baby {
            self.swaddling(f);
        } else {
            self.neck(f);
            self.clothes(f);
            self.amulet(f);
        }
        self.head(f);
        self.face(f);
        self.beard(f);
        self.hair(f);
        self.marks(f);
        self.head_wound(f);
        self.helmet(f);
        self.circlet(f);
        self.crown(f);
        self.braids(f);
    }

    fn shield(&self, f: &mut Canvas) {
        let Some(m) = self.look.kit.shield else {
            return;
        };
        let (dark, mid, light) = worn::metal(m);
        let at = (MID + self.broad * 0.8, 51.0);
        f.piece(|x, y| oval(x, y, at, (14.0, 15.0)).then_some(dark));
        f.paint(|x, y| {
            oval(x, y, at, (11.5, 12.5)).then_some(if x - at.0 + y - at.1 < -6.0 {
                light
            } else {
                mid
            })
        });
    }

    /// Hair in strands: lit near the crown, dark between the locks.
    fn strand(&self, x: f32, y: f32) -> Rgb {
        let (h, c) = (self.h, self.c);
        let fan = (x - MID) * (1.0 - 0.018 * (y - h.top()).clamp(0.0, 30.0));
        let lock = (fan * 0.95 + 0.6 * (y * 0.22).sin()).rem_euclid(4.0);
        let gloss = ((x - MID + 3.0).powi(2) * 0.03 + h.top() + 3.2 - y).abs() < 1.1;
        if gloss && lock > 0.9 {
            c.hair_light
        } else if lock < 0.9 {
            dim(c.hair, 0.74)
        } else if x - MID > h.wide * 0.55 {
            dim(c.hair, 0.87)
        } else {
            c.hair
        }
    }

    fn hair_behind(&self, f: &mut Canvas) {
        let h = self.h;
        let dark = |x: f32, y: f32| dim(self.strand(x, y), 0.8);
        match self.style() {
            HairStyle::Long => f.piece(|x, y| {
                let low = h.chin() + 11.0;
                let wide = h.wide + 3.2 + ((y - h.y) * 0.08).clamp(0.0, 1.5);
                let end = low - ((x * 0.9).sin() * 1.2).abs();
                (y > h.y - 4.0 && y < end && (x - MID).abs() < wide).then(|| dark(x, y))
            }),
            HairStyle::Tail => {
                let root = (MID + h.wide - 1.0, h.y - 3.0);
                let bend = (MID + h.wide + 5.5, h.y + 5.0);
                let tip = (MID + h.wide + 4.0, h.chin() + 9.0);
                f.piece(|x, y| {
                    (limb(x, y, root, bend, (4.0, 6.0)) || limb(x, y, bend, tip, (6.5, 2.0)))
                        .then(|| dark(x, y))
                });
            }
            HairStyle::Bun => f.piece(|x, y| {
                oval(x, y, (MID, h.top() - 2.0), (5.5, 4.8)).then(|| self.strand(x, y + 4.0))
            }),
            HairStyle::Bunches => {
                let goblin = self.look.folk == Folk::Goblin;
                let (out, up) = if goblin { (-2.0, -11.0) } else { (4.0, 0.0) };
                for side in [-1.0, 1.0] {
                    let at = (MID + side * (h.wide + out), h.y + up);
                    f.piece(|x, y| oval(x, y, at, (4.2, 5.8)).then(|| self.strand(x, y)));
                }
            }
            _ => {}
        }
    }

    fn ears(&self, f: &mut Canvas) {
        let (h, skin) = (self.h, self.c.skin);
        let low = self.c.skin_dark;
        for side in [-1.0f32, 1.0] {
            let out = |k: f32| MID + side * (h.wide + k);
            let y0 = h.eye() + 2.0;
            match self.look.folk {
                Folk::Elf | Folk::HalfElf => {
                    let gone = self.look.looks.ears_lost > u8::from(side > 0.0);
                    if gone {
                        // A healed stump.
                        f.piece(|x, y| {
                            oval(x, y, (out(0.0), y0 + 0.5), (1.8, 3.0)).then_some(mix(
                                skin,
                                [176, 80, 84],
                                0.45,
                            ))
                        });
                        continue;
                    }
                    let tip = if self.look.folk == Folk::Elf {
                        (out(13.5), y0 - 9.5)
                    } else {
                        (out(6.5), y0 - 6.0)
                    };
                    let root = (out(-1.0), y0);
                    f.piece(|x, y| limb(x, y, root, tip, (7.4, 0.6)).then_some(skin));
                    let inner = (out(0.5), y0);
                    let end = ((inner.0 + tip.0) / 2.0, (inner.1 + tip.1) / 2.0);
                    f.paint(|x, y| limb(x, y, inner, end, (3.4, 0.8)).then_some(low));
                }
                Folk::Goblin => {
                    let (root, tip) = ((out(-2.0), y0 - 1.0), (out(17.0), y0 - 9.0));
                    f.piece(|x, y| limb(x, y, root, tip, (11.5, 0.8)).then_some(skin));
                    let end = (out(11.0), y0 - 6.0);
                    f.paint(|x, y| {
                        limb(x, y, (out(0.0), y0 - 1.0), end, (6.0, 0.8)).then_some(PINK)
                    });
                }
                Folk::StagWildblood => {
                    let tip = (out(8.0), y0 - 8.5);
                    f.piece(|x, y| {
                        limb(x, y, (out(0.0), y0 - 6.0), tip, (6.5, 1.5)).then_some(skin)
                    });
                    f.paint(|x, y| {
                        limb(x, y, (out(1.5), y0 - 6.2), tip, (3.0, 0.0)).then_some(PINK)
                    });
                }
                Folk::HareWildblood | Folk::BoarWildblood => {}
                _ => {
                    f.piece(|x, y| oval(x, y, (out(0.3), y0), (2.6, 4.0)).then_some(skin));
                    f.paint(|x, y| oval(x, y, (out(0.5), y0), (1.1, 2.4)).then_some(low));
                }
            }
        }
    }

    /// Antlers and upright ears, over the hair.
    fn crown(&self, f: &mut Canvas) {
        let h = self.h;
        let skin = self.c.skin;
        for side in [-1.0f32, 1.0] {
            let at = |k: f32| MID + side * k;
            match self.look.folk {
                Folk::StagWildblood => {
                    let y = h.top() + 2.0;
                    let small = if self.grown() { 1.0 } else { 0.55 };
                    let p = |k: f32, up: f32| (at(5.5 + k * small), y - up * small);
                    f.piece(|x, yy| {
                        (limb(x, yy, p(0.0, 0.0), p(4.5, 7.0), (2.8, 2.2))
                            || limb(x, yy, p(4.5, 7.0), p(11.0, 13.5), (2.2, 1.0))
                            || limb(x, yy, p(3.0, 5.0), p(-0.5, 12.0), (1.9, 1.0))
                            || limb(x, yy, p(7.0, 9.5), p(6.0, 15.0), (1.7, 0.9)))
                        .then_some(if side * (x - MID) > 11.0 {
                            mix(ANTLER, [255; 3], 0.35)
                        } else {
                            ANTLER
                        })
                    });
                }
                Folk::HareWildblood => {
                    let root = (at(5.0), h.top() + 3.5);
                    let tip = (at(8.0), h.top() - 11.0);
                    f.piece(|x, y| limb(x, y, root, tip, (5.5, 4.4)).then_some(skin));
                    f.paint(|x, y| {
                        limb(x, y, (root.0, root.1 - 2.0), tip, (2.0, 1.6)).then_some(PINK)
                    });
                }
                Folk::BoarWildblood => {
                    let (root, tip) = ((at(8.5), h.top() + 4.5), (at(12.5), h.top() - 3.5));
                    f.piece(|x, y| limb(x, y, root, tip, (7.0, 1.6)).then_some(skin));
                    f.paint(|x, y| limb(x, y, root, tip, (3.0, 0.4)).then_some(self.c.skin_dark));
                }
                _ => {}
            }
        }
    }

    fn neck(&self, f: &mut Canvas) {
        let (h, l) = (self.h, self.look.looks);
        let wide = h.wide * 0.5 + 1.3 * f32::from(l.strength) + f32::from(l.toughness) * 0.7;
        let c = self.c;
        f.piece(|x, y| {
            ((x - MID).abs() < wide && y > h.y + 4.0 && y < self.neck + 6.0).then_some(
                if y < h.chin() + 2.5 {
                    dim(c.skin_dark, 0.86)
                } else if x > MID + wide * 0.4 {
                    c.skin_dark
                } else {
                    c.skin
                },
            )
        });
    }

    /// The row the shoulders reach at `x`.
    fn shoulder(&self, x: f32) -> f32 {
        let l = self.look.looks;
        let out = ((x - MID) / self.broad).abs();
        // Held square, or let slope.
        let slope = 3.0 - 2.0 * f32::from(l.presence) - 1.2 * f32::from(l.strength.max(0));
        self.neck + slope * out + 9.0 * out.powi(6)
    }

    fn trunk(&self, x: f32, y: f32) -> bool {
        (x - MID).abs() < self.broad && y > self.shoulder(x)
    }

    fn clothes(&self, f: &mut Canvas) {
        let c = self.c;
        let worn = if self.look.kit.mail.is_some() {
            Outfit::Mail
        } else {
            self.look.outfit
        };
        let worn = if self.grown() { worn } else { Outfit::Tunic };
        let (neck, broad) = (self.neck, self.broad);
        let arm = broad * 0.66;
        let cloth = |x: f32, y: f32| {
            let out = (x - MID).abs();
            if (out - arm).abs() < 0.55 && y > neck + 7.0 {
                c.tunic_dark
            } else if y < self.shoulder(x) + 1.6 && x < MID {
                c.tunic_light
            } else if x > MID + arm * 1.05 || (x < MID && x > MID - arm && x < MID - arm + 1.6) {
                dim(c.tunic, 0.82)
            } else {
                c.tunic
            }
        };
        f.piece(|x, y| self.trunk(x, y).then(|| cloth(x, y)));
        // The open neck, and the collar in the family's colour round it.
        let collar = mix(c.trim, [255; 3], 0.2);
        let deep = match worn {
            Outfit::Mail | Outfit::Plate => 2.0,
            Outfit::Leather => 4.0,
            _ => 6.5,
        };
        let open = self.h.wide * 0.52;
        let vee = |x: f32, y: f32, by: f32| {
            (x - MID).abs() < (open + by) * (1.0 - (y - neck + 1.0) / (deep + by * 1.6))
                && y > neck - 2.0
        };
        match worn {
            Outfit::Tunic => {}
            Outfit::Apron => {
                let (hide, edge): (Rgb, Rgb) = ([200, 160, 104], [107, 72, 46]);
                f.each(Some(edge), |x, y| {
                    let out = (x - MID).abs();
                    let bib = out < arm - 1.5 && y > neck + 8.5;
                    let strap = out > arm - 4.5 && out < arm - 1.5 && y > self.shoulder(x) + 0.5;
                    (bib || strap).then_some(if x > MID + arm * 0.5 {
                        dim(hide, 0.86)
                    } else {
                        hide
                    })
                });
                f.paint(|x, y| {
                    ((x - MID).abs() < arm - 2.5 && (y - neck - 11.0).abs() < 0.5)
                        .then_some(mix(edge, hide, 0.35))
                });
            }
            Outfit::Coat => {
                f.paint(|x, y| {
                    let out = (x - MID).abs();
                    if !self.trunk(x, y) {
                        return None;
                    }
                    let lapel = open + 3.5 - (y - neck) * 0.28;
                    if out < 0.6 && y > neck + 4.0 {
                        Some(c.tunic_dark)
                    } else if out < lapel && out > lapel - 2.4 && y > neck {
                        Some(collar)
                    } else {
                        None
                    }
                });
                for y in [neck + 8.0, neck + 13.0] {
                    f.dot(MID + 2.0, y, (2, 2), BUCKLE);
                }
            }
            Outfit::Leather | Outfit::Mail | Outfit::Plate => {
                let (dark, mid, light) = match self.look.kit.mail {
                    Some(m) => worn::metal(m),
                    None => armour_colours(self.look.outfit),
                };
                f.paint(|x, y| {
                    let out = (x - MID).abs();
                    if !self.trunk(x, y) {
                        return None;
                    }
                    let (i, j) = (x.floor() as i32, y.floor() as i32);
                    Some(match worn {
                        Outfit::Mail => match (i + 2 * (j % 2)).rem_euclid(4) {
                            0 => light,
                            2 => dark,
                            _ => mid,
                        },
                        Outfit::Leather if out > arm => return None,
                        Outfit::Leather => {
                            if (out - arm + 1.5).abs() < 0.6 && j % 3 != 0 {
                                light
                            } else if out > arm - 0.9 || out < 0.6 {
                                dark
                            } else {
                                mid
                            }
                        }
                        _ => {
                            if out < 0.6 || (y - neck - 9.0 - out * 0.12).abs() < 0.6 {
                                dark
                            } else if x < MID - 3.0 && x > MID - 6.0 {
                                light
                            } else {
                                shade(mid, (x - MID) / broad)
                            }
                        }
                    })
                });
                if worn == Outfit::Plate {
                    for side in [-1.0, 1.0] {
                        let at = (MID + side * (broad - 4.0), neck + 7.5);
                        f.piece(|x, y| {
                            oval(x, y, at, (7.0, 6.5)).then_some(if y < at.1 - 3.0 {
                                light
                            } else if y > at.1 + 3.5 {
                                dark
                            } else {
                                mid
                            })
                        });
                    }
                }
            }
        }
        f.paint(|x, y| vee(x, y, 2.6).then_some(collar));
        if self.look.winter {
            self.fur_collar(f, open);
        }
        f.paint(|x, y| {
            vee(x, y, 0.4).then_some(if y < self.h.chin() + 2.5 {
                dim(c.skin_dark, 0.86)
            } else {
                c.skin
            })
        });
        self.trunk_wounds(f, arm);
    }

    /// A thick collar lying on the shoulders, and fur down the front.
    fn fur_collar(&self, f: &mut Canvas, open: f32) {
        let fur = fur(&self.c);
        let tuft = |x: f32, y: f32| {
            let (i, j) = (x.floor() as i32, y.floor() as i32);
            match (i * 5 + j * 3 + i * j % 3).rem_euclid(7) {
                0 | 1 => dim(fur, 0.8),
                2 => mix(fur, [255; 3], 0.4),
                _ => fur,
            }
        };
        let neck = self.neck;
        f.paint(|x, y| {
            ((x - MID).abs() < 2.2 && y > neck + 8.0 && self.trunk(x, y)).then(|| tuft(x, y))
        });
        f.piece(|x, y| {
            let out = (x - MID).abs();
            let sag = neck + 2.5 + out * 0.1;
            let round = ((out - open).max(0.0) / 7.5).powi(2);
            let deep = 5.5 * (1.0 - round).max(0.0).sqrt();
            ((y - sag).abs() < deep && out < open + 7.5).then(|| tuft(x, y))
        });
    }

    fn trunk_wounds(&self, f: &mut Canvas, arm: f32) {
        let (neck, broad) = (self.neck, self.broad);
        match self.hurt(BodyPart::Torso) {
            Hurt::None => {}
            Hurt::Dressed => f.paint(|x, y| {
                // Wound across the chest from one shoulder.
                let at = y - (neck + 9.0) - (x - MID) * 0.42;
                (at.abs() < 2.4 && (x - MID).abs() < arm && self.trunk(x, y)).then_some(
                    if (at - 1.4).abs() < 0.6 {
                        LINEN_DARK
                    } else if oval(x, y, (MID + 4.0, neck + 10.5), (2.4, 1.2)) {
                        BLOOD
                    } else {
                        LINEN
                    },
                )
            }),
            hurt => self.gash(f, hurt, (MID + 3.0, neck + 8.5), (MID + 8.5, neck + 13.0)),
        }
        let at = MID - (arm + broad) / 2.0;
        match self.hurt(BodyPart::Arm) {
            Hurt::None => {}
            Hurt::Dressed => f.paint(|x, y| {
                (x < MID - arm && self.trunk(x, y) && (y - neck - 12.0).abs() < 2.5).then_some(
                    if (y - neck - 13.5).abs() < 0.6 {
                        LINEN_DARK
                    } else if oval(x, y, (at, neck + 11.5), (1.6, 1.2)) {
                        BLOOD
                    } else {
                        LINEN
                    },
                )
            }),
            hurt => self.gash(f, hurt, (at - 1.5, neck + 9.0), (at + 1.5, neck + 14.5)),
        }
    }

    fn gash(&self, f: &mut Canvas, hurt: Hurt, a: (f32, f32), b: (f32, f32)) {
        let (wide, colour): (f32, Rgb) = match hurt {
            Hurt::Cut => (2.2, BLOOD),
            Hurt::Burn => (4.6, [110, 46, 30]),
            _ => (5.0, [112, 74, 128]),
        };
        f.paint(|x, y| limb(x, y, a, b, (wide * 0.6, wide)).then_some(colour));
        let inner = match hurt {
            Hurt::Burn => [206, 92, 58],
            Hurt::Cut => [228, 74, 66],
            _ => [84, 52, 104],
        };
        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        f.paint(|x, y| limb(x, y, a, mid, (0.6, 1.4)).then_some(inner));
    }

    /// A baby is wrapped to the chin.
    fn swaddling(&self, f: &mut Canvas) {
        let (c, h) = (self.c, self.h);
        let at = (MID, h.chin() + 13.0);
        f.piece(|x, y| {
            oval(x, y, at, (17.0, 19.0)).then(|| {
                let fold = (y - at.1 + (x - MID) * 0.5).rem_euclid(7.0);
                if fold < 1.0 {
                    c.tunic_dark
                } else {
                    shade(c.tunic, (x - MID) / 17.0)
                }
            })
        });
        f.piece(|x, y| {
            (h.holds(x, y, 3.4) && y > h.y - 2.0).then_some(mix(c.tunic, [255; 3], 0.3))
        });
    }

    fn head(&self, f: &mut Canvas) {
        let (h, c) = (self.h, self.c);
        f.piece(|x, y| h.holds(x, y, 0.0).then(|| shade(c.skin, h.light(x, y))));
        if self.grown() && self.look.looks.toughness < 0 {
            // Cheeks fallen in.
            for side in [-1.0, 1.0] {
                let at = (MID + side * h.wide * 0.62, h.mouth() - 1.5);
                f.paint(|x, y| oval(x, y, at, (2.2, 3.2)).then_some(c.skin_dark));
            }
        }
        if self.look.stage == LifeStage::Child || self.look.stage == LifeStage::Baby {
            for side in [-1.0, 1.0] {
                let at = (MID + side * h.wide * 0.56, h.y + h.down * 0.42);
                let blush = mix(c.skin, [226, 96, 90], 0.3);
                f.paint(|x, y| oval(x, y, at, (2.2, 1.6)).then_some(blush));
            }
        }
    }

    fn face(&self, f: &mut Canvas) {
        let (h, c, l) = (self.h, self.c, self.look.looks);
        let (ey, out) = (h.eye(), h.eye_out());
        let young = self.look.stage <= LifeStage::Child;
        let brow = if self.look.stage == LifeStage::Elder {
            mix(c.hair, [228, 226, 222], 0.4)
        } else {
            dim(c.hair, 0.78)
        };
        // Dark hair must stand off dark skin, and fair hair off fair.
        let brow = if brow.iter().zip(c.skin).all(|(a, b)| a.abs_diff(b) < 26) {
            dim(c.skin, 0.55)
        } else {
            brow
        };
        if self.look.folk == Folk::Orc {
            f.paint(|x, y| {
                (h.holds(x, y, -1.5) && y > ey - 4.5 && y < ey - 2.0).then_some(c.skin_dark)
            });
        }
        if l.toughness < 0 {
            for side in [-1.0, 1.0] {
                let at = (MID + side * out, ey + 2.0);
                f.paint(|x, y| oval(x, y, at, (3.2, 1.9)).then_some(dim(c.skin_dark, 0.92)));
            }
        }
        let high = if young { 4 } else { 3 };
        for side in [-1.0f32, 1.0] {
            let x = MID + side * out;
            let left = x - 2.5;
            f.dot(left, ey - 1.0, (5, high), WHITE);
            f.dot(x - 1.5, ey - 1.0, (3, high), eye_colour(l.eyes));
            f.dot(x - 0.5, ey, (1, high - 2), OUTLINE);
            f.dot(
                x - 0.5,
                ey - 1.0,
                (1, 1),
                mix(eye_colour(l.eyes), [255; 3], 0.45),
            );
            f.dot(left, ey - 2.0, (5, 1), OUTLINE);
            f.dot(left, ey - 1.0 + high as f32, (5, 1), c.skin_dark);
            if self.female() && !self.beastly() && !young {
                let lash = if side < 0.0 { left - 1.0 } else { left + 5.0 };
                f.dot(lash, ey - 2.0, (1, 2), OUTLINE);
            }
            let heavy = self.marked(FaceMark::HeavyBrows);
            let (w, tall, up) = if heavy { (7, 3, 6.0) } else { (6, 1, 4.5) };
            let bx = if side < 0.0 { left - 1.0 } else { left };
            f.dot(bx, ey - up, (w, tall), brow);
            if self.look.stage == LifeStage::Elder {
                // Crow's feet, and a line down from the nose.
                let line = dim(c.skin_dark, 0.86);
                f.dot(MID + side * (out + 4.5) - 0.5, ey, (1, 1), line);
                f.dot(MID + side * (out + 5.5) - 0.5, ey - 1.0, (1, 1), line);
                f.dot(MID + side * (out + 5.5) - 0.5, ey + 2.0, (1, 1), line);
                f.dot(MID + side * 5.0 - 0.5, h.mouth() - 3.0, (1, 2), line);
                f.dot(MID + side * 6.0 - 0.5, h.mouth() - 1.0, (1, 2), line);
            }
        }
        if self.look.stage == LifeStage::Elder && self.look.folk != Folk::Orc {
            f.dot(MID - 4.0, ey - 8.0, (8, 1), c.skin_dark);
        }
        self.nose(f);
        self.mouth(f);
    }

    fn nose(&self, f: &mut Canvas) {
        let (h, c, kind) = (self.h, self.c, self.look.looks.nose);
        let (ey, low) = (h.eye(), h.y + h.down * 0.42);
        let dark = dim(c.skin_dark, 0.84);
        let light = mix(c.skin, [255; 3], 0.24);
        match self.look.folk {
            Folk::BoarWildblood => {
                let wide = if kind == Nose::Broad { 6.2 } else { 5.0 };
                let down = if kind == Nose::Long { 1.2 } else { 0.0 };
                let at = (MID, low + 1.0 + down);
                f.piece(|x, y| oval(x, y, at, (wide, 3.6)).then_some(PINK));
                f.dot(MID - 3.0, at.1 - 1.0, (2, 2), dim(PINK, 0.5));
                f.dot(MID + 1.0, at.1 - 1.0, (2, 2), dim(PINK, 0.5));
                return;
            }
            Folk::StagWildblood | Folk::HareWildblood => {
                // A muzzle, paler than the rest, with the nose at its tip.
                let long = if kind == Nose::Long { 1.3 } else { 0.0 };
                let wide = if kind == Nose::Broad { 6.0 } else { 4.6 };
                let pale = mix(c.skin, [255; 3], 0.32);
                f.paint(|x, y| oval(x, y, (MID, low + 2.5 + long), (wide, 5.0)).then_some(pale));
                let tip = if self.look.folk == Folk::StagWildblood {
                    [52, 38, 34]
                } else {
                    PINK
                };
                let w = if kind == Nose::Broad { 3.0 } else { 2.2 };
                f.paint(|x, y| oval(x, y, (MID, low + long), (w, 1.7)).then_some(tip));
                f.dot(MID - 0.5, low + long + 1.5, (1, 3), dim(c.skin_dark, 0.7));
                return;
            }
            Folk::Goblin => {
                let down = if kind == Nose::Long { 7.5 } else { 5.0 };
                let wide = if kind == Nose::Broad { 5.4 } else { 3.8 };
                f.each(Some(dark), |x, y| {
                    limb(x, y, (MID, ey + 1.0), (MID + 0.5, ey + down), (2.4, wide))
                        .then_some(if x < MID { light } else { c.skin })
                });
                return;
            }
            _ => {}
        }
        let big = f32::from(i8::from(self.look.folk == Folk::Dwarf));
        let (wide, tip) = match kind {
            Nose::Small => (2.0 + big, low - 0.8),
            Nose::Broad => (3.6 + big, low),
            Nose::Long => (2.3 + big, low + 1.8),
        };
        // Lit down the ridge, dark along one side and under the tip.
        f.paint(|x, y| {
            limb(
                x,
                y,
                (MID + 1.0, ey - 1.0),
                (MID + wide * 0.6, tip - 1.0),
                (1.0, 1.6),
            )
            .then_some(c.skin_dark)
        });
        f.paint(|x, y| {
            limb(
                x,
                y,
                (MID - 0.5, ey - 0.5),
                (MID - 0.5, tip - 1.0),
                (1.2, 1.6),
            )
            .then_some(light)
        });
        f.paint(|x, y| oval(x, y, (MID, tip), (wide, 1.5 + big * 0.5)).then_some(c.skin));
        f.paint(|x, y| {
            (oval(x, y, (MID, tip), (wide + 0.7, 2.2 + big * 0.5)) && y > tip + 0.7).then_some(dark)
        });
        f.dot(MID - 1.5, tip - 0.5, (2, 1), light);
        if kind == Nose::Broad {
            f.dot(MID - wide, tip, (1, 1), dark);
            f.dot(MID + wide - 1.0, tip, (1, 1), dark);
        }
    }

    fn mouth(&self, f: &mut Canvas) {
        let (h, c) = (self.h, self.c);
        let y = h.mouth();
        let lip = mix(c.skin, [150, 44, 48], 0.55);
        let line = dim(lip, 0.62);
        match self.look.folk {
            Folk::Orc => {
                f.dot(MID - 7.0, y, (14, 1), line);
                f.dot(MID - 6.0, y + 1.0, (12, 1), c.skin_dark);
                let tusks: &[f32] = match self.look.stage {
                    LifeStage::Baby => &[],
                    _ => &[-1.0, 1.0],
                };
                for side in tusks {
                    let x = MID + side * 6.5;
                    f.piece(|px, py| {
                        limb(px, py, (x, y + 1.5), (x + side * 0.6, y - 4.0), (2.8, 1.0))
                            .then_some(IVORY)
                    });
                }
            }
            Folk::BoarWildblood => {
                let y = h.chin() - 2.5;
                f.dot(MID - 4.0, y, (8, 1), line);
                if self.grown() {
                    for side in [-1.0, 1.0] {
                        let x = MID + side * 6.6;
                        f.piece(|px, py| {
                            limb(px, py, (x, y), (x + side * 1.2, y - 5.5), (2.6, 0.8))
                                .then_some(IVORY)
                        });
                    }
                }
            }
            Folk::HareWildblood | Folk::StagWildblood => {
                let y = h.y + h.down * 0.42 + 5.0;
                f.dot(MID - 3.0, y, (6, 1), line);
                if self.look.folk == Folk::HareWildblood {
                    f.dot(MID - 2.0, y + 1.0, (4, 2), IVORY);
                    for side in [-1.0, 1.0] {
                        for (k, dy) in [(8.0, -4.0), (8.5, -1.5)] {
                            let x = MID + side * k - 1.5;
                            f.dot(x, y + dy, (4, 1), mix(c.skin, [255; 3], 0.5));
                        }
                    }
                }
            }
            Folk::Goblin => {
                f.dot(MID - 5.0, y + 0.5, (10, 1), line);
                f.dot(MID - 4.0, y + 1.5, (1, 2), IVORY);
                f.dot(MID + 3.0, y + 1.5, (1, 1), IVORY);
            }
            _ => {
                let w = if self.female() { 6 } else { 7 };
                let x = MID - w as f32 / 2.0;
                f.dot(x, y, (w, 1), line);
                if self.female() {
                    f.dot(x + 1.0, y - 1.0, (w - 2, 1), lip);
                }
                f.dot(x + 1.0, y + 1.0, (w - 2, 1), lip);
            }
        }
        if self.marked(FaceMark::GapTooth) {
            // Lips apart, and the gap between the front teeth.
            let y = match self.look.folk {
                Folk::BoarWildblood => h.chin() - 2.5,
                Folk::HareWildblood | Folk::StagWildblood => h.y + h.down * 0.42 + 5.0,
                _ => y,
            };
            f.dot(MID - 3.5, y, (7, 3), line);
            f.dot(MID - 2.5, y, (2, 2), WHITE);
            f.dot(MID + 0.5, y, (2, 2), WHITE);
        }
    }

    fn marks(&self, f: &mut Canvas) {
        let (h, c) = (self.h, self.c);
        let ey = h.eye();
        if self.marked(FaceMark::Freckles) {
            let spot = mix(c.skin, [140, 62, 30], 0.5);
            for (x, y) in [
                (-7.0, 3.5),
                (-5.0, 4.5),
                (-3.5, 3.0),
                (-6.0, 6.0),
                (-3.5, 6.0),
                (6.5, 3.5),
                (4.5, 4.5),
                (3.0, 3.0),
                (5.5, 6.0),
                (3.0, 6.0),
                (-0.5, 2.5),
            ] {
                f.dot(MID + x, ey + y, (1, 1), spot);
            }
        }
        if self.marked(FaceMark::Mole) {
            f.dot(MID + 5.0, h.mouth() - 2.5, (2, 2), dim(c.skin, 0.34));
        }
        if self.marked(FaceMark::Birthmark) {
            let wine = mix(c.skin, [110, 30, 50], 0.62);
            let at = (MID - h.wide * 0.68, ey + 2.5);
            f.paint(|x, y| {
                let edge = 0.6 * (x * 1.7).sin();
                ((oval(x, y, at, (3.2, 3.6 + edge))
                    || oval(x, y, (at.0 + 1.5, at.1 + 3.0), (2.0, 1.8)))
                    && h.holds(x, y, 0.0))
                .then_some(wine)
            });
        }
    }

    fn beard(&self, f: &mut Canvas) {
        let (h, style) = (self.h, self.look.looks.beard);
        let c = self.c;
        let my = h.mouth();
        let dwarf = if self.look.folk == Folk::Dwarf {
            1.5
        } else {
            0.0
        };
        let coarse = |x: f32, y: f32| {
            let lock = (x * 0.9 + (y * 0.45).sin() * 1.1).rem_euclid(3.6);
            if lock < 0.9 {
                dim(c.hair, 0.72)
            } else if lock > 2.9 && x < MID + 3.0 {
                c.hair_light
            } else {
                c.hair
            }
        };
        let lash = |f: &mut Canvas, drop: f32| {
            f.each(Some(dim(c.hair, 0.6)), |x, y| {
                let out = (x - MID).abs();
                (limb(out, y, (1.0, my - 1.8), (6.0, my - 0.4 + drop), (2.6, 1.4)) && y < my + 4.0)
                    .then(|| coarse(x, y))
            });
        };
        let lips = |f: &mut Canvas| {
            f.dot(MID - 2.5, my, (5, 1), [120, 60, 60]);
            f.dot(MID - 1.5, my + 1.0, (3, 1), [162, 88, 82]);
        };
        // The cheek line: high at the ears, low by the mouth.
        let cheek = |x: f32| my - 2.5 - ((x - MID).abs() / h.wide).powi(3) * 7.0;
        match style {
            Beard::None => {}
            Beard::Moustache => lash(f, 3.0),
            Beard::Chin => {
                f.piece(|x, y| oval(x, y, (MID, h.chin() + 0.5), (3.2, 3.8)).then(|| coarse(x, y)));
            }
            Beard::Short => {
                f.paint(|x, y| {
                    (h.holds(x, y, 0.0) && y > cheek(x) && !oval(x, y, (MID, my + 0.5), (4.2, 1.8)))
                        .then(|| coarse(x, y))
                });
                lips(f);
            }
            Beard::Locks => {
                for side in [-1.0, 1.0] {
                    let a = (MID + side * (h.wide - 1.5), my - 4.0);
                    let b = (MID + side * (h.wide - 3.5), h.chin() + 9.0);
                    f.piece(|x, y| limb(x, y, a, b, (5.4, 1.6)).then(|| coarse(x, y)));
                }
            }
            Beard::Full | Beard::Long | Beard::Forked | Beard::Braided => {
                let drop = match style {
                    Beard::Full => 6.0,
                    Beard::Long => 21.0,
                    Beard::Forked => 13.0,
                    _ => 5.0,
                } + dwarf;
                let end = h.chin() + drop;
                f.piece(|x, y| {
                    let out = (x - MID).abs();
                    let down = (y - my).max(0.0) / (end - my);
                    let wide = (h.wide + 1.2 + dwarf) * (1.0 - down.powf(2.4)).max(0.0).powf(0.6);
                    let split = style == Beard::Forked
                        && y > h.chin() + 3.0
                        && out < (y - h.chin() - 3.0) * 0.42;
                    (y > cheek(x) && out < wide && y < end && !split).then(|| coarse(x, y))
                });
                lips(f);
                lash(f, 1.6);
                if style == Beard::Braided {
                    self.plait(f, (MID, h.chin() + 3.0), (MID, h.chin() + 18.0), 5.0);
                }
            }
        }
    }

    /// A plait from `a` down to `b`, banded near its end.
    fn plait(&self, f: &mut Canvas, a: (f32, f32), b: (f32, f32), wide: f32) {
        let c = self.c;
        f.piece(|x, y| {
            limb(x, y, a, b, (wide, wide * 0.7)).then(|| {
                let mid = a.0 + (b.0 - a.0) * ((y - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
                let knot = (y + (x - mid).abs() * 1.2).rem_euclid(4.0);
                if y > b.1 - 3.4 && y < b.1 - 1.4 {
                    BAND
                } else if knot < 1.1 {
                    dim(c.hair, 0.64)
                } else if x < mid {
                    c.hair_light
                } else {
                    c.hair
                }
            })
        });
    }

    fn hair(&self, f: &mut Canvas) {
        let h = self.h;
        let style = self.style();
        let top = h.top();
        match style {
            HairStyle::Bald => {
                let shine = mix(self.c.skin, [255; 3], 0.42);
                f.paint(|x, y| oval(x, y, (MID - 4.0, top + 4.0), (3.0, 1.6)).then_some(shine));
                return;
            }
            HairStyle::Topknot => {
                let stubble = mix(self.c.skin, self.c.hair, 0.28);
                f.paint(|x, y| (h.holds(x, y, 0.0) && y < top + 4.5).then_some(stubble));
                f.piece(|x, y| {
                    (limb(x, y, (MID, top + 2.5), (MID, top - 4.5), (5.0, 7.5))
                        || limb(
                            x,
                            y,
                            (MID + 2.0, top - 5.0),
                            (MID + 8.0, top - 1.0),
                            (4.0, 1.0),
                        ))
                    .then(|| self.strand(x, y))
                });
                f.dot(MID - 2.5, top - 1.0, (5, 1), BAND);
                if self.female() {
                    for side in [-1.0, 1.0] {
                        let x0 = MID + side * (h.wide - 0.5);
                        let low = (MID + side * (h.wide + 1.0), h.chin() + 4.0);
                        f.piece(|x, y| {
                            limb(x, y, (x0, h.y - 5.0), low, (3.4, 2.4)).then(|| self.strand(x, y))
                        });
                    }
                }
                return;
            }
            HairStyle::Crest => {
                let stubble = mix(self.c.skin, self.c.hair, 0.28);
                f.paint(|x, y| (h.holds(x, y, 0.0) && y < top + 4.5).then_some(stubble));
                f.piece(|x, y| {
                    let out = (x - MID).abs();
                    let high = top - 6.5 + out * 1.1 + (x * 1.9).sin().abs() * 1.6;
                    (out < 3.8 && y > high && y < top + 6.5 - out * 0.8).then(|| self.strand(x, y))
                });
                return;
            }
            HairStyle::Tuft => {
                for (dx, up) in [(-3.5, 5.0), (0.0, 7.5), (3.8, 5.5)] {
                    f.piece(|x, y| {
                        limb(x, y, (MID, top + 2.0), (MID + dx, top - up), (4.0, 0.9))
                            .then(|| self.strand(x, y))
                    });
                }
                return;
            }
            _ => {}
        }
        // How full it is, how low the sides come and where the brow shows.
        let (full, down, brow) = match style {
            HairStyle::Cropped => (0.6, h.y - 1.0, top + 4.2),
            HairStyle::Short => (2.0, h.y + 2.0, top + 5.0),
            HairStyle::Tousled => (2.4, h.y + 3.0, top + 5.6),
            HairStyle::Long => (2.6, h.chin() + 9.0, top + 5.0),
            HairStyle::Braid | HairStyle::TwoBraids => (2.0, h.chin() - 2.0, top + 5.0),
            _ => (1.6, h.y + 1.0, top + 4.0),
        };
        let parted = matches!(style, HairStyle::TwoBraids | HairStyle::Bunches);
        let goblin = self.look.folk == Folk::Goblin;
        f.piece(|x, y| {
            let out = (x - MID).abs();
            let ragged = if style == HairStyle::Tousled {
                1.9 * (x * 1.15).sin() + 0.8 * (y * 1.3 + x).sin()
            } else {
                0.0
            };
            let curve = (out / h.wide).powi(2);
            let line = match style {
                _ if goblin => top + 2.0 + 2.0 * curve,
                HairStyle::Cropped | HairStyle::Bun | HairStyle::Tail => brow + 3.5 * curve,
                HairStyle::Tousled => brow + 1.3 * (x * 1.5).sin() + 3.0 * curve,
                _ if parted => brow - 1.5 + 6.0 * curve,
                // Combed to one side.
                _ => brow + (MID + 5.0 - x).abs() * 0.24 + 2.2 * curve - 1.0,
            };
            let side = match style {
                HairStyle::Cropped | HairStyle::Bun | HairStyle::Tail => h.wide - 1.2,
                _ => h.wide - 2.2,
            };
            let long = y > h.y + 4.0;
            let shape = if long {
                out < h.wide + full && out > h.wide - 2.0 + (y - h.y - 4.0) * 0.06
            } else {
                h.holds(x, y.min(h.y), full + ragged)
            };
            (shape && y < down && (y < line || out > side)).then(|| self.strand(x, y))
        });
        if parted {
            f.paint(|x, y| {
                ((x - MID).abs() < 0.6 && y > top - 1.0 && y < brow - 1.0)
                    .then_some(dim(self.c.hair, 0.6))
            });
        }
    }

    fn braids(&self, f: &mut Canvas) {
        let h = self.h;
        let y = h.chin() - 3.0;
        match self.style() {
            HairStyle::Braid => {
                let x = MID + h.wide;
                self.plait(f, (x, y), (x - 2.5, h.chin() + 20.0), 6.0);
            }
            HairStyle::TwoBraids => {
                for side in [-1.0, 1.0] {
                    let x = MID + side * h.wide;
                    self.plait(f, (x, y), (x - side, h.chin() + 16.0), 4.8);
                }
            }
            _ => {}
        }
    }

    fn head_wound(&self, f: &mut Canvas) {
        let (h, ey) = (self.h, self.h.eye());
        match self.hurt(BodyPart::Head) {
            Hurt::None => {}
            Hurt::Dressed => {
                f.each(Some(dim(LINEN_DARK, 0.6)), |x, y| {
                    let at = y - (ey - 7.5) - (x - MID) * 0.1;
                    (at.abs() < 2.4 && h.holds(x, y.min(h.y), 2.6)).then_some(
                        if oval(x, y, (MID - 5.0, ey - 8.0), (2.4, 1.3)) {
                            BLOOD
                        } else if (at - 0.2).abs() < 0.5 {
                            LINEN_DARK
                        } else {
                            LINEN
                        },
                    )
                });
            }
            Hurt::Burn => {
                // Raw skin down one cheek, blistered in the middle.
                let at = (MID - h.wide * 0.58, ey + 5.5);
                let raw = mix(self.c.skin, [198, 52, 40], 0.62);
                f.paint(|x, y| {
                    let edge = 0.5 * ((x * 1.7).sin() + (y * 1.3).cos());
                    let inside = oval(x, y, at, (3.9 + edge, 5.0 + edge)) && h.holds(x, y, 0.0);
                    inside.then_some(raw)
                });
                for (dx, dy) in [(-1.5, -2.0), (0.8, -0.5), (-0.8, 1.8)] {
                    f.dot(at.0 + dx, at.1 + dy, (1, 1), [244, 176, 140]);
                    f.dot(at.0 + dx, at.1 + dy + 1.0, (1, 1), [150, 36, 30]);
                }
            }
            hurt => self.gash(
                f,
                hurt,
                (MID - 7.5, ey - 7.5),
                (MID - h.wide * 0.55, ey + 7.0),
            ),
        }
    }

    fn circlet(&self, f: &mut Canvas) {
        let Some(j) = self.look.kit.jewels.crown.filter(|_| self.helm().is_none()) else {
            return;
        };
        let (dark, mid, light) = worn::metal(j.metal);
        let h = self.h;
        let (rim, wide) = (h.top() + 8.0, h.wide + 1.0);
        f.piece(|x, y| {
            let out = (x - MID) / wide;
            // Five points, the middle one tallest.
            let point = ((out * 2.0).rem_euclid(1.0) - 0.5).abs() * 2.0;
            let high = rim - 5.0 - 6.5 * point * (1.0 - 0.3 * out.abs());
            (out.abs() < 1.0 && y < rim && y > high).then(|| {
                if y > rim - 1.6 {
                    dark
                } else if y > rim - 5.0 && y < rim - 3.8 {
                    light
                } else {
                    shade(mid, h.light(x, y))
                }
            })
        });
        let at = (MID, rim - 3.0);
        if let Some(gem) = j.gem {
            self.stone(f, at, 2.6, gem);
        }
    }

    /// A cut gem with the light on its upper left.
    fn stone(&self, f: &mut Canvas, at: (f32, f32), r: f32, gem: sim::MaterialId) {
        let (dark, mid, light) = worn::metal(gem);
        f.piece(|x, y| {
            oval(x, y, at, (r, r)).then_some(match x - at.0 + y - at.1 {
                d if d < -0.8 => light,
                d if d > 1.4 => dark,
                _ => mid,
            })
        });
    }

    fn amulet(&self, f: &mut Canvas) {
        let Some(j) = self.look.kit.jewels.amulet else {
            return;
        };
        let (dark, mid, light) = worn::metal(j.metal);
        let at = (MID, self.neck + 11.0);
        f.paint(|x, y| {
            let chain = (y - self.neck + 1.0) + (x - MID).abs() * 1.3 - 10.0;
            (chain.abs() < 0.9 && y > self.neck - 1.0 && y < at.1).then_some(
                if (x.floor() as i32 + y.floor() as i32) % 2 == 0 {
                    light
                } else {
                    dark
                },
            )
        });
        f.piece(|x, y| {
            oval(x, y, at, (3.6, 3.6)).then_some(if x - at.0 + y - at.1 < 0.0 {
                light
            } else {
                mid
            })
        });
        if let Some(gem) = j.gem {
            self.stone(f, at, 2.2, gem);
        }
    }

    fn helmet(&self, f: &mut Canvas) {
        let Some((dark, mid, light)) = self.helm() else {
            return;
        };
        let h = self.h;
        let rim = h.eye() - 4.5;
        f.piece(|x, y| {
            (h.holds(x, y.min(h.y), 2.8) && y < rim).then(|| {
                if y > rim - 2.4 {
                    dark
                } else if (x - MID).abs() < 1.0 {
                    light
                } else {
                    shade(mid, h.light(x, y) * 1.1 - 0.05)
                }
            })
        });
        for k in [-0.8f32, -0.4, 0.4, 0.8] {
            f.dot(MID + k * h.wide, rim - 1.8, (1, 1), light);
        }
        f.piece(|x, y| {
            ((x - MID).abs() < 1.3 && y > rim - 2.0 && y < h.eye() + 3.0).then_some(mid)
        });
    }
}
