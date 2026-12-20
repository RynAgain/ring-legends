//! What the map overlays read: one value, 0 to 255, for each tile of a
//! level. Beauty, danger and room value are worked out when asked; traffic
//! is a decayed count of steps, saved and hashed.

use super::{Furniture, World};
use crate::Pos;
use std::collections::BTreeMap;

/// Ticks between traffic decay passes.
pub const TRAFFIC_PERIOD: u64 = 200;
/// What one step adds to a tile's traffic.
const TRAFFIC_STEP: u8 = 16;

/// Counts a step onto `p`.
pub(super) fn note_step(traffic: &mut BTreeMap<Pos, u8>, p: Pos) {
    let seen = traffic.entry(p).or_insert(0);
    *seen = seen.saturating_add(TRAFFIC_STEP);
}
/// Tiles from a threat that still count as in danger.
pub const DANGER_REACH: i32 = 6;
/// Beauty one decoration adds to each tile beside it, and its own.
const DECOR_BEAUTY: u32 = 2;

impl World {
    /// Fades traffic: each tile loses an eighth and one more, and tiles
    /// that reach nothing are forgotten.
    pub(super) fn fade_traffic(&mut self) {
        self.traffic.retain(|_, v| {
            *v -= *v / 8 + 1;
            *v > 0
        });
    }

    pub(super) fn hash_traffic(&self, h: &mut super::Fnv) {
        for (&p, &v) in &self.traffic {
            h.pos(p);
            h.write(u64::from(v));
        }
    }

    /// Recent footsteps on each tile of level `z`, row by row.
    pub fn traffic_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        for (&p, &v) in self.traffic.iter().filter(|(p, _)| p.z == z) {
            self.raise(&mut grid, p, u32::from(v));
        }
        grid
    }

    /// How fine each tile of level `z` looks: smoothed and engraved stone
    /// and chairs, tables and bookcases, felt on the tile and its eight
    /// neighbours.
    pub fn beauty_grid(&self, z: i32) -> Vec<u8> {
        let mut sums = vec![0u32; self.level_len()];
        let mut spread = |p: Pos, worth: u32| {
            for (dx, dy) in AROUND {
                self.add(&mut sums, p.offset(dx, dy, 0), worth);
            }
        };
        for p in self.smoothed.iter().filter(|p| p.z == z) {
            spread(*p, 1);
        }
        for (p, e) in self.engravings.iter().filter(|(p, _)| p.z == z) {
            spread(*p, 3 + e.quality as u32);
        }
        for (p, f) in self.furniture.iter().filter(|(p, _)| p.z == z) {
            if matches!(f, Furniture::Chair | Furniture::Table | Furniture::Bookcase) {
                spread(*p, DECOR_BEAUTY);
            }
        }
        sums.into_iter().map(|v| (v * 8).min(255) as u8).collect()
    }

    /// Nearness to what can hurt on level `z`: raiders and sneaks in
    /// sight, monsters and fire. 255 on top of it, fading to nothing at
    /// `DANGER_REACH` tiles.
    pub fn danger_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        let mut sources: Vec<Pos> = self
            .raiders()
            .iter()
            .filter(|(_, r)| !self.raider_hidden(r.band))
            .map(|(_, r)| r.pos)
            .collect();
        sources.extend(self.monsters().iter().map(|m| m.pos));
        sources.extend(self.fires().keys().copied());
        for at in sources.into_iter().filter(|p| p.z == z) {
            for dy in -DANGER_REACH..=DANGER_REACH {
                for dx in -DANGER_REACH..=DANGER_REACH {
                    let near = DANGER_REACH + 1 - dx.abs().max(dy.abs());
                    let level = (near * 255 / (DANGER_REACH + 1)) as u32;
                    self.raise(&mut grid, at.offset(dx, dy, 0), level);
                }
            }
        }
        grid
    }

    /// The worth of the room each tile of level `z` lies in, from
    /// [`World::room_value`]; 0 outside any zone.
    pub fn room_value_grid(&self, z: i32) -> Vec<u8> {
        let mut grid = self.blank_level();
        for (_, zone) in self.zones().iter() {
            let value = self.room_value(zone).min(255);
            for p in zone.area.positions().filter(|p| p.z == z) {
                self.raise(&mut grid, p, value);
            }
        }
        grid
    }

    fn level_len(&self) -> usize {
        let (w, h, _) = self.map.size();
        (w * h) as usize
    }

    fn blank_level(&self) -> Vec<u8> {
        vec![0; self.level_len()]
    }

    fn slot(&self, p: Pos) -> Option<usize> {
        let (w, h, _) = self.map.size();
        (p.x >= 0 && p.y >= 0 && p.x < w && p.y < h).then(|| (p.y * w + p.x) as usize)
    }

    /// Raises the tile's value to at least `v`.
    fn raise(&self, grid: &mut [u8], p: Pos, v: u32) {
        if let Some(i) = self.slot(p) {
            grid[i] = grid[i].max(v.min(255) as u8);
        }
    }

    fn add(&self, sums: &mut [u32], p: Pos, v: u32) {
        if let Some(i) = self.slot(p) {
            sums[i] += v;
        }
    }
}

const AROUND: [(i32, i32); 9] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];
