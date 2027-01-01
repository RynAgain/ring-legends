//! Where creatures are drawn. The sim moves them a whole tile at a time;
//! the client glides each sprite across the step over the ticks the step
//! takes, so movement reads as walking rather than hopping.

use crate::render::TILE;
use bevy::prelude::*;
use sim::{Pos, World};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

/// Steps longer than this many tiles (a load, being pushed aside by a
/// wall) jump instead of sliding across the map.
const MAX_GLIDE: i32 = 3;
/// How far a creature stands from its tile's centre, in world units.
const SPREAD: f32 = TILE as f32 * 3.0 / 16.0;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: Vec2,
    to: Vec2,
    /// Sim time the step began, in ticks.
    start: f32,
    ticks: f32,
    tile: Pos,
    pub facing_left: bool,
    /// The way faced on the map, y south: the last step, or what was last
    /// turned to. The view's own, never the sim's.
    pub way: (i32, i32),
}

impl Glide {
    pub fn standing(tile: Pos, at: Vec2) -> Glide {
        Glide {
            from: at,
            to: at,
            start: 0.0,
            ticks: 1.0,
            tile,
            facing_left: false,
            way: (0, 1),
        }
    }

    /// Starts gliding to `tile`, drawn at `to`, if the creature moved
    /// there. A step taken mid-glide starts from where it is drawn now.
    pub fn follow(&mut self, tile: Pos, to: Vec2, now: f32, ticks: f32) {
        if tile == self.tile && to == self.to {
            return;
        }
        let far = tile.z != self.tile.z
            || (tile.x - self.tile.x).abs() > MAX_GLIDE
            || (tile.y - self.tile.y).abs() > MAX_GLIDE;
        let here = self.at(now);
        let step = (
            (tile.x - self.tile.x).signum(),
            (tile.y - self.tile.y).signum(),
        );
        if step != (0, 0) {
            self.way = step;
        }
        if tile.x != self.tile.x {
            self.facing_left = tile.x < self.tile.x;
        }
        *self = Glide {
            from: if far { to } else { here },
            to,
            start: now,
            ticks: ticks.max(1.0),
            tile,
            facing_left: self.facing_left,
            way: self.way,
        };
    }

    /// How far through the step, from 0 to 1. A creature that has arrived
    /// or never moved is at 1.
    pub fn progress(&self, now: f32) -> f32 {
        ((now - self.start) / self.ticks).clamp(0.0, 1.0)
    }

    pub fn at(&self, now: f32) -> Vec2 {
        self.from.lerp(self.to, self.progress(now))
    }

    /// Whether a step is under way, so the sprite is walking.
    pub fn moving(&self, now: f32) -> bool {
        self.from != self.to && self.progress(now) < 1.0
    }

    /// The step under way, on the map (y south).
    pub fn heading(&self) -> Vec2 {
        let step = self.to - self.from;
        Vec2::new(step.x, -step.y)
    }

    /// The tile the step ends on.
    pub fn tile(&self) -> Pos {
        self.tile
    }
}

/// Which creature, across every kind that stands on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Who(u8, u32);

impl Who {
    pub fn citizen(id: sim::CitizenId) -> Who {
        Who(0, id.index())
    }
    pub fn animal(id: sim::AnimalId) -> Who {
        Who(1, id.index())
    }
    pub fn raider(id: sim::RaiderId) -> Who {
        Who(2, id.index())
    }
    pub fn monster(id: u32) -> Who {
        Who(3, id)
    }
    pub fn body(id: sim::PersonId) -> Who {
        Who(4, id)
    }

    #[cfg(test)]
    pub fn animal_for_tests(index: u32) -> Who {
        Who(1, index)
    }

    #[cfg(test)]
    pub fn citizen_for_tests(index: u32) -> Who {
        Who(0, index)
    }

    /// The creature's index among its kind.
    pub fn index(self) -> u32 {
        self.1
    }

