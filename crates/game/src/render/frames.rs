//! Citizen animation frames. Every frame is made from the one hand-drawn
//! base sprite of a look, so folk, sex and outfit stay palette swaps on
//! every pose: the body and legs are shifted a pixel at a time, and the
//! tool arm of a work pose is drawn over the old arm.

use super::pixel::{SPRITE, citizen_palette, citizen_sprite, folk_fit};
use super::{CitizenLook, LifeStage, Rgb};
use std::collections::BTreeMap;

/// What a citizen is doing, as far as the art goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pose {
    Idle,
    Walk,
    Dig,
    Chop,
    Craft,
    Carry,
    Fight,
    Sleep,
    Sit,
    Down,
}

impl Pose {
    pub const ALL: [Pose; 10] = [
        Pose::Idle,
        Pose::Walk,
        Pose::Dig,
        Pose::Chop,
        Pose::Craft,
        Pose::Carry,
        Pose::Fight,
        Pose::Sleep,
        Pose::Sit,
        Pose::Down,
    ];

    /// Frames in the strip of this pose, the same for every look.
    pub const fn frames(self) -> usize {
        match self {
            Pose::Idle => 3,
            Pose::Walk | Pose::Dig | Pose::Chop | Pose::Craft | Pose::Carry | Pose::Fight => 4,
            Pose::Sleep | Pose::Sit => 2,
            Pose::Down => 1,
        }
    }

    /// Whether a look of this stage is drawn in this pose. Babies and
    /// children only idle, walk and lie down.
    pub fn drawn(self, stage: LifeStage) -> bool {
        match stage {
            LifeStage::Baby => matches!(self, Pose::Idle | Pose::Walk),
            LifeStage::Child => matches!(self, Pose::Idle | Pose::Walk | Pose::Sleep | Pose::Down),
            LifeStage::Adult | LifeStage::Elder => true,
        }
    }

    /// The pose a look is drawn in when it has none of its own.
    pub fn for_stage(self, stage: LifeStage) -> Pose {
        if self.drawn(stage) {
            self
        } else if self == Pose::Carry {
            Pose::Walk
        } else {
            Pose::Idle
        }
    }
}

impl Pose {
    /// Where this pose's frames begin in the strip of a look of `stage`,
    /// which holds every pose the stage is drawn in, in `ALL` order.
    pub fn start(self, stage: LifeStage) -> usize {
        let at = self.for_stage(stage);
        Pose::ALL
            .into_iter()
            .take_while(|&p| p != at)
            .filter(|p| p.drawn(stage))
            .map(Pose::frames)
            .sum()
    }

    /// Frames in the strip of a look of `stage`.
    pub fn strip_len(stage: LifeStage) -> usize {
        Pose::ALL
            .into_iter()
            .filter(|p| p.drawn(stage))
            .map(Pose::frames)
            .sum()
    }
}

/// Every frame of a look in one image, side by side, `Pose::strip_len`
/// frames wide and one tall, so a sprite shows a pose by picking a frame
/// of the one image.
pub fn citizen_strip(art: &dyn super::Art, look: CitizenLook) -> Vec<u8> {
    let side = art.sprite_px();
    let frames: Vec<Vec<u8>> = Pose::ALL
        .into_iter()
        .filter(|p| p.drawn(look.stage))
        .flat_map(|p| art.citizen_frames(look, p))
        .collect();
    let mut out = vec![0; side * side * 4 * frames.len()];
    let row = side * 4;
    for (i, f) in frames.iter().enumerate() {
        for y in 0..side {
            let to = (y * frames.len() + i) * row;
            out[to..to + row].copy_from_slice(&f[y * row..(y + 1) * row]);
        }
    }
    out
}

const S: i32 = SPRITE as i32;
const CLEAR: [u8; 4] = [0; 4];

#[derive(Clone)]
struct Frame(Vec<u8>);

type Region = (i32, i32, i32, i32);

impl Frame {
    fn get(&self, x: i32, y: i32) -> [u8; 4] {
        if !(0..S).contains(&x) || !(0..S).contains(&y) {
            return CLEAR;
        }
        let i = (y * S + x) as usize * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2], self.0[i + 3]]
    }

    fn set(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if (0..S).contains(&x) && (0..S).contains(&y) {
            let i = (y * S + x) as usize * 4;
            self.0[i..i + 4].copy_from_slice(&c);
        }
    }

    fn clear(&mut self, (x0, x1, y0, y1): Region) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, CLEAR);
            }
        }
    }

    /// Moves a block of pixels. A gap left in the block repeats the edge
    /// row it was cut from when `stretch` is on, so an arm stays whole.
    fn shift(&mut self, r: Region, dx: i32, dy: i32, stretch: bool) {
        let (x0, x1, y0, y1) = r;
        let mut block = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                block.push((x, y, self.get(x, y)));
            }
        }
        self.clear(r);
        for &(x, y, c) in &block {
            self.set(x + dx, y + dy, c);
        }
        if stretch && dy != 0 {
            let (edge, gap): (i32, Vec<i32>) = if dy > 0 {
                (y0, (y0..y0 + dy).collect())
            } else {
                (y1, (y1 + dy + 1..=y1).collect())
            };
            for &(x, y, c) in &block {
                if y == edge {
                    for &g in &gap {
                        self.set(x + dx, g, c);
                    }
                }
            }
        }
    }

    fn mirrored(&self) -> Frame {
        let mut out = Frame(vec![0; self.0.len()]);
        for y in 0..S {
            for x in 0..S {
                out.set(S - 1 - x, y, self.get(x, y));
            }
        }
        out
    }

    /// The box the drawn pixels fill.
    fn bounds(&self) -> Region {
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

    /// Cuts rows out and lets what is above fall, so a figure sits lower.
    fn remove_rows(&mut self, rows: &[i32]) {
        let old = self.clone();
        *self = Frame(vec![0; self.0.len()]);
        let mut to = S - 1;
        for y in (0..S).rev() {
            if rows.contains(&y) {
                continue;
            }
            for x in 0..S {
                self.set(x, to, old.get(x, y));
            }
            to -= 1;
        }
    }
}

