//! A person drawn from parts: head, hair, beard, ears, torso, arms, legs
//! and tail, placed by folk and by the side of them seen. A [`Stance`] says
//! where the limbs are, so one table of poses serves every folk.

use super::pixel::SPRITE;
use super::{CitizenLook, Facing, Folk, LifeStage, Outfit, Rgb};
use sim::Sex;

const S: i32 = SPRITE as i32;
const CLEAR: [u8; 4] = [0; 4];
/// The row the soles stand on; the outline is the row below.
const SOLE: i32 = 28;

const OUTLINE: Rgb = [24, 20, 26];
const EYE: Rgb = [30, 24, 24];
const BELT: Rgb = [70, 48, 32];
const BUCKLE: Rgb = [200, 170, 80];
const BOOTS: Rgb = [70, 48, 32];
const TROUSERS: Rgb = [64, 60, 70];
const TROUSERS_LIGHT: Rgb = [92, 88, 100];
const IVORY: Rgb = [250, 236, 190];
const ANTLER: Rgb = [214, 179, 132];
const PINK: Rgb = [182, 128, 127];
const METAL: Rgb = [178, 186, 198];
const METAL_DARK: Rgb = [108, 116, 130];
const WOOD: Rgb = [156, 108, 62];
const STEEL: Rgb = [236, 240, 248];
const CRATE: Rgb = [182, 134, 78];
const CRATE_DARK: Rgb = [122, 84, 48];
const CRATE_LIGHT: Rgb = [220, 178, 112];
const LOAF: Rgb = [232, 192, 120];
const CRUST: Rgb = [172, 118, 64];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8)
}

fn dim(a: Rgb, by: f32) -> Rgb {
    a.map(|c| (f32::from(c) * by) as u8)
}

#[derive(Clone, PartialEq)]
pub(super) struct Frame(pub(super) Vec<u8>);

impl Frame {
    pub(super) fn empty() -> Frame {
        Frame(vec![0; SPRITE * SPRITE * 4])
    }

    pub(super) fn get(&self, x: i32, y: i32) -> [u8; 4] {
        if !(0..S).contains(&x) || !(0..S).contains(&y) {
            return CLEAR;
        }
        let i = (y * S + x) as usize * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2], self.0[i + 3]]
    }

    pub(super) fn set(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if (0..S).contains(&x) && (0..S).contains(&y) {
            let i = (y * S + x) as usize * 4;
            self.0[i..i + 4].copy_from_slice(&c);
        }
    }

    /// The box the drawn pixels fill: left, right, top, bottom.
    pub(super) fn bounds(&self) -> (i32, i32, i32, i32) {
        let (mut x0, mut x1, mut y0, mut y1) = (S, -1, S, -1);
        for y in 0..S {
            for x in 0..S {
                if self.get(x, y)[3] != 0 {
                    (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                }
            }
        }
        (x0, x1, y0, y1)
    }
}

/// One piece of a figure, stamped with an outline round it so it stands
/// off what lies behind.
#[derive(Default)]
pub(super) struct Part(Vec<(i32, i32, Rgb)>);

impl Part {
    pub(super) fn put(&mut self, x: i32, y: i32, c: Rgb) {
        self.0.push((x, y, c));
    }

    /// Both corners are inside.
    pub(super) fn rect(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, c: Rgb) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.put(x, y, c);
            }
        }
    }

    /// A rectangle with `top` and `bottom` pixels cut off its corners.
    fn round(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, (top, bottom): (i32, i32), c: Rgb) {
        for y in y0..=y1 {
            let cut = (top - (y - y0)).max(bottom - (y1 - y)).max(0);
            for x in x0 + cut..=x1 - cut {
                self.put(x, y, c);
            }
        }
    }

    pub(super) fn line(&mut self, a: (i32, i32), b: (i32, i32), thick: i32, c: Rgb) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        let wide = (b.0 - a.0).abs() <= (b.1 - a.1).abs();
        for i in 0..=n {
            let x = a.0 + ((b.0 - a.0) * i + n / 2 * (b.0 - a.0).signum()) / n;
            let y = a.1 + ((b.1 - a.1) * i + n / 2 * (b.1 - a.1).signum()) / n;
            for k in 0..thick {
                if wide {
                    self.put(x + k, y, c);
                } else {
                    self.put(x, y + k, c);
                }
            }
        }
    }

    pub(super) fn stamp(&self, f: &mut Frame, outline: Rgb) {
        let mut here = [false; SPRITE * SPRITE];
        for &(x, y, _) in &self.0 {
            if (0..S).contains(&x) && (0..S).contains(&y) {
                here[(y * S + x) as usize] = true;
            }
        }
        for &(x, y, _) in &self.0 {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (x, y) = (x + dx, y + dy);
                if (0..S).contains(&x) && (0..S).contains(&y) && !here[(y * S + x) as usize] {
                    f.set(x, y, rgba(outline));
                }
            }
        }
        self.paint(f);
    }

    /// Paints with no outline: a detail on a part already there.
    pub(super) fn paint(&self, f: &mut Frame) {
        for &(x, y, c) in &self.0 {
            f.set(x, y, rgba(c));
        }
    }
}

pub(super) fn rgba(c: Rgb) -> [u8; 4] {
    [c[0], c[1], c[2], 255]
}

#[derive(Clone, Copy)]
pub(super) struct Colours {
    pub skin: Rgb,
    pub skin_dark: Rgb,
    pub hair: Rgb,
    pub hair_light: Rgb,
    pub tunic: Rgb,
    pub tunic_light: Rgb,
    pub tunic_dark: Rgb,
}

pub(super) fn colours(look: CitizenLook) -> Colours {
    let (skin, hair): (Rgb, Rgb) = match look.folk {
        Folk::Men => ([232, 186, 150], [92, 58, 34]),
        Folk::Dwarf => ([213, 156, 117], [141, 63, 36]),
        Folk::Elf => ([236, 208, 178], [201, 168, 92]),
        Folk::Orc => ([128, 160, 104], [44, 48, 42]),
        Folk::Goblin => ([163, 181, 83], [65, 65, 42]),
        Folk::StagWildblood => ([192, 151, 103], [96, 67, 49]),
        Folk::HareWildblood => ([214, 198, 176], [135, 115, 104]),
        Folk::BoarWildblood => ([169, 148, 130], [71, 58, 49]),
        Folk::HalfElf => ([234, 192, 158], [140, 100, 52]),
    };
    let hair = if look.stage == LifeStage::Elder {
        [168, 164, 166]
    } else {
        hair
    };
    let tunic = match (look.stage, look.outfit) {
        (LifeStage::Baby, _) => [174, 87, 84],
        (LifeStage::Elder, Outfit::Tunic) => [132, 100, 164],
        (LifeStage::Child, Outfit::Tunic) => [80, 159, 121],
        (_, Outfit::Tunic) => [70, 130, 210],
        (_, Outfit::Apron) => [157, 111, 67],
        (_, Outfit::Coat) => [143, 72, 98],
        (_, Outfit::Leather) => [149, 98, 57],
        (_, Outfit::Mail) => [122, 142, 151],
        (_, Outfit::Plate) => [143, 164, 182],
    };
    Colours {
        skin,
        skin_dark: dim(skin, 0.81),
        hair,
        hair_light: mix(hair, [255; 3], 0.27),
        tunic,
        tunic_light: mix(tunic, [255; 3], 0.3),
        tunic_dark: dim(tunic, 0.62),
    }
}

/// The measures of a body, without its outline: head, trunk and legs.
#[derive(Clone, Copy)]
pub(super) struct Build {
    pub hw: i32,
    pub hh: i32,
    pub tw: i32,
    pub th: i32,
    pub lh: i32,
    pub aw: i32,
}

const fn build(hw: i32, hh: i32, tw: i32, th: i32, lh: i32, aw: i32) -> Build {
    Build {
        hw,
        hh,
        tw,
        th,
        lh,
        aw,
    }
}

