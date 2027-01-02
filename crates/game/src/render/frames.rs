//! Citizen animation frames. One table of poses says where the limbs are,
//! and [`super::body`] draws a figure of any look standing so.

use super::body::{Build, Frame, Held, Part, Stance, Tool, colours, figure, head, rgba};
use super::pixel::SPRITE;
use super::{CitizenLook, Facing, LifeStage, Rgb, Shroud};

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
    /// Fighting with a war hammer.
    Smash,
    /// Dead, a sheet over the legs.
    Dead,
    /// At a grave, the head bowed and the hands folded.
    Mourn,
}

impl Pose {
    pub const ALL: [Pose; 13] = [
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
        Pose::Smash,
        Pose::Dead,
        Pose::Mourn,
    ];

    /// Frames in the strip of this pose, the same for every look.
    pub const fn frames(self) -> usize {
        match self {
            Pose::Idle => 3,
            Pose::Walk
            | Pose::Dig
            | Pose::Chop
            | Pose::Craft
            | Pose::Carry
            | Pose::Fight
            | Pose::Smash => 4,
            Pose::Sleep | Pose::Sit => 2,
            Pose::Down | Pose::Dead | Pose::Mourn => 1,
        }
    }

    /// Whether a look of this stage is drawn in this pose. Babies and
    /// children only idle, walk, lie down and mourn.
    pub fn drawn(self, stage: LifeStage) -> bool {
        match stage {
            LifeStage::Baby => matches!(self, Pose::Idle | Pose::Walk),
            LifeStage::Child => matches!(
                self,
                Pose::Idle | Pose::Walk | Pose::Sleep | Pose::Down | Pose::Mourn
            ),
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
const ZED: [Rgb; 2] = [[200, 214, 244], [230, 238, 255]];

/// A stance with both feet placed and both arms swung.
fn step(bob: i32, legs: [(i32, i32); 2], arms: [i32; 2]) -> Stance {
    Stance {
        bob,
        legs,
        arms,
        ..Stance::default()
    }
}

/// Four beats: a stride with the trunk down and arms swung one way, one
/// foot passing, then the stride the other way. Side on, the feet part
/// along the way walked.
fn walk(look: CitizenLook, beat: usize) -> Stance {
    let child = look.stage == LifeStage::Child;
    let (amp, pass) = if child { (1, 1) } else { (2, 2) };
    if look.facing == Facing::Side {
        let far = if child { 2 } else { 3 };
        return match beat % 4 {
            0 => step(1, [(-far, 0), (far, 0)], [1, -1]),
            1 => step(0, [(0, pass), (0, 0)], [0, 0]),
            2 => step(1, [(far, 0), (-far, 0)], [-1, 1]),
            _ => step(0, [(0, 0), (0, pass)], [0, 0]),
        };
    }
    match beat % 4 {
        0 => step(1, [(-1, 0), (1, 1)], [amp, -amp]),
        1 => step(0, [(0, 0), (0, pass)], [0, 0]),
        2 => step(1, [(-1, 1), (1, 0)], [-amp, amp]),
        _ => step(0, [(0, pass), (0, 0)], [0, 0]),
    }
}

/// One beat of a tool's swing: the hand from the shoulder, the way the tool
/// points, its length and how far the trunk drops.
type Beat = ((i32, i32), f32, f32, i32);

/// Seen from front or back the tool goes up beside the head and comes down
/// across the body; side on it goes up behind the head and comes down in
/// front.
fn swings(tool: Tool, side: bool) -> [Beat; 4] {
    match (tool, side) {
        (Tool::Pick, false) => [
            ((1, -5), -88.0, 7.0, 0),
            ((1, -8), -72.0, 6.0, 0),
            ((-7, 3), 105.0, 9.0, 1),
            ((1, -4), -62.0, 6.0, 0),
        ],
        (Tool::Axe, false) => [
            ((1, -5), -88.0, 7.0, 0),
            ((1, -8), -75.0, 6.0, 0),
            ((-8, 3), 98.0, 8.0, 1),
            ((1, -4), -62.0, 6.0, 0),
        ],
        (Tool::Hammer, false) => [
            ((1, -3), -85.0, 5.0, 0),
            ((1, -6), -72.0, 5.0, 0),
            ((-8, 4), 90.0, 6.0, 1),
            ((1, -2), -65.0, 5.0, 0),
        ],
        (Tool::Sword, false) => [
            ((1, -1), -85.0, 9.0, 0),
            ((1, -6), -62.0, 9.0, 0),
            ((-4, 2), 14.0, 8.0, 0),
            ((1, -1), -70.0, 9.0, 0),
        ],
        (Tool::WarHammer, false) => [
            ((1, 0), -85.0, 6.0, 0),
            ((1, -5), -78.0, 5.0, 0),
            ((-6, 2), 78.0, 6.0, 1),
            ((1, -2), -58.0, 6.0, 0),
        ],
        (Tool::WarHammer, true) => [
            ((5, 0), -72.0, 7.0, 0),
            ((1, -5), -128.0, 6.0, 0),
            ((7, 2), 38.0, 6.0, 1),
            ((6, -1), -35.0, 6.0, 0),
        ],
        (Tool::Sword, true) => [
            ((5, 1), -75.0, 9.0, 0),
            ((2, -4), -120.0, 9.0, 0),
            ((8, 2), 5.0, 8.0, 1),
            ((5, 0), -45.0, 9.0, 0),
        ],
        (Tool::Hammer, true) => [
            ((5, -1), -80.0, 5.0, 0),
            ((3, -5), -110.0, 5.0, 0),
            ((7, 3), 45.0, 5.0, 1),
            ((6, 0), -40.0, 5.0, 0),
        ],
        (Tool::Pick | Tool::Axe, true) => [
            ((4, -3), -90.0, 7.0, 0),
            ((1, -6), -135.0, 7.0, 0),
            ((7, 3), 55.0, 7.0, 1),
            ((6, -1), -35.0, 7.0, 0),
        ],
    }
}

fn armed(look: CitizenLook, tool: Tool) -> Vec<Frame> {
    swings(tool, look.facing == Facing::Side)
        .iter()
        .map(|&(hand, angle, len, bob)| {
            figure(
                look,
                &Stance {
                    bob,
                    held: Some(Held {
                        tool,
                        hand,
                        angle,
                        len,
                    }),
                    ..Stance::default()
                },
            )
        })
        .collect()
}

/// The head on a pillow, the body flat to its right, under a blanket or in
/// its own clothes. `up` lifts the chest a row: a breath.
fn lying(look: CitizenLook, up: i32) -> Frame {
    let child = look.stage == LifeStage::Child;
    let head = head(look);
    let (x0, x1, _, y1) = head.bounds();
    let y1 = y1.min(Build::person(look).torso_top() + 2);
    let end = if child { 25 } else { 29 };
    let (dx, dy) = (3 - x0, 26 - y1);
    let c = colours(look);
    let (top, ground) = (19 - up, 27);
    let mut body = Part::default();
    for y in top..=ground {
        for x in 15..=end {
            let round = y == top && !(19..=end - 3).contains(&x)
                || y == top + 1 && !(17..=end - 1).contains(&x);
            if round {
                continue;
            }
            let colour = if y == top {
                [204, 112, 112]
            } else if y >= ground - 1 {
                [118, 50, 60]
            } else if x == 22 || x == 23 {
                [138, 62, 70]
            } else {
                [168, 74, 80]
            };
            body.put(x, y, colour);
        }
    }
    let mut f = Frame::empty();
    let mut pillow = Part::default();
    pillow.rect(1, (x1 + dx + 1).min(S - 2), 25, ground, [232, 234, 242]);
    pillow.rect(
        1,
        (x1 + dx + 1).min(S - 2),
        ground + 1,
        ground + 1,
        [190, 194, 208],
    );
    pillow.stamp(&mut f, c.tunic_dark);
    body.stamp(&mut f, c.tunic_dark);
    for y in 0..=y1 {
        for x in 0..S {
            let p = head.get(x, y);
            if p[3] != 0 {
                f.set(x + dx, y + dy, p);
            }
        }
    }
    let mut z = Part::default();
    let (at, size): ((i32, i32), i32) = if up == 0 { ((22, 8), 3) } else { ((24, 3), 4) };
    let colour = ZED[up as usize];
    z.line(at, (at.0 + size, at.1), 1, colour);
    z.line((at.0 + size, at.1), (at.0, at.1 + size), 1, colour);
    z.line((at.0, at.1 + size), (at.0 + size, at.1 + size), 1, colour);
    z.paint(&mut f);
    f
}

/// The whole figure laid on its back, head to the left: the standing
/// sprite turned a quarter, squeezed a little so a body is not as wide as
/// it was tall, and a shadow under it.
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
    let mut f = Frame::empty();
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
    f
}

/// Blood by the head of somebody fallen.
fn stain(f: &mut Frame) {
    let left = f.bounds().0;
    let under = (0..S)
        .rev()
        .find(|&y| f.get(left + 3, y)[3] != 0)
        .unwrap_or(28);
    for (dx, dy) in [(2, 0), (3, 0), (3, 1)] {
        f.set(left + dx, under + dy, rgba([176, 36, 40]));
    }
}

/// A linen sheet, or `rough` sacking, over somebody fallen, from the waist
/// to the feet, close to the body.
fn sheet(f: &mut Frame, rough: bool) {
    // Sacking is darker and brown.
    let worn = |c: Rgb| {
        let part = |i: usize, of: [u16; 3]| (u16::from(c[i]) * of[i] / 100) as u8;
        let of = if rough { [62, 54, 43] } else { [100; 3] };
        [0, 1, 2].map(|i| part(i, of))
    };
    let (x0, x1, ..) = f.bounds();
    let waist = x0 + (x1 - x0) * 11 / 20;
    let solid = |x: i32| {
        let mut ys = (0..S).filter(|&y| f.get(x, y)[3] == 255);
        let top = ys.next()?;
        Some((top, ys.next_back().unwrap_or(top)))
    };
    let spans: Vec<Option<(i32, i32)>> = (waist..=x1).map(solid).collect();
    let last = spans.len() - 1;
    for (i, span) in spans.iter().enumerate() {
        let Some((mut top, mut low)) = *span else {
            continue;
        };
        // Gaps between the legs and steps in the outline are bridged.
        for &(t, l) in spans[i.saturating_sub(1)..=(i + 1).min(last)]
            .iter()
            .flatten()
        {
            (top, low) = (top.min(t), low.max(l));
        }
        if i == last {
            (top, low) = (top + 2, low - 2);
        }
        for y in top..=low {
            let fold = (y - top) % 5 == 3 && i % 7 != 2;
            let colour = if i == last || y == top || y == low {
                [104, 94, 88]
            } else if i == 0 || i == 2 {
                [196, 184, 164]
            } else if i == 1 || y == top + 1 {
                [255, 250, 236]
            } else if fold || y >= low - 1 {
                [206, 194, 174]
            } else {
                [238, 228, 208]
            };
            f.set(waist + i as i32, y, rgba(worn(colour)));
        }
    }
}

/// Somebody's bones as they lay, head to the left: `o` is the outline, `l`,
/// `m` and `d` bone in the light, as it is and in shade, `s` the shadow.
const BONES: [&str; 14] = [
    "..ooooo.........................",
    ".olllllo.....o.o.o.o............",
    "ollllllmo...olololmo.oooooooo...",
    "ollooolmo..oololololollllllllo..",
    "olloodlmooolmlmlmlmloooooooomdo.",
    "omllllmmlllllllllllllllo....ooo.",
    "omloolmdooolmlmlmlmlollloo......",
    ".ommmmddo.omomomomooooollllooo..",
    ".ooddddo...olololmo...ooolllllo.",
    "...oooo.....o.o.o.o......oooomdo",
    ".sssssss.ooooooooooo.sssss..ooo.",
    "........olllllooommmo.....ssss..",
    ".........ooooosssooo............",
    "..........ssss..................",
];

fn skeleton() -> Frame {
    let mut f = Frame::empty();
    for (y, row) in BONES.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            let c = match c {
                b'o' => rgba([66, 60, 54]),
                b'l' => rgba([236, 228, 206]),
                b'm' => rgba([208, 196, 170]),
                b'd' => rgba([164, 150, 126]),
                b's' => [20, 24, 18, 110],
                _ => continue,
            };
            f.set(x as i32, 15 + y as i32, c);
        }
    }
    f
}