/// Where the base sprite's points land once a folk's body is stretched, so
/// the parts of the drawn body can be found on any of them.
#[derive(Clone, Copy)]
struct Fit {
    w: i32,
    h: i32,
}

impl Fit {
    fn of(folk: super::Folk) -> Fit {
        let (w, h) = folk_fit(folk).unwrap_or((SPRITE, SPRITE));
        Fit {
            w: w as i32,
            h: h as i32,
        }
    }

    fn x(self, x: i32) -> i32 {
        x * self.w / S + (S - self.w) / 2
    }

    fn y(self, y: i32) -> i32 {
        y * self.h / S + S - self.h
    }

    fn point(self, (x, y): (i32, i32)) -> (i32, i32) {
        (self.x(x), self.y(y))
    }

    /// The block a block of the base sprite covers.
    fn region(self, (x0, x1, y0, y1): Region) -> Region {
        (
            self.x(x0),
            self.x(x1 + 1) - 1,
            self.y(y0),
            self.y(y1 + 1) - 1,
        )
    }
}

/// Where the moving parts of a body are, for one stage.
struct Rig {
    fit: Fit,
    /// Last row of the trunk; the legs run below it.
    trunk: i32,
    /// First row of the legs.
    hip: i32,
    /// The arms below the shoulder.
    arms: Option<[Region; 2]>,
    /// How far an arm swings, and how high a passing foot rises.
    amp: i32,
    pass: i32,
}

impl Rig {
    fn adult(fit: Fit) -> Rig {
        Rig {
            fit,
            trunk: fit.y(24) - 1,
            hip: fit.y(25),
            arms: Some([(3, 7, 19, 24), (24, 28, 19, 24)].map(|r| fit.region(r))),
            amp: 2,
            pass: 2,
        }
    }

    fn child(fit: Fit) -> Rig {
        Rig {
            fit,
            trunk: fit.y(26) - 1,
            hip: fit.y(26),
            arms: Some([(9, 11, 20, 23), (19, 21, 20, 23)].map(|r| fit.region(r))),
            amp: 1,
            pass: 1,
        }
    }
}

/// A body for one beat: the trunk dropped `down` pixels and the arms
/// swung (each by its own rows, down is positive).
fn stance(rig: &Rig, base: &Frame, down: i32, swing: [i32; 2]) -> Frame {
    let mut f = base.clone();
    if let Some(arms) = rig.arms {
        for (side, &r) in arms.iter().enumerate() {
            if swing[side] != 0 {
                f.shift(r, 0, swing[side], true);
            }
        }
    }
    if down != 0 {
        f.shift((0, S - 1, 0, rig.trunk), 0, down, false);
    }
    f
}

/// A stride: the legs from the hip down moved apart by `spread` (each its
/// own way) and raised by `lift`, the arms swung, the trunk dropped.
fn gait(
    rig: &Rig,
    base: &Frame,
    down: i32,
    spread: [i32; 2],
    lift: [i32; 2],
    swing: [i32; 2],
) -> Frame {
    let mut f = stance(rig, base, down, swing);
    let split = rig.fit.x(16);
    let sides = [(0, split - 1), (split, S - 1)];
    for &(x0, x1) in &sides {
        for y in rig.hip..S {
            for x in x0..=x1 {
                if base.get(x, y)[3] != 0 {
                    f.set(x, y, CLEAR);
                }
            }
        }
    }
    for (side, &(x0, x1)) in sides.iter().enumerate() {
        for y in rig.hip..S {
            for x in x0..=x1 {
                let c = base.get(x, y);
                if c[3] != 0 {
                    f.set(x + spread[side], y - lift[side], c);
                }
            }
        }
    }
    f
}

/// Four beats: a stride with the trunk down and arms swung one way, feet
/// together with one foot passing, then the stride the other way.
fn walk(rig: &Rig, base: &Frame, beat: usize, arms: bool) -> Frame {
    let swing = |a: i32| if arms { [a, -a] } else { [0, 0] };
    match beat % 4 {
        0 => gait(rig, base, 1, [-1, 1], [0, 1], swing(rig.amp)),
        1 => gait(rig, base, 0, [0, 0], [0, rig.pass], [0, 0]),
        2 => gait(rig, base, 1, [-1, 1], [1, 0], swing(-rig.amp)),
        _ => gait(rig, base, 0, [0, 0], [rig.pass, 0], [0, 0]),
    }
}

/// Shuts the eyes: the upper pixel of each goes to skin and the lower
/// widens into a lid line, so the blink shows at 1x.
fn blink(f: &Frame, skin: [u8; 4], shade: [u8; 4], eye: [u8; 4]) -> Frame {
    let mut out = f.clone();
    for y in 0..S {
        for x in 0..S {
            if f.get(x, y) != eye {
                continue;
            }
            if f.get(x, y + 1) == eye {
                out.set(x, y, skin);
            } else if f.get(x, y - 1) != eye {
                out.set(x, y, shade);
            } else {
                for dx in [-1, 1] {
                    if f.get(x + dx, y)[3] != 0 && f.get(x + dx, y) != eye {
                        out.set(x + dx, y, eye);
                    }
                }
            }
        }
    }
    out
}

fn rgba(c: Rgb) -> [u8; 4] {
    [c[0], c[1], c[2], 255]
}

const METAL: Rgb = [178, 186, 198];
const METAL_DARK: Rgb = [108, 116, 130];
const WOOD: Rgb = [156, 108, 62];
const CRATE: Rgb = [182, 134, 78];
const CRATE_DARK: Rgb = [122, 84, 48];
const CRATE_LIGHT: Rgb = [220, 178, 112];

/// Pixels to paint, by position.
#[derive(Default)]
struct Layer(BTreeMap<(i32, i32), [u8; 4]>);