impl Build {
    /// Men stand 28 rows with their outline; each folk differs from them as
    /// the table in docs/design/12-peoples.md says.
    pub(super) fn of(folk: Folk, stage: LifeStage) -> Build {
        if stage == LifeStage::Child {
            return match folk {
                Folk::Dwarf => build(14, 8, 10, 5, 3, 3),
                Folk::Elf => build(11, 9, 7, 7, 5, 2),
                Folk::HalfElf => build(11, 9, 7, 6, 5, 2),
                Folk::Orc => build(13, 9, 11, 7, 4, 3),
                Folk::Goblin => build(10, 7, 6, 4, 3, 2),
                Folk::HareWildblood => build(12, 8, 8, 6, 4, 2),
                _ => build(12, 9, 8, 6, 4, 2),
            };
        }
        match folk {
            Folk::Men => build(16, 11, 12, 8, 7, 3),
            Folk::Dwarf => build(16, 10, 14, 8, 4, 4),
            Folk::Elf => build(13, 11, 9, 9, 8, 2),
            Folk::HalfElf => build(14, 11, 10, 8, 8, 2),
            Folk::Orc => build(14, 10, 16, 11, 7, 4),
            Folk::Goblin => build(12, 9, 8, 5, 4, 2),
            Folk::StagWildblood => build(15, 10, 12, 8, 7, 3),
            Folk::HareWildblood => build(15, 9, 12, 8, 7, 3),
            Folk::BoarWildblood => build(16, 10, 13, 8, 7, 3),
        }
    }

    pub(super) fn leg_top(self) -> i32 {
        SOLE + 1 - self.lh
    }

    pub(super) fn torso_top(self) -> i32 {
        self.leg_top() - self.th
    }

    pub(super) fn head_top(self) -> i32 {
        self.torso_top() - self.hh
    }

    fn head_x(self) -> (i32, i32) {
        let x = (S - self.hw) / 2;
        (x, x + self.hw - 1)
    }

    pub(super) fn torso_x(self) -> (i32, i32) {
        let x = (S - self.tw) / 2;
        (x, x + self.tw - 1)
    }

    /// The trunk seen from the side.
    fn depth(self) -> i32 {
        (self.tw * 3 / 4).max(6)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Pick,
    Axe,
    Hammer,
    Sword,
    WarHammer,
}

/// A tool in hand: where the hand is from the shoulder, and how the tool
/// points in degrees, zero outward or forward and positive down.
#[derive(Clone, Copy)]
pub(super) struct Held {
    pub tool: Tool,
    pub hand: (i32, i32),
    pub angle: f32,
    pub len: f32,
}

/// Where the limbs are.
#[derive(Clone, Copy, Default)]
pub(super) struct Stance {
    /// Rows the trunk and head have dropped.
    pub bob: i32,
    /// For each leg, how far it is moved along and lifted.
    pub legs: [(i32, i32); 2],
    /// How far each hanging arm has swung.
    pub arms: [i32; 2],
    pub held: Option<Held>,
    pub crate_load: bool,
    /// Eating a loaf, at the mouth when true.
    pub loaf: Option<bool>,
    /// On a chair: the legs short.
    pub sit: bool,
    pub shut: bool,
}

const CHAIR_TOP: Rgb = [168, 126, 82];
const CHAIR_SIDE: Rgb = [128, 92, 58];
const CHAIR_EDGE: Rgb = [58, 40, 28];

/// A look standing at rest.
pub(super) fn citizen_sprite(look: CitizenLook) -> Vec<u8> {
    figure(look, &Stance::default()).0
}

/// One figure of `look`, standing on the tile's foot.
pub(super) fn figure(look: CitizenLook, stance: &Stance) -> Frame {
    if look.stage == LifeStage::Baby {
        return baby(look);
    }
    let mut b = Build::of(look.folk, look.stage);
    // Sitting folds the legs away and lets the rest down.
    if stance.sit {
        b.lh = (b.lh - 3).max(1);
    }
    let mut f = Frame::empty();
    let who = Person {
        look,
        b,
        c: colours(look),
    };
    match look.facing {
        Facing::Front => who.front(&mut f, stance),
        Facing::Back => who.back(&mut f, stance),
        Facing::Side => who.side(&mut f, stance),
    }
    f
}

/// The head alone, seen from the front with its eyes shut: a sleeper's.
pub(super) fn head(look: CitizenLook) -> Frame {
    let who = Person {
        look,
        b: Build::of(look.folk, look.stage),
        c: colours(look),
    };
    let stance = Stance {
        shut: true,
        ..Stance::default()
    };
    let mut f = Frame::empty();
    who.hair_behind(&mut f, 0);
    who.head_front(&mut f, &stance);
    f
}

struct Person {
    look: CitizenLook,
    b: Build,
    c: Colours,
}

impl Person {
    fn female(&self) -> bool {
        self.look.sex == Sex::Female
    }

    fn adult(&self) -> bool {
        self.look.stage >= LifeStage::Adult
    }

    fn bearded(&self) -> bool {
        self.adult() && self.look.folk == Folk::Dwarf
    }

    fn front(&self, f: &mut Frame, s: &Stance) {
        let b = self.b;
        let (x0, x1) = b.torso_x();
        self.tail_front(f, s.bob);
        self.hair_behind(f, s.bob);
        self.legs(f, s, false);
        self.torso(f, s.bob, false);
        let tool_side = 0;
        for side in [0, 1] {
            if s.crate_load || (s.held.is_some() && side == tool_side) {
                continue;
            }
            if s.loaf.is_some() && side == 1 {
                continue;
            }
            self.arm(f, side, s.bob, s.arms[side]);
        }
        self.head_front(f, s);
        if let Some(held) = s.held {
            // Drawn for the eye's left, away from the braid.
            let shoulder = (x0 - 1, b.torso_top() + s.bob + 2);
            self.tool(f, shoulder, held, -1);
        }
        if s.crate_load {
            let top = b.torso_top() + s.bob + b.th / 2 - 1;
            self.crate_arms(f, (x0 - 1, x1 + 1), s.bob, top);
            self.crate_box(f, x0, x1, top);
        }
        if let Some(up) = s.loaf {
            let hand = if up {
                (17, b.torso_top() + s.bob)
            } else {
                (x1, b.torso_top() + s.bob + b.th - 2)
            };
            self.eating_arm(f, (x1 + 1, b.torso_top() + s.bob + 2), hand);
        }
        if s.sit {
            chair(f, x0 - 3, x1 + 3, b.leg_top() - 1);
        }
    }

    fn back(&self, f: &mut Frame, s: &Stance) {
        let b = self.b;
        let (x0, x1) = b.torso_x();
        let shoulder = (x1 + 1, b.torso_top() + s.bob + 2);
        let crate_top = b.torso_top() + s.bob + b.th / 2 - 1;
        // What is held in front is behind the body from here.
        let low = s.held.is_some_and(|h| h.hand.1 > 0);
        if let Some(held) = s.held
            && low
        {
            let beside = Held {
                hand: (2, 3),
                angle: held.angle.min(if held.tool == Tool::WarHammer {
                    65.0
                } else {
                    40.0
                }),
                ..held
            };
            self.tool(f, shoulder, beside, 1);
        }
        if s.crate_load {
            self.crate_box(f, x0 - 2, x1 + 2, crate_top);
        }
        self.legs(f, s, true);
        self.torso(f, s.bob, true);
        for side in [0, 1] {
            if s.crate_load || (s.held.is_some() && side == 1) {
                continue;
            }
            let swing = if s.loaf.is_some() && side == 0 {
                -2
            } else {
                s.arms[side]
            };
            self.arm(f, side, s.bob, swing);
        }
        if s.crate_load {
            self.crate_arms(f, (x0 - 1, x1 + 1), s.bob, crate_top);
        }
        self.tail_back(f, s.bob);
        self.head_back(f, s.bob);
        if let Some(held) = s.held
            && !low
        {
            self.tool(f, shoulder, held, 1);
        }
        if s.sit {
            let top = b.torso_top() + s.bob + b.th / 2;
            let mut back = Part::default();
            back.rect(x0 - 1, x1 + 1, top, top + 1, CHAIR_TOP);
            back.rect(x0 - 1, x0, top, SOLE, CHAIR_SIDE);
            back.rect(x1, x1 + 1, top, SOLE, CHAIR_SIDE);
            back.rect(x0 - 1, x1 + 1, b.leg_top(), b.leg_top() + 1, CHAIR_SIDE);
            back.stamp(f, CHAIR_EDGE);
        }
    }

