//! Placing and capturing stamps.

use super::World;
use crate::{
    Area, Cell, CitizenId, DigKind, DigOrder, Furniture, MechKind, Piece, Pos, Priority, Shape,
    Stamp, ZoneKind,
};

/// What a cell builds, in the order to try: a door or wall, else the
/// furniture and its variants.
fn cell_pieces(cell: &Cell) -> Vec<Piece> {
    if cell.door {
        return vec![Piece::Mechanism(MechKind::Door)];
    }
    if cell.wall {
        return vec![Piece::Wall];
    }
    cell.choices().map(Piece::Furniture).collect()
}

/// The bench kind of the first choice, if it is a bench.
fn bench_kind(choices: &[Piece]) -> Option<crate::WorkshopKind> {
    match choices.first() {
        Some(&Piece::Furniture(Furniture::Workshop(kind))) => Some(kind),
        _ => None,
    }
}

impl World {
    /// Roof tiles waiting for a wall to hold them.
    pub fn planned_roofs(&self) -> &std::collections::BTreeSet<Pos> {
        &self.planned_roofs
    }

    /// Stockpile tiles waiting for their dig to finish.
    pub fn planned_stockpile(&self) -> &std::collections::BTreeSet<Pos> {
        &self.planned_stockpile
    }

    /// Places the stamp as [`plan_stamp`](Self::plan_stamp) works it out.
    /// `owner` is given the first bedroom or office the stamp makes, if
    /// they are still here.
    pub(super) fn place_stamp(
        &mut self,
        stamp: &Stamp,
        at: Pos,
        priority: Priority,
        blueprint: bool,
        owner: Option<CitizenId>,
    ) {
        let plan = self.plan_stamp(stamp, at);
        let steps = plan.steps();
        for (p, cell) in steps {
            if let Some(kind) = cell.dig {
                self.add_job(
                    *p,
                    DigOrder::new(kind).priority(priority).blueprint(blueprint),
                );
            }
        }
        for (p, cell) in steps {
            if !cell.stockpile {
                continue;
            }
            let ready = self
                .map
                .get(*p)
                .is_some_and(|t| t.walkable() && t.revealed() && !t.designated());
            if ready {
                self.set_stockpile(Area::single(*p), true);
            } else if self.job_at.contains_key(p) && self.planned_stockpile.insert(*p) {
                self.goods_version += 1;
            }
        }
        for (p, cell) in steps {
            let choices = cell_pieces(cell);
            if !choices.is_empty() {
                self.plan_pieces(*p, choices);
            }
        }
        for (p, cell) in steps {
            if cell.replace {
                self.plan_replace(Area::single(*p));
            }
        }
        self.plan_floors(steps.iter().filter(|(_, c)| c.floor).map(|(p, _)| *p));
        for (p, cell) in steps {
            if cell.smooth {
                if self.job_at.contains_key(p) {
                    self.planned_smooth.insert(*p);
                } else {
                    self.mark_smooth(Area::single(*p), true);
                }
            }
        }
        for (p, cell) in steps {
            if cell.engrave {
                if self.job_at.contains_key(p) {
                    self.planned_engrave.insert(*p);
                } else {
                    self.mark_engrave(Area::single(*p), true);
                }
            }
        }
        self.planned_roofs.extend(plan.roofs().iter().copied());
        self.settle_roofs();
        for (area, kind) in stamp.zones(at) {
            self.set_zone(area, Some(kind));
        }
        self.give_stamp_room(stamp, at, owner);
    }

    /// Hands the first bedroom or office the stamp made to `owner`. A
    /// citizen who is gone leaves it to the housing policy.
    fn give_stamp_room(&mut self, stamp: &Stamp, at: Pos, owner: Option<CitizenId>) {
        let Some(owner) = owner.filter(|&c| self.citizens.contains(c)) else {
            return;
        };
        let room = stamp
            .zones(at)
            .into_iter()
            .filter(|(_, kind)| matches!(kind, ZoneKind::Bedroom | ZoneKind::Office))
            .find_map(|(area, _)| self.zone_at(area.min()).map(|(id, _)| id));
        if let Some(room) = room {
            self.assign_bedroom(room, Some(owner));
        }
    }

    /// Roofs of placed stamps wait for a wall or floor to hold them up;
    /// this sites each that one now does, and those beside it in turn.
    pub(super) fn settle_roofs(&mut self) {
        loop {
            let open: Vec<Pos> = self
                .planned_roofs
                .iter()
                .copied()
                .filter(|&p| self.map.get(p).is_some_and(|t| t.shape() == Shape::Open))
                .collect();
            self.planned_roofs.retain(|p| open.contains(p));
            let ready: Vec<Pos> = open.into_iter().filter(|&p| self.floor_held(p)).collect();
            if ready.is_empty() {
                return;
            }
            for p in ready {
                self.planned_roofs.remove(&p);
                self.add_site(p, Piece::Floor);
            }
        }
    }

