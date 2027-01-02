//! Which pose a citizen is drawn in, and which frame of it, each moment.
//! Both are pure: the pose from what the sim says the citizen is doing,
//! the frame from the glide, the sim clock and who it is, so a paused
//! game holds still and neighbours do not move as one.

use crate::MOVE_TICKS;
use crate::motion::{Glide, Who};
use crate::render::{CreaturePose, Pose};
use bevy::prelude::Component;
use sim::{Care, CitizenId, DOWN_AT, Furniture, ItemKind, LifeStage, Need, STRIKE_TICKS, World};

/// The sim clock as the animation sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// Sim time in ticks, with the fraction of the tick under way.
    pub now: f32,
    /// Ticks per second at the speed in force; zero while paused.
    pub ticks_per_sec: f32,
}

impl Clock {
    /// Ticks in `secs` seconds of play at this speed. A paused clock
    /// counts as the slowest speed, though it does not advance.
    fn ticks(self, secs: f32) -> f32 {
        secs * self.ticks_per_sec.max(10.0)
    }
}

/// Where a creature is in its step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// How far through the step, 1 once it has arrived.
    pub progress: f32,
    /// Alternates with each tile walked, so the feet take turns.
    pub odd: bool,
}

/// What the sim says about a citizen, boiled down to what the art shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Mid-step, or steps left on the path.
    pub walking: bool,
    /// Asleep on the sleep spot, or lying in a hospital bed.
    pub lying: bool,
    /// The tile under them is a bed.
    pub in_bed: bool,
    pub carrying: bool,
    /// Wounded past standing.
    pub down: bool,
    /// Able to fight, with a raider or monster beside them.
    pub fighting: bool,
    /// Carries a war hammer.
    pub hammer: bool,
    /// On a chair, or eating where they stand.
    pub seated: bool,
    /// Standing at the grave of someone they mourn.
    pub mourning: bool,
    pub felling: bool,
    pub digging: bool,
    /// Building, crafting, engraving, smoothing or cleaning.
    pub making: bool,
}

/// What a citizen is doing as the art shows it. `moving` says the sprite
/// is mid-step, which the sim's path alone does not: the last step of a
/// path has no path left while its glide is still under way.
pub fn facts_of(world: &World, id: CitizenId, moving: bool) -> Facts {
    let Some(c) = world.citizens().get(id) else {
        return Facts::default();
    };
    let walking = moving || !c.path.is_empty();
    let patient = matches!(c.care, Some(Care::Patient { bed }) if bed == c.pos);
    Facts {
        walking,
        lying: world.asleep(id) || (!walking && patient),
        in_bed: world.furniture().get(&c.pos) == Some(&Furniture::Bed),
        carrying: c.haul.is_some_and(|h| h.carrying)
            || c.build.is_some_and(|b| {
                b.fetch.is_some_and(|f| f.carrying) || b.item.is_some_and(|i| i.carrying)
            })
            || c.craft.is_some_and(|k| {
                k.fetch.is_some_and(|f| f.carrying) || k.barrel.is_some_and(|i| i.carrying)
            })
            || c.carry.is_some_and(|k| k.carrying)
            || c.crew.is_some_and(|k| k.carrying)
            || world.bearing(id).is_some(),
        down: c.body.harm() >= DOWN_AT,
        fighting: c.body.can_fight() && foe_beside(world, c.pos),
        hammer: c.arms.worn.iter().any(|w| w.kind == ItemKind::Hammer),
        seated: world.furniture().get(&c.pos) == Some(&Furniture::Chair)
            || c.errand
                .is_some_and(|e| e.need == Need::Hunger && e.at == c.pos),
        mourning: world.mourning_at(id).is_some(),
        felling: c.fell.is_some(),
        digging: c.job.is_some_and(|j| world.jobs().get(j).is_some()),
        making: c.build.is_some()
            || c.craft.is_some()
            || c.engrave.is_some()
            || c.smooth.is_some()
            || c.clean.is_some(),
    }
}

fn fight_pose(hammer: bool) -> Pose {
    if hammer { Pose::Smash } else { Pose::Fight }
}

