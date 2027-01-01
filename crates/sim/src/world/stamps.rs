//! Placing and capturing stamps.

use super::World;
use crate::{
    Area, Cell, CitizenId, DigKind, DigOrder, Furniture, MaterialId, MechKind, Picks, Piece, Pos,
    Priority, Shape, Stamp, ZoneKind,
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

/// How far round a tile the level under it must be done: the width of a
/// tower level, so a tower goes up one whole level at a time.
const UNDER: i32 = 4;

/// The tiles within `r` of `p` on its level, corners included.
fn round(p: Pos, r: i32) -> impl Iterator<Item = Pos> {
    (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| p.offset(dx, dy, 0)))
}

fn sides(p: Pos) -> impl Iterator<Item = Pos> {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .map(move |(dx, dy)| p.offset(dx, dy, 0))
}

/// Whether a stamp's material choice applies to the piece: walls, floors
/// and doors, not furniture or machines.
fn structural(piece: Piece) -> bool {
    matches!(
        piece,
        Piece::Wall | Piece::Floor | Piece::Mechanism(MechKind::Door)
    )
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
        material: Option<MaterialId>,
    ) {
        let plan = self.plan_stamp(stamp, at);
        let steps = plan.steps();
        for (p, cell) in steps {
            if let Some(kind) = cell.dig.filter(|_| !plan.stairs().contains(p)) {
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
            if choices.is_empty() {
                continue;
            }
            if stamp.stacks() && cell.floor && cell.wall {
                // Waits for its floor.
                if let Some(m) = material.filter(|_| structural(choices[0])) {
                    self.wish(*p, Picks::One(m));
                }
                self.planned_sites.insert(*p, choices);
                self.rooms_version += 1;
            } else {
                self.plan_pieces(*p, choices, material);
            }
        }
        for (p, cell) in steps {
            if cell.replace {
                self.plan_replace(Area::single(*p), material);
            }
        }
        // Bottom up, one well a column. Before the floors, which look for it.
        let mut columns: std::collections::BTreeMap<(i32, i32), (i32, i32)> = Default::default();
        for &p in plan.stairs() {
            let (lo, hi) = columns.entry((p.x, p.y)).or_insert((p.z, p.z));
            (*lo, *hi) = ((*lo).min(p.z), (*hi).max(p.z));
        }
        for (&(x, y), &(lo, hi)) in &columns {
            self.plan_stairwell(Area::new(Pos::new(x, y, lo), Pos::new(x, y, hi)), None);
        }
        let floors: Vec<Pos> = steps
            .iter()
            .filter(|(_, c)| c.floor)
            .map(|&(p, _)| p)
            .collect();
        if stamp.stacks() {
            // A floor over a level still being built waits for it, as does
            // one nothing holds yet.
            let now: Vec<Pos> = floors
                .iter()
                .copied()
                .filter(|&p| !self.unfinished_below(p))
                .collect();
            self.plan_floors(now, material);
            for p in floors {
                if !self.sites.contains_key(&p) {
                    self.planned_roofs.insert(p);
                    if let Some(m) = material {
                        self.wish(p, Picks::One(m));
                    }
                }
            }
        } else {
            self.plan_floors(floors, material);
        }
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
        // The trees under its own walls, doors and furniture.
        for &p in plan.fells() {
            self.order_mark(p);
        }
        self.planned_roofs.extend(plan.roofs().iter().copied());
        if let Some(m) = material {
            self.wished.extend(plan.roofs().iter().map(|&p| (p, m)));
        }
        self.settle_roofs();
        self.prune_wished();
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

    /// Whether a wall or door is still to go up at `q`.
    pub(super) fn wall_pending(&self, q: Pos) -> bool {
        let wall = |piece: Piece| matches!(piece, Piece::Wall | Piece::Mechanism(MechKind::Door));
        !self.replacing.contains(&q)
            && (self.sites.get(&q).is_some_and(|s| wall(s.piece))
                || self
                    .planned_sites
                    .get(&q)
                    .and_then(|c| c.first())
                    .is_some_and(|&piece| wall(piece)))
    }

    /// Whether a floor is still to be laid at `q`.
    fn floor_pending(&self, q: Pos) -> bool {
        self.planned_roofs.contains(&q)
            || !self.replacing.contains(&q)
                && self.sites.get(&q).is_some_and(|s| s.piece == Piece::Floor)
    }

    /// Sides of `p` a builder can stand on that no wall is coming to.
    fn open_sides(&self, p: Pos) -> usize {
        sides(p)
            .filter(|&q| self.map.walkable(q) && !self.wall_pending(q))
            .count()
    }

    /// Whether the wall planned at `p` is not to be sited yet: a floor
    /// round it is still to be laid, or a wall beside it has fewer places
    /// to build it from and goes first (a corner over open air can only be
    /// built from the tiles of its two neighbours).
    pub(super) fn raised_waits(&self, p: Pos) -> bool {
        round(p, 1).any(|q| self.floor_pending(q))
            || self.wall_pending(p) && {
                let open = self.open_sides(p);
                sides(p).any(|q| self.wall_pending(q) && self.open_sides(q) < open)
            }
    }

    /// Whether `p` is on a tower level and the one under it still has walls
    /// or floors to go up, so a tower is built from the bottom. A tower
    /// level has a stair on it and under it; a room's roof does not.
    fn unfinished_below(&self, p: Pos) -> bool {
        let below = p.down();
        let stair_by = |at: Pos| round(at, UNDER).any(|q| self.stair_coming(q));
        round(below, UNDER).any(|q| self.floor_pending(q) || self.wall_pending(q))
            && stair_by(p)
            && stair_by(below)
    }

    /// Roofs and upper floors of placed stamps wait for a wall or floor to
    /// hold them up and for the level under them; this sites each that can
    /// go now, and those beside it in turn. Then the walls that waited for
    /// those floors.
    pub(super) fn settle_roofs(&mut self) {
        loop {
            let open: Vec<Pos> = self
                .planned_roofs
                .iter()
                .copied()
                .filter(|&p| self.map.get(p).is_some_and(|t| t.shape() == Shape::Open))
                .collect();
            self.planned_roofs.retain(|p| open.contains(p));
            self.prune_wished();
            let treed: Vec<Pos> = open.iter().filter_map(|&p| self.standing_at(p)).collect();
            for base in treed {
                self.order_mark(base);
            }
            let ready: Vec<Pos> = open
                .into_iter()
                .filter(|&p| {
                    self.floor_held(p) && !self.unfinished_below(p) && self.standing_at(p).is_none()
                })
                .collect();
            if ready.is_empty() {
                break;
            }
            for p in ready {
                self.planned_roofs.remove(&p);
                let picks = self.wished_picks(p);
                self.add_site_of(p, Piece::Floor, picks);
            }
            self.prune_wished();
        }
        self.settle_raised();
    }

    /// Sites the walls whose floor is down, once no floor beside them is
    /// still to be laid: a wall first would leave a corner out of reach.
    /// Also those whose tree is now down.
    pub(super) fn settle_raised(&mut self) {
        let ready: Vec<Pos> = self
            .planned_sites
            .iter()
            .filter(|&(&p, _)| {
                !self.job_at.contains_key(&p)
                    && self.standing_at(p).is_none()
                    && self.wall_pending(p)
                    && self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
                    && !self.raised_waits(p)
            })
            .map(|(&p, _)| p)
            .collect();
        for p in ready {
            if let Some(choices) = self.planned_sites.remove(&p) {
                self.rooms_version += 1;
                let picks = self.take_wish(p);
                self.site_first_fit(p, &choices, picks);
            }
        }
    }

    /// Forgets the material asked for tiles that no longer wait for a
    /// dig or a wall to hold a roof.
    pub(super) fn prune_wished(&mut self) {
        let (sites, roofs) = (&self.planned_sites, &self.planned_roofs);
        self.wished
            .retain(|p, _| sites.contains_key(p) || roofs.contains(p));
        let wished = &self.wished;
        self.wished_second.retain(|p, _| wished.contains_key(p));
    }

    /// Keeps the picks of an order that waits; none leaves what is there.
    pub(super) fn wish(&mut self, p: Pos, picks: Picks) {
        let mut picks = picks.iter();
        let Some(first) = picks.next() else {
            return;
        };
        self.wished.insert(p, first);
        match picks.next() {
            Some(second) => self.wished_second.insert(p, second),
            None => self.wished_second.remove(&p),
        };
    }

    pub(super) fn wished_picks(&self, p: Pos) -> Picks {
        Picks::new(
            self.wished.get(&p).copied(),
            self.wished_second.get(&p).copied(),
        )
    }

    pub(super) fn take_wish(&mut self, p: Pos) -> Picks {
        let picks = self.wished_picks(p);
        self.wished.remove(&p);
        self.wished_second.remove(&p);
        picks
    }

    /// Pieces of placed stamps waiting for their dig, the ones to try at
    /// each tile in order.
    pub fn planned_sites(&self) -> &std::collections::BTreeMap<Pos, Vec<Piece>> {
        &self.planned_sites
    }

    /// A site for the first of `choices` that fits at `p`, or all of them
    /// kept for when the dig there is done or the tree there is down.
    fn plan_pieces(&mut self, p: Pos, choices: Vec<Piece>, material: Option<MaterialId>) {
        let material = material.filter(|_| structural(choices[0]));
        if self.job_at.contains_key(&p) || self.bench_waits_for_dig(p, &choices) {
            self.keep_planned(p, choices, material.into());
        } else {
            self.order_site(p, &choices, material.into());
        }
    }

    /// Keeps `choices` to site later and marks the trees in the way.
    pub(super) fn keep_planned(&mut self, p: Pos, choices: Vec<Piece>, picks: Picks) {
        for base in self.trees_in_way(p, choices[0]) {
            self.order_mark(base);
        }
        self.wish(p, picks);
        self.planned_sites.insert(p, choices);
        self.rooms_version += 1;
    }

    /// Whether the first choice is a bench with a tile still to be dug.
    pub(super) fn bench_waits_for_dig(&self, p: Pos, choices: &[Piece]) -> bool {
        bench_kind(choices).is_some_and(|kind| {
            kind.footprint(p)
                .iter()
                .any(|q| self.job_at.contains_key(q))
        })
    }

    pub(super) fn site_first_fit(&mut self, p: Pos, choices: &[Piece], picks: Picks) {
        for &piece in choices {
            self.add_site_of(p, piece, picks);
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
                    !self.bench_waits_for_dig(q, c)
                        && self.trees_in_way(q, c[0]).is_empty()
                        && (q == p || bench_kind(c).is_some())
                })
            })
            .collect();
        for q in ready {
            if let Some(choices) = self.planned_sites.remove(&q) {
                self.rooms_version += 1;
                let picks = self.take_wish(q);
                self.site_first_fit(q, &choices, picks);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, hall};
    use crate::{Command, DigKind, DigOrder, Tile, material};

    /// A tile of rock a dig order is on, under the hall.
    fn digging() -> (World, Pos) {
        let mut w = hall();
        let p = Pos::new(10, 8, Z - 1);
        w.map.set(
            p,
            Tile::new(material::STONE, Shape::Wall).with_revealed(true),
        );
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(DigKind::Floor),
        });
        w.apply_pending();
        assert!(w.job_at.contains_key(&p));
        (w, p)
    }

    #[test]
    fn walls_floors_and_doors_take_the_choice_and_furniture_does_not() {
        assert!(structural(Piece::Wall));
        assert!(structural(Piece::Floor));
        assert!(structural(Piece::Mechanism(MechKind::Door)));
        assert!(!structural(Piece::Furniture(Furniture::Bed)));
        assert!(!structural(Piece::Mechanism(MechKind::Lever)));
        assert!(!structural(Piece::Stair));
    }

    #[test]
    fn the_choice_waits_with_the_piece_for_its_dig() {
        let (mut w, p) = digging();
        w.plan_pieces(p, vec![Piece::Wall], Some(material::WOOD));
        assert!(w.planned_sites.contains_key(&p));
        assert_eq!(w.wished.get(&p), Some(&material::WOOD));
        w.map.set(
            p,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        w.job_at.remove(&p);
        w.settle_planned(p);
        assert_eq!(w.sites[&p].material, crate::Picks::One(material::WOOD));
        assert!(w.wished.is_empty());
    }

    #[test]
    fn no_choice_leaves_nothing_wished() {
        let (mut w, p) = digging();
        w.plan_pieces(p, vec![Piece::Wall], None);
        assert!(w.planned_sites.contains_key(&p));
        assert!(w.wished.is_empty());
    }

    #[test]
    fn cancelling_the_dig_forgets_the_choice() {
        let (mut w, p) = digging();
        w.plan_pieces(p, vec![Piece::Wall], Some(material::WOOD));
        w.submit(Command::CancelDesignation {
            area: Area::single(p),
        });
        w.apply_pending();
        assert!(w.planned_sites.is_empty());
        assert!(w.wished.is_empty());
    }

    #[test]
    fn a_roof_keeps_its_choice_until_it_is_sited() {
        let mut w = hall();
        let roof = Pos::new(10, 8, Z + 2);
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            w.map.set(
                roof.offset(dx, dy, 0),
                Tile::new(material::AIR, Shape::Open).with_revealed(true),
            );
        }
        w.planned_roofs.insert(roof);
        w.wished.insert(roof, material::WOOD);
        w.settle_roofs();
        assert!(w.planned_roofs.contains(&roof), "nothing holds it up yet");
        assert_eq!(w.wished.get(&roof), Some(&material::WOOD));
        w.map.set(
            roof.offset(1, 0, 0),
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        w.settle_roofs();
        assert_eq!(w.sites[&roof].material, crate::Picks::One(material::WOOD));
        assert!(w.wished.is_empty());
    }

    #[test]
    fn settling_roofs_sites_no_waiting_furniture() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        w.planned_sites
            .insert(p, vec![Piece::Furniture(Furniture::Bed)]);
        w.settle_roofs();
        assert!(w.sites.is_empty());
        assert!(w.planned_sites.contains_key(&p));
    }

    #[test]
    fn a_choice_for_a_tile_nothing_waits_at_is_pruned() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        w.wished.insert(p, material::WOOD);
        w.prune_wished();
        assert!(w.wished.is_empty());
        w.wished.insert(p, material::WOOD);
        w.planned_roofs.insert(p);
        w.prune_wished();
        assert_eq!(w.wished.len(), 1, "a waiting roof keeps its choice");
        w.planned_roofs.clear();
        w.planned_sites.insert(p, vec![Piece::Wall]);
        w.prune_wished();
        assert_eq!(w.wished.len(), 1, "a waiting piece keeps its choice");
    }

    #[test]
    fn a_bench_waiting_on_a_dig_beside_its_centre_is_a_consistent_world() {
        let (mut w, p) = digging();
        let centre = p.offset(1, 0, 0);
        let bench = Piece::Furniture(Furniture::Workshop(crate::WorkshopKind::Stonecutter));
        w.plan_pieces(centre, vec![bench], None);
        assert!(w.planned_sites.contains_key(&centre));
        assert!(!w.job_at.contains_key(&centre));
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_wall_waits_for_the_neighbour_with_fewer_places_to_build_it_from() {
        let p = Pos::new(10, 8, Z);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut w = hall();
            let q = p.offset(dx, dy, 0);
            w.planned_sites.insert(p, vec![Piece::Wall]);
            w.planned_sites.insert(q, vec![Piece::Wall]);
            assert!(!w.raised_waits(p), "as open as each other");
            let rock = Tile::new(material::STONE, Shape::Wall);
            w.map.set(q.offset(dx, dy, 0), rock);
            assert!(w.raised_waits(p), "{dx} {dy}");
        }
    }

    #[test]
    fn a_waiting_wall_that_goes_up_or_is_given_up_redraws_the_rooms() {
        let p = Pos::new(10, 8, Z);
        for blocked in [false, true] {
            let mut w = hall();
            w.planned_sites.insert(p, vec![Piece::Wall]);
            if blocked {
                w.furniture.insert(p, Furniture::Bed);
            }
            let before = w.rooms_version;
            w.settle_raised();
            assert!(w.planned_sites.is_empty());
            assert_eq!(w.sites.is_empty(), blocked);
            assert_ne!(w.rooms_version, before);
        }
    }

    #[test]
    fn only_a_wall_that_waits_for_its_floor_is_not_sited_at_once() {
        let mut stair = Cell::at(0, 0, 0);
        stair.dig = Some(DigKind::Stair);
        let mut raised = Cell::at(1, 0, 0);
        raised.floor = true;
        raised.wall = true;
        let mut plain = Cell::at(3, 0, 0);
        plain.wall = true;
        let stamp = Stamp::new("Tower", [stair, raised, plain]).expect("cells");
        let place = |w: &mut World, at: Pos| {
            w.submit(Command::PlaceStamp {
                stamp: stamp.clone(),
                at,
                priority: Priority::DEFAULT,
                blueprint: false,
                owner: None,
                material: None,
            });
            w.apply_pending();
        };

        // On bare ground there is no floor to wait for.
        let at = Pos::new(10, 8, Z);
        let wall = at.offset(1, 0, 0);
        let mut w = hall();
        let before = w.rooms_version;
        place(&mut w, at);
        assert!(w.sites.contains_key(&wall));
        assert_eq!(w.rooms_version, before + 2, "two walls sited, none waiting");
        assert!(!w.planned_sites.contains_key(&wall));
        // A wall with no floor of its own goes up like any other.
        assert!(w.sites.contains_key(&at.offset(3, 0, 0)));

        // In rock the floor is kept, and the rooms are told.
        let mut w = hall();
        let at = at.down();
        let wall = wall.down();
        for p in [at, wall] {
            let rock = Tile::new(material::STONE, Shape::Wall);
            w.map.set(p, rock.with_revealed(true));
        }
        let before = w.rooms_version;
        place(&mut w, at);
        assert!(w.planned_sites.contains_key(&wall));
        assert_eq!(w.rooms_version, before + 1);
    }
}
