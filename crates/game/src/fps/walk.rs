//! Moving the eye: where it may go is where a citizen may step.

use super::scene::{Grid, Kind, LEVEL};
use sim::Pos;

/// Tiles a second, about a citizen's pace at normal speed.
pub const PACE: f32 = 3.0;
/// How close the eye comes to a wall.
const RADIUS: f32 = 0.25;
const EYE: f32 = 0.85;
/// Looking this far up or down, in radians, takes a stair.
const STEEP: f32 = 0.45;

/// Where the eye stands. `x` and `y` are map tiles, `z` the level stood on,
/// and `climb` how far up a stair towards the level above, under 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub x: f32,
    pub y: f32,
    pub z: i32,
    pub climb: f32,
    rising: bool,
}

impl Eye {
    pub fn at(p: Pos) -> Eye {
        Eye {
            x: p.x as f32 + 0.5,
            y: p.y as f32 + 0.5,
            z: p.z,
            climb: 0.0,
            rising: true,
        }
    }

    pub fn tile(&self) -> Pos {
        Pos::new(self.x.floor() as i32, self.y.floor() as i32, self.z)
    }

    /// How high the eye is, in tiles from the bottom of the map.
    pub fn height(&self, grid: &Grid) -> f32 {
        let p = self.tile();
        let slope = grid.slope(p).map_or(0.0, |(dx, dy)| {
            let (fx, fy) = (self.x - p.x as f32, self.y - p.y as f32);
            match (dx, dy) {
                (1, _) => fx,
                (-1, _) => 1.0 - fx,
                (_, 1) => fy,
                _ => 1.0 - fy,
            }
        });
        (self.z as f32 + slope + self.climb) * LEVEL + EYE
    }

    /// Walks `(dx, dy)` tiles, looking `pitch` radians above level.
    pub fn walk(&mut self, grid: &Grid, dx: f32, dy: f32, pitch: f32) {
        self.settle(grid);
        let far = dx.hypot(dy);
        let steps = (far / 0.1).ceil().max(1.0);
        for _ in 0..steps as u32 {
            if !self.climb_stair(grid, far / steps, pitch) {
                self.slide(grid, dx / steps, 0.0);
                self.slide(grid, 0.0, dy / steps);
            }
        }
    }

    /// Takes a stair under the eye. False when this step is a level one.
    fn climb_stair(&mut self, grid: &Grid, far: f32, pitch: f32) -> bool {
        if far == 0.0 {
            return false;
        }
        let here = self.tile();
        if self.climb == 0.0 {
            let joins = |to: Pos| {
                let (a, b) = (grid.cell(here), grid.cell(to));
                b.walkable() && (a.kind == Kind::Stair && b.kind == Kind::Stair || a.lift && b.lift)
            };
            if pitch > STEEP && joins(here.up()) {
                self.rising = true;
            } else if pitch < -STEEP && joins(here.down()) {
                self.z -= 1;
                self.climb = 0.999;
                self.rising = false;
            } else {
                return false;
            }
        } else if pitch.abs() > STEEP {
            self.rising = pitch > 0.0;
        }
        // Up the middle of the shaft, so the walls stay clear of the eye.
        let centre = |v: f32| v + (v.floor() + 0.5 - v).clamp(-far, far);
        (self.x, self.y) = (centre(self.x), centre(self.y));
        let rise = far / LEVEL;
        if self.rising {
            self.climb += rise;
            if self.climb >= 1.0 {
                self.z += 1;
                self.climb = 0.0;
            }
        } else {
            self.climb = (self.climb - rise).max(0.0);
        }
        true
    }

    /// The level reached by stepping from `from` to the column `to`: a
    /// level step, up off the top of a ramp, or down onto one.
    fn enter(grid: &Grid, from: Pos, to: (i32, i32)) -> Option<i32> {
        let (dx, dy) = (to.0 - from.x, to.1 - from.y);
        let q = Pos::new(to.0, to.1, from.z);
        if grid.walkable(q) {
            return Some(from.z);
        }
        if grid.slope(from) == Some((dx, dy)) {
            return Some(from.z + 1);
        }
        (grid.cell(q).kind == Kind::Open && grid.slope(q.down()) == Some((-dx, -dy)))
            .then_some(from.z - 1)
    }

    /// Moves along one axis, stopping short of what cannot be entered.
    fn slide(&mut self, grid: &Grid, dx: f32, dy: f32) {
        let here = self.tile();
        let (x, y) = (self.x + dx, self.y + dy);
        let lead = |v: f32, d: f32| (v + RADIUS.copysign(d)).floor() as i32;
        let edges = |v: f32| [(v - RADIUS).floor() as i32, (v + RADIUS).floor() as i32];
        let blocked = if dx != 0.0 {
            let column = lead(x, dx);
            column != here.x
                && edges(self.y).iter().any(|&row| {
                    let from = Pos::new(here.x, row, self.z);
                    Self::enter(grid, from, (column, row)).is_none()
                })
        } else if dy != 0.0 {
            let row = lead(y, dy);
            row != here.y
                && edges(self.x).iter().any(|&column| {
                    let from = Pos::new(column, here.y, self.z);
                    Self::enter(grid, from, (column, row)).is_none()
                })
        } else {
            return;
        };
        if blocked {
            return;
        }
        let to = (x.floor() as i32, y.floor() as i32);
        if to != (here.x, here.y) {
            let Some(z) = Self::enter(grid, here, to) else {
                return;
            };
            self.z = z;
        }
        (self.x, self.y) = (x, y);
    }

    /// Puts the eye somewhere to stand when the ground under it has gone.
    pub fn settle(&mut self, grid: &Grid) {
        let here = self.tile();
        let held = grid.walkable(here) || self.climb > 0.0 && grid.walkable(here.up());
        if held {
            return;
        }
        let near = (0..=3).flat_map(|r: i32| {
            let ring = (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy)));
            ring.filter(move |&(dx, dy)| dx.abs().max(dy.abs()) == r)
        });
        let depth = grid.size.2;
        for (dx, dy) in near {
            let mut levels = (0..depth)
                .map(|d| here.offset(dx, dy, -d))
                .chain((1..depth).map(|d| here.offset(dx, dy, d)));
            if let Some(p) = levels.find(|&p| grid.walkable(p)) {
                *self = Eye::at(p);
                return;
            }
        }
    }
}
