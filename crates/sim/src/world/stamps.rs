//! Placing and capturing stamps.

use super::World;
use crate::{Area, Cell, DigKind, DigOrder, Pos, Priority, Shape, Stamp};

impl World {
    /// Stockpile tiles waiting for their dig to finish.
    pub fn planned_stockpile(&self) -> &std::collections::BTreeSet<Pos> {
        &self.planned_stockpile
    }

    pub(super) fn place_stamp(
        &mut self,
        stamp: &Stamp,
        at: Pos,
        priority: Priority,
        blueprint: bool,
    ) {
        for (p, cell) in stamp.place(at) {
            if let Some(kind) = cell.dig
                && self.map.get(p).is_some()
            {
                self.add_job(
                    p,
                    DigOrder::new(kind).priority(priority).blueprint(blueprint),
                );
            }
        }
        for (p, cell) in stamp.place(at) {
            if !cell.stockpile {
                continue;
            }
            let ready = self
                .map
                .get(p)
                .is_some_and(|t| t.walkable() && t.revealed() && !t.designated());
            if ready {
                self.set_stockpile(Area::single(p), true);
            } else if self.job_at.contains_key(&p) && self.planned_stockpile.insert(p) {
                self.goods_version += 1;
            }
        }
        for (p, cell) in stamp.place(at) {
            let Some(piece) = cell.furniture else {
                continue;
            };
            if self.job_at.contains_key(&p) {
                if self.planned_sites.insert(p, piece).is_none() {
                    self.rooms_version += 1;
                }
            } else {
                self.add_site(p, crate::Piece::Furniture(piece));
            }
        }
        for (p, cell) in stamp.place(at) {
            if cell.replace {
                self.plan_replace(Area::single(p));
            }
        }
        self.plan_floors(stamp.place(at).filter(|(_, c)| c.floor).map(|(p, _)| p));
        for (area, kind) in stamp.zones(at) {
            self.set_zone(area, Some(kind));
        }
    }

    /// Furniture of placed stamps waiting for its dig.
    pub fn planned_sites(&self) -> &std::collections::BTreeMap<Pos, crate::Furniture> {
        &self.planned_sites
    }

    /// Turns a planned stockpile tile into stockpile, and planned
    /// furniture into a site, once its dig is done.
    pub(super) fn settle_planned(&mut self, p: Pos) {
        if self.planned_stockpile.remove(&p) {
            self.goods_version += 1;
            self.set_stockpile(Area::single(p), true);
        }
        if let Some(piece) = self.planned_sites.remove(&p) {
            self.rooms_version += 1;
            self.add_site(p, crate::Piece::Furniture(piece));
        }
    }

    /// A stamp of what is planned and dug in `area`: designations, dug
    /// floors, stairs and ramps, stockpiles, beds built or to build, floors
    /// to build, and zones. Walls, open space and unexplored tiles are left out. `None`
    /// when the area holds nothing.
    pub fn capture(&self, area: Area, name: &str) -> Option<Stamp> {
        let area = area.clamped(self.map.size())?;
        let (min, max) = (area.min(), area.max());
        let cells = area.positions().map(|p| {
            let tile = self.map.get(p).expect("clamped");
            let dug = match tile.shape() {
                _ if !tile.revealed() => None,
                Shape::Floor => Some(DigKind::Floor),
                Shape::Stair => Some(DigKind::Stair),
                Shape::Ramp => Some(DigKind::Ramp),
                Shape::Wall | Shape::Open | Shape::Liquid => None,
            };
            let planned = self
                .job_at
                .get(&p)
                .map(|&id| self.jobs.get(id).expect("live").kind);
            Cell {
                dx: p.x - min.x,
                dy: p.y - min.y,
                dz: p.z - max.z,
                dig: planned.or(dug),
                stockpile: self.stockpile.contains(&p) || self.planned_stockpile.contains(&p),
                // Stamps only carry beds so far.
                furniture: self
                    .furniture
                    .get(&p)
                    .copied()
                    .or(self.sites.get(&p).and_then(|s| match s.piece {
                        crate::Piece::Furniture(f) => Some(f),
                        crate::Piece::Wall
                        | crate::Piece::Floor
                        | crate::Piece::Mechanism(_)
                        | crate::Piece::Stair
                        | crate::Piece::Ramp => None,
                    }))
                    .or(self.planned_sites.get(&p).copied())
                    .filter(|&f| f == crate::Furniture::Bed),
                zone: self.zone_at(p).map(|(_, z)| z.kind),
                floor: self
                    .sites
                    .get(&p)
                    .is_some_and(|s| s.piece == crate::Piece::Floor)
                    && !self.replacing.contains(&p),
                replace: self.replacing.contains(&p),
            }
        });
        Stamp::new(name, cells.collect::<Vec<_>>())
    }
}