impl Layer {
    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        self.0.insert((x, y), rgba(c));
    }

    fn line(&mut self, a: (i32, i32), b: (i32, i32), thick: i32, c: Rgb) {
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

    /// An outline of one pixel round everything painted, for the base to
    /// show through only past it.
    fn outlined(&self, outline: Rgb) -> Layer {
        let mut out = Layer::default();
        for &(x, y) in self.0.keys() {
            for (dx, dy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ] {
                out.put(x + dx, y + dy, outline);
            }
        }
        out.0.extend(self.0.iter().map(|(k, v)| (*k, *v)));
        out
    }

    fn paint(&self, f: &mut Frame) {
        for (&(x, y), &c) in &self.0 {
            f.set(x, y, c);
        }
    }
}

struct Colours {
    outline: Rgb,
    sleeve: Rgb,
    sleeve_dark: Rgb,
    skin: Rgb,
    skin_dark: Rgb,
    trousers: Rgb,
    boots: Rgb,
}

#[derive(Clone, Copy)]
enum Tool {
    Pick,
    Axe,
    Hammer,
    Sword,
}

/// Where the right hand is and how the tool points: `angle` in degrees,
/// zero to the right and positive down.
struct Swing {
    hand: (i32, i32),
    angle: f32,
    len: f32,
    down: i32,
}

const fn swing(hand: (i32, i32), angle: f32, len: f32, down: i32) -> Swing {
    Swing {
        hand,
        angle,
        len,
        down,
    }
}

fn swings(tool: Tool) -> [Swing; 4] {
    match tool {
        Tool::Pick => [
            swing((26, 13), -88.0, 7.0, 0),
            swing((26, 10), -72.0, 6.0, 0),
            swing((18, 21), 105.0, 9.0, 1),
            swing((26, 14), -62.0, 6.0, 0),
        ],
        Tool::Axe => [
            swing((26, 13), -88.0, 7.0, 0),
            swing((26, 10), -75.0, 6.0, 0),
            swing((17, 21), 98.0, 8.0, 1),
            swing((26, 14), -62.0, 6.0, 0),
        ],
        Tool::Hammer => [
            swing((26, 15), -85.0, 5.0, 0),
            swing((26, 12), -72.0, 5.0, 0),
            swing((17, 22), 90.0, 6.0, 1),
            swing((26, 16), -65.0, 5.0, 0),
        ],
        Tool::Sword => [
            swing((26, 17), -85.0, 9.0, 0),
            swing((26, 12), -62.0, 9.0, 0),
            swing((21, 20), 14.0, 8.0, 0),
            swing((26, 17), -70.0, 9.0, 0),
        ],
    }
}

fn at(from: (i32, i32), angle: f32, len: f32) -> (i32, i32) {
    let a = angle.to_radians();
    (
        from.0 + (a.cos() * len).round() as i32,
        from.1 + (a.sin() * len).round() as i32,
    )
}

/// The tool arm raised, drawn over the base. Drawn on the right and then
/// mirrored, so the tool is held on the side away from the braid.
fn armed(rig: &Rig, base: &Frame, pal: &Colours, tool: Tool, s: &Swing) -> Frame {
    armed_right(rig, &base.mirrored(), pal, tool, s).mirrored()
}

