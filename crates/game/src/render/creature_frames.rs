//! Animal and monster animation frames. Like the citizens', every frame is
//! made from the one hand-drawn base sprite (tame and wild palettes, every
//! species, the great beasts at 64 by 64), so the art stays as it was
//! approved and only moves: the legs are lifted and swung a pixel or two
//! at a time, the body above them settles, breathes and sways, and a
//! monster leans back and lunges for a blow.

use super::pixel::MonsterShape;
use super::{Art, MonsterLook};
use sim::{BeastKind, Species};

/// What a creature's strip has frames for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreaturePose {
    Walk,
    Idle,
    Attack,
}

impl CreaturePose {
    pub const ALL: [CreaturePose; 3] =
        [CreaturePose::Walk, CreaturePose::Idle, CreaturePose::Attack];

    pub const fn frames(self) -> usize {
        match self {
            CreaturePose::Walk => 4,
            CreaturePose::Idle | CreaturePose::Attack => 3,
        }
    }

    /// Whether animals of the wild (as opposed to monsters) are drawn so.
    pub const fn animal(self) -> bool {
        !matches!(self, CreaturePose::Attack)
    }

    /// Where the pose's frames begin in a strip.
    pub const fn start(self) -> usize {
        match self {
            CreaturePose::Walk => 0,
            CreaturePose::Idle => CreaturePose::Walk.frames(),
            CreaturePose::Attack => CreaturePose::Idle.start() + CreaturePose::Idle.frames(),
        }
    }

    /// Frames in the strip of an animal (`false`) or a monster (`true`).
    pub const fn strip_len(monster: bool) -> usize {
        if monster {
            CreaturePose::Attack.start() + CreaturePose::Attack.frames()
        } else {
            CreaturePose::Attack.start()
        }
    }
}

/// How one base drawing is taken apart to move.
#[derive(Clone, Copy, Debug)]
pub struct Rig {
    /// The first row of the legs.
    top: i32,
    /// Columns of each leg that moves; anything else stays with the body.
    legs: &'static [(i32, i32)],
    /// Pixels a leg swings, and lifts, in a step.
    swing: i32,
    lift: i32,
    /// How far the top of the body sways when it idles.
    sway: i32,
    /// How far the top leans into a blow, and how far the whole body goes.
    lean: i32,
    lunge: i32,
}

const FERNSTAG: Rig = Rig {
    top: 23,
    legs: &[(3, 9), (15, 18), (19, 25)],
    swing: 2,
    lift: 2,
    sway: 1,
    lean: 0,
    lunge: 0,
};
const BURROWHOP: Rig = Rig {
    top: 22,
    legs: &[(5, 13), (17, 22)],
    swing: 2,
    lift: 2,
    sway: 1,
    lean: 0,
    lunge: 0,
};
const TUSKHOG: Rig = Rig {
    top: 22,
    legs: &[(4, 10), (18, 25)],
    swing: 2,
    lift: 2,
    sway: 1,
    lean: 0,
    lunge: 0,
};
const SPIDER: Rig = Rig {
    top: 19,
    legs: &[(2, 6), (7, 10)],
    swing: 1,
    lift: 1,
    sway: 1,
    lean: 1,
    lunge: 1,
};
const CRAWLER: Rig = Rig {
    top: 25,
    legs: &[(3, 6), (8, 11), (13, 16), (18, 21), (23, 26)],
    swing: 1,
    lift: 1,
    sway: 1,
    lean: 1,
    lunge: 0,
};
const DEMON: Rig = Rig {
    top: 54,
    legs: &[(27, 38), (39, 48)],
    swing: 2,
    lift: 3,
    sway: 2,
    lean: 6,
    lunge: 3,
};
const WYRM: Rig = Rig {
    top: 55,
    legs: &[(17, 32), (35, 48)],
    swing: 2,
    lift: 3,
    sway: 2,
    lean: 6,
    lunge: 3,
};
const GIANT: Rig = Rig {
    top: 51,
    legs: &[(25, 36), (37, 52)],
    swing: 2,
    lift: 3,
    sway: 1,
    lean: 2,
    lunge: 2,
};
const ROC: Rig = Rig {
    top: 54,
    legs: &[(27, 38), (39, 50)],
    swing: 2,
    lift: 3,
    sway: 2,
    lean: 3,
    lunge: 3,
};
const HYDRA: Rig = Rig {
    top: 58,
    legs: &[(2, 9), (10, 22), (29, 41), (42, 54)],
    swing: 0,
    lift: 2,
    sway: 2,
    lean: 6,
    lunge: 2,
};
const TITAN: Rig = Rig {
    top: 55,
    legs: &[(22, 35), (36, 58)],
    swing: 1,
    lift: 2,
    sway: 1,
    lean: 4,
    lunge: 2,
};