/// The frames of one pose of one look, each `SPRITE` square RGBA. Nobody
/// asleep or down is seen from any side but above.
pub fn citizen_frames(look: CitizenLook, pose: Pose) -> Vec<Vec<u8>> {
    let pose = pose.for_stage(look.stage);
    if look.stage == LifeStage::Baby {
        return baby_frames(look, pose);
    }
    let still = |stance: Stance| figure(look, &stance);
    let shut = Stance {
        shut: true,
        ..Stance::default()
    };
    let flat = CitizenLook {
        facing: Facing::Front,
        ..look
    };
    let frames: Vec<Frame> = match pose {
        Pose::Idle => vec![
            still(Stance::default()),
            still(Stance {
                bob: 1,
                ..Stance::default()
            }),
            still(shut),
        ],
        Pose::Walk => (0..4).map(|i| still(walk(look, i))).collect(),
        Pose::Dig => armed(look, Tool::Pick),
        Pose::Chop => armed(look, Tool::Axe),
        Pose::Craft => armed(look, Tool::Hammer),
        Pose::Fight => armed(look, Tool::Sword),
        Pose::Smash => armed(look, Tool::WarHammer),
        Pose::Carry => (0..4)
            .map(|i| {
                still(Stance {
                    crate_load: true,
                    ..walk(look, i)
                })
            })
            .collect(),
        Pose::Sleep => vec![lying(flat, 0), lying(flat, 1)],
        Pose::Sit => [false, true]
            .into_iter()
            .map(|up| {
                still(Stance {
                    sit: true,
                    loaf: Some(up),
                    ..Stance::default()
                })
            })
            .collect(),
        Pose::Down => {
            let child = look.stage == LifeStage::Child;
            let mut f = fallen(&figure(flat, &shut), child);
            stain(&mut f);
            vec![f]
        }
        Pose::Mourn => vec![still(Stance {
            bow: if look.stage == LifeStage::Child { 1 } else { 2 },
            arms: [2, 2],
            ..Stance::default()
        })],
        Pose::Dead if look.shroud == Shroud::Bones => vec![skeleton()],
        Pose::Dead => {
            let mut f = fallen(&figure(flat, &shut), false);
            sheet(&mut f, look.shroud == Shroud::Sacking);
            vec![f]
        }
    };
    debug_assert_eq!(frames.len(), pose.frames());
    frames.into_iter().map(|f| f.0).collect()
}