fn armed_right(rig: &Rig, base: &Frame, pal: &Colours, tool: Tool, s: &Swing) -> Frame {
    let fit = rig.fit;
    let mut f = stance(rig, base, s.down, [0, 0]);
    let hand = fit.point(s.hand);
    let across = hand.1 >= fit.y(20);
    // Across the chest the arm leaves the sleeve's edge in place.
    f.clear(fit.region((if across { 25 } else { 24 }, 28, 17, 24)));
    let shoulder = {
        let p = fit.point((if across { 24 } else { 25 }, 18));
        (p.0, p.1 + s.down)
    };
    let out = if across { 0 } else { 2 };
    let elbow = (
        (shoulder.0 + hand.0) / 2 + out,
        (shoulder.1 + hand.1) / 2 + 1,
    );
    let mut arm = Layer::default();
    arm.line(shoulder, elbow, 2, pal.sleeve);
    // Across the chest the forearm is shaded so it stands off the tunic.
    let forearm = if out == 0 {
        pal.sleeve_dark
    } else {
        pal.sleeve
    };
    arm.line(elbow, hand, 2, forearm);
    for (x, y) in [(shoulder.0 + 1, shoulder.1 + 1), (elbow.0 + 1, elbow.1)] {
        arm.put(x, y, pal.sleeve_dark);
    }
    arm.put(hand.0, hand.1, pal.skin);
    arm.put(hand.0 + 1, hand.1, pal.skin);
    arm.put(hand.0, hand.1 + 1, pal.skin_dark);
    arm.put(hand.0 + 1, hand.1 + 1, pal.skin_dark);
    if matches!(tool, Tool::Pick | Tool::Axe) {
        // The other fist closes on the haft above the first.
        let up = at(hand, s.angle, 3.0);
        for (dx, dy, c) in [
            (0, 0, pal.skin),
            (1, 0, pal.skin),
            (0, 1, pal.skin_dark),
            (1, 1, pal.skin_dark),
        ] {
            arm.put(up.0 + dx, up.1 + dy, c);
        }
    }

    let tip = at(hand, s.angle, s.len);
    let across = at((0, 0), s.angle + 90.0, 1.0);
    let mut head = Layer::default();
    let mut handle = Layer::default();
    match tool {
        Tool::Sword => {
            let guard = at(hand, s.angle, 2.0);
            handle.line(hand, guard, 1, WOOD);
            let root = at(hand, s.angle, 3.0);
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
        Tool::Pick => {
            handle.line(hand, tip, 1, WOOD);
            for k in -3..=3 {
                let (x, y) = (tip.0 + across.0 * k, tip.1 + across.1 * k);
                head.put(x, y, if k.abs() == 3 { METAL_DARK } else { METAL });
            }
            head.put(tip.0, tip.1, METAL_DARK);
        }
        Tool::Axe => {
            handle.line(hand, tip, 1, WOOD);
            let back = at(tip, s.angle, -1.0);
            let fore = at(tip, s.angle, 1.0);
            // A blade that flares to one side, a poll on the other.
            head.put(tip.0 - across.0, tip.1 - across.1, METAL_DARK);
            for k in 0..=2 {
                head.put(tip.0 + across.0 * k, tip.1 + across.1 * k, METAL);
                head.put(back.0 + across.0 * k, back.1 + across.1 * k, METAL);
                head.put(fore.0 + across.0 * k, fore.1 + across.1 * k, METAL);
            }
            head.put(
                back.0 + across.0 * 3,
                back.1 + across.1 * 3,
                [236, 240, 248],
            );
            head.put(tip.0 + across.0 * 3, tip.1 + across.1 * 3, [236, 240, 248]);
            head.put(
                fore.0 + across.0 * 3,
                fore.1 + across.1 * 3,
                [236, 240, 248],
            );
        }
        Tool::Hammer => {
            handle.line(hand, tip, 1, WOOD);
            for k in -1..=1 {
                for j in 0..=1 {
                    let c = at(tip, s.angle, j as f32);
                    head.put(
                        c.0 + across.0 * k,
                        c.1 + across.1 * k,
                        if j == 1 { METAL_DARK } else { METAL },
                    );
                }
            }
        }
    }
    let mut ink = Layer::default();
    ink.0.extend(arm.0.iter().map(|(k, v)| (*k, *v)));
    ink.0.extend(head.0.iter().map(|(k, v)| (*k, *v)));
    ink.outlined(pal.outline).paint(&mut f);
    handle.paint(&mut f);
    // Hand, then the head on top of the handle's end.
    arm.paint(&mut f);
    head.paint(&mut f);
    f
}

/// Both arms out front round a crate, hands under it.
fn carrying(rig: &Rig, base: &Frame, pal: &Colours, beat: usize) -> Frame {
    let fit = rig.fit;
    let mut f = walk(rig, base, beat, false);
    let down = i32::from(beat % 2 == 1);
    f.clear(fit.region((3, 7, 17, 24)));
    f.clear(fit.region((24, 28, 17, 24)));
    let at = |x: i32, y: i32| {
        let p = fit.point((x, y));
        (p.0, p.1 + down)
    };
    let mut arms = Layer::default();
    arms.line(at(6, 18), at(10, 21), 2, pal.sleeve);
    arms.line(at(25, 18), at(21, 21), 2, pal.sleeve);
    let mut cargo = Layer::default();
    for y in 0..6 {
        for x in 0..10 {
            let c = if y == 0 {
                CRATE_LIGHT
            } else if y >= 4 || x == 0 || x == 9 || x == 5 {
                CRATE_DARK
            } else {
                CRATE
            };
            let p = at(11, 17);
            cargo.put(p.0 + x, p.1 + y, c);
        }
    }
    arms.outlined(pal.outline).paint(&mut f);
    arms.paint(&mut f);
    cargo.outlined(pal.outline).paint(&mut f);
    cargo.paint(&mut f);
    for x in [9, 22] {
        for y in [21, 22] {
            let p = at(x, y);
            f.set(p.0, p.1, rgba(pal.skin));
        }
    }
    f
}

/// Sat a little lower with a loaf: held out, then at the mouth.
fn eating(rig: &Rig, base: &Frame, pal: &Colours, up: bool) -> Frame {
    let fit = rig.fit;
    let mut f = base.clone();
    f.remove_rows(&[fit.y(24), fit.y(25), fit.y(26)]);
    f.clear(fit.region((24, 28, 20, 27)));
    let shoulder = fit.point((25, 21));
    let hand = if up {
        fit.point((17, 19))
    } else {
        fit.point((21, 25))
    };
    let mut arm = Layer::default();
    arm.line(shoulder, (hand.0 + 1, hand.1), 2, pal.sleeve);
    arm.put(shoulder.0 + 1, shoulder.1 + 1, pal.sleeve_dark);
    arm.outlined(pal.outline).paint(&mut f);
    arm.paint(&mut f);
    let mut loaf = Layer::default();
    for x in 0..4 {
        loaf.put(hand.0 + x - 1, hand.1 - 2, [232, 192, 120]);
        loaf.put(hand.0 + x - 1, hand.1 - 1, [172, 118, 64]);
    }
    loaf.outlined(pal.outline).paint(&mut f);
    loaf.paint(&mut f);
    for x in 0..2 {
        f.set(hand.0 + x, hand.1, rgba(pal.skin));
    }
    f
}

/// The head on a pillow, the body flat to its right, under a blanket or in
/// its own clothes. `up` lifts the chest a row: a breath.
fn lying(shut: &Frame, fit: Fit, child: bool, pal: &Colours, blanket: bool, up: i32) -> Frame {
    let (x0, x1, y0, y1) = fit.region(if child {
        (8, 23, 10, 17)
    } else {
        (6, 25, 2, 12)
    });
    let end = if child { 25 } else { 29 };
    let (dx, dy) = (3 - x0, 26 - y1);
    let mut body = Layer::default();
    let (top, ground) = (19 - up, 27);
    if blanket {
        for y in top..=ground {
            for x in 15..=end {
                let round = y == top && !(19..=end - 3).contains(&x)
                    || y == top + 1 && !(17..=end - 1).contains(&x);
                if round {
                    continue;
                }
                let c = if y == top {
                    [204, 112, 112]
                } else if y >= ground - 1 {
                    [118, 50, 60]
                } else if x == 22 || x == 23 {
                    [138, 62, 70]
                } else {
                    [168, 74, 80]
                };
                body.put(x, y, c);
            }
        }
    } else {
        for y in 19..=ground {
            for x in 19..=end + 1 {
                let c = if x >= end {
                    pal.boots
                } else if x >= end - 3 {
                    pal.trousers
                } else if y >= ground - 1 {
                    pal.sleeve_dark
                } else {
                    pal.sleeve
                };
                body.put(x, y, c);
            }
        }
        body.put(end - 4, 23, [196, 164, 80]);
    }
    let mut f = Frame(vec![0; shut.0.len()]);
    if blanket {
        let mut pillow = Layer::default();
        for y in 25..=ground + 1 {
            for x in 1..=x1 + dx + 1 {
                pillow.put(
                    x,
                    y,
                    if y == ground + 1 {
                        [190, 194, 208]
                    } else {
                        [232, 234, 242]
                    },
                );
            }
        }
        pillow.outlined(pal.outline).paint(&mut f);
    }
    body.outlined(pal.outline).paint(&mut f);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = shut.get(x, y);
            if c[3] != 0 {
                f.set(x + dx, y + dy, c);
            }
        }
    }
    f
}