pub fn animal_rig(species: Species) -> Rig {
    match species {
        Species::Fernstag | Species::GiantElk => FERNSTAG,
        Species::Burrowhop
        | Species::Pallidhop
        | Species::DireWolf
        | Species::GiantEagle
        | Species::GiantSpider => BURROWHOP,
        _ => TUSKHOG,
    }
}

pub fn monster_rig(look: MonsterLook) -> Rig {
    match look.shape {
        MonsterShape::CaveSpider => SPIDER,
        MonsterShape::CaveCrawler => CRAWLER,
        MonsterShape::Beast(kind) => match kind {
            BeastKind::Demon => DEMON,
            BeastKind::Wyrm => WYRM,
            BeastKind::Giant => GIANT,
            BeastKind::Roc => ROC,
            BeastKind::Hydra => HYDRA,
            _ => TITAN,
        },
    }
}

/// One move of the body: where each leg is, how the rest sits.
struct Move {
    /// Per leg: sideways swing and lift.
    legs: Vec<(i32, i32)>,
    /// The body drops this many pixels.
    sink: i32,
    /// The top of the body leans this far (the feet stay put).
    shear: i32,
    /// The whole body, legs apart, slides this far.
    shift: i32,
}

fn alpha(rgba: &[u8], side: usize, x: i32, y: i32) -> bool {
    rgba[(y as usize * side + x as usize) * 4 + 3] > 0
}

fn pose_frame(base: &[u8], side: usize, rig: &Rig, mv: &Move) -> Vec<u8> {
    let s = side as i32;
    let mut out = vec![0u8; base.len()];
    // Which pixels were put down by a leg, for tidying a toe left alone.
    let mut by_leg = vec![false; side * side];
    let mut put = |out: &mut Vec<u8>, x: i32, y: i32, from: usize, leg: bool| {
        if (0..s).contains(&x) && (0..s).contains(&y) {
            let to = (y as usize * side + x as usize) * 4;
            out[to..to + 4].copy_from_slice(&base[from..from + 4]);
            by_leg[to / 4] = leg;
        }
    };
    let leg_of = |x: i32, y: i32| {
        if y < rig.top {
            return None;
        }
        rig.legs.iter().position(|&(a, b)| (a..=b).contains(&x))
    };
    let first = (0..s)
        .find(|&y| (0..s).any(|x| alpha(base, side, x, y)))
        .unwrap_or(0);
    let last = (0..s)
        .rev()
        .find(|&y| (0..s).any(|x| alpha(base, side, x, y)))
        .unwrap_or(s - 1);
    let height = (last - rig.top).max(1);
    for y in rig.top..s {
        for x in 0..s {
            let Some(g) = leg_of(x, y).filter(|_| alpha(base, side, x, y)) else {
                continue;
            };
            let (swing, lift) = mv.legs[g];
            let dx = (swing as f32 * (y - rig.top) as f32 / height as f32).round() as i32;
            put(
                &mut out,
                x + dx,
                y - lift,
                (y as usize * side + x as usize) * 4,
                true,
            );
        }
    }
    let reach = (rig.top - first).max(1) as f32;
    for y in 0..s {
        let weight = if y < rig.top {
            (rig.top - y) as f32 / reach
        } else {
            0.0
        };
        let own: Vec<i32> = (0..s)
            .filter(|&x| alpha(base, side, x, y) && leg_of(x, y).is_none())
            .collect();
        let (Some(&lo), Some(&hi)) = (own.first(), own.last()) else {
            continue;
        };
        let dx = ((mv.shear as f32 * weight).round() as i32 + mv.shift).clamp(-lo, s - 1 - hi);
        for &x in &own {
            put(
                &mut out,
                x + dx,
                y + mv.sink,
                (y as usize * side + x as usize) * 4,
                false,
            );
        }
    }
    for y in 0..s {
        for x in 0..s {
            let lone = (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    (dx == 0 && dy == 0)
                        || !(0..s).contains(&(x + dx))
                        || !(0..s).contains(&(y + dy))
                        || !alpha(&out, side, x + dx, y + dy)
                })
            });
            if lone
                && (by_leg[y as usize * side + x as usize] || y >= rig.top)
                && alpha(&out, side, x, y)
            {
                out[(y as usize * side + x as usize) * 4 + 3] = 0;
            }
        }
    }
    out
}