    fn torso(&self, f: &mut Frame, bob: i32, back: bool) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.torso_x();
        let (top, waist) = (b.torso_top() + bob, b.leg_top() - 1);
        let mid = 16;
        let mut t = Part::default();
        let cut = if self.look.folk == Folk::Orc { 2 } else { 1 };
        t.round(x0, x1, top, waist + 1, (cut, 0), c.tunic);
        t.stamp(f, OUTLINE);
        let mut d = Part::default();
        for y in top + 2..waist {
            d.put(x0, y, c.tunic_dark);
            d.put(x1, y, c.tunic_dark);
        }
        d.rect(x0, x1, waist, waist, BELT);
        d.rect(x0, x1, waist + 1, waist + 1, TROUSERS);
        if back {
            for y in top + 2..waist {
                d.put(mid, y, c.tunic_dark);
            }
            d.rect(x0 + 2, x0 + 3, top + 1, top + 1, c.tunic_light);
            d.rect(x1 - 3, x1 - 2, top + 1, top + 1, c.tunic_light);
        } else {
            d.rect(mid - 2, mid - 1, waist, waist, BUCKLE);
            for (x, y) in [(mid - 3, top), (mid - 2, top + 1), (mid - 1, top + 2)] {
                d.put(x, y, c.tunic_light);
                d.put(2 * mid - 1 - x, y, c.tunic_light);
            }
        }
        d.paint(f);
        if self.adult() {
            self.outfit(f, bob, back);
        }
    }

