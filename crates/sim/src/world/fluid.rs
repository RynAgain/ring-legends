//! Poured water that flows. A tile holds 0 to 7 units of water. Water
//! falls through open air and stairs, then evens out sideways, one unit
//! at a time, until each tile is within one unit of its neighbours.
//!
//! Only active tiles are looked at. A tile that moved water, or sits beside
//! one that did, stays active for the next pass; one that settled sleeps and
//! costs nothing. Every `WAKE_PERIOD` ticks every wet tile is woken once,
//! so water finds a way round a wall that was dug or a floor that was made.
//! The active list is a cache: a loaded game wakes every wet tile.
//!
//! Lakes and rivers are not sources, so a shore never floods. A lake takes
//! in any water that reaches it. Magma is not in the map yet.

use std::collections::{BTreeMap, BTreeSet};

use super::World;
use crate::{Area, Pos, Shape, Tile, material};

/// The deepest a tile can hold.
pub const MAX_DEPTH: u8 = 7;
/// Ticks between flow passes.
pub const FLOW_PERIOD: u64 = 5;
/// Ticks between waking every wet tile.
pub const WAKE_PERIOD: u64 = 500;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Where water is and which tiles are still moving.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Fluid {
    pub(super) depth: BTreeMap<Pos, u8>,
    #[serde(skip)]
    active: BTreeSet<Pos>,
    #[serde(skip)]
    woken: bool,
}

impl Fluid {
    pub(super) fn wake_all(&mut self) {
        self.active.extend(self.depth.keys().copied());
    }
}

/// Water can lie on anything but rock and walls and the open water of a lake.
fn holds_water(shape: Shape) -> bool {
    !matches!(shape, Shape::Wall | Shape::Liquid)
}

impl World {
    /// Water on each tile, 1 to 7.
    pub fn water_depth(&self, p: Pos) -> u8 {
        self.fluid.depth.get(&p).copied().unwrap_or(0)
    }

    pub fn flowing_water(&self) -> &BTreeMap<Pos, u8> {
        &self.fluid.depth
    }

    /// How many wet tiles are still being worked out.
    pub fn water_active(&self) -> usize {
        self.fluid.active.len()
    }

    pub(super) fn pour_water(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let Some(tile) = self.map.get(p) else {
                continue;
            };
            if !on {
                self.drain_tile(p);
            } else if holds_water(tile.shape()) {
                self.fluid.depth.insert(p, MAX_DEPTH);
                self.wake_around(p);
            }
        }
    }

    /// Takes the water off a tile that became a wall.
    pub(super) fn drain_tile(&mut self, p: Pos) {
        if self.fluid.depth.remove(&p).is_some() {
            self.wake_around(p);
        }
    }

    fn wake_around(&mut self, p: Pos) {
        let active = &mut self.fluid.active;
        active.insert(p);
        for (dx, dy) in SIDES {
            active.insert(p.offset(dx, dy, 0));
        }
        active.insert(p.up());
        active.insert(p.down());
    }

    pub(super) fn flow_water(&mut self) {
        if !self.fluid.woken {
            self.fluid.woken = true;
            self.fluid.wake_all();
        }
        if self.tick % WAKE_PERIOD == 2 {
            self.fluid.wake_all();
            self.silt_floors();
        }
        if self.fluid.active.is_empty() {
            return;
        }
        let cells = std::mem::take(&mut self.fluid.active);
        for p in cells {
            self.flow_cell(p);
        }
    }

    /// Turns each bare rock floor with water lying on it into mud. It
    /// runs at the wake tick, so water has to be standing there then.
    fn silt_floors(&mut self) {
        let silted: Vec<Pos> = self
            .fluid
            .depth
            .keys()
            .copied()
            .filter(|&p| {
                self.map
                    .get(p)
                    .is_some_and(|t| t.shape() == Shape::Floor && material::is_rock(t.material()))
            })
            .collect();
        for &p in &silted {
            let tile = self.map.get(p).expect("listed");
            self.map.set(
                p,
                Tile::new(material::MUD, Shape::Floor)
                    .with_revealed(tile.revealed())
                    .with_designated(tile.designated()),
            );
        }
        if !silted.is_empty() {
            self.farms_version += 1;
        }
    }

    fn flow_cell(&mut self, p: Pos) {
        let Some(mut d) = self.fluid.depth.get(&p).copied() else {
            return;
        };
        let here = self.map.get(p).map(|t| t.shape());
        if !here.is_some_and(holds_water) {
            self.fluid.depth.remove(&p);
            self.wake_around(p);
            return;
        }
        let mut moved = false;
        if matches!(here, Some(Shape::Open | Shape::Stair))
            && let Some(below) = self.map.get(p.down())
        {
            match below.shape() {
                Shape::Wall => {}
                Shape::Liquid => {
                    self.fluid.depth.remove(&p);
                    self.wake_around(p);
                    return;
                }
                _ => {
                    let at = p.down();
                    let there = self.water_depth(at);
                    let go = d.min(MAX_DEPTH - there);
                    if go > 0 {
                        d -= go;
                        self.fluid.depth.insert(at, there + go);
                        moved = true;
                    }
                }
            }
        }
        for (dx, dy) in SIDES {
            if d == 0 {
                break;
            }
            let at = p.offset(dx, dy, 0);
            let Some(next) = self.map.get(at) else {
                continue;
            };
            match next.shape() {
                Shape::Wall => {}
                Shape::Liquid if next.material() == material::WATER => {
                    d -= 1;
                    moved = true;
                }
                Shape::Liquid => {}
                _ => {
                    let there = self.water_depth(at);
                    if d > there + 1 && there < MAX_DEPTH {
                        d -= 1;
                        self.fluid.depth.insert(at, there + 1);
                        moved = true;
                    }
                }
            }
        }
        if d == 0 {
            self.fluid.depth.remove(&p);
        } else {
            self.fluid.depth.insert(p, d);
        }
        if moved {
            self.wake_around(p);
            for (dx, dy) in SIDES {
                self.wake_around(p.offset(dx, dy, 0));
            }
            self.wake_around(p.down());
        }
    }

    pub(super) fn water_ok(&self) -> Result<(), Pos> {
        for (&p, &d) in &self.fluid.depth {
            let on = self.map.get(p).map(|t| t.shape());
            if d == 0 || d > MAX_DEPTH || !on.is_some_and(holds_water) {
                return Err(p);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, hall};

    #[test]
    fn standing_water_silts_bare_rock_floors_once() {
        let mut w = hall();
        let (a, b) = (Pos::new(3, 3, Z), Pos::new(4, 3, Z));
        w.fluid.depth.insert(a, 2);
        let before = w.farms_version;
        w.silt_floors();
        assert_eq!(w.map.get(a).map(|t| t.material()), Some(material::MUD));
        assert_eq!(w.map.get(b).map(|t| t.material()), Some(material::STONE));
        assert_eq!(w.farms_version, before + 1);
        w.silt_floors();
        assert_eq!(w.farms_version, before + 1);
        w.farms_version = 5;
        w.fluid.depth.insert(b, 1);
        w.silt_floors();
        assert_eq!(w.farms_version, 6);
    }

    #[test]
    fn dry_floors_leave_the_farms_alone() {
        let mut w = hall();
        w.farms_version = 7;
        w.silt_floors();
        assert_eq!(w.farms_version, 7);
    }
}