/// The pose for what a citizen is doing, most pressing first.
pub fn pose_from(f: Facts) -> Pose {
    if f.lying {
        return if f.in_bed { Pose::Sleep } else { Pose::Down };
    }
    if f.walking {
        return if f.carrying { Pose::Carry } else { Pose::Walk };
    }
    if f.down {
        Pose::Down
    } else if f.fighting {
        fight_pose(f.hammer)
    } else if f.seated {
        Pose::Sit
    } else if f.mourning {
        Pose::Mourn
    } else if f.felling {
        Pose::Chop
    } else if f.digging {
        Pose::Dig
    } else if f.making {
        Pose::Craft
    } else if f.carrying {
        Pose::Carry
    } else {
        Pose::Idle
    }
}

pub fn pose_of(world: &World, id: CitizenId, moving: bool) -> Pose {
    pose_from(facts_of(world, id, moving))
}

/// A raider or monster in reach: the eight neighbours on one level. (The
/// sim also asks that a diagonal have both corners open.)
fn foe_beside(world: &World, at: sim::Pos) -> bool {
    let near = |p: sim::Pos| p.z == at.z && (p.x - at.x).abs() <= 1 && (p.y - at.y).abs() <= 1;
    world.raiders().iter().any(|(_, r)| near(r.pos)) || world.monsters().iter().any(|m| near(m.pos))
}

/// Which frame of a look's strip to show now: the citizen's pose (as far
/// as the stage is drawn in it) and its frame, as an index into the strip.
pub fn strip_index(
    world: &World,
    id: CitizenId,
    stage: LifeStage,
    glide: &Glide,
    clock: Clock,
) -> usize {
    let pose = pose_of(world, id, glide.moving(clock.now)).for_stage(stage);
    let step = step_of(glide, clock.now);
    let frame = frame_index(pose, step, clock, Who::citizen(id));
    pose.start(stage) + frame.min(pose.frames() - 1)
}

/// Where `glide` is in its step at `now`.
pub fn step_of(glide: &Glide, now: f32) -> Step {
    let tile = glide.tile();
    Step {
        progress: glide.progress(now),
        odd: (tile.x + tile.y) & 1 == 1,
    }
}

/// A flash of colour on a citizen who has just taken a wound. The sim
/// keeps no record of a blow landing, only the wounds, so the flash is
/// read off the wounds growing.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Flinch {
    harm: u8,
    until: f32,
}

impl Flinch {
    pub fn new(harm: u8) -> Flinch {
        Flinch { harm, until: 0.0 }
    }

    /// Notes the citizen's wounds at `clock`; whether to flash now.
    pub fn flashing(&mut self, harm: u8, clock: Clock) -> bool {
        if harm > self.harm {
            self.until = clock.now + clock.ticks(0.25);
        }
        self.harm = harm;
        clock.now < self.until
    }
}

/// Resting looks over the idle cycle: still, a breath, a blink.
const IDLE: [usize; 18] = [0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0];

/// Which frame of `pose` to show: an index into the pose's own frames.
pub fn frame_index(pose: Pose, step: Step, clock: Clock, who: Who) -> usize {
    let n = pose.frames();
    let phase = who.seed();
    // Frames of a cycle that runs `secs` a frame, started at a different
    // moment for each creature.
    let cycle = |secs: f32| {
        let per = clock.ticks(secs).max(1.0);
        let at = clock.now / per + (phase % 1000) as f32 / 1000.0 * n as f32;
        at.floor().max(0.0) as usize % n
    };
    match pose {
        Pose::Walk | Pose::Carry => walk_beat(step, clock, phase),
        Pose::Idle => {
            let per = clock.ticks(0.4).max(1.0);
            let at = clock.now / per + (phase % IDLE.len() as u32) as f32;
            IDLE[at.floor().max(0.0) as usize % IDLE.len()]
        }
        Pose::Dig | Pose::Chop | Pose::Craft => cycle(0.18),
        Pose::Fight | Pose::Smash => {
            if clock.ticks_per_sec <= 30.0 {
                // The sim lands a blow when `tick + index` is a multiple
                // of STRIKE_TICKS: that is frame 2, the strike.
                let per = STRIKE_TICKS as f32 / 4.0;
                let at = (clock.now + who.index() as f32) / per + 2.0;
                (at.floor().max(0.0) as usize) % n
            } else {
                cycle(0.2)
            }
        }
        Pose::Sleep => cycle(1.2),
        Pose::Sit => cycle(0.7),
        Pose::Down | Pose::Dead | Pose::Mourn => 0,
    }
}