    fn outfit(&self, f: &mut Frame, bob: i32, back: bool) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.torso_x();
        let (top, waist) = (b.torso_top() + bob, b.leg_top() - 1);
        let mid = 16;
        let mut d = Part::default();
        match self.look.outfit {
            Outfit::Tunic => {}
            Outfit::Apron => {
                let (hide, edge): (Rgb, Rgb) = ([200, 160, 104], [107, 72, 46]);
                if back {
                    for y in top..waist {
                        let dx = (y - top) / 2;
                        d.put(x0 + 2 + dx, y, hide);
                        d.put(x1 - 2 - dx, y, hide);
                    }
                    d.rect(x0, x1, waist - 1, waist - 1, hide);
                    d.rect(mid - 2, mid + 1, waist, waist + 1, edge);
                } else {
                    d.rect(x0 + 2, x1 - 2, top + 2, waist + 2, hide);
                    d.rect(x0 + 2, x0 + 2, top + 2, waist + 2, edge);
                    d.rect(x1 - 2, x1 - 2, top + 2, waist + 2, edge);
                    d.rect(mid - 2, mid + 1, waist - 1, waist - 1, edge);
                    d.put(x0 + 2, top, edge);
                    d.put(x0 + 2, top + 1, edge);
                    d.put(x1 - 2, top, edge);
                    d.put(x1 - 2, top + 1, edge);
                }
            }
            Outfit::Coat => {
                let (light, seam): (Rgb, Rgb) = ([191, 118, 111], [80, 39, 62]);
                let mut skirt = Part::default();
                let hem = (waist + 3).min(SOLE - 1);
                skirt.rect(x0, x1, waist + 1, hem, c.tunic);
                skirt.stamp(f, OUTLINE);
                if back {
                    for y in top + 1..=hem {
                        d.put(mid, y, seam);
                    }
                    d.rect(x0 + 2, x1 - 2, top, top, light);
                } else {
                    for y in top..=hem {
                        d.put(mid - 1, y, seam);
                        d.put(mid - 3, y, light);
                        d.put(mid + 1, y, light);
                    }
                    for y in [top + 2, top + 5] {
                        d.put(mid, y, [227, 190, 125]);
                    }
                }
                d.rect(x0, x1, hem, hem, light);
            }
            Outfit::Leather | Outfit::Mail | Outfit::Plate => {
                let (dark, mid_c, light) = armour_colours(self.look.outfit);
                for y in top..waist {
                    for x in x0..=x1 {
                        let rim = x == x0 || x == x1 || y == waist - 1;
                        let shine = match self.look.outfit {
                            Outfit::Leather => (x == x0 + 2 || x == x1 - 2) && y % 2 == 0,
                            Outfit::Mail => (x + 2 * y) % 4 == 0,
                            Outfit::Plate => y == top || (y == top + 3 && !back),
                            _ => false,
                        };
                        let spine = back && x == mid;
                        d.put(
                            x,
                            y,
                            if rim || spine {
                                dark
                            } else if shine {
                                light
                            } else {
                                mid_c
                            },
                        );
                    }
                }
                if self.look.outfit == Outfit::Plate {
                    let mut p = Part::default();
                    p.rect(x0 - 2, x0 + 1, top, top + 1, mid_c);
                    p.rect(x1 - 1, x1 + 2, top, top + 1, mid_c);
                    p.rect(x0 - 2, x0 + 1, top, top, light);
                    p.rect(x1 - 1, x1 + 2, top, top, light);
                    d.paint(f);
                    p.stamp(f, OUTLINE);
                    return;
                }
            }
        }
        d.paint(f);
    }

    /// The hanging arm on the eye's left (0) or right (1).
    fn arm(&self, f: &mut Frame, side: usize, bob: i32, swing: i32) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.torso_x();
        let (ax0, ax1) = if side == 0 {
            (x0 - b.aw, x0 - 1)
        } else {
            (x1 + 1, x1 + b.aw)
        };
        let top = b.torso_top() + bob + 1;
        let hand = (b.torso_top() + bob + b.th + swing - 1).min(SOLE - 1);
        let mut a = Part::default();
        a.round(ax0, ax1, top, hand, (1, 0), c.tunic);
        for y in top + 2..hand - 1 {
            a.put(if side == 0 { ax1 } else { ax0 }, y, c.tunic_dark);
        }
        a.rect(ax0, ax1, hand - 1, hand, c.skin);
        a.rect(ax0, ax1, hand, hand, c.skin_dark);
        if self.look.outfit == Outfit::Plate && self.adult() {
            let (dark, mid, light) = armour_colours(Outfit::Plate);
            a.rect(ax0, ax1, top + 2, hand - 2, mid);
            a.rect(ax0, ax1, top + 3, top + 3, light);
            a.rect(ax0, ax1, hand - 2, hand - 2, dark);
        }
        a.stamp(f, OUTLINE);
    }

    fn legs(&self, f: &mut Frame, s: &Stance, back: bool) {
        let b = self.b;
        let (x0, x1) = b.torso_x();
        let gap = if b.tw >= 10 { 2 } else { 1 };
        let lw = (b.tw - gap) / 2;
        let boot = if b.lh <= 3 { 1 } else { 2 };
        for (side, (dx, lift)) in s.legs.iter().copied().enumerate() {
            let (a, z) = if side == 0 {
                (x0 + dx, x0 + lw - 1 + dx)
            } else {
                (x1 - lw + 1 + dx, x1 + dx)
            };
            let (top, sole) = (b.leg_top() - 1, SOLE - lift);
            let mut l = Part::default();
            l.rect(a, z, top, sole, TROUSERS);
            l.put((a + z) / 2, top + 1 + b.lh / 2, TROUSERS_LIGHT);
            // Toes show from the front, heels from behind.
            let (ba, bz) = match (side, back) {
                (0, false) => (a - 1, z),
                (_, false) => (a, z + 1),
                _ => (a, z),
            };
            l.rect(ba, bz, sole - boot + 1, sole, BOOTS);
            l.stamp(f, OUTLINE);
        }
    }

    /// Long hair that hangs behind the shoulders, seen from the front.
    fn hair_behind(&self, f: &mut Frame, bob: i32) {
        if !self.female() || matches!(self.look.folk, Folk::Goblin | Folk::Orc) {
            return;
        }
        let b = self.b;
        let (x0, x1) = b.head_x();
        let top = b.head_top() + bob;
        let mut h = Part::default();
        h.round(
            x0 - 1,
            x1 + 1,
            top + b.hh / 2,
            top + b.hh + 3,
            (0, 2),
            dim(self.c.hair, 0.8),
        );
        h.stamp(f, OUTLINE);
    }

    fn eye_row(&self) -> i32 {
        self.b.head_top() + self.b.hh * 6 / 11
    }

    /// Ears, antlers and whatever else stands out from the skull, seen
    /// from front or back.
    fn ears(&self, f: &mut Frame, bob: i32, back: bool) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.head_x();
        let (top, ey) = (b.head_top() + bob, self.eye_row() + bob);
        for right in [false, true] {
            // `k` pixels out from the side of the head.
            let out = |k: i32| if right { x1 + k } else { x0 - k };
            let mut e = Part::default();
            match self.look.folk {
                Folk::Elf | Folk::HalfElf => {
                    let len = if self.look.folk == Folk::Elf { 5 } else { 3 };
                    for k in 0..=len {
                        let y = ey + 1 - k * 4 / 5;
                        e.put(out(k), y, c.skin);
                        if k < len {
                            e.put(out(k), y + 1, c.skin_dark);
                            e.put(out(k), y - 1, c.skin);
                        }
                    }
                }
                Folk::Goblin => {
                    for k in 0..=6 {
                        let tip = ey - 1 - k / 2;
                        let deep = (6 - k + 1) * 2 / 3;
                        for y in tip..=tip + deep {
                            let inner = (1..4).contains(&k) && y > tip && y < tip + deep;
                            e.put(out(k), y, if inner { PINK } else { c.skin });
                        }
                    }
                }
                Folk::StagWildblood => {
                    // A leaf of an ear under the antler.
                    e.rect(
                        out(1).min(out(0)),
                        out(1).max(out(0)),
                        ey - 2,
                        ey - 1,
                        c.skin,
                    );
                    e.put(out(2), ey - 2, c.skin);
                }
                Folk::BoarWildblood => {
                    for (k, dy) in [(0, 0), (0, -1), (1, -1), (1, -2), (1, 0)] {
                        e.put(out(k), top + 2 + dy, c.skin);
                        e.put(out(k - 1), top + 2 + dy, c.skin_dark);
                    }
                }
                Folk::HareWildblood => {}
                _ => {
                    e.rect(
                        out(1).min(out(0)),
                        out(1).max(out(0)),
                        ey,
                        ey + 1,
                        c.skin_dark,
                    );
                }
            }
            e.stamp(f, OUTLINE);
            let mut high = Part::default();
            // A point in from the side of the head.
            let at = |k: i32| if right { x1 - k } else { x0 + k };
            match self.look.folk {
                Folk::StagWildblood => {
                    for (k, dy) in [
                        (3, 0),
                        (3, -1),
                        (2, -1),
                        (2, -2),
                        (1, -2),
                        (1, -3),
                        (0, -3),
                        (-1, -3),
                        (-1, -4),
                        (3, -3),
                        (3, -4),
                    ] {
                        high.put(at(k), top + dy, ANTLER);
                    }
                }
                Folk::HareWildblood => {
                    let (a, z) = (at(2).min(at(4)), at(2).max(at(4)));
                    high.round(a, z, top - 4, top + 2, (1, 0), c.skin);
                    if !back {
                        high.rect(a + 1, a + 1, top - 3, top, PINK);
                    }
                }
                _ => {}
            }
            high.stamp(f, OUTLINE);
        }
    }

    fn skull(&self, f: &mut Frame, bob: i32) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.head_x();
        let top = b.head_top() + bob;
        let bottom = top + b.hh - 1;
        let (high, low) = match self.look.folk {
            Folk::Orc => (3, 1),
            Folk::Goblin => (3, 4),
            Folk::Elf | Folk::HalfElf => (3, 4),
            Folk::BoarWildblood => (3, 2),
            _ => (3, 3),
        };
        let mut h = Part::default();
        h.round(x0, x1, top, bottom, (high, low), c.skin);
        for x in x0 + low + 1..x1 - low {
            h.put(x, bottom, c.skin_dark);
        }
        h.stamp(f, OUTLINE);
    }

    fn head_front(&self, f: &mut Frame, s: &Stance) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.head_x();
        let top = b.head_top() + s.bob;
        let bottom = top + b.hh - 1;
        let ey = self.eye_row() + s.bob;
        self.ears(f, s.bob, false);
        self.skull(f, s.bob);

        let mut h = Part::default();
        match self.look.folk {
            Folk::Goblin => {
                // Bare but for a tuft, or two bunches.
                h.rect(15, 16, top - 1, top + 1, c.hair);
                h.put(17, top - 1, c.hair);
                if self.female() {
                    h.rect(x0 + 1, x0 + 2, top, top + 2, c.hair);
                    h.rect(x1 - 2, x1 - 1, top, top + 2, c.hair);
                }
            }
            Folk::Orc => {
                // A topknot on a shaved head.
                h.rect(14, 17, top - 1, top + 1, c.hair);
                h.rect(15, 16, top - 2, top - 2, c.hair);
                if self.female() {
                    h.rect(x0, x0 + 1, top + 3, bottom + 1, c.hair);
                    h.rect(x1 - 1, x1, top + 3, bottom + 1, c.hair);
                }
                h.rect(x0 + 3, x1 - 3, top, top, c.hair);
            }
            _ => {
                h.round(x0, x1, top, top + 3, (3, 0), c.hair);
                let (down, wide) = if self.female() {
                    (bottom + 1, 2)
                } else {
                    (ey, 1)
                };
                for (a, z) in [(x0, x0 + wide), (x1 - wide, x1)] {
                    h.rect(a, z, top + 3, down, c.hair);
                }
                // A fringe off centre.
                h.rect(x0 + 2, x0 + b.hw / 2 - 1, top + 4, top + 4, c.hair);
                for x in [x0 + 4, x0 + 5, x1 - 5] {
                    h.put(x, top + 1, c.hair_light);
                }
                h.put(x0 + 3, top + 2, c.hair_light);
            }
        }
        if matches!(self.look.folk, Folk::Goblin | Folk::Orc) {
            h.stamp(f, OUTLINE);
        } else {
            h.paint(f);
        }

        let mut face = Part::default();
        let inset = if b.hw >= 15 { 3 } else { 2 };
        for x in [x0 + inset, x1 - inset] {
            if s.shut {
                face.rect(x, x + 1, ey + 1, ey + 1, EYE);
            } else {
                face.rect(x, x, ey, ey + 1, EYE);
            }
        }
        match self.look.folk {
            Folk::Orc => {
                // A heavy brow, a wide mouth and a tusk at each end of it.
                face.rect(x0 + 2, x1 - 2, ey - 1, ey - 1, c.skin_dark);
                face.rect(13, 18, bottom - 1, bottom - 1, [48, 56, 38]);
                for x in [12, 19] {
                    face.rect(x, x, bottom - 3, bottom - 1, IVORY);
                }
            }
            Folk::Goblin => {
                face.rect(15, 16, ey + 1, ey + 2, c.skin_dark);
                face.rect(13, 18, bottom - 1, bottom - 1, [60, 70, 30]);
                face.put(14, bottom - 1, IVORY);
            }
            Folk::Dwarf => face.rect(15, 16, ey, ey + 2, c.skin_dark),
            Folk::StagWildblood => face.rect(15, 16, bottom - 2, bottom - 1, BELT),
            Folk::HareWildblood => {
                face.rect(15, 16, ey + 2, ey + 2, PINK);
                face.put(16, ey + 3, c.hair);
                face.rect(15, 16, bottom - 1, bottom - 1, IVORY);
            }
            Folk::BoarWildblood => {}
            _ => face.rect(15, 16, ey + 2, ey + 2, c.skin_dark),
        }
        face.paint(f);

        if self.look.folk == Folk::BoarWildblood {
            let mut snout = Part::default();
            snout.round(13, 18, ey + 1, ey + 3, (1, 1), PINK);
            snout.put(14, ey + 2, OUTLINE);
            snout.put(17, ey + 2, OUTLINE);
            snout.stamp(f, OUTLINE);
            if self.adult() {
                let mut t = Part::default();
                for x in [12, 19] {
                    t.rect(x, x, ey + 2, ey + 3, IVORY);
                }
                t.paint(f);
            }
        }
        if self.bearded() {
            let dark = dim(c.hair, 0.75);
            let mut beard = Part::default();
            let start = ey + 3;
            if self.female() {
                for (a, z) in [(x0, x0 + 2), (x1 - 2, x1)] {
                    beard.rect(a, z, start, bottom + 3, c.hair);
                    beard.rect(a + 1, a + 1, bottom + 4, bottom + 5, c.hair);
                }
            } else {
                beard.round(x0 - 1, x1 + 1, start, bottom + 5, (0, 5), c.hair);
                for x in (x0 + 1..x1).step_by(3) {
                    beard.rect(x, x, start + 2, bottom + 2, dark);
                }
            }
            beard.stamp(f, OUTLINE);
            let mut lip = Part::default();
            lip.rect(13, 18, start, start, c.hair_light);
            lip.rect(15, 16, start + 1, start + 1, [120, 60, 60]);
            lip.paint(f);
        } else if self.female() && !matches!(self.look.folk, Folk::Goblin | Folk::Orc) {
            // A braid over the shoulder, tied with a yellow band.
            let mut braid = Part::default();
            for y in bottom - 1..=bottom + 6 {
                let x = x1 - 1 - (y - bottom + 1).min(2) / 2;
                let band = y == bottom + 5;
                braid.put(x, y, if band { [215, 178, 92] } else { c.hair });
                braid.put(x + 1, y, if y % 2 == 0 { c.hair_light } else { c.hair });
            }
            braid.stamp(f, OUTLINE);
        }
        if self.adult() && self.look.outfit == Outfit::Plate {
            self.helmet(f, s.bob, false);
        }
    }

    fn helmet(&self, f: &mut Frame, bob: i32, back: bool) {
        let b = self.b;
        let (x0, x1) = b.head_x();
        let top = b.head_top() + bob;
        let (dark, mid, light) = armour_colours(Outfit::Plate);
        let mut h = Part::default();
        let low = if back { top + 6 } else { top + 4 };
        h.round(x0, x1, top, low, (3, 0), mid);
        h.rect(x0, x1, low, low, dark);
        h.rect(15, 16, top, low - 1, light);
        h.stamp(f, OUTLINE);
    }

    fn head_back(&self, f: &mut Frame, bob: i32) {
        let (b, c) = (self.b, self.c);
        let (x0, x1) = b.head_x();
        let top = b.head_top() + bob;
        let bottom = top + b.hh - 1;
        let ey = self.eye_row() + bob;
        if self.bearded() {
            // The beard's edges show past the jaw.
            let mut beard = Part::default();
            beard.rect(x0 - 1, x0, ey + 2, bottom + 2, c.hair);
            beard.rect(x1, x1 + 1, ey + 2, bottom + 2, c.hair);
            beard.stamp(f, OUTLINE);
        }
        self.ears(f, bob, true);
        self.skull(f, bob);
        let mut h = Part::default();
        match self.look.folk {
            Folk::Goblin => {
                h.rect(15, 16, top - 1, top + 3, c.hair);
                h.put(17, top - 1, c.hair);
                if self.female() {
                    h.rect(x0 + 1, x0 + 2, top, top + 3, c.hair);
                    h.rect(x1 - 2, x1 - 1, top, top + 3, c.hair);
                }
                h.stamp(f, OUTLINE);
                let mut nape = Part::default();
                nape.rect(15, 16, top + 5, bottom - 1, c.skin_dark);
                nape.paint(f);
            }
            Folk::Orc => {
                let tail = if self.female() { bottom + 4 } else { ey };
                h.rect(14, 17, top - 1, top + 2, c.hair);
                h.rect(15, 16, top - 2, tail, c.hair);
                h.stamp(f, OUTLINE);
                let mut nape = Part::default();
                nape.rect(x0 + 3, x0 + 4, bottom - 2, bottom - 2, c.skin_dark);
                nape.rect(x1 - 4, x1 - 3, bottom - 2, bottom - 2, c.skin_dark);
                nape.paint(f);
            }
            _ => {
                let down = if self.female() {
                    bottom - 1
                } else {
                    bottom - 2
                };
                h.round(x0, x1, top, down, (3, 1), c.hair);
                for x in [x0 + 4, x0 + 5, x1 - 5] {
                    h.put(x, top + 1, c.hair_light);
                }
                for y in top + 2..down - 1 {
                    h.put(15 + (y - top) / 4, y, dim(c.hair, 0.72));
                }
                h.paint(f);
                if self.female() {
                    let mut braid = Part::default();
                    for y in bottom - 1..=bottom + 6 {
                        let (a, z) = if y > bottom + 4 { (15, 16) } else { (14, 17) };
                        for x in a..=z {
                            let knot = (x + y) % 3 == 0;
                            braid.put(x, y, if knot { c.hair_light } else { c.hair });
                        }
                    }
                    braid.rect(15, 16, bottom + 5, bottom + 5, [215, 178, 92]);
                    braid.stamp(f, OUTLINE);
                }
            }
        }
        if self.adult() && self.look.outfit == Outfit::Plate {
            self.helmet(f, bob, true);
        }
    }

    /// The tail's tip shows past the hip.
    fn tail_front(&self, f: &mut Frame, bob: i32) {
        let b = self.b;
        let (_, x1) = b.torso_x();
        let y = b.leg_top() + bob;
        let mut t = Part::default();
        match self.look.folk {
            Folk::StagWildblood => {
                t.round(x1, x1 + 3, y - 1, y + 3, (1, 1), [236, 226, 204]);
                t.rect(x1 + 1, x1 + 3, y - 1, y - 1, self.c.hair);
            }
            Folk::HareWildblood => t.round(x1, x1 + 4, y - 1, y + 3, (2, 2), [244, 240, 232]),
            Folk::BoarWildblood => {
                for (dx, dy) in [
                    (0, 1),
                    (1, 1),
                    (2, 1),
                    (3, 0),
                    (4, -1),
                    (3, -2),
                    (2, -1),
                    (5, -2),
                ] {
                    t.put(x1 + dx, y + dy, PINK);
                }
            }
            _ => return,
        }
        t.stamp(f, OUTLINE);
    }

    fn tail_back(&self, f: &mut Frame, bob: i32) {
        let b = self.b;
        let y = b.leg_top() + bob - 2;
        let mut t = Part::default();
        match self.look.folk {
            Folk::StagWildblood => {
                t.round(14, 17, y - 1, y + 4, (1, 1), [236, 226, 204]);
                t.rect(15, 16, y - 1, y + 2, self.c.hair);
            }
            Folk::HareWildblood => t.round(13, 18, y, y + 5, (2, 2), [244, 240, 232]),
            Folk::BoarWildblood => {
                for (x, dy) in [
                    (15, 0),
                    (16, 1),
                    (17, 2),
                    (18, 3),
                    (17, 4),
                    (16, 4),
                    (15, 3),
                ] {
                    t.put(x, y + dy, PINK);
                }
            }
            _ => return,
        }
        t.stamp(f, OUTLINE);
    }

    /// An arm from the shoulder to a tool, the tool pointing `way` (1 to
    /// the eye's right, -1 to its left).
    fn tool(&self, f: &mut Frame, shoulder: (i32, i32), held: Held, way: i32) {
        let c = self.c;
        let hand = (
            shoulder.0 + way * held.hand.0,
            (shoulder.1 + held.hand.1).min(SOLE - 3),
        );
        let angle = if way < 0 {
            180.0 - held.angle
        } else {
            held.angle
        };
        let at = |from: (i32, i32), angle: f32, len: f32| {
            let a = angle.to_radians();
            (
                from.0 + (a.cos() * len).round() as i32,
                from.1 + (a.sin() * len).round() as i32,
            )
        };
        let across = at((0, 0), angle + 90.0 * way as f32, 1.0);
        let elbow = (
            (shoulder.0 + hand.0) / 2 + way,
            (shoulder.1 + hand.1) / 2 + 1,
        );
        let mut arm = Part::default();
        arm.line(shoulder, elbow, 2, c.tunic);
        arm.line(elbow, hand, 2, c.tunic);
        arm.put(elbow.0, elbow.1, c.tunic_dark);
        arm.rect(hand.0, hand.0 + 1, hand.1, hand.1, c.skin);
        arm.rect(hand.0, hand.0 + 1, hand.1 + 1, hand.1 + 1, c.skin_dark);

        let tip = at(hand, angle, held.len);
        let mut head = Part::default();
        let mut haft = Part::default();
        match held.tool {
            Tool::Sword => {
                let guard = at(hand, angle, 2.0);
                haft.line(hand, guard, 1, WOOD);
                let root = at(hand, angle, 3.0);
                head.line(root, tip, 1, METAL);
                head.line(
                    (root.0 + across.0, root.1 + across.1),
                    (tip.0 + across.0, tip.1 + across.1),
                    1,
                    METAL_DARK,
                );
                for k in [-1, 1] {
                    head.put(guard.0 + across.0 * k, guard.1 + across.1 * k, CRATE_LIGHT);
                }
            }
            Tool::WarHammer => {
                haft.line(hand, tip, 1, WOOD);
                // Every pixel the turned block covers, so that it has no
                // holes at a slant: a beak behind and a wide face in front.
                let (sin, cos) = angle.to_radians().sin_cos();
                for dy in -5..=5 {
                    for dx in -5..=5 {
                        let (x, y) = (dx as f32, dy as f32);
                        let out = x * cos + y * sin;
                        let fore = (y * cos - x * sin) * way as f32;
                        let high = if fore < -2.5 { 0.6 } else { 1.5 };
                        if (-3.5..=3.5).contains(&fore) && (out - 1.0).abs() <= high {
                            let shade = match fore {
                                2.5.. => STEEL,
                                _ if out < 0.5 => METAL_DARK,
                                _ => METAL,
                            };
                            head.put(tip.0 + dx, tip.1 + dy, shade);
                        }
                    }
                }
            }
            Tool::Pick => {
                haft.line(hand, tip, 1, WOOD);
                for k in -3..=3 {
                    let (x, y) = (tip.0 + across.0 * k, tip.1 + across.1 * k);
                    head.put(x, y, if k.abs() == 3 { METAL_DARK } else { METAL });
                }
            }
            Tool::Axe => {
                haft.line(hand, tip, 1, WOOD);
                let back = at(tip, angle, -1.0);
                let fore = at(tip, angle, 1.0);
                head.put(tip.0 - across.0, tip.1 - across.1, METAL_DARK);
                for k in 0..=2 {
                    for p in [tip, back, fore] {
                        head.put(p.0 + across.0 * k, p.1 + across.1 * k, METAL);
                    }
                }
                for p in [tip, back, fore] {
                    head.put(p.0 + across.0 * 3, p.1 + across.1 * 3, STEEL);
                }
            }
            Tool::Hammer => {
                haft.line(hand, tip, 1, WOOD);
                for k in -2..=2 {
                    for j in 0..=2 {
                        let p = at(tip, angle, j as f32);
                        head.put(
                            p.0 + across.0 * k,
                            p.1 + across.1 * k,
                            if j == 2 { METAL_DARK } else { METAL },
                        );
                    }
                }
            }
        }
        haft.stamp(f, OUTLINE);
        arm.stamp(f, c.tunic_dark);
        head.stamp(f, OUTLINE);
    }

    fn crate_box(&self, f: &mut Frame, x0: i32, x1: i32, top: i32) {
        let bottom = (top + 5).min(SOLE - 1);
        let mut k = Part::default();
        k.rect(x0, x1, top, bottom, CRATE);
        k.rect(x0, x1, top, top, CRATE_LIGHT);
        k.rect(x0, x1, bottom - 1, bottom, CRATE_DARK);
        for x in [x0, 16, x1] {
            k.rect(x, x, top + 1, bottom, CRATE_DARK);
        }
        k.stamp(f, OUTLINE);
    }

    /// Both arms out to a crate, from the shoulder columns given.
    fn crate_arms(&self, f: &mut Frame, (left, right): (i32, i32), bob: i32, top: i32) {
        let y = self.b.torso_top() + bob + 1;
        for (x, dir) in [(left, 1), (right, -1)] {
            let mut a = Part::default();
            a.line((x - dir, y), (x - dir, top + 2), 2, self.c.tunic);
            a.rect(
                x.min(x + dir * 2),
                x.max(x + dir * 2),
                top + 3,
                top + 4,
                self.c.skin,
            );
            a.stamp(f, OUTLINE);
        }
    }

    fn eating_arm(&self, f: &mut Frame, shoulder: (i32, i32), hand: (i32, i32)) {
        let mut arm = Part::default();
        arm.line(shoulder, (hand.0 + 1, hand.1), 2, self.c.tunic);
        arm.rect(hand.0, hand.0 + 1, hand.1, hand.1 + 1, self.c.skin);
        arm.stamp(f, OUTLINE);
        let mut loaf = Part::default();
        loaf.rect(hand.0 - 1, hand.0 + 2, hand.1 - 2, hand.1 - 2, LOAF);
        loaf.rect(hand.0 - 1, hand.0 + 2, hand.1 - 1, hand.1 - 1, CRUST);
        loaf.stamp(f, OUTLINE);
    }

    /// Facing the eye's right.
    fn side(&self, f: &mut Frame, s: &Stance) {
        let (b, c) = (self.b, self.c);
        let deep = b.depth();
        let x0 = 16 - deep / 2 - 1;
        let x1 = x0 + deep - 1;
        let (top, waist) = (b.torso_top() + s.bob, b.leg_top() - 1);
        let mid = (x0 + x1) / 2;
        let shoulder = (mid - 1, top + 2);
        let hand_row = (top + b.th - 1).min(SOLE - 2);
        let hanging = |swing: i32| (mid + swing * 2, hand_row - swing.abs());

        self.tail_side(f, x0, s.bob);
        // The far arm, only its end showing past the trunk.
        if s.held.is_none() && s.loaf.is_none() {
            let hand = hanging(s.arms[0]);
            let mut a = Part::default();
            a.line(shoulder, hand, 2, c.tunic_dark);
            a.rect(hand.0, hand.0 + 1, hand.1, hand.1 + 1, c.skin_dark);
            a.stamp(f, OUTLINE);
        }
        // The far leg first, darker.
        let lw = (deep * 3 / 5).max(3);
        let boot = if b.lh <= 3 { 1 } else { 2 };
        for (leg, trousers, boots) in [
            (0, dim(TROUSERS, 0.72), dim(BOOTS, 0.72)),
            (1, TROUSERS, BOOTS),
        ] {
            let (dx, lift) = s.legs[leg];
            let lift = lift.min(b.lh - 2).max(0);
            let at = if leg == 0 { x1 - lw + 1 } else { x0 };
            let mut l = Part::default();
            let sole = SOLE - lift;
            if s.sit {
                // Thigh forward along the seat, shin down from the knee.
                l.rect(at, x1 + 4, b.leg_top() - 1, b.leg_top() + 1, trousers);
                l.rect(x1 + 2, x1 + 4, b.leg_top(), SOLE, trousers);
                l.rect(x1 + 2, x1 + 6, SOLE, SOLE, boots);
            } else {
                for y in waist..=sole {
                    // Angled from the hip to the foot.
                    let lean = dx * (y - waist) / (sole - waist).max(1);
                    l.rect(at + lean, at + lw - 1 + lean, y, y, trousers);
                }
                // The foot points where they face.
                l.rect(at + dx, at + lw + 1 + dx, sole - boot + 1, sole, boots);
            }
            l.stamp(f, OUTLINE);
        }
        let mut t = Part::default();
        let chest = i32::from(matches!(self.look.folk, Folk::Orc | Folk::Dwarf));
        t.round(x0, x1 + chest, top, waist + 1, (2, 0), c.tunic);
        t.stamp(f, OUTLINE);
        let mut d = Part::default();
        d.rect(x0, x1 + chest, waist, waist, BELT);
        d.rect(x0, x1 + chest, waist + 1, waist + 1, TROUSERS);
        d.rect(x0, x0, top + 2, waist - 1, c.tunic_dark);
        d.rect(x1, x1, top + 1, top + 2, c.tunic_light);
        d.paint(f);
        if self.adult() {
            self.outfit_side(f, x0, x1 + chest, top, waist);
        }
        if s.crate_load {
            let ctop = top + b.th / 2 - 1;
            let bottom = (ctop + 5).min(SOLE - 1);
            let mut a = Part::default();
            a.line(shoulder, (x1, ctop + 3), 2, c.tunic);
            a.stamp(f, OUTLINE);
            let mut k = Part::default();
            k.rect(x1 + 1, x1 + 7, ctop, bottom, CRATE);
            k.rect(x1 + 1, x1 + 7, ctop, ctop, CRATE_LIGHT);
            k.rect(x1 + 1, x1 + 7, bottom - 1, bottom, CRATE_DARK);
            k.rect(x1 + 4, x1 + 4, ctop + 1, bottom, CRATE_DARK);
            k.stamp(f, OUTLINE);
            let mut hand = Part::default();
            hand.rect(x1, x1 + 2, ctop + 3, ctop + 4, c.skin);
            hand.stamp(f, OUTLINE);
        }
        self.head_side(f, s);
        if let Some(held) = s.held {
            self.tool(f, shoulder, held, 1);
        } else if let Some(up) = s.loaf {
            let hand = if up {
                (x1 + 4, top)
            } else {
                (x1 + 3, hand_row - 1)
            };
            self.eating_arm(f, shoulder, hand);
        } else if !s.crate_load {
            let hand = hanging(s.arms[1]);
            let mut a = Part::default();
            let thick = b.aw.clamp(2, 3);
            a.line(shoulder, hand, thick, c.tunic);
            a.rect(hand.0, hand.0 + thick - 1, hand.1, hand.1 + 1, c.skin);
            a.stamp(f, c.tunic_dark);
        }
        if s.sit {
            let seat = b.leg_top() + 1;
            let mut chair = Part::default();
            chair.rect(x0 - 3, x0 - 2, top + b.th / 2, SOLE, CHAIR_SIDE);
            chair.rect(x0 - 1, x1 + 1, seat + 1, seat + 1, CHAIR_TOP);
            chair.rect(x0, x0 + 1, seat + 2, SOLE, CHAIR_SIDE);
            chair.stamp(f, CHAIR_EDGE);
        }
    }

    fn outfit_side(&self, f: &mut Frame, x0: i32, x1: i32, top: i32, waist: i32) {
        let c = self.c;
        let mut d = Part::default();
        match self.look.outfit {
            Outfit::Tunic => {}
            Outfit::Apron => {
                let mut a = Part::default();
                a.rect(x1, x1 + 1, top + 2, waist + 2, [200, 160, 104]);
                a.stamp(f, OUTLINE);
                d.rect(x0, x1, waist - 1, waist - 1, [107, 72, 46]);
            }
            Outfit::Coat => {
                let mut skirt = Part::default();
                let hem = (waist + 3).min(SOLE - 1);
                skirt.rect(x0 - 1, x1, waist + 1, hem, c.tunic);
                skirt.stamp(f, OUTLINE);
                d.rect(x0 - 1, x1, hem, hem, [191, 118, 111]);
                d.rect(x1, x1, top, hem, [191, 118, 111]);
            }
            Outfit::Leather | Outfit::Mail | Outfit::Plate => {
                let (dark, mid, light) = armour_colours(self.look.outfit);
                d.rect(x0, x1, top + 1, waist - 1, mid);
                d.rect(x0, x0, top + 1, waist - 1, dark);
                d.rect(x0, x1, waist - 1, waist - 1, dark);
                match self.look.outfit {
                    Outfit::Mail => {
                        for y in top + 1..waist - 1 {
                            for x in x0..=x1 {
                                if (x + 2 * y) % 4 == 0 {
                                    d.put(x, y, light);
                                }
                            }
                        }
                    }
                    _ => d.rect(x0 + 1, x1, top + 1, top + 1, light),
                }
            }
        }
        d.paint(f);
    }

    fn tail_side(&self, f: &mut Frame, x0: i32, bob: i32) {
        let y = self.b.leg_top() + bob - 2;
        let mut t = Part::default();
        match self.look.folk {
            Folk::StagWildblood => {
                t.round(x0 - 4, x0, y - 1, y + 3, (1, 1), [236, 226, 204]);
                t.rect(x0 - 3, x0, y - 1, y, self.c.hair);
            }
            Folk::HareWildblood => t.round(x0 - 5, x0, y, y + 4, (2, 2), [244, 240, 232]),
            Folk::BoarWildblood => {
                for (dx, dy) in [
                    (0, 1),
                    (-1, 1),
                    (-2, 1),
                    (-3, 0),
                    (-4, -1),
                    (-3, -2),
                    (-2, -1),
                    (-5, -2),
                ] {
                    t.put(x0 + dx, y + dy, PINK);
                }
            }
            _ => return,
        }
        t.stamp(f, OUTLINE);
    }

    fn head_side(&self, f: &mut Frame, s: &Stance) {
        let (b, c) = (self.b, self.c);
        let w = (b.hw - 3).max(10);
        let x0 = 16 - w / 2 - 1;
        let x1 = x0 + w - 1;
        let top = b.head_top() + s.bob;
        let bottom = top + b.hh - 1;
        let ey = self.eye_row() + s.bob;
        let folk = self.look.folk;
        let hairy = !matches!(folk, Folk::Goblin | Folk::Orc);

        if self.female() && hairy {
            let mut long = Part::default();
            long.round(x0 - 1, x0 + 3, top + 3, bottom + 5, (0, 2), c.hair);
            long.stamp(f, OUTLINE);
        }
        // The far antler or ear, behind the skull.
        if folk == Folk::HareWildblood {
            self.crown_side(f, x0 + w / 2 + 2, top, ANTLER, true);
        }

        let mut h = Part::default();
        let chin = match folk {
            Folk::Orc => 1,
            Folk::Elf | Folk::HalfElf => 3,
            _ => 2,
        };
        h.round(x0, x1, top, bottom, (3, chin), c.skin);
        // The profile: nose, snout or jaw standing out in front.
        match folk {
            Folk::Goblin => {
                h.rect(x1 + 1, x1 + 2, ey + 1, ey + 1, c.skin);
            }
            Folk::Dwarf => h.rect(x1 + 1, x1 + 2, ey, ey + 2, c.skin),
            Folk::Orc => h.rect(x1 - 2, x1 + 1, bottom - 2, bottom, c.skin),
            Folk::BoarWildblood => h.rect(x1 + 1, x1 + 3, ey + 1, ey + 3, PINK),
            Folk::HareWildblood => h.rect(x1 + 1, x1 + 1, ey + 1, ey + 2, c.skin),
            Folk::StagWildblood => h.rect(x1 + 1, x1 + 2, ey + 2, bottom - 1, c.skin),
            _ => h.rect(x1 + 1, x1 + 1, ey + 1, ey + 2, c.skin),
        }
        h.stamp(f, OUTLINE);

        let mut hair = Part::default();
        match folk {
            Folk::Goblin => {
                hair.rect(x0 + 1, x0 + 3, top - 1, top + 1, c.hair);
                if self.female() {
                    hair.rect(x0 - 1, x0, top + 1, top + 5, c.hair);
                }
                hair.stamp(f, OUTLINE);
            }
            Folk::Orc => {
                let down = if self.female() { bottom + 3 } else { top + 2 };
                hair.rect(x0 + 1, x0 + 4, top - 1, top + 1, c.hair);
                hair.rect(x0 + 1, x0 + 2, top - 2, top - 2, c.hair);
                hair.rect(x0 - 1, x0, top, down, c.hair);
                hair.stamp(f, OUTLINE);
                let mut brow = Part::default();
                brow.rect(x1 - 4, x1, ey - 1, ey - 1, c.skin_dark);
                brow.paint(f);
            }
            _ => {
                hair.round(x0, x1 - 1, top, top + 3, (3, 0), c.hair);
                let down = if self.female() { bottom } else { bottom - 3 };
                hair.round(x0, x0 + w * 2 / 5, top + 3, down, (0, 2), c.hair);
                hair.rect(x1 - 3, x1 - 1, top + 4, top + 4, c.hair);
                hair.put(x0 + 4, top + 1, c.hair_light);
                hair.put(x0 + 5, top + 1, c.hair_light);
                hair.paint(f);
            }
        }

        let mut face = Part::default();
        if s.shut {
            face.rect(x1 - 3, x1 - 2, ey + 1, ey + 1, EYE);
        } else {
            face.rect(x1 - 2, x1 - 2, ey, ey + 1, EYE);
        }
        match folk {
            Folk::Orc => face.rect(x1 - 3, x1 + 1, bottom - 2, bottom - 2, [48, 56, 38]),
            Folk::Goblin => face.rect(x1 - 3, x1, bottom - 2, bottom - 2, [60, 70, 30]),
            Folk::BoarWildblood => face.put(x1 + 3, ey + 2, OUTLINE),
            Folk::HareWildblood => face.put(x1 + 1, ey + 1, PINK),
            Folk::StagWildblood => face.rect(x1 + 2, x1 + 2, ey + 2, ey + 3, BELT),
            _ => {}
        }
        // A goblin's eye is large and pale.
        if folk == Folk::Goblin && !s.shut {
            face.rect(x1 - 3, x1 - 3, ey, ey + 1, IVORY);
        }
        face.paint(f);
        if self.adult() && matches!(folk, Folk::Orc | Folk::BoarWildblood) {
            let mut t = Part::default();
            t.rect(x1, x1, bottom - 4, bottom - 2, IVORY);
            t.stamp(f, OUTLINE);
        }

        // The near ear, over the hair and well back from the eye.
        let ex = x0 + w / 3;
        let mut ear = Part::default();
        match folk {
            Folk::Elf | Folk::HalfElf => {
                // Thin past the root, so it reads as an ear and not a wing.
                let len = if folk == Folk::Elf { 6 } else { 4 };
                for k in 0..=len {
                    let y = ey + 1 - k * 4 / 5;
                    ear.put(ex - k, y, c.skin);
                    if k < 2 {
                        ear.put(ex - k, y - 1, c.skin);
                        ear.put(ex - k + 1, y, c.skin);
                    }
                }
                ear.stamp(f, c.skin_dark);
            }
            Folk::Goblin => {
                for k in 0..=6 {
                    let tip = ey - 1 - k * 2 / 3;
                    for y in tip..=tip + (6 - k + 1) / 3 {
                        let inner = (2..5).contains(&k) && y == tip + 1;
                        ear.put(ex - k, y, if inner { PINK } else { c.skin });
                    }
                }
                ear.stamp(f, OUTLINE);
            }
            Folk::BoarWildblood => {
                for (dx, dy) in [(0, 0), (1, 0), (0, -1), (1, -1), (0, -2), (-1, -2)] {
                    ear.put(ex + dx, top + 2 + dy, c.skin_dark);
                }
                ear.stamp(f, OUTLINE);
            }
            Folk::HareWildblood => {}
            // A round ear sits flat on the head: no line round it.
            _ => {
                ear.rect(ex, ex + 1, ey, ey + 1, c.skin);
                ear.put(ex + 1, ey + 2, c.skin_dark);
                ear.put(ex - 1, ey, c.skin_dark);
                ear.paint(f);
            }
        }
        self.crown_side(f, x0 + w / 2 - 2, top, ANTLER, false);

        if self.bearded() {
            let mut beard = Part::default();
            let start = ey + 3;
            let long = if self.female() { 3 } else { 6 };
            beard.round(x1 - 5, x1 + 3, start, bottom + long, (0, 4), c.hair);
            beard.rect(x1 - 7, x1 - 5, ey + 2, bottom, c.hair);
            beard.stamp(f, OUTLINE);
            let mut lip = Part::default();
            lip.rect(x1 - 2, x1 + 2, start, start, c.hair_light);
            lip.paint(f);
        }
        if self.adult() && self.look.outfit == Outfit::Plate {
            let (dark, mid, light) = armour_colours(Outfit::Plate);
            let mut helm = Part::default();
            helm.round(x0, x1, top, top + 4, (3, 0), mid);
            helm.rect(x0, x0 + 3, top + 5, top + 6, mid);
            helm.rect(x0, x1, top + 4, top + 4, dark);
            helm.rect(x0 + 3, x1 - 2, top, top, light);
            helm.stamp(f, OUTLINE);
        }
    }

    /// An antler or a hare's ear seen side on, rooted at `x`.
    fn crown_side(&self, f: &mut Frame, x: i32, top: i32, antler: Rgb, far: bool) {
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
                    p.put(x + dx, top + dy, antler);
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
                    p.rect(x - 2, x - 2, top - 2, top - 1, PINK);
                }
            }
            _ => return,
        }
        p.stamp(f, OUTLINE);
    }
}