/// The frames of a pose, from the base drawing.
pub fn pose_frames(base: &[u8], side: usize, rig: &Rig, pose: CreaturePose) -> Vec<Vec<u8>> {
    let legs = rig.legs.len();
    let still = |sink, shear, shift| Move {
        legs: vec![(0, 0); legs],
        sink,
        shear,
        shift,
    };
    let (s, l) = (rig.swing, rig.lift);
    match pose {
        CreaturePose::Walk => (0..4)
            .map(|f| {
                let cycle = [(s, 0), (0, 0), (-s, l), (0, l)];
                pose_frame(
                    base,
                    side,
                    rig,
                    &Move {
                        legs: (0..legs).map(|g| cycle[(f + 2 * (g % 2)) % 4]).collect(),
                        sink: i32::from(f % 2 == 0),
                        shear: 0,
                        shift: 0,
                    },
                )
            })
            .collect(),
        CreaturePose::Idle => [still(0, 0, 0), still(1, 0, 0), still(0, rig.sway, 0)]
            .iter()
            .map(|m| pose_frame(base, side, rig, m))
            .collect(),
        CreaturePose::Attack => [
            still(1, -(rig.lean / 2), 0),
            still(0, rig.lean, rig.lunge),
            still(0, rig.lean / 3, rig.lunge / 2),
        ]
        .iter()
        .map(|m| pose_frame(base, side, rig, m))
        .collect(),
    }
}