/// The walk's four frames: lift a foot, put it down, lift the other,
/// put it down; two to a tile. Faster speeds make a step too short to
/// show both, then one, then none, so a run does not flicker.
fn walk_beat(step: Step, clock: Clock, phase: u32) -> usize {
    step_beat(step, clock, phase, MOVE_TICKS as f32)
}

/// The same for a creature whose step takes `step_ticks`.
fn step_beat(step: Step, clock: Clock, phase: u32, step_ticks: f32) -> usize {
    let odd = step.odd ^ (phase & 0x80 != 0);
    let base = if odd { 2 } else { 0 };
    let secs = step_ticks / clock.ticks_per_sec.max(10.0);
    if secs < 0.06 {
        1
    } else if secs < 0.2 || step.progress >= 1.0 {
        base + usize::from(step.progress >= 1.0)
    } else {
        base + usize::from(step.progress >= 0.5)
    }
}

/// Resting looks of an animal or monster over its idle cycle: still, a
/// breath, a flick of the head.
const CREATURE_IDLE: [usize; 20] = [0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 0, 0];

/// An animal's frame of its strip, from how it is moving. Walking beats
/// with each tile, as a citizen's does, at the pace of its own step;
/// standing it breathes, each animal at a moment of its own.
pub fn animal_index(moving: bool, step_ticks: f32, step: Step, clock: Clock, who: Who) -> usize {
    if moving {
        CreaturePose::Walk.start() + step_beat(step, clock, who.seed(), step_ticks)
    } else {
        CreaturePose::Idle.start() + idle_beat(clock, who)
    }
}

fn idle_beat(clock: Clock, who: Who) -> usize {
    let per = clock.ticks(0.4).max(1.0);
    let at = clock.now / per + (who.seed() % CREATURE_IDLE.len() as u32) as f32;
    CREATURE_IDLE[at.floor().max(0.0) as usize % CREATURE_IDLE.len()]
}

/// What a raider is doing, as far as the art goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaiderFacts {
    pub moving: bool,
    /// Wounded to the point of going down.
    pub down: bool,
    /// A colonist in reach.
    pub fighting: bool,
    /// Carries a war hammer.
    pub hammer: bool,
}

/// The pose picker for raiders: down beats fighting beats walking.
pub fn raider_pose(f: RaiderFacts) -> Pose {
    if f.down {
        Pose::Down
    } else if f.fighting {
        fight_pose(f.hammer)
    } else if f.moving {
        Pose::Walk
    } else {
        Pose::Idle
    }
}

/// A raider's frame of its strip (see [`crate::render::RAIDER_POSES`]).
pub fn raider_index(f: RaiderFacts, step: Step, clock: Clock, who: Who) -> usize {
    let pose = raider_pose(f);
    crate::render::raider_start(pose) + frame_index(pose, step, clock, who).min(pose.frames() - 1)
}

/// What a monster is doing, as far as the art goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonsterFacts {
    pub moving: bool,
    /// A colonist in reach.
    pub fighting: bool,
}

/// The pose picker for monsters.
pub fn monster_pose(f: MonsterFacts) -> CreaturePose {
    if f.fighting {
        CreaturePose::Attack
    } else if f.moving {
        CreaturePose::Walk
    } else {
        CreaturePose::Idle
    }
}

/// A monster's frame of its strip (walk, idle, attack). The sim lands a
/// monster's blow when `tick + id` is a multiple of `STRIKE_TICKS`
/// (`monsters_trade_blows`, sim/src/world/monster.rs): that is the
/// strike frame, with the wind-up before it and the recovery after.
pub fn monster_index(f: MonsterFacts, step: Step, clock: Clock, who: Who) -> usize {
    let pose = monster_pose(f);
    match pose {
        CreaturePose::Walk => pose.start() + step_beat(step, clock, who.seed(), MOVE_TICKS as f32),
        CreaturePose::Idle => pose.start() + idle_beat(clock, who),
        CreaturePose::Attack => {
            let beat = STRIKE_TICKS as f32;
            if clock.ticks_per_sec > 30.0 {
                let per = clock.ticks(0.2).max(1.0);
                return pose.start() + (clock.now / per).floor().max(0.0) as usize % 3;
            }
            let at = (clock.now + who.index() as f32).rem_euclid(beat);
            // The blow is the one tick the sim lands it on; the recovery
            // follows, a rest, then the wind-up for the next.
            let part = if at < 1.0 {
                0
            } else if at < 3.0 {
                1
            } else if at < beat - 3.0 {
                2
            } else {
                3
            };
            match part {
                0 => pose.start() + 1,
                1 => pose.start() + 2,
                2 => CreaturePose::Idle.start(),
                _ => pose.start(),
            }
        }
    }
}