fn armour_colours(outfit: Outfit) -> (Rgb, Rgb, Rgb) {
    match outfit {
        Outfit::Leather => ([96, 58, 39], [142, 87, 49], [218, 158, 90]),
        Outfit::Mail => ([67, 82, 91], [111, 133, 143], [186, 205, 205]),
        _ => ([79, 96, 121], [153, 174, 195], [225, 236, 236]),
    }
}

/// The front of a chair drawn over a sitter: a plank across the thighs with
/// a leg at each end.
fn chair(f: &mut Frame, x0: i32, x1: i32, top: i32) {
    let mut chair = Part::default();
    chair.rect(x0, x1, top, top, CHAIR_TOP);
    chair.rect(x0, x1, top + 1, top + 1, CHAIR_SIDE);
    chair.rect(x0, x0 + 1, top + 2, SOLE, CHAIR_SIDE);
    chair.rect(x1 - 1, x1, top + 2, SOLE, CHAIR_SIDE);
    chair.stamp(f, CHAIR_EDGE);
}

const BABY: [&str; 9] = [
    "....hhhh....",
    "..hhssssh...",
    ".hsssssssh..",
    ".sSessseSs..",
    "..sssssss...",
    ".tttttttttt.",
    "tttTTTTTTttt",
    ".tddddddddt.",
    "..dddddddd..",
];