fn join(side: usize, frames: &[Vec<u8>]) -> Vec<u8> {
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

/// An animal's walk and idle frames, side by side in one image.
pub fn animal_strip(art: &dyn Art, species: Species, tame: bool) -> Vec<u8> {
    let (base, side, rig) = (
        art.animal(species, tame),
        art.sprite_px(),
        animal_rig(species),
    );
    let frames: Vec<Vec<u8>> = CreaturePose::ALL
        .into_iter()
        .filter(|p| p.animal())
        .flat_map(|p| pose_frames(&base, side, &rig, p))
        .collect();
    join(side, &frames)
}

/// A monster's walk, idle and attack frames, side by side in one image.
pub fn monster_strip(art: &dyn Art, look: MonsterLook) -> Vec<u8> {
    let (base, side, rig) = (art.monster(look), look.side(), monster_rig(look));
    let frames: Vec<Vec<u8>> = CreaturePose::ALL
        .into_iter()
        .flat_map(|p| pose_frames(&base, side, &rig, p))
        .collect();
    join(side, &frames)
}

/// The poses a raider is drawn in, in the order of its strip: the same
/// frames as a citizen's, so a raider picks its pose as a citizen does.
pub const RAIDER_POSES: [super::Pose; 5] = [
    super::Pose::Idle,
    super::Pose::Walk,
    super::Pose::Fight,
    super::Pose::Down,
    super::Pose::Smash,
];

/// Where a raider's pose begins in its strip.
pub fn raider_start(pose: super::Pose) -> usize {
    RAIDER_POSES
        .iter()
        .take_while(|&&p| p != pose)
        .map(|p| p.frames())
        .sum()
}

pub fn raider_strip_len() -> usize {
    RAIDER_POSES.iter().map(|p| p.frames()).sum()
}

/// A raider's idle, walk, fight, down and hammer frames, side by side.
pub fn raider_strip(art: &dyn Art, look: super::CitizenLook) -> Vec<u8> {
    let frames: Vec<Vec<u8>> = RAIDER_POSES
        .into_iter()
        .flat_map(|p| art.citizen_frames(look, p))
        .collect();
    join(art.sprite_px(), &frames)
}

#[cfg(test)]
mod tests {
    use super::super::preview::loose;
    use super::super::{Baked, CitizenLook, Folk, Pose, citizen_frames};
    use super::*;
    use sim::Sex;

    fn frames_of(strip: &[u8], side: usize, n: usize) -> Vec<Vec<u8>> {
        (0..n)
            .map(|i| {
                let mut f = vec![0u8; side * side * 4];
                for y in 0..side {
                    let from = (y * n + i) * side * 4;
                    f[y * side * 4..(y + 1) * side * 4]
                        .copy_from_slice(&strip[from..from + side * 4]);
                }
                f
            })
            .collect()
    }

    fn differ(a: &[u8], b: &[u8]) -> usize {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .filter(|(p, q)| p != q)
            .count()
    }

    /// Every strip, with the art it is made from, the side of a frame and
    /// the poses it holds.
    /// A creature's name, its strip, the side of a frame, the frames in the
    /// strip and its base drawing.
    type Strip = (String, Vec<u8>, usize, usize, Vec<u8>);

    fn every_strip() -> Vec<Strip> {
        let art = Baked::new();
        let mut all = Vec::new();
        for s in Species::EVERY {
            for tame in [false, true] {
                all.push((
                    format!("{s:?} tame {tame}"),
                    animal_strip(&art, s, tame),
                    32,
                    CreaturePose::strip_len(false),
                    art.animal(s, tame),
                ));
            }
        }
        for l in MonsterLook::every() {
            all.push((
                format!("{l:?}"),
                monster_strip(&art, l),
                l.side(),
                CreaturePose::strip_len(true),
                art.monster(l),
            ));
        }
        all
    }

    #[test]
    fn every_frame_is_the_size_of_its_drawing_and_opaque() {
        for (name, strip, side, n, base) in every_strip() {
            assert_eq!(strip.len(), side * side * 4 * n, "{name}: strip size");
            for (i, f) in frames_of(&strip, side, n).iter().enumerate() {
                assert_eq!(f.len(), base.len(), "{name} frame {i}: size");
                assert!(
                    f.as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| p[3] == 0 || p[3] == 255),
                    "{name} frame {i}: a pixel is half see-through"
                );
                assert!(
                    f.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
                    "{name} {i}: empty"
                );
            }
        }
    }

    /// A pose may not cut anything off that the standing drawing does not
    /// already have apart.
    #[test]
    fn no_pixel_floats_free_of_the_figure_on_creatures() {
        for (name, strip, side, n, base) in every_strip() {
            let allowed = loose(&base, side).len();
            for (i, f) in frames_of(&strip, side, n).iter().enumerate() {
                let cut = loose(f, side);
                assert!(
                    cut.len() <= allowed,
                    "{name} frame {i} has {} pixels cut off (the drawing has {allowed}) at {:?}",
                    cut.len(),
                    &cut[..cut.len().min(8)]
                );
            }
        }
    }

    #[test]
    fn a_creature_that_idles_keeps_its_drawing_and_one_that_walks_moves() {
        for (name, strip, side, n, base) in every_strip() {
            let f = frames_of(&strip, side, n);
            assert_eq!(
                f[CreaturePose::Idle.start()],
                base,
                "{name}: idle starts at rest"
            );
            let least = if name.contains("Cave") {
                2
            } else if side == 32 {
                6
            } else {
                30
            };
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                assert!(
                    differ(&f[a], &f[b]) >= least,
                    "{name}: walk frames {a} and {b} differ by {}",
                    differ(&f[a], &f[b])
                );
            }
            for i in 1..3 {
                assert!(
                    differ(
                        &f[CreaturePose::Idle.start()],
                        &f[CreaturePose::Idle.start() + i]
                    ) >= 2,
                    "{name}: idle frame {i} is the resting one"
                );
            }
            if n == CreaturePose::strip_len(true) {
                let strike = &f[CreaturePose::Attack.start() + 1];
                assert!(
                    differ(&base, strike) >= 8,
                    "{name}: the strike is a pose of its own"
                );
            }
        }
    }

    /// A raider's strip holds the citizen's frames of its poses, in the
    /// order the picker counts them.
    #[test]
    fn a_raider_strip_is_the_citizen_frames_of_its_poses() {
        let art = Baked::new();
        let look = CitizenLook {
            folk: Folk::Orc,
            ..CitizenLook::colony(
                super::super::LifeStage::Adult,
                Sex::Female,
                super::super::Outfit::Mail,
            )
        };
        let strip = frames_of(&raider_strip(&art, look), 32, raider_strip_len());
        for pose in RAIDER_POSES {
            for (i, f) in citizen_frames(look, pose).iter().enumerate() {
                assert_eq!(&strip[raider_start(pose) + i], f, "{pose:?} frame {i}");
            }
        }
        assert_eq!(raider_start(Pose::Idle), 0);
        assert_eq!(
            raider_start(Pose::Smash) + Pose::Smash.frames(),
            raider_strip_len()
        );
    }
}