    /// A number that differs from one creature to the next, to put their
    /// animations out of step: neighbours do not move as one.
    pub fn seed(self) -> u32 {
        let mut h = (u32::from(self.0) << 28) ^ self.1.wrapping_mul(0x9E37_79B1);
        h ^= h >> 15;
        h = h.wrapping_mul(0x85EB_CA6B);
        h ^ (h >> 13)
    }
}

/// Who stands on each tile, so a crowd can be fanned out instead of piled
/// on one spot.
pub struct Crowd(BTreeMap<Pos, Vec<Who>>);

impl Crowd {
    pub fn of(world: &World) -> Crowd {
        let mut tiles: BTreeMap<Pos, Vec<Who>> = BTreeMap::new();
        let mut add = |p: Pos, who: Who| tiles.entry(p).or_default().push(who);
        for (id, c) in world.citizens().iter() {
            if world.baby_carrier(id).is_none() {
                add(c.pos, Who::citizen(id));
            }
        }
        for (id, a) in world.animals().iter() {
            add(a.pos, Who::animal(id));
        }
        for (id, r) in world.raiders().iter() {
            add(r.pos, Who::raider(id));
        }
        for m in world.monsters() {
            add(m.pos, Who::monster(m.id));
        }
        for list in tiles.values_mut() {
            list.sort();
        }
        Crowd(tiles)
    }

    /// Where `who` stands on tile `p`: the pattern slot when others share
    /// the tile, nothing otherwise.
    pub fn slot(&self, p: Pos, who: Who) -> Option<Vec2> {
        let list = self.0.get(&p).filter(|l| l.len() > 1)?;
        let index = list.iter().position(|&w| w == who)?;
        Some(fan(list.len(), index))
    }

    /// Where to draw `who` on tile `p`: its slot in a crowd, else a fixed
    /// spot near the centre.
    pub fn spot(&self, center: (f32, f32), p: Pos, who: Who) -> Vec2 {
        match self.slot(p, who) {
            Some(offset) => Vec2::new(center.0, center.1) + offset,
            None => spot(center, who),
        }
    }
}

/// Most slots in the pattern; a bigger crowd shares the last ones.
const MAX_SLOTS: usize = 9;

/// Offset of slot `index` of `count` on a tile: two side by side, three
/// as a triangle, more as a grid up to three wide.
pub fn fan(count: usize, index: usize) -> Vec2 {
    let t = TILE as f32;
    let (dx, dy) = (t * 0.25, t * 0.2);
    let index = index.min(MAX_SLOTS - 1);
    match count.min(MAX_SLOTS) {
        0 | 1 => Vec2::ZERO,
        2 => Vec2::new(if index == 0 { -dx } else { dx }, 0.0),
        3 => match index {
            0 => Vec2::new(-dx, -dy / 2.0),
            1 => Vec2::new(dx, -dy / 2.0),
            _ => Vec2::new(0.0, dy),
        },
        n => {
            let cols = if n == 4 { 2 } else { 3 };
            let rows = n.div_ceil(cols);
            let (col, row) = (index % cols, index / cols);
            Vec2::new(
                (col as f32 - (cols - 1) as f32 / 2.0) * dx,
                ((rows - 1) as f32 / 2.0 - row as f32) * dy,
            )
        }
    }
}

/// Draw depth of creatures. Lower on screen is in front; two at the same
/// height are told apart by who they are, so they never trade places from
/// one frame to the next. The band sits above items and furniture (7) and
/// the selection marker (9), below nothing else in the world.
pub struct Depth {
    bottom: f32,
    span: f32,
}

const DEPTH_BASE: f32 = 9.1;
const DEPTH_BAND: f32 = 0.8;
/// Tie-break slots inside one height step.
const TIE_SLOTS: u32 = 16;

impl Depth {
    pub fn new(map_size: (i32, i32, i32)) -> Depth {
        let height = (map_size.1 * TILE) as f32 + 4.0 * TILE as f32;
        Depth {
            bottom: -height / 2.0,
            span: height,
        }
    }

    fn step(&self) -> f32 {
        DEPTH_BAND / self.span
    }