/// A swaddled baby: its face to the front, the back of its head from
/// behind, and half a face from the side.
fn baby(look: CitizenLook) -> Frame {
    let c = colours(look);
    let mut part = Part::default();
    for (y, row) in BABY.iter().enumerate() {
        for (x, k) in row.chars().enumerate() {
            let face = y < 5;
            let shown = match look.facing {
                Facing::Front => true,
                Facing::Back => false,
                Facing::Side => x >= 6,
            };
            let colour = match k {
                'h' => c.hair,
                's' | 'S' | 'e' if face && !shown => c.hair,
                's' => c.skin,
                'S' => c.skin_dark,
                'e' => EYE,
                't' => c.tunic,
                'T' => c.tunic_light,
                'd' => c.tunic_dark,
                _ => continue,
            };
            part.put(10 + x as i32, 12 + y as i32, colour);
        }
    }
    let mut ears = Part::default();
    if matches!(look.folk, Folk::Elf | Folk::HalfElf | Folk::Goblin) {
        for (x, y) in [(10, 14), (9, 13), (21, 14), (22, 13)] {
            ears.put(x, y, c.skin);
        }
    }
    if look.folk == Folk::HareWildblood {
        ears.rect(12, 13, 9, 13, c.skin);
        ears.rect(18, 19, 9, 13, c.skin);
    }
    if look.folk == Folk::StagWildblood {
        for (x, y) in [(12, 11), (11, 10), (19, 11), (20, 10)] {
            ears.put(x, y, ANTLER);
        }
    }
    let mut f = Frame::empty();
    ears.stamp(&mut f, OUTLINE);
    part.stamp(&mut f, OUTLINE);
    f
}