/// The whole figure laid on its back, head to the left: the standing
/// sprite turned a quarter, squeezed a little so a body is not as wide as
/// it was tall, a shadow under it and a small stain by the head.
fn fallen(standing: &Frame, child: bool) -> Frame {
    let (x0, x1, y0, y1) = standing.bounds();
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    // Turned: along the old height, and across the old width.
    let mut rows: Vec<Vec<[u8; 4]>> = (0..w)
        .map(|y| {
            (0..h)
                .map(|x| standing.get(x1 - y, y0 + x))
                .collect::<Vec<_>>()
        })
        .collect();
    let keep = if child { w } else { w * 3 / 4 };
    while rows.len() as i32 > keep {
        // Drop the row most like the one after it, never two together.
        let cost = |i: usize| {
            rows[i]
                .iter()
                .zip(&rows[i + 1])
                .filter(|(a, b)| a != b)
                .count()
        };
        let drop = (2..rows.len() - 3).min_by_key(|&i| cost(i)).unwrap();
        rows.remove(drop);
    }
    let mut f = Frame(vec![0; standing.0.len()]);
    let left = (S - h) / 2;
    let top = 28 - rows.len() as i32 + 1;
    for (y, row) in rows.iter().enumerate() {
        for (x, &c) in row.iter().enumerate() {
            if c[3] != 0 {
                f.set(left + x as i32, top + y as i32, c);
            }
        }
    }
    for x in 0..S {
        let bottom = (0..S).rev().find(|&y| f.get(x, y)[3] != 0);
        if let Some(y) = bottom {
            f.set(x, y + 1, [20, 24, 18, 120]);
        }
    }
    let under = (0..S)
        .rev()
        .find(|&y| f.get(left + 3, y)[3] != 0)
        .unwrap_or(28);
    for (dx, dy) in [(2, 0), (3, 0), (3, 1)] {
        f.set(left + dx, under + dy, rgba([176, 36, 40]));
    }
    f
}

fn zed(f: &mut Frame, at: (i32, i32), size: i32, c: Rgb) {
    let mut z = Layer::default();
    z.line(at, (at.0 + size, at.1), 1, c);
    z.line((at.0 + size, at.1), (at.0, at.1 + size), 1, c);
    z.line((at.0, at.1 + size), (at.0 + size, at.1 + size), 1, c);
    z.paint(f);
}

/// The frames of one pose of one look, each `SPRITE` square RGBA.
pub fn citizen_frames(look: CitizenLook, pose: Pose) -> Vec<Vec<u8>> {
    let pose = pose.for_stage(look.stage);
    let base = Frame(citizen_sprite(look));
    let (palette, tunic) = citizen_palette(look);
    let pick = |k: char| palette.iter().find(|p| p.0 == k).map_or(tunic, |p| p.1);
    let pal = Colours {
        outline: pick('o'),
        sleeve: pick('t'),
        sleeve_dark: pick('d'),
        skin: pick('s'),
        skin_dark: pick('S'),
        trousers: pick('p'),
        boots: pick('b'),
    };
    let eye = rgba(pick('e'));
    let child = look.stage == LifeStage::Child;
    let shut = |f: &Frame| blink(f, rgba(pal.skin), rgba(pal.skin_dark), eye);
    let fit = Fit::of(look.folk);
    let rig = &match look.stage {
        LifeStage::Baby => return baby_frames(&base, pose),
        LifeStage::Child => Rig::child(fit),
        LifeStage::Adult | LifeStage::Elder => Rig::adult(fit),
    };
    let frames: Vec<Frame> = match pose {
        Pose::Idle => vec![base.clone(), stance(rig, &base, 1, [0, 0]), shut(&base)],
        Pose::Walk => (0..4).map(|i| walk(rig, &base, i, true)).collect(),
        Pose::Dig => swings(Tool::Pick)
            .iter()
            .map(|s| armed(rig, &base, &pal, Tool::Pick, s))
            .collect(),
        Pose::Chop => swings(Tool::Axe)
            .iter()
            .map(|s| armed(rig, &base, &pal, Tool::Axe, s))
            .collect(),
        Pose::Craft => swings(Tool::Hammer)
            .iter()
            .map(|s| armed(rig, &base, &pal, Tool::Hammer, s))
            .collect(),
        Pose::Carry => (0..4).map(|i| carrying(rig, &base, &pal, i)).collect(),
        Pose::Fight => swings(Tool::Sword)
            .iter()
            .map(|s| armed(rig, &base, &pal, Tool::Sword, s))
            .collect(),
        Pose::Sleep => {
            let shut = shut(&base);
            let mut a = lying(&shut, fit, child, &pal, true, 0);
            let mut b = lying(&shut, fit, child, &pal, true, 1);
            zed(&mut a, (22, 8), 3, [200, 214, 244]);
            zed(&mut b, (24, 3), 4, [230, 238, 255]);
            vec![a, b]
        }
        Pose::Sit => vec![
            eating(rig, &base, &pal, false),
            eating(rig, &base, &pal, true),
        ],
        Pose::Down => {
            vec![fallen(&shut(&base), child)]
        }
    };
    debug_assert_eq!(frames.len(), pose.frames());
    frames.into_iter().map(|f| f.0).collect()
}

