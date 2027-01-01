//! Stairwells. The player picks columns and the levels they join; the
//! colony works out each tile, bottom up: dig a stair where it is rock,
//! build one where it is open. One flight is one tile at a time, so a
//! stair is always there to stand on or climb from for the next.

use super::World;
use crate::{Area, DigKind, DigOrder, MaterialId, Picks, Piece, Pos, Shape};

impl World {
    /// Stairwells still being made: bottom tile to the highest level.
    pub fn stairwells(&self) -> &std::collections::BTreeMap<Pos, i32> {
        &self.wells
    }

    /// Joins the levels of `area` by stairs in every column of it.
    pub(super) fn plan_stairwell(&mut self, area: Area, material: Option<MaterialId>) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let (lo, hi) = (area.min().z, area.max().z);
        for y in area.min().y..=area.max().y {
            for x in area.min().x..=area.max().x {
                let bottom = Pos::new(x, y, lo);
                let top = self.wells.entry(bottom).or_insert(hi);
                *top = (*top).max(hi);
                match material.filter(|&m| Piece::Stair.takes(m)) {
                    Some(m) => self.well_picks.insert(bottom, m),
                    None => self.well_picks.remove(&bottom),
                };
            }
        }
        self.advance_stairwells();
    }

    /// Forgets the stairwells that touch `area`.
    pub(super) fn cancel_stairwells(&mut self, area: Area) {
        self.wells.retain(|&bottom, &mut top| {
            let column = (area.min().x..=area.max().x).contains(&bottom.x)
                && (area.min().y..=area.max().y).contains(&bottom.y);
            !(column && bottom.z <= area.max().z && top >= area.min().z)
        });
        let wells = &self.wells;
        self.well_picks.retain(|p, _| wells.contains_key(p));
    }

    /// Whether a stairwell still being made covers `p`.
    pub(super) fn in_stairwell(&self, p: Pos) -> bool {
        self.wells
            .iter()
            .any(|(b, &top)| (b.x, b.y) == (p.x, p.y) && (b.z..=top).contains(&p.z))
    }

    /// Orders the lowest tile of each stairwell that is not a stair yet.
    pub(super) fn advance_stairwells(&mut self) {
        let wells: Vec<(Pos, i32)> = self.wells.iter().map(|(&b, &t)| (b, t)).collect();
        for (bottom, top) in wells {
            let next = (bottom.z..=top)
                .map(|z| Pos::new(bottom.x, bottom.y, z))
                .find(|&p| self.map.get(p).is_none_or(|t| t.shape() != Shape::Stair));
            let Some(p) = next else {
                self.wells.remove(&bottom);
                self.well_picks.remove(&bottom);
                continue;
            };
            let picks = Picks::from(self.well_picks.get(&bottom).copied());
            match self.map.get(p).map(|t| t.shape()) {
                Some(Shape::Ramp) => {
                    let tile = self.map.get(p).expect("just matched");
                    self.map.set(p, tile.with_shape(Shape::Stair));
                    self.reach.rebuild(&self.map);
                    self.reach_version += 1;
                }
                Some(Shape::Wall) if self.dug_from_above(p, top) => {
                    self.add_site_of(p.up(), Piece::Stair, picks);
                }
                Some(Shape::Wall) => {
                    self.add_job(p, DigOrder::new(DigKind::Stair));
                }
                Some(Shape::Floor | Shape::Open) => self.add_site_of(p, Piece::Stair, picks),
                _ => {}
            }
        }
    }

    /// Whether rock at `p` can only be reached through the well's floor
    /// above it, which must become a stair first for a miner to stand on.
    fn dug_from_above(&self, p: Pos, top: i32) -> bool {
        let above = p.up();
        let floor_above = above.z <= top
            && self
                .map
                .get(above)
                .is_some_and(|t| t.shape() == Shape::Floor);
        let walled_in = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .all(|(dx, dy)| {
                !self
                    .map
                    .get(p.offset(dx, dy, 0))
                    .is_some_and(|t| t.walkable())
            });
        floor_above && walled_in
    }

    /// Turns each stair in `area` into a ramp where there is open space
    /// above it, and each ramp into a stair. No material is used.
    pub(super) fn swap_slopes(&mut self, area: Area) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let mut changed = false;
        for p in area.positions() {
            let tile = self.map.get(p).expect("area is clamped to the map");
            let open_above = self
                .map
                .get(p.up())
                .is_some_and(|t| t.shape() == Shape::Open);
            let to = match tile.shape() {
                Shape::Stair if open_above => Shape::Ramp,
                Shape::Ramp => Shape::Stair,
                _ => continue,
            };
            if self.job_at.contains_key(&p) || self.in_stairwell(p) {
                continue;
            }
            self.map.set(p, tile.with_shape(to));
            self.drop_stair_above_unfit(p);
            changed = true;
        }
        if changed {
            self.reach.rebuild(&self.map);
            self.reach_version += 1;
        }
    }
}