fn baby_frames(look: CitizenLook, pose: Pose) -> Vec<Vec<u8>> {
    let base = figure(look, &Stance::default());
    let moved = |dx: i32, dy: i32| {
        let mut f = Frame::empty();
        for y in 0..S {
            for x in 0..S {
                f.set(x + dx, y + dy, base.get(x, y));
            }
        }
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
    use super::super::preview;
    use super::super::{Art, Baked, Folk, Outfit};
    use super::*;
    use sim::{Sex, material};

    fn look(folk: Folk, stage: LifeStage, sex: Sex, outfit: Outfit) -> CitizenLook {
        CitizenLook {
            folk,
            ..CitizenLook::colony(stage, sex, outfit)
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
    fn carried_bones_show_instead_of_a_crate() {
        let art = Baked::new();
        for facing in Facing::ALL {
            let with = |bones| {
                let look = look(Folk::Men, LifeStage::Adult, Sex::Male, Outfit::Tunic);
                let look = CitizenLook {
                    facing,
                    bones,
                    ..look
                };
                [Pose::Carry, Pose::Idle].map(|pose| art.citizen_frames(look, pose))
            };
            let [carry, idle] = with(None);
            let [bone, bone_idle] = with(Some(material::BONE));
            let [wyrm, _] = with(Some(material::WYRM_BONE));
            assert_ne!(carry, bone, "{facing:?}");
            assert_ne!(bone, wyrm, "{facing:?}");
            assert_eq!(idle, bone_idle, "{facing:?}");
        }
    }

    #[test]
    fn a_carried_statue_shows_in_its_own_colour_instead_of_a_crate() {
        let art = Baked::new();
        for facing in Facing::ALL {
            let with = |statue| {
                let look = look(Folk::Men, LifeStage::Adult, Sex::Male, Outfit::Tunic);
                let look = CitizenLook {
                    facing,
                    statue,
                    ..look
                };
                [Pose::Carry, Pose::Idle].map(|pose| art.citizen_frames(look, pose))
            };
            let [carry, idle] = with(None);
            let [gold, gold_idle] = with(Some(material::GOLD));
            let [marble, _] = with(Some(material::MARBLE));
            assert_ne!(carry, gold, "{facing:?}");
            assert_ne!(gold, marble, "{facing:?}");
            assert_eq!(idle, gold_idle, "{facing:?}");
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
            Pose::Smash,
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
        preview::loose(f, SPRITE)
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
    fn each_folk_has_its_own_outline_from_every_side() {
        let art = Baked::new();
        for facing in Facing::ALL {
            let outlines: Vec<(Folk, Vec<bool>)> = Folk::ALL
                .into_iter()
                .map(|folk| {
                    let look = CitizenLook {
                        facing,
                        ..look(folk, LifeStage::Adult, Sex::Male, Outfit::Tunic)
                    };
                    let frame = art.citizen_frames(look, Pose::Idle).remove(0);
                    (folk, frame.chunks(4).map(|p| p[3] != 0).collect())
                })
                .collect();
            for (i, (a, outline)) in outlines.iter().enumerate() {
                for (b, other) in &outlines[i + 1..] {
                    let apart = outline.iter().zip(other).filter(|(x, y)| x != y).count();
                    assert!(apart >= 12, "{a:?} and {b:?} from the {facing:?}: {apart}");
                }
            }
        }
    }

    #[test]
    fn the_three_sides_are_three_drawings() {
        let art = Baked::new();
        for look in CitizenLook::colony_variants() {
            let [front, back, side] = Facing::ALL.map(|facing| {
                art.citizen_frames(CitizenLook { facing, ..look }, Pose::Idle)
                    .remove(0)
            });
            if look.stage != LifeStage::Baby {
                assert_ne!(front, back, "{look:?}");
                assert_ne!(front, side, "{look:?}");
                assert_ne!(back, side, "{look:?}");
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

    /// Age shows in the hair alone, so the strips of those still dark at
    /// sixty are their children's too.
    #[test]
    fn an_elder_is_the_adult_gone_grey() {
        let art = Baked::new();
        for look in CitizenLook::colony_variants().filter(|l| l.stage == LifeStage::Adult) {
            let mut elder = CitizenLook {
                stage: LifeStage::Elder,
                ..look
            };
            let idle = |look| art.citizen_frames(look, Pose::Idle).remove(0);
            assert_eq!(idle(look), idle(elder), "{look:?}");
            elder.looks.grey = 2;
            let (a, e) = (idle(look), idle(elder));
            assert_ne!(a, e, "{look:?}");
            for (pa, pe) in a.as_chunks::<4>().0.iter().zip(e.as_chunks::<4>().0) {
                assert_eq!(pa[3], pe[3], "{look:?}: the shape differs");
            }
        }
    }

    mod sheets {
        use super::*;
        use crate::render::Folk;
        use crate::render::preview::{Canvas, gif};
        use std::path::Path;

        const GAP: usize = 2;

        /// One row of frames per pose, for a list of looks.
        fn sheet(path: &Path, looks: &[CitizenLook], poses: &[Pose], zoom: usize) {
            let cell = SPRITE * zoom + GAP * zoom;
            let cols: usize = poses.iter().map(|p| p.frames()).sum::<usize>() + poses.len();
            let mut canvas = Canvas::new(cols * cell, looks.len() * cell);
            for (row, &look) in looks.iter().enumerate() {
                let mut col = 0;
                for &pose in poses {
                    for f in citizen_frames(look, pose) {
                        canvas.blit((col * cell, row * cell), &f, SPRITE, zoom, false);
                        col += 1;
                    }
                    col += 1;
                }
            }
            canvas.save(path);
        }

        fn strip_gif(path: &Path, looks: &[CitizenLook], pose: Pose, zoom: usize, cycles: usize) {
            let cell = SPRITE * zoom;
            let frames: Vec<Canvas> = (0..pose.frames() * cycles)
                .map(|beat| {
                    let mut canvas = Canvas::new(cell * looks.len(), cell);
                    for (i, &look) in looks.iter().enumerate() {
                        let fs = citizen_frames(look, pose);
                        // Neighbours a beat apart, so the strip shows the phase too.
                        canvas.blit(
                            (i * cell, 0),
                            &fs[(beat + i) % fs.len()],
                            SPRITE,
                            zoom,
                            false,
                        );
                    }
                    canvas
                })
                .collect();
            gif(path, &frames, 12);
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
                    Pose::Sit,
                ] {
                    strip_gif(
                        &out.join(format!("{name}_{pose:?}_2x.gif")),
                        &looks,
                        pose,
                        2,
                        6,
                    );
                }
            }
        }
    }
}