fn baby_frames(base: &Frame, pose: Pose) -> Vec<Vec<u8>> {
    let whole = (0, S - 1, 0, S - 1);
    let moved = |dx: i32, dy: i32| {
        let mut f = base.clone();
        f.shift(whole, dx, dy, false);
        f.0
    };
    match pose {
        // A waddle: a sway to each side with a hop between.
        Pose::Walk => vec![moved(-1, 0), moved(0, -1), moved(1, 0), moved(0, -1)],
        _ => vec![base.0.clone(), moved(0, 1), base.0.clone()],
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Art, Baked, Folk, Outfit};
    use super::*;
    use sim::Sex;

    fn look(folk: Folk, stage: LifeStage, sex: Sex, outfit: Outfit) -> CitizenLook {
        CitizenLook {
            stage,
            folk,
            sex,
            outfit,
        }
    }

    #[test]
    fn every_look_and_pose_has_one_size_and_opaque_pixels() {
        let art = Baked::new();
        for look in CitizenLook::colony_variants() {
            for pose in Pose::ALL {
                let frames = art.citizen_frames(look, pose);
                assert_eq!(
                    frames.len(),
                    pose.for_stage(look.stage).frames(),
                    "{look:?} {pose:?}"
                );
                for f in &frames {
                    assert_eq!(f.len(), SPRITE * SPRITE * 4, "{look:?} {pose:?}");
                    assert!(
                        f.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
                        "{look:?} {pose:?} has no pixels"
                    );
                }
            }
        }
    }

    #[test]
    fn a_strip_holds_each_pose_where_start_says() {
        let art = Baked::new();
        for stage in [
            LifeStage::Baby,
            LifeStage::Child,
            LifeStage::Adult,
            LifeStage::Elder,
        ] {
            let look = look(Folk::Men, stage, Sex::Male, Outfit::Tunic);
            let strip = citizen_strip(&art, look);
            let n = Pose::strip_len(stage);
            assert_eq!(strip.len(), SPRITE * SPRITE * 4 * n);
            for pose in Pose::ALL {
                let at = pose.for_stage(stage);
                for (i, f) in art.citizen_frames(look, at).iter().enumerate() {
                    let x = (at.start(stage) + i) * SPRITE;
                    let row = SPRITE * 4;
                    for y in 0..SPRITE {
                        let from = (y * n * SPRITE + x) * 4;
                        assert_eq!(strip[from..from + row], f[y * row..(y + 1) * row]);
                    }
                }
            }
        }
    }

    #[test]
    fn a_pose_a_stage_lacks_falls_back_to_one_it_has() {
        assert_eq!(Pose::Dig.for_stage(LifeStage::Baby), Pose::Idle);
        assert_eq!(Pose::Carry.for_stage(LifeStage::Child), Pose::Walk);
        assert_eq!(Pose::Sleep.for_stage(LifeStage::Child), Pose::Sleep);
        assert_eq!(Pose::Dig.for_stage(LifeStage::Elder), Pose::Dig);
    }

    #[test]
    fn the_frames_of_a_cycle_differ_from_each_other() {
        let l = look(Folk::Men, LifeStage::Adult, Sex::Male, Outfit::Tunic);
        for pose in [
            Pose::Walk,
            Pose::Dig,
            Pose::Chop,
            Pose::Craft,
            Pose::Carry,
            Pose::Fight,
        ] {
            let frames = citizen_frames(l, pose);
            for i in 0..frames.len() {
                for j in i + 1..frames.len() {
                    let contacts = i % 2 == 1 && j % 2 == 1;
                    if matches!(pose, Pose::Walk | Pose::Carry) && contacts {
                        continue;
                    }
                    assert!(frames[i] != frames[j], "{pose:?} {i} {j}");
                }
            }
        }
    }

    #[test]
    fn folk_and_outfit_palettes_survive_on_every_pose() {
        let men = look(Folk::Men, LifeStage::Adult, Sex::Male, Outfit::Tunic);
        let orc = look(Folk::Orc, LifeStage::Adult, Sex::Male, Outfit::Tunic);
        let coat = look(Folk::Men, LifeStage::Adult, Sex::Male, Outfit::Coat);
        for pose in Pose::ALL {
            assert_ne!(
                citizen_frames(men, pose),
                citizen_frames(orc, pose),
                "{pose:?}"
            );
            if pose == Pose::Sleep {
                // Under the blanket every outfit looks alike.
                continue;
            }
            assert_ne!(
                citizen_frames(men, pose),
                citizen_frames(coat, pose),
                "{pose:?}"
            );
        }
    }

    /// Writes contact sheets and animated GIFs to `$I135_OUT` for review:
    /// `cargo test -p game --lib dump_sheets -- --ignored`.
    /// Poses that draw loose particles beside the figure on purpose: the
    /// sleeper's "z".
    const PARTICLES: [Pose; 1] = [Pose::Sleep];

    /// The pixels not joined (corners count) to the largest piece.
    fn loose(f: &[u8]) -> Vec<(usize, usize)> {
        let solid: Vec<bool> = f.as_chunks::<4>().0.iter().map(|p| p[3] != 0).collect();
        let mut piece = vec![usize::MAX; solid.len()];
        let mut sizes = Vec::new();
        for start in (0..solid.len()).filter(|&i| solid[i]) {
            if piece[start] != usize::MAX {
                continue;
            }
            let id = sizes.len();
            let mut size = 0;
            let mut stack = vec![start];
            piece[start] = id;
            while let Some(i) = stack.pop() {
                size += 1;
                let (x, y) = ((i % SPRITE) as i32, (i / SPRITE) as i32);
                for (dx, dy) in [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let (nx, ny) = (x + dx, y + dy);
                    if !(0..SPRITE as i32).contains(&nx) || !(0..SPRITE as i32).contains(&ny) {
                        continue;
                    }
                    let j = ny as usize * SPRITE + nx as usize;
                    if solid[j] && piece[j] == usize::MAX {
                        piece[j] = id;
                        stack.push(j);
                    }
                }
            }
            sizes.push(size);
        }
        let main = (0..sizes.len()).max_by_key(|&i| sizes[i]).unwrap();
        (0..solid.len())
            .filter(|&i| solid[i] && piece[i] != main)
            .map(|i| (i % SPRITE, i / SPRITE))
            .collect()
    }

    /// A pose may not cut anything off that the standing sprite does not
    /// already have apart (a tusk, say).
    #[test]
    fn no_pixel_floats_free_of_the_figure() {
        let art = Baked::new();
        for look in CitizenLook::colony_variants() {
            let allowed = loose(&art.citizen(look)).len();
            for pose in Pose::ALL.into_iter().filter(|p| !PARTICLES.contains(p)) {
                for (n, f) in art.citizen_frames(look, pose).iter().enumerate() {
                    let cut = loose(f);
                    assert!(
                        cut.len() <= allowed,
                        "{look:?} {pose:?} frame {n} has pixels cut off from the figure at {:?}",
                        &cut[..cut.len().min(8)]
                    );
                }
            }
        }
    }

    #[test]
    fn a_walk_moves_the_feet_and_arms_enough_to_read() {
        let art = Baked::new();
        for look in CitizenLook::colony_variants() {
            let f = art.citizen_frames(look, Pose::Walk);
            let differ = |a: usize, b: usize| {
                f[a].as_chunks::<4>()
                    .0
                    .iter()
                    .zip(f[b].as_chunks::<4>().0)
                    .filter(|(p, q)| p != q)
                    .count()
            };
            let least = match look.stage {
                LifeStage::Baby => 4,
                LifeStage::Child => 14,
                _ => 30,
            };
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                assert!(
                    differ(a, b) >= least,
                    "{look:?}: walk beats {a} and {b} differ by only {} pixels",
                    differ(a, b)
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn dump_sheets() {
        sheets::dump(std::path::Path::new(
            &std::env::var("I135_OUT").expect("set I135_OUT"),
        ));
    }

    mod sheets {
        use super::*;
        use crate::render::Folk;
        use std::io::Write;
        use std::path::Path;

        const GROUND: [u8; 3] = [92, 128, 70];
        const GAP: usize = 2;

        fn blit(dst: &mut [u8], width: usize, at: (usize, usize), src: &[u8], zoom: usize) {
            for y in 0..SPRITE * zoom {
                for x in 0..SPRITE * zoom {
                    let i = ((y / zoom) * SPRITE + x / zoom) * 4;
                    let a = u32::from(src[i + 3]);
                    let o = ((at.1 + y) * width + at.0 + x) * 3;
                    for c in 0..3 {
                        let v =
                            (u32::from(src[i + c]) * a + u32::from(dst[o + c]) * (255 - a)) / 255;
                        dst[o + c] = v as u8;
                    }
                }
            }
        }

        fn png(path: &Path, w: usize, h: usize, rgb: &[u8]) {
            let file = std::fs::File::create(path).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(rgb).unwrap();
        }

        /// One row of frames per pose, for a list of looks.
        fn sheet(path: &Path, looks: &[CitizenLook], poses: &[Pose], zoom: usize) {
            let cell = SPRITE * zoom + GAP * zoom;
            let cols: usize = poses.iter().map(|p| p.frames()).sum::<usize>() + poses.len();
            let (w, h) = (cols * cell, looks.len() * cell);
            let mut rgb: Vec<u8> = GROUND.iter().copied().cycle().take(w * h * 3).collect();
            for (row, &look) in looks.iter().enumerate() {
                let mut col = 0;
                for &pose in poses {
                    for f in citizen_frames(look, pose) {
                        blit(&mut rgb, w, (col * cell, row * cell), &f, zoom);
                        col += 1;
                    }
                    col += 1;
                }
            }
            png(path, w, h, &rgb);
        }

        fn lzw(indices: &[u8]) -> Vec<u8> {
            // Code size 8, clearing before the table can grow past 9 bits.
            let mut bits = Vec::new();
            let (mut acc, mut n) = (0u32, 0u32);
            let mut put = |code: u32, size: u32, out: &mut Vec<u8>| {
                acc |= code << n;
                n += size;
                while n >= 8 {
                    out.push(acc as u8);
                    acc >>= 8;
                    n -= 8;
                }
            };
            put(256, 9, &mut bits);
            for (i, &p) in indices.iter().enumerate() {
                if i > 0 && i % 250 == 0 {
                    put(256, 9, &mut bits);
                }
                put(u32::from(p), 9, &mut bits);
            }
            put(257, 9, &mut bits);
            if n > 0 {
                bits.push(acc as u8);
            }
            bits
        }

        fn gif(path: &Path, frames: &[Vec<u8>], side: usize, delay: u16) {
            let mut palette: Vec<[u8; 3]> = vec![GROUND];
            let mut indexed = Vec::new();
            for f in frames {
                let mut out = Vec::new();
                for p in f.as_chunks::<3>().0 {
                    let c = [p[0], p[1], p[2]];
                    let i = palette.iter().position(|&q| q == c).unwrap_or_else(|| {
                        palette.push(c);
                        palette.len() - 1
                    });
                    out.push(u8::try_from(i).expect("fewer than 256 colours"));
                }
                indexed.push(out);
            }
            palette.resize(256, [0; 3]);
            let mut b = Vec::new();
            b.extend(b"GIF89a");
            b.extend((side as u16).to_le_bytes());
            b.extend((side as u16).to_le_bytes());
            b.extend([0xF7, 0, 0]);
            for c in &palette {
                b.extend(c);
            }
            b.extend([0x21, 0xFF, 0x0B]);
            b.extend(b"NETSCAPE2.0");
            b.extend([3, 1, 0, 0, 0]);
            for f in &indexed {
                b.extend([0x21, 0xF9, 4, 0]);
                b.extend(delay.to_le_bytes());
                b.extend([0, 0]);
                b.push(0x2C);
                b.extend([0, 0, 0, 0]);
                b.extend((side as u16).to_le_bytes());
                b.extend((side as u16).to_le_bytes());
                b.extend([0, 8]);
                for chunk in lzw(f).chunks(255) {
                    b.push(chunk.len() as u8);
                    b.extend(chunk);
                }
                b.push(0);
            }
            b.push(0x3B);
            std::fs::File::create(path).unwrap().write_all(&b).unwrap();
        }

        fn strip_gif(path: &Path, looks: &[CitizenLook], pose: Pose, zoom: usize, cycles: usize) {
            let cell = SPRITE * zoom;
            let w = cell * looks.len();
            let mut frames = Vec::new();
            for beat in 0..pose.frames() * cycles {
                let mut rgb: Vec<u8> = GROUND.iter().copied().cycle().take(w * cell * 3).collect();
                for (i, &look) in looks.iter().enumerate() {
                    let fs = citizen_frames(look, pose);
                    // Neighbours a beat apart, so the strip shows the phase too.
                    blit(&mut rgb, w, (i * cell, 0), &fs[(beat + i) % fs.len()], zoom);
                }
                let mut square = vec![0u8; w * w * 3];
                for (y, row) in rgb.chunks_exact(w * 3).enumerate() {
                    square[(y + (w - cell)) * w * 3..(y + (w - cell) + 1) * w * 3]
                        .copy_from_slice(row);
                }
                for p in square
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .take((w - cell) * w)
                {
                    p.copy_from_slice(&GROUND);
                }
                frames.push(square);
            }
            gif(path, &frames, w, 12);
        }

        pub fn dump(out: &Path) {
            std::fs::create_dir_all(out).unwrap();
            for zoom in [1, 4] {
                for folk in Folk::ALL {
                    for stage in CitizenLook::STAGES {
                        let looks: Vec<CitizenLook> = [Sex::Female, Sex::Male]
                            .into_iter()
                            .map(|sex| look(folk, stage, sex, Outfit::Tunic))
                            .collect();
                        let poses: Vec<Pose> =
                            Pose::ALL.into_iter().filter(|p| p.drawn(stage)).collect();
                        sheet(
                            &out.join(format!("sheet_{folk:?}_{stage:?}_{zoom}x.png")),
                            &looks,
                            &poses,
                            zoom,
                        );
                    }
                }
            }
            for pose in Pose::ALL {
                let looks: Vec<CitizenLook> = [Folk::Men, Folk::Orc]
                    .into_iter()
                    .map(|f| look(f, LifeStage::Adult, Sex::Female, Outfit::Tunic))
                    .collect();
                sheet(
                    &out.join(format!("detail_{pose:?}_8x.png")),
                    &looks,
                    &[pose],
                    8,
                );
            }
            for (name, folks) in [
                ("men_dwarf_orc", [Folk::Men, Folk::Dwarf, Folk::Orc]),
                (
                    "elf_goblin_hare",
                    [Folk::Elf, Folk::Goblin, Folk::HareWildblood],
                ),
            ] {
                let looks: Vec<CitizenLook> = folks
                    .into_iter()
                    .map(|f| look(f, LifeStage::Adult, Sex::Female, Outfit::Apron))
                    .collect();
                for pose in [
                    Pose::Walk,
                    Pose::Dig,
                    Pose::Chop,
                    Pose::Craft,
                    Pose::Carry,
                    Pose::Fight,
                    Pose::Idle,
                ] {
                    strip_gif(
                        &out.join(format!("{name}_{pose:?}.gif")),
                        &looks,
                        pose,
                        4,
                        4,
                    );
                    strip_gif(
                        &out.join(format!("{name}_{pose:?}_2x.gif")),
                        &looks,
                        pose,
                        2,
                        6,
                    );
                }
            }
            everyone(&out.join("everyone_Walk_2x.gif"));
            if let Ok(v1) = std::env::var("I135_V1") {
                compare(Path::new(&v1), out);
            }
        }

        /// Eighteen citizens of mixed folk and ages walking out of step.
        fn everyone(path: &Path) {
            let (cols, rows, zoom) = (6, 3, 2);
            let cell = SPRITE * zoom;
            let side = cols * cell;
            let looks: Vec<CitizenLook> = (0..cols * rows)
                .map(|i| {
                    let stage = [
                        LifeStage::Adult,
                        LifeStage::Adult,
                        LifeStage::Child,
                        LifeStage::Elder,
                        LifeStage::Adult,
                        LifeStage::Baby,
                    ][i % 6];
                    let sex = if i % 2 == 0 { Sex::Female } else { Sex::Male };
                    look(Folk::ALL[i % Folk::ALL.len()], stage, sex, Outfit::Tunic)
                })
                .collect();
            let mut frames = Vec::new();
            for beat in 0..24 {
                let mut rgb: Vec<u8> = GROUND
                    .iter()
                    .copied()
                    .cycle()
                    .take(side * side * 3)
                    .collect();
                for (i, &look) in looks.iter().enumerate() {
                    let fs = citizen_frames(look, Pose::Walk);
                    let phase = (i * 3 + i / cols) % 4;
                    let (cx, cy) = (i % cols, i / cols);
                    blit(
                        &mut rgb,
                        side,
                        (cx * cell, (cy + 1) * cell + cell / 2),
                        &fs[(beat + phase) % fs.len()],
                        zoom,
                    );
                }
                frames.push(rgb);
            }
            gif(path, &frames, side, 12);
        }

        fn read_png(path: &Path) -> (usize, usize, Vec<u8>) {
            let dec =
                png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
            let mut r = dec.read_info().unwrap();
            let mut buf = vec![0; r.output_buffer_size().unwrap()];
            let info = r.next_frame(&mut buf).unwrap();
            (info.width as usize, info.height as usize, buf)
        }

        /// The v1 and v2 detail strips side by side: Walk, Down, Carry (orc)
        /// and Dig, one row of frames each.
        fn compare(v1: &Path, v2: &Path) {
            let cell = (SPRITE + GAP) * 8;
            let rows = [
                ("Walk", 0, 4),
                ("Down", 0, 1),
                ("Carry", 1, 4),
                ("Dig", 0, 4),
            ];
            let side = 4 * cell;
            let (w, h) = (side * 2 + 40, rows.len() * cell);
            let mut out: Vec<u8> = GROUND.iter().copied().cycle().take(w * h * 3).collect();
            for (r, &(pose, line, frames)) in rows.iter().enumerate() {
                for (half, dir) in [v1, v2].into_iter().enumerate() {
                    let (iw, _, px) = read_png(&dir.join(format!("detail_{pose}_8x.png")));
                    for y in 0..cell {
                        for x in 0..frames * cell {
                            let from = ((line * cell + y) * iw + x) * 3;
                            let to = ((r * cell + y) * w + half * (side + 40) + x) * 3;
                            out[to..to + 3].copy_from_slice(&px[from..from + 3]);
                        }
                    }
                }
            }
            png(&v2.join("compare_v1_v2.png"), w, h, &out);
        }
    }
}
