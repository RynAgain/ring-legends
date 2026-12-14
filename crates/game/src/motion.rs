//! Where creatures are drawn. The sim moves them a whole tile at a time;
//! the client glides each sprite across the step over the ticks the step
//! takes, so movement reads as walking rather than hopping.

use crate::render::TILE;
use bevy::prelude::*;
use sim::Pos;
use std::hash::{Hash, Hasher};

/// Steps longer than this many tiles (a load, being pushed aside by a
/// wall) jump instead of sliding across the map.
const MAX_GLIDE: i32 = 3;
/// How far a creature stands from its tile's centre, in world units.
const SPREAD: f32 = TILE as f32 * 3.0 / 16.0;
/// Height of the walking bob, in world units.
const BOB: f32 = TILE as f32 * 1.5 / 16.0;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: Vec2,
    to: Vec2,
    /// Sim time the step began, in ticks.
    start: f32,
    ticks: f32,
    tile: Pos,
    pub facing_left: bool,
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
        }
    }

    /// Starts gliding to `tile`, drawn at `to`, if the creature moved
    /// there. A step taken mid-glide starts from where it is drawn now.
    pub fn follow(&mut self, tile: Pos, to: Vec2, now: f32, ticks: f32) {
        if tile == self.tile {
            return;
        }
        let far = tile.z != self.tile.z
            || (tile.x - self.tile.x).abs() > MAX_GLIDE
            || (tile.y - self.tile.y).abs() > MAX_GLIDE;
        let here = self.at(now);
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
        };
    }

    fn progress(&self, now: f32) -> f32 {
        ((now - self.start) / self.ticks).clamp(0.0, 1.0)
    }

    pub fn at(&self, now: f32) -> Vec2 {
        self.from.lerp(self.to, self.progress(now))
    }

    /// Where to draw the sprite: the glide plus a bob while it walks.
    pub fn drawn(&self, now: f32) -> Vec2 {
        let t = self.progress(now);
        let bob = if self.from == self.to || t >= 1.0 {
            0.0
        } else {
            (t * std::f32::consts::PI).sin() * BOB
        };
        self.at(now) + Vec2::new(0.0, bob)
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
        assert!(g.drawn(12.0).y > 0.0, "bobs mid-step");
        assert_eq!(g.at(14.0), v1);
        assert_eq!(g.drawn(20.0), v1);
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