    /// Pieces of placed stamps waiting for their dig, the ones to try at
    /// each tile in order.
    pub fn planned_sites(&self) -> &std::collections::BTreeMap<Pos, Vec<Piece>> {
        &self.planned_sites
    }

    /// A site for the first of `choices` that fits at `p`, or all of them
    /// kept for when the dig there is done.
    fn plan_pieces(&mut self, p: Pos, choices: Vec<Piece>) {
        if self.job_at.contains_key(&p) || self.bench_waits_for_dig(p, &choices) {
            if self.planned_sites.insert(p, choices).is_none() {
                self.rooms_version += 1;
            }
            return;
        }
        self.site_first_fit(p, &choices);
    }

    /// Whether the first choice is a bench with a tile still to be dug.
    fn bench_waits_for_dig(&self, p: Pos, choices: &[Piece]) -> bool {
        bench_kind(choices).is_some_and(|kind| {
            kind.footprint(p)
                .iter()
                .any(|q| self.job_at.contains_key(q))
        })
    }

    fn site_first_fit(&mut self, p: Pos, choices: &[Piece]) {
        for &piece in choices {
            self.add_site(p, piece);
            if self.sites.contains_key(&p) {
                break;
            }
        }
    }

    /// Turns a planned stockpile tile into stockpile, and planned
    /// furniture into a site, once its dig is done.
    pub(super) fn settle_planned(&mut self, p: Pos) {
        if self.planned_stockpile.remove(&p) {
            self.goods_version += 1;
            self.set_stockpile(Area::single(p), true);
        }
        let ready: Vec<Pos> = self
            .tiles_near(p)
            .into_iter()
            .filter(|&q| {
                self.planned_sites.get(&q).is_some_and(|c| {
                    !self.bench_waits_for_dig(q, c) && (q == p || bench_kind(c).is_some())
                })
            })
            .collect();
        for q in ready {
            if let Some(choices) = self.planned_sites.remove(&q) {
                self.rooms_version += 1;
                self.site_first_fit(q, &choices);
            }
        }
        self.forget_smooth(p);
        if self.planned_smooth.remove(&p) {
            self.mark_smooth(Area::single(p), true);
        }
        if self.planned_engrave.remove(&p) {
            self.mark_engrave(Area::single(p), true);
        }
    }

    /// The piece sited at `p`, or the first planned there.
    fn site_or_plan(&self, p: Pos) -> Option<Piece> {
        self.sites
            .get(&p)
            .map(|s| s.piece)
            .or(self.planned_sites.get(&p).and_then(|c| c.first().copied()))
    }

    /// The furniture built, to build or planned at `p`. A bench's other
    /// tiles are left out, since placing the bench makes them.
    fn furniture_for_stamp(&self, p: Pos) -> Option<crate::Furniture> {
        self.furniture
            .get(&p)
            .copied()
            .or(self.sites.get(&p).and_then(|s| match s.piece {
                Piece::Furniture(f) => Some(f),
                _ => None,
            }))
            .or(self
                .planned_sites
                .get(&p)
                .and_then(|choices| match choices.first() {
                    Some(&Piece::Furniture(f)) => Some(f),
                    _ => None,
                }))
            .filter(|&f| f != crate::Furniture::Annex)
    }

    /// A stamp of what is planned and dug in `area`: designations, dug
    /// floors, stairs and ramps, stockpiles, furniture built or to build,
    /// floors, walls and doors to build, engrave marks, and zones. Built walls,
    /// open space and unexplored tiles are left out. `None` when the area
    /// holds nothing.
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
                furniture: self.furniture_for_stamp(p),
                zone: self.zone_at(p).map(|(_, z)| z.kind),
                floor: self
                    .sites
                    .get(&p)
                    .is_some_and(|s| s.piece == crate::Piece::Floor)
                    && !self.replacing.contains(&p),
                replace: self.replacing.contains(&p),
                wall: self.site_or_plan(p) == Some(Piece::Wall) && !self.replacing.contains(&p),
                door: self
                    .mechs
                    .get(&p)
                    .is_some_and(|m| m.kind() == MechKind::Door)
                    || self.site_or_plan(p) == Some(Piece::Mechanism(MechKind::Door)),
                smooth: self.smooth.contains(&p) || self.planned_smooth.contains(&p),
                engrave: self.engrave.contains(&p) || self.planned_engrave.contains(&p),
                variants: Vec::new(),
            }
        });
        Stamp::new(name, cells.collect::<Vec<_>>())
    }
}