    /// Depth of `who` drawn at height `y`.
    pub fn of(&self, y: f32, who: Who) -> f32 {
        let up = ((y - self.bottom) / self.span).clamp(0.0, 1.0);
        let tie = (who.1.wrapping_mul(7).wrapping_add(u32::from(who.0) * 3)) % TIE_SLOTS;
        DEPTH_BASE
            + DEPTH_BAND * (1.0 - up)
            + self.step() * (tie as f32 + 0.5) / (TIE_SLOTS as f32 * 2.0)
    }

    /// In front of something drawn at `z`, but behind anyone lower down.
    pub fn above(&self, z: f32) -> f32 {
        z + self.step() * 0.5
    }
}

/// A fixed spot near the tile centre for each creature, so a group on
/// one tile or one row does not stand in a perfect line.
pub fn spot(center: (f32, f32), id: impl Hash) -> Vec2 {
    let mut h = std::hash::DefaultHasher::new();
    id.hash(&mut h);
    let bits = h.finish();
    let unit = |b: u64| (b & 0xff) as f32 / 255.0 * 2.0 - 1.0;
    Vec2::new(center.0, center.1) + Vec2::new(unit(bits), unit(bits >> 8)) * SPREAD
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32) -> (Pos, Vec2) {
        (Pos::new(x, 0, 0), Vec2::new(x as f32 * 16.0, 0.0))
    }

    #[test]
    fn a_step_glides_over_its_ticks_and_rests_at_the_end() {
        let (p0, v0) = at(0);
        let (p1, v1) = at(1);
        let mut g = Glide::standing(p0, v0);
        g.follow(p1, v1, 10.0, 4.0);
        assert_eq!(g.at(10.0), v0);
        assert_eq!(g.at(12.0), v0.lerp(v1, 0.5));
        assert!(g.moving(12.0), "walks mid-step");
        assert_eq!(g.at(14.0), v1);
        assert!(!g.moving(20.0));
        assert_eq!(g.at(20.0), v1);
        assert!(!g.facing_left);
    }

    #[test]
    fn a_step_mid_glide_starts_from_where_it_is_drawn() {
        let (p0, v0) = at(0);
        let (p1, v1) = at(1);
        let mut g = Glide::standing(p1, v1);
        g.follow(p0, v0, 0.0, 2.0);
        let mid = g.at(1.0);
        let (p2, v2) = at(-1);
        g.follow(p2, v2, 1.0, 2.0);
        assert_eq!(g.at(1.0), mid);
        assert!(g.facing_left);
        g.follow(p2, v2, 1.5, 2.0);
        assert_eq!(g.at(3.0), v2, "same tile again restarts nothing");
    }

    #[test]
    fn the_way_faced_is_kept_when_standing_still() {
        let (p0, v0) = at(0);
        let mut glide = Glide::standing(p0, v0);
        assert_eq!(glide.way, (0, 1), "a newcomer faces down the map");
        let north = Pos { y: p0.y - 1, ..p0 };
        glide.follow(north, v0 + Vec2::Y, 0.0, 4.0);
        assert_eq!(glide.way, (0, -1));
        glide.follow(north, v0 + Vec2::Y, 100.0, 4.0);
        assert!(!glide.moving(100.0));
        assert_eq!(glide.way, (0, -1));
    }

    #[test]
    fn long_jumps_and_level_changes_snap() {
        let (p0, v0) = at(0);
        let (p9, v9) = at(9);
        let mut g = Glide::standing(p0, v0);
        g.follow(p9, v9, 0.0, 3.0);
        assert_eq!(g.at(0.0), v9);
        g.follow(p9.up(), v9, 1.0, 3.0);
        assert_eq!(g.at(1.0), v9);
    }

    #[test]
    fn spots_stay_near_the_centre_and_differ_by_creature() {
        let a = spot((8.0, 8.0), 1u32);
        let b = spot((8.0, 8.0), 2u32);
        assert_ne!(a, b);
        assert_eq!(a, spot((8.0, 8.0), 1u32));
        for s in [a, b] {
            assert!((s - Vec2::splat(8.0)).abs().max_element() <= SPREAD);
        }
    }
}