/// The way (map steps, y south) a citizen standing at their business
/// faces: the table by their chair, a foe or their work beside them, or
/// someone near to talk with. Nothing leaves them as they were.
pub fn toward(world: &World, id: CitizenId) -> Option<(i32, i32)> {
    let c = world.citizens().get(id)?;
    let at = c.pos;
    if world.furniture().get(&at) == Some(&Furniture::Chair) {
        let table = [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .find(|&(x, y)| {
                let beside = sim::Pos {
                    x: at.x + x,
                    y: at.y + y,
                    ..at
                };
                world.furniture().get(&beside) == Some(&Furniture::Table)
            });
        if table.is_some() {
            return table;
        }
    }
    let way = |p: sim::Pos| ((p.x - at.x).signum(), (p.y - at.y).signum());
    // Work up to two tiles off is faced; farther is still being walked to.
    let near = |p: &sim::Pos| {
        let off = (p.x - at.x).abs().max((p.y - at.y).abs());
        (1..=2).contains(&off) && (p.z - at.z).abs() <= 1
    };
    if let Some(foe) = foe_near(world, at) {
        return Some(way(foe));
    }
    let work = [
        c.job.and_then(|j| world.jobs().get(j)).map(|j| j.target),
        c.build.map(|b| b.site),
        c.craft.map(|k| k.shop),
        c.fell.map(|f| f.tree),
        c.clean.map(|k| k.at),
        c.engrave.map(|e| e.at),
        c.smooth.map(|s| s.at),
        c.farm.map(|f| f.plot),
        c.forage.map(|f| f.bush),
        c.hunt
            .and_then(|h| world.animals().get(h.animal))
            .map(|a| a.pos),
        c.pray.map(|p| p.at),
        c.revel.map(|r| r.at),
        c.reading.map(|r| r.at),
        world.mourning_at(id),
        c.errand.map(|e| e.at),
    ];
    if let Some(at) = work.into_iter().flatten().find(near) {
        return Some(way(at));
    }
    if !c.idle() || world.asleep(id) {
        return None;
    }
    world
        .citizens()
        .iter()
        .filter(|&(other, o)| other != id && o.idle() && !world.asleep(other))
        .map(|(_, o)| o.pos)
        .filter(|p| p.z == at.z && *p != at)
        .map(|p| ((p.x - at.x).abs().max((p.y - at.y).abs()), p))
        .filter(|&(off, _)| off <= TALK_RANGE)
        .min_by_key(|&(off, p)| (off, p))
        .map(|(_, p)| way(p))
}

/// How near two idle people stand to be talking, as the sim's bonds take
/// it.
const TALK_RANGE: i32 = 4;

/// The way a raider faces: a colonist beside them.
pub fn raider_toward(world: &World, at: sim::Pos) -> Option<(i32, i32)> {
    world
        .citizens()
        .iter()
        .map(|(_, c)| c.pos)
        .find(|p| p.z == at.z && *p != at && (p.x - at.x).abs() <= 1 && (p.y - at.y).abs() <= 1)
        .map(|p| ((p.x - at.x).signum(), (p.y - at.y).signum()))
}

/// A raider or monster in reach, if any.
fn foe_near(world: &World, at: sim::Pos) -> Option<sim::Pos> {
    let near = |p: &sim::Pos| {
        p.z == at.z && *p != at && (p.x - at.x).abs() <= 1 && (p.y - at.y).abs() <= 1
    };
    world
        .raiders()
        .iter()
        .map(|(_, r)| r.pos)
        .chain(world.monsters().iter().map(|m| m.pos))
        .find(near)
}

/// A colonist in reach of `at`: the eight neighbours on one level.
pub fn citizen_beside(world: &World, at: sim::Pos) -> bool {
    world
        .citizens()
        .iter()
        .any(|(_, c)| c.pos.z == at.z && (c.pos.x - at.x).abs() <= 1 && (c.pos.y - at.y).abs() <= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(now: f32) -> Clock {
        Clock {
            now,
            ticks_per_sec: 10.0,
        }
    }

    fn at(progress: f32) -> Step {
        Step {
            progress,
            odd: false,
        }
    }

    #[test]
    fn a_walk_moves_forward_with_the_step_and_alternates_feet() {
        let who = Who::monster(3);
        let c = clock(100.0);
        let first = frame_index(Pose::Walk, at(0.1), c, who);
        let second = frame_index(Pose::Walk, at(0.7), c, who);
        assert_eq!(second, first + 1, "foot up, then down");
        let odd = Step {
            progress: 0.1,
            odd: true,
        };
        assert_eq!(
            frame_index(Pose::Walk, odd, c, who) % 2,
            first % 2,
            "the next tile lifts the other foot"
        );
        assert_ne!(frame_index(Pose::Walk, odd, c, who), first);
        let steps: Vec<usize> = (0..10)
            .map(|i| frame_index(Pose::Walk, at(i as f32 / 10.0), c, who))
            .collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
    }

    #[test]
    fn a_fast_run_shows_fewer_frames_so_it_does_not_flicker() {
        let who = Who::monster(3);
        let speed = |ticks_per_sec| Clock {
            now: 50.0,
            ticks_per_sec,
        };
        let seen = |c| -> Vec<usize> {
            let mut v: Vec<usize> = (0..10)
                .map(|i| frame_index(Pose::Walk, at(i as f32 / 10.0), c, who))
                .collect();
            v.dedup();
            v
        };
        assert_eq!(seen(speed(10.0)).len(), 2);
        assert_eq!(seen(speed(30.0)).len(), 1);
        assert_eq!(seen(speed(90.0)), vec![1]);
    }

    #[test]
    fn a_paused_game_holds_every_pose_still() {
        let paused = Clock {
            now: 123.4,
            ticks_per_sec: 0.0,
        };
        for pose in Pose::ALL {
            for i in 0..8 {
                let who = Who::monster(i);
                let a = frame_index(pose, at(1.0), paused, who);
                let b = frame_index(pose, at(1.0), paused, who);
                assert_eq!(a, b, "{pose:?}");
                assert!(a < pose.frames(), "{pose:?}");
            }
        }
    }

    #[test]
    fn work_poses_cycle_through_every_frame_as_time_runs() {
        let who = Who::monster(5);
        for pose in [
            Pose::Dig,
            Pose::Chop,
            Pose::Craft,
            Pose::Fight,
            Pose::Sleep,
            Pose::Sit,
        ] {
            let seen: std::collections::BTreeSet<usize> = (0..400)
                .map(|t| frame_index(pose, at(1.0), clock(t as f32 / 2.0), who))
                .collect();
            assert_eq!(seen.len(), pose.frames(), "{pose:?} {seen:?}");
        }
        let idle: std::collections::BTreeSet<usize> = (0..800)
            .map(|t| frame_index(Pose::Idle, at(1.0), clock(t as f32), who))
            .collect();
        assert_eq!(idle.len(), 3, "rest, breathe and blink");
    }

    #[test]
    fn a_fighter_strikes_on_the_beat_the_sim_lands_blows() {
        let who = Who::citizen_for_tests(7);
        for tick in 0..32 {
            let struck = (tick + 7) % STRIKE_TICKS == 0;
            let frame = frame_index(Pose::Fight, at(1.0), clock(tick as f32), who);
            assert_eq!(frame == 2 && struck, struck, "tick {tick} frame {frame}");
        }
    }

    #[test]
    fn neighbours_are_out_of_phase() {
        let c = clock(300.0);
        for pose in [Pose::Idle, Pose::Walk, Pose::Dig, Pose::Sleep] {
            let frames: std::collections::BTreeSet<usize> = (0..24)
                .map(|i| frame_index(pose, at(0.2), c, Who::monster(i)))
                .collect();
            assert!(frames.len() > 1, "{pose:?} moves as one: {frames:?}");
        }
        assert_ne!(Who::monster(1).seed() % 1000, Who::monster(2).seed() % 1000);
    }

    #[test]
    fn what_a_citizen_does_picks_the_pose() {
        let on = |f: Facts| pose_from(f);
        let f = Facts::default();
        assert_eq!(on(f), Pose::Idle);
        assert_eq!(on(Facts { walking: true, ..f }), Pose::Walk);
        assert_eq!(
            on(Facts {
                walking: true,
                carrying: true,
                ..f
            }),
            Pose::Carry
        );
        assert_eq!(
            on(Facts {
                carrying: true,
                ..f
            }),
            Pose::Carry
        );
        assert_eq!(on(Facts { digging: true, ..f }), Pose::Dig);
        assert_eq!(
            on(Facts {
                mourning: true,
                ..f
            }),
            Pose::Mourn
        );
        assert_eq!(on(Facts { felling: true, ..f }), Pose::Chop);
        assert_eq!(on(Facts { making: true, ..f }), Pose::Craft);
        assert_eq!(
            on(Facts {
                fighting: true,
                ..f
            }),
            Pose::Fight
        );
        assert_eq!(
            on(Facts {
                fighting: true,
                hammer: true,
                ..f
            }),
            Pose::Smash
        );
        assert_eq!(on(Facts { hammer: true, ..f }), Pose::Idle);
        assert_eq!(on(Facts { seated: true, ..f }), Pose::Sit);
        assert_eq!(on(Facts { down: true, ..f }), Pose::Down);
        let asleep = Facts { lying: true, ..f };
        assert_eq!(on(asleep), Pose::Down, "on the ground");
        assert_eq!(
            on(Facts {
                in_bed: true,
                ..asleep
            }),
            Pose::Sleep
        );
        // The most pressing wins: a hurt fighter lies down, a walker walks
        // before any work.
        assert_eq!(
            on(Facts {
                down: true,
                fighting: true,
                digging: true,
                ..f
            }),
            Pose::Down
        );
        assert_eq!(
            on(Facts {
                walking: true,
                digging: true,
                making: true,
                ..f
            }),
            Pose::Walk
        );
        assert_eq!(
            on(Facts {
                fighting: true,
                digging: true,
                ..f
            }),
            Pose::Fight
        );
    }

    #[test]
    fn the_poses_of_a_running_colony_follow_what_its_citizens_do() {
        let mut sim = crate::new_sim(1, crate::AREA);
        let mut seen = std::collections::BTreeSet::new();
        for tick in 0..900 {
            sim.world.step();
            if tick % 3 != 0 {
                continue;
            }
            for (id, c) in sim.world.citizens().iter() {
                let f = facts_of(&sim.world, id, false);
                let pose = pose_from(f);
                assert_eq!(f.walking, !c.path.is_empty(), "tick {tick}");
                if !c.path.is_empty() && !f.lying {
                    assert!(matches!(pose, Pose::Walk | Pose::Carry), "{pose:?}");
                }
                if sim.world.asleep(id) {
                    assert!(matches!(pose, Pose::Sleep | Pose::Down), "{pose:?}");
                }
                seen.insert(pose);
            }
        }
        assert!(seen.contains(&Pose::Idle), "{seen:?}");
        assert!(seen.len() >= 2, "{seen:?}");
    }

    #[test]
    fn what_a_raider_does_picks_the_pose() {
        let f = RaiderFacts::default();
        let on = raider_pose;
        assert_eq!(on(f), Pose::Idle);
        assert_eq!(on(RaiderFacts { moving: true, ..f }), Pose::Walk);
        assert_eq!(
            on(RaiderFacts {
                fighting: true,
                ..f
            }),
            Pose::Fight
        );
        assert_eq!(
            on(RaiderFacts {
                moving: true,
                fighting: true,
                ..f
            }),
            Pose::Fight
        );
        assert_eq!(on(RaiderFacts { down: true, ..f }), Pose::Down);
        assert_eq!(
            on(RaiderFacts {
                down: true,
                moving: true,
                fighting: true,
                hammer: false,
            }),
            Pose::Down,
            "the most pressing wins"
        );
    }

    #[test]
    fn what_a_monster_does_picks_the_pose() {
        let f = MonsterFacts::default();
        assert_eq!(monster_pose(f), CreaturePose::Idle);
        assert_eq!(
            monster_pose(MonsterFacts { moving: true, ..f }),
            CreaturePose::Walk
        );
        assert_eq!(
            monster_pose(MonsterFacts {
                fighting: true,
                ..f
            }),
            CreaturePose::Attack
        );
        assert_eq!(
            monster_pose(MonsterFacts {
                moving: true,
                fighting: true
            }),
            CreaturePose::Attack
        );
    }

    fn people(at: &[(i32, i32)]) -> World {
        let map = sim::Map::layered(1, 1, 1, 10, &mut sim::Rng::new(1));
        let mut w = World::new(map);
        w.set_migration(false);
        for &(x, y) in at {
            w.submit(sim::Command::SpawnCitizen {
                at: sim::Pos::new(x, y, 10),
            });
        }
        w.apply_pending();
        w
    }

    fn first(w: &World) -> CitizenId {
        w.citizens().iter().next().expect("spawned").0
    }

    #[test]
    fn a_sitter_faces_the_table_beside_the_chair() {
        for way in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let mut w = people(&[(8, 8)]);
            let put = |w: &mut World, (x, y): (i32, i32), furniture| {
                w.submit(sim::Command::PlaceFurniture {
                    area: sim::Area::single(sim::Pos::new(x, y, 10)),
                    furniture,
                });
            };
            put(&mut w, (8, 8), Furniture::Chair);
            put(&mut w, (8 + way.0, 8 + way.1), Furniture::Table);
            w.apply_pending();
            assert_eq!(toward(&w, first(&w)), Some(way));
        }
    }

    #[test]
    fn the_idle_face_whoever_is_near_enough_to_talk() {
        let alone = people(&[(8, 8)]);
        assert_eq!(toward(&alone, first(&alone)), None);
        let pair = people(&[(8, 8), (8 + TALK_RANGE, 8)]);
        assert_eq!(toward(&pair, first(&pair)), Some((1, 0)));
        let apart = people(&[(8, 8), (9 + TALK_RANGE, 8)]);
        assert_eq!(toward(&apart, first(&apart)), None);
    }

    #[test]
    fn a_monster_strikes_on_the_beat_the_sim_lands_blows() {
        let fighting = MonsterFacts {
            fighting: true,
            ..Default::default()
        };
        for id in [0u32, 3, 7, 11] {
            let who = Who::monster(id);
            let strike = CreaturePose::Attack.start() + 1;
            for tick in 0..64u32 {
                for fraction in [0.0, 0.5] {
                    let frame =
                        monster_index(fighting, at(1.0), clock(tick as f32 + fraction), who);
                    let lands = (tick + id) % STRIKE_TICKS as u32 == 0;
                    assert_eq!(frame == strike, lands, "id {id} tick {tick}+{fraction}");
                }
            }
            let frames: std::collections::BTreeSet<usize> = (0..64)
                .map(|t| monster_index(fighting, at(1.0), clock(t as f32), who))
                .collect();
            assert!(frames.contains(&CreaturePose::Attack.start()), "wind-up");
            assert!(
                frames.contains(&(CreaturePose::Attack.start() + 2)),
                "recovery"
            );
        }
    }

    #[test]
    fn animals_and_monsters_stay_in_their_strip_and_out_of_step() {
        let c = clock(300.0);
        let strip = CreaturePose::strip_len(true);
        for i in 0..24 {
            let who = Who::animal_for_tests(i);
            assert!(animal_index(true, 4.0, at(0.2), c, who) < CreaturePose::strip_len(false));
            assert!(animal_index(false, 4.0, at(0.2), c, who) < CreaturePose::strip_len(false));
            for facts in [
                MonsterFacts::default(),
                MonsterFacts {
                    moving: true,
                    ..Default::default()
                },
                MonsterFacts {
                    fighting: true,
                    ..Default::default()
                },
            ] {
                assert!(monster_index(facts, at(0.2), c, Who::monster(i)) < strip);
            }
        }
        for moving in [false, true] {
            let seen: std::collections::BTreeSet<usize> = (0..24)
                .map(|i| animal_index(moving, 4.0, at(0.2), c, Who::animal_for_tests(i)))
                .collect();
            assert!(
                seen.len() > 1,
                "animals move as one (moving {moving}): {seen:?}"
            );
        }
        let mut idle = std::collections::BTreeSet::new();
        for t in 0..600 {
            idle.insert(animal_index(
                false,
                4.0,
                at(1.0),
                clock(t as f32),
                Who::monster(3),
            ));
        }
        assert_eq!(idle.len(), 3, "rest, breathe and flick: {idle:?}");
    }
}
