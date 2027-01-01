//! What placing a stamp does at each tile, worked out from what is there:
//! dig the wall inside a room, floor open air, wall the outline with a
//! door, roof what the sky reaches, and list the tiles that cannot take
//! their step. Reads the world and changes nothing.

use std::collections::BTreeSet;

use super::World;
use super::autoplan::HAZARD_GAP;
use super::weather::open_sky;
use crate::{Cell, DigKind, Furniture, MechKind, Piece, Pos, Shape, Stamp, material, misfit};

/// Why a dig is left out of a plan: water would get in.
pub const FLOOD_WARNING: &str = "Flood warning";
/// Why a dig is left out of a plan: magma or a cavern is close.
pub const NEAR_MAGMA: &str = "Too close to magma or a cavern";

/// The tiles round a room's footprint that its outline walls take.
fn outline_ring(foot: &BTreeSet<Pos>) -> BTreeSet<Pos> {
    foot.iter()
        .flat_map(|p| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| p.offset(dx, dy, 0))))
        .filter(|q| !foot.contains(q))
        .collect()
}

/// The outline of `stamp` anchored at the origin, as offsets; empty for a
/// stamp that gets none. [`World::plan_stamp`] refuses an outline tile
/// over open air, so a search can test these few tiles first.
pub(super) fn outline_offsets(stamp: &Stamp) -> Vec<Pos> {
    if !stamp.is_room() || stamp.margin() == 0 {
        return Vec::new();
    }
    let foot: BTreeSet<Pos> = stamp.place(Pos::new(0, 0, 0)).map(|(p, _)| p).collect();
    outline_ring(&foot).into_iter().collect()
}

/// How many tiles each kind of step covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepCounts {
    pub dig: usize,
    pub walls: usize,
    pub doors: usize,
    pub floors: usize,
    pub roofs: usize,
    pub beds: usize,
    /// Furniture other than beds.
    pub furniture: usize,
    /// Stairs built in open air; dug ones count as digs.
    pub stairs: usize,
}

impl StepCounts {
    /// The steps on one line, such as "Dig 18, walls 12, door 1, beds 3".
    /// Kinds with no tiles are left out.
    pub fn text(&self) -> String {
        let door = if self.doors == 1 { "door" } else { "doors" };
        let bed = if self.beds == 1 { "bed" } else { "beds" };
        let stair = if self.stairs == 1 { "stair" } else { "stairs" };
        let parts = [
            ("Dig", self.dig),
            (stair, self.stairs),
            ("walls", self.walls),
            (door, self.doors),
            ("floor", self.floors),
            ("roof", self.roofs),
            (bed, self.beds),
            ("furniture", self.furniture),
        ];
        let words: Vec<String> = parts
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(name, n)| format!("{name} {n}"))
            .collect();
        if words.is_empty() {
            "Nothing to do".to_string()
        } else {
            words.join(", ")
        }
    }
}

/// The steps a placement takes and the tiles that cannot take theirs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StampPlan {
    steps: Vec<(Pos, Cell)>,
    roofs: Vec<Pos>,
    refused: Vec<(Pos, &'static str)>,
    /// Stair cells over open air: built, not dug.
    stairs: BTreeSet<Pos>,
    /// Wall and door tiles with a tree to fell first.
    fells: Vec<Pos>,
    pub counts: StepCounts,
}

impl StampPlan {
    /// Each tile with what is done there, the cell as it will be placed.
    pub fn steps(&self) -> &[(Pos, Cell)] {
        &self.steps
    }

    /// The stairs to build in open air.
    pub fn stairs(&self) -> &BTreeSet<Pos> {
        &self.stairs
    }

    /// The wall and door tiles a tree stands on. Placing marks each tree,
    /// and the piece waits until it is down.
    pub fn fells(&self) -> &[Pos] {
        &self.fells
    }

    /// The tiles to roof, one level above the room.
    pub fn roofs(&self) -> &[Pos] {
        &self.roofs
    }

    /// The tiles that cannot take their step, and why.
    pub fn refused(&self) -> &[(Pos, &'static str)] {
        &self.refused
    }

    pub fn refused_at(&self, p: Pos) -> Option<&'static str> {
        self.refused.iter().find(|(q, _)| *q == p).map(|&(_, w)| w)
    }

    /// The door the outline got, if the stamp spelled none.
    pub fn door(&self) -> Option<Pos> {
        self.steps.iter().find(|(_, c)| c.door).map(|&(p, _)| p)
    }

    fn refuse(&mut self, p: Pos, why: &'static str) {
        self.refused.push((p, why));
    }

    fn count(&mut self) {
        let mut n = StepCounts {
            roofs: self.roofs.len(),
            stairs: self.stairs.len(),
            ..StepCounts::default()
        };
        for (p, c) in &self.steps {
            n.dig += usize::from(c.dig.is_some() && !self.stairs.contains(p));
            n.walls += usize::from(c.wall);
            n.doors += usize::from(c.door);
            n.floors += usize::from(c.floor);
            match c.furniture {
                Some(Furniture::Bed) => n.beds += 1,
                Some(_) => n.furniture += 1,
                None => {}
            }
        }
        self.counts = n;
    }
}

impl World {
    /// What placing `stamp` with its anchor at `at` would do here.
    pub fn plan_stamp(&self, stamp: &Stamp, at: Pos) -> StampPlan {
        if self.is_fort_part(stamp, at) {
            return self.plan_stamp_gapped(stamp, at);
        }
        let mut plan = self.plan_stamp_steps(stamp, at);
        self.refuse_digs(&mut plan, |p, kind| self.dig_unsafe(p, kind));
        plan.count();
        plan
    }

    /// [`plan_stamp`](Self::plan_stamp) for the auto fort, which keeps its
    /// own gap from water, magma and caverns.
    pub(super) fn plan_stamp_gapped(&self, stamp: &Stamp, at: Pos) -> StampPlan {
        let mut plan = self.plan_stamp_steps(stamp, at);
        self.refuse_near_hazards(&mut plan);
        plan.count();
        plan
    }

    /// [`plan_stamp`](Self::plan_stamp) before any dig is refused for a
    /// hazard, which costs a scan around every dig.
    pub(super) fn plan_stamp_steps(&self, stamp: &Stamp, at: Pos) -> StampPlan {
        self.lay_stamp(stamp, at, None)
    }

    /// [`plan_stamp_steps`](Self::plan_stamp_steps) as far as a search
    /// needs it: no roofs or trees to fell, neither of which refuses a tile
    /// or moves a door, and nothing past the first stage that refuses one.
    /// `outline` is the stamp's [`outline_offsets`], worked out once for
    /// all the spots.
    pub(super) fn plan_stamp_bare(&self, stamp: &Stamp, at: Pos, outline: &[Pos]) -> StampPlan {
        self.lay_stamp(stamp, at, Some(outline))
    }

    fn lay_stamp(&self, stamp: &Stamp, at: Pos, search: Option<&[Pos]>) -> StampPlan {
        let mut plan = StampPlan::default();
        // Only a tower level builds up into open air.
        let tower = stamp.stacks();
        for (p, cell) in stamp.place(at) {
            self.plan_cell(p, cell, tower, &mut plan);
        }
        self.hold_stairs(&mut plan);
        self.hold_floors(tower, &mut plan);
        let foot = || -> BTreeSet<Pos> { stamp.place(at).map(|(p, _)| p).collect() };
        if let Some(outline) = search {
            if plan.refused.is_empty() && !outline.is_empty() {
                let ring = outline.iter().map(|o| at.offset(o.x, o.y, o.z));
                self.plan_outline(ring, &foot(), &mut plan);
            }
            return plan;
        }
        if stamp.is_room() {
            let foot = foot();
            let mut covered: Vec<Pos> = foot.iter().copied().collect();
            if stamp.margin() > 0 {
                covered.extend(self.plan_outline(outline_ring(&foot), &foot, &mut plan));
            }
            self.plan_roofs(&covered, &mut plan);
        }
        let mut fells = BTreeSet::new();
        for (p, cell) in &plan.steps {
            let first = if cell.door {
                Some(Piece::Mechanism(MechKind::Door))
            } else if cell.wall {
                Some(Piece::Wall)
            } else {
                cell.choices().next().map(Piece::Furniture)
            };
            if let Some(piece) = first {
                fells.extend(self.trees_in_way(*p, piece));
            }
        }
        plan.fells = fells.into_iter().collect();
        plan
    }

    /// Takes out the digs near water, magma or a cavern, as the auto fort
    /// keeps two tiles of rock between.
    pub(super) fn refuse_near_hazards(&self, plan: &mut StampPlan) {
        // What is near but neither wet nor magma or a cavern is water
        // inside the gap.
        self.refuse_digs(plan, |p, kind| {
            self.near_hazard(p)
                .then(|| self.dig_unsafe(p, kind).unwrap_or(FLOOD_WARNING))
        });
    }

    /// Why a player's stamp leaves out a `kind` dig at `p`, if it does:
    /// water would get in, or magma or a cavern is close.
    pub(super) fn dig_unsafe(&self, p: Pos, kind: DigKind) -> Option<&'static str> {
        if self.dig_would_wet(p, kind) {
            return Some(FLOOD_WARNING);
        }
        let gap = -HAZARD_GAP..=HAZARD_GAP;
        (-1..=1)
            .any(|dz| {
                gap.clone().any(|dy| {
                    gap.clone().any(|dx| {
                        let q = p.offset(dx, dy, dz);
                        self.map.get(q).is_some_and(|t| {
                            (t.shape() == Shape::Liquid && t.material() != material::WATER)
                                || material::cavern_layer(t.material()).is_some()
                                || t.material() == material::DEEP_ROCK
                        }) || self.magma_depth(q) > 0
                    })
                })
            })
            .then_some(NEAR_MAGMA)
    }

    fn refuse_digs(
        &self,
        plan: &mut StampPlan,
        why: impl Fn(Pos, DigKind) -> Option<&'static str>,
    ) {
        let mut ok = Vec::new();
        for (p, c) in std::mem::take(&mut plan.steps) {
            match c.dig.and_then(|kind| why(p, kind)) {
                Some(why) => plan.refuse(p, why),
                None => ok.push((p, c)),
            }
        }
        plan.steps = ok;
    }

    /// Whether [`plan_stamp`](Self::plan_stamp) refuses `cell` at `p`. Each
    /// cell is planned alone and a refusal is never taken back, so a stamp
    /// with any such cell is refused.
    pub(super) fn cell_refused(&self, p: Pos, cell: &Cell) -> bool {
        let mut plan = StampPlan::default();
        self.plan_cell(p, cell.clone(), false, &mut plan);
        !plan.refused.is_empty()
    }

    fn plan_cell(&self, p: Pos, mut cell: Cell, tower: bool, plan: &mut StampPlan) {
        let Some(tile) = self.map.get(p) else {
            plan.refuse(p, "Off the map");
            return;
        };
        if tower
            && !cell.replace
            && cell.dig == Some(DigKind::Stair)
            && tile.shape() == Shape::Open
            && !cell.wall
            && !cell.door
        {
            cell.floor = false;
            if let Some(why) = self.settle_taken(p, &mut cell) {
                plan.refuse(p, why);
                return;
            }
            plan.stairs.insert(p);
            plan.steps.push((p, cell));
            return;
        }
        let mut floored = false;
        if !cell.replace {
            match tile.shape() {
                Shape::Wall => {
                    let wants_ground = cell.furniture.is_some()
                        || cell.stockpile
                        || cell.door
                        || cell.zone.is_some()
                        || cell.floor;
                    // Rock with a dig still waiting on it is not the wall:
                    // the order is kept and goes up once the rock is out.
                    let stays = !self.job_at.contains_key(&p);
                    if cell.wall && !cell.door && !wants_ground && stays {
                        cell.wall = false;
                    } else if cell.dig.is_none() && (wants_ground || cell.wall) {
                        cell.dig = Some(DigKind::Floor);
                    }
                }
                Shape::Floor => {
                    if matches!(cell.dig, Some(DigKind::Floor | DigKind::Remove)) {
                        cell.dig = None;
                    }
                    cell.floor = false;
                }
                Shape::Open
                    if matches!(cell.dig, None | Some(DigKind::Floor))
                        && !cell.wall
                        && !cell.door =>
                {
                    cell.dig = None;
                    cell.floor = true;
                    floored = true;
                }
                // A spelled floor goes down first and the wall stands on
                // it. A door this high would open on air, so it is wall.
                Shape::Open if tower && cell.floor && (cell.wall || cell.door) => {
                    cell.dig = None;
                    cell.wall = true;
                    cell.door = false;
                }
                Shape::Liquid => {
                    plan.refuse(p, "Water here");
                    return;
                }
                _ => {}
            }
        }
        if floored && (cell.furniture.is_some() || cell.stockpile) {
            plan.refuse(p, "Build the floor first");
            cell.furniture = None;
            cell.variants.clear();
            cell.stockpile = false;
        }
        let raised = tower && tile.shape() == Shape::Open && cell.floor && cell.wall;
        let ground = Cell {
            wall: cell.wall && !raised,
            ..cell.clone()
        };
        if let Some(why) = misfit(&self.map, p, &ground) {
            plan.refuse(p, why);
            return;
        }
        if let Some(why) = self.settle_taken(p, &mut cell) {
            plan.refuse(p, why);
            return;
        }
        if cell.variants.is_empty() && cell.furniture.is_some_and(|f| !self.magma_fits(p, f)) {
            plan.refuse(p, "Needs magma in reach");
            return;
        }
        plan.steps.push((p, cell));
    }

    /// Drops what is already built or sited at `p` from the cell, and says
    /// when something else is in the way of the rest.
    fn settle_taken(&self, p: Pos, cell: &mut Cell) -> Option<&'static str> {
        let mut wants: Vec<(Piece, bool)> = Vec::new();
        if let Some(f) = cell.furniture {
            wants.push((Piece::Furniture(f), true));
        }
        if cell.door {
            wants.push((Piece::Mechanism(MechKind::Door), false));
        } else if cell.wall {
            wants.push((Piece::Wall, false));
        }
        for (piece, is_furniture) in wants {
            if self.has_piece(p, piece) {
                if is_furniture {
                    cell.furniture = None;
                    cell.variants.clear();
                } else {
                    cell.wall = false;
                    cell.door = false;
                }
            } else if self.occupied(p) && !self.only_a_tree(p) {
                return Some("Something is already here");
            }
        }
        None
    }

    /// Whether `piece` is built, sited or planned at `p`.
    fn has_piece(&self, p: Pos, piece: Piece) -> bool {
        self.sites.get(&p).is_some_and(|s| s.piece == piece)
            || self
                .planned_sites
                .get(&p)
                .is_some_and(|c| c.first() == Some(&piece))
            || match piece {
                Piece::Furniture(f) => self.furniture.get(&p) == Some(&f),
                Piece::Mechanism(kind) => self.mechs.get(&p).is_some_and(|m| m.kind() == kind),
                _ => false,
            }
    }

    /// Whether all that is at `p` is a tree rooted there, which is felled
    /// first.
    fn only_a_tree(&self, p: Pos) -> bool {
        (self.trees.contains_key(&p) || self.fruit_tree_at(p) == Some(p))
            && !self.planned_sites.contains_key(&p)
            && !self.planned_farms.contains(&p)
    }

    fn occupied(&self, p: Pos) -> bool {
        self.furniture.contains_key(&p)
            || self.mechs.contains_key(&p)
            || self.sites.contains_key(&p)
            || self.planned_sites.contains_key(&p)
            || self.standing_at(p).is_some()
            || self.farms.contains_key(&p)
            || self.planned_farms.contains(&p)
    }

    /// Whether a stair is, or is on its way to be, at `q`.
    pub(super) fn stair_coming(&self, q: Pos) -> bool {
        self.map.get(q).is_some_and(|t| t.shape() == Shape::Stair)
            || self.in_stairwell(q)
            || self
                .job_at
                .get(&q)
                .and_then(|&id| self.jobs.get(id))
                .is_some_and(|j| j.kind == DigKind::Stair)
    }

    /// Whether a wall or stair on its way at `q` will hold a floor over
    /// it or, when `q` is beside the floor, next to it.
    fn support_coming(&self, q: Pos, plan: &StampPlan) -> bool {
        self.stair_coming(q)
            || self.wall_pending(q)
            || plan
                .steps
                .iter()
                .any(|(p, c)| *p == q && (c.wall || c.dig == Some(DigKind::Stair)))
    }

    /// Stairs in open air hang from the stair under or over them, so a
    /// column is good from any stair in it.
    fn hold_stairs(&self, plan: &mut StampPlan) {
        let dug: BTreeSet<Pos> = plan
            .steps
            .iter()
            .filter(|(p, c)| c.dig == Some(DigKind::Stair) && !plan.stairs.contains(p))
            .map(|&(p, _)| p)
            .collect();
        let mut held: BTreeSet<Pos> = BTreeSet::new();
        // Lowest first, so each stair holds the next.
        for &p in &plan.stairs {
            let holds = |q: Pos| self.stair_coming(q) || dug.contains(&q) || held.contains(&q);
            if holds(p.down()) || holds(p.up()) {
                held.insert(p);
            }
        }
        let loose: Vec<Pos> = plan.stairs.difference(&held).copied().collect();
        for p in loose {
            plan.stairs.remove(&p);
            plan.steps.retain(|(q, _)| *q != p);
            plan.refuse(p, "Nothing to hold a stair");
        }
    }

    /// Floors only where something holds them up, from the shore out; the
    /// rest are refused.
    fn hold_floors(&self, tower: bool, plan: &mut StampPlan) {
        let wanted: BTreeSet<Pos> = plan
            .steps
            .iter()
            .filter(|(_, c)| c.floor)
            .map(|&(p, _)| p)
            .collect();
        let mut held: BTreeSet<Pos> = wanted
            .iter()
            .copied()
            .filter(|&p| {
                self.floor_held(p)
                    || tower && self.support_coming(p.down(), plan)
                    || tower
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                            let q = p.offset(dx, dy, 0);
                            self.planned_roofs.contains(&q)
                                || !wanted.contains(&q) && self.support_coming(q, plan)
                        })
            })
            .collect();
        let mut todo: Vec<Pos> = held.iter().copied().collect();
        while let Some(p) = todo.pop() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let q = p.offset(dx, dy, 0);
                if wanted.contains(&q) && held.insert(q) {
                    todo.push(q);
                }
            }
        }
        for p in wanted.difference(&held) {
            if let Some(i) = plan.steps.iter().position(|(q, _)| q == p) {
                plan.steps.remove(i);
            }
            plan.refuse(*p, "Nothing to hold a floor");
        }
    }

    /// Walls round a room that spells none, with one door on the side
    /// facing the colony. Rock that stays and floor under rock stay as
    /// they are.
    /// Returns the outline tiles that are not open air.
    fn plan_outline(
        &self,
        ring: impl IntoIterator<Item = Pos>,
        foot: &BTreeSet<Pos>,
        plan: &mut StampPlan,
    ) -> Vec<Pos> {
        let mut standing: Vec<Pos> = Vec::new();
        let mut walls: Vec<Pos> = Vec::new();
        for r in ring {
            let Some(tile) = self.map.get(r) else {
                continue;
            };
            // Rock being mined out leaves floor, which needs the wall as
            // any floor does.
            let mined = tile.shape() == Shape::Wall
                && self
                    .job_at
                    .get(&r)
                    .and_then(|&id| self.jobs.get(id))
                    .is_some_and(|j| j.kind == DigKind::Floor);
            match tile.shape() {
                Shape::Floor | Shape::Wall
                    if (mined || tile.shape() == Shape::Floor) && self.open_above(r) =>
                {
                    standing.push(r);
                    if self.has_piece(r, Piece::Wall)
                        || self.has_piece(r, Piece::Mechanism(MechKind::Door))
                    {
                        continue;
                    }
                    if (self.occupied(r) && !self.only_a_tree(r))
                        || !mined && self.job_at.contains_key(&r)
                    {
                        plan.refuse(r, "Something is already here");
                    } else {
                        walls.push(r);
                    }
                }
                Shape::Open => plan.refuse(r, "No ground to hold a wall"),
                Shape::Liquid => plan.refuse(r, "Water here"),
                _ => standing.push(r),
            }
        }
        let door = self.door_among(&walls, foot);
        for r in walls {
            let rock = self.map.get(r).is_some_and(|t| t.shape() == Shape::Wall);
            let cell = Cell {
                dig: rock.then_some(DigKind::Floor),
                wall: Some(r) != door,
                door: Some(r) == door,
                ..Cell::at(0, 0, 0)
            };
            plan.steps.push((r, cell));
        }
        standing
    }

    /// The wall tile beside the room nearest a citizen.
    fn door_among(&self, walls: &[Pos], foot: &BTreeSet<Pos>) -> Option<Pos> {
        let beside = |w: &&Pos| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dy)| foot.contains(&w.offset(dx, dy, 0)))
        };
        let away = |w: &Pos| {
            self.citizens
                .iter()
                .map(|(_, c)| {
                    i64::from((c.pos.x - w.x).abs() + (c.pos.y - w.y).abs())
                        + 8 * i64::from((c.pos.z - w.z).abs())
                })
                .min()
                .unwrap_or(0)
        };
        walls
            .iter()
            .filter(beside)
            .min_by_key(|w| (away(w), **w))
            .copied()
    }

    /// Whether the tile above `p` is open air.
    fn open_above(&self, p: Pos) -> bool {
        self.map
            .get(p.up())
            .is_some_and(|t| t.shape() == Shape::Open)
    }

    /// A roof over each covered tile whose sky is open.
    fn plan_roofs(&self, covered: &[Pos], plan: &mut StampPlan) {
        let mut roofs: BTreeSet<Pos> = BTreeSet::new();
        for &p in covered {
            if plan.refused_at(p).is_some() {
                continue;
            }
            let up = p.up();
            let open = self.map.get(up).is_some_and(|t| t.shape() == Shape::Open);
            if open && open_sky(&self.map, up) && !self.sites.contains_key(&up) {
                roofs.insert(up);
            }
        }
        plan.roofs = roofs.into_iter().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::farm::SEASON_TICKS;
    use crate::world::mechanism::Mech;
    use crate::world::testkit::{self, Z};
    use crate::{
        Area, CHUNK, Command, DigOrder, ItemKind, Labors, Map, Priority, Rng, Tile, material,
    };

    type Put = fn(&mut World, Pos);

    fn wall_stamp() -> Stamp {
        let mut cell = Cell::at(0, 0, 0);
        cell.wall = true;
        Stamp::new("Wall", [cell]).expect("a cell")
    }

    fn place(w: &mut World, at: Pos) {
        w.submit(Command::PlaceStamp {
            stamp: wall_stamp(),
            at,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        w.apply_pending();
    }

    /// Soil under the sky, where a tree takes root.
    fn yard() -> World {
        World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(3)))
    }

    #[test]
    fn a_wall_on_a_tree_marks_it_and_goes_up_once_it_is_down() {
        let p = Pos::new(10, 8, Z);
        let mut w = yard();
        w.plant_tree(p, true);
        let other = p.offset(3, 0, 0);
        w.plant_tree(other, true);

        let plan = w.plan_stamp(&wall_stamp(), p);
        assert_eq!((plan.refused(), plan.fells()), (&[][..], &[p][..]));
        assert!(!w.trees[&p].marked, "a preview marks nothing");

        place(&mut w, p);
        assert!(w.trees[&p].marked && !w.trees[&other].marked);
        assert_eq!(w.planned_sites.get(&p), Some(&vec![Piece::Wall]));
        w.settle_roofs();
        assert!(w.planned_sites.contains_key(&p), "the tree still stands");
        assert_eq!(w.check_invariants(), Ok(()));

        w.drop_tree(p);
        assert!(w.planned_sites.is_empty());
        assert_eq!(w.sites.get(&p).map(|s| s.piece), Some(Piece::Wall));
    }

    #[test]
    fn a_marked_tree_under_a_planned_wall_is_felled_within_a_season_of_a_long_dig() {
        let (ground, p) = (Z, Pos::new(3, 3, Z));
        let mut w = World::new(Map::layered(1, 1, 1, ground, &mut Rng::new(3)));
        w.set_migration(false);
        let (lo, hi) = (
            Pos::new(0, 8, ground),
            Pos::new(CHUNK - 1, CHUNK - 1, ground),
        );
        let rock = Area::new(lo, hi);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let tile = Tile::new(material::STONE, Shape::Wall);
                w.map.set(Pos::new(x, y, ground), tile);
            }
        }
        w.plant_tree(p, true);
        w.submit(Command::Designate {
            area: rock,
            order: DigOrder::new(DigKind::Floor),
        });
        w.apply_pending();
        for x in 0..3 {
            let miner = w.add_citizen(Pos::new(x, 6, ground), None);
            w.equip(miner, ItemKind::Pick);
        }
        let cutter = w.add_citizen(Pos::new(14, 6, ground), None);
        w.citizens.get_mut(cutter).expect("live").labors = Labors::WOODCUTTING;
        w.equip(cutter, ItemKind::Axe);
        place(&mut w, p);

        for _ in 0..SEASON_TICKS {
            if !w.trees.contains_key(&p) {
                break;
            }
            w.step();
        }
        assert!(!w.trees.contains_key(&p), "felled");
        assert!(w.job_at.len() > 100, "the dig queue is still long");
        assert!(w.sites.contains_key(&p) || w.map.get(p).is_some_and(|t| t.shape() == Shape::Wall));
    }

    #[test]
    fn a_tree_takes_furniture_but_a_door_over_a_wall_waiting_on_it_is_refused() {
        let p = Pos::new(10, 8, Z);
        let mut w = yard();
        w.plant_tree(p, true);
        let mut bed = Cell::at(0, 0, 0);
        bed.furniture = Some(Furniture::Bed);
        let bed = Stamp::new("Bed", [bed]).expect("a cell");
        let plan = w.plan_stamp(&bed, p);
        assert_eq!((plan.refused_at(p), plan.fells()), (None, &[p][..]));
        place(&mut w, p);
        let mut door = Cell::at(0, 0, 0);
        door.door = true;
        let door = Stamp::new("Door", [door]).expect("a cell");
        assert_eq!(
            w.plan_stamp(&door, p).refused_at(p),
            Some("Something is already here")
        );
    }

    #[test]
    fn a_wall_on_rock_a_dig_waits_on_is_kept_for_when_the_rock_is_out() {
        let p = Pos::new(10, 8, Z);
        let rock = || {
            let mut w = testkit::hall();
            w.map.set(p, Tile::new(material::STONE, Shape::Wall));
            w
        };

        let mut w = rock();
        place(&mut w, p);
        assert!(w.planned_sites.is_empty(), "rock that stays is the wall");

        let mut w = rock();
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(DigKind::Floor),
        });
        w.apply_pending();
        place(&mut w, p);
        assert_eq!(w.planned_sites.get(&p), Some(&vec![Piece::Wall]));
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        w.map.set(p, floor);
        w.job_at.remove(&p);
        w.settle_planned(p);
        assert_eq!(w.sites.get(&p).map(|s| s.piece), Some(Piece::Wall));
    }

    #[test]
    fn a_room_outline_walls_rock_a_dig_waits_on_once_it_is_out() {
        let p = Pos::new(10, 8, Z);
        let r = p.offset(-1, 0, 0);
        let mut bed = Cell::at(0, 0, 0);
        bed.furniture = Some(Furniture::Bed);
        let bed = Stamp::new("Bed", [bed]).expect("a cell");
        let rock = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
        let ordered = |kind: Option<DigKind>| {
            let mut w = yard();
            w.map.set(r, rock);
            if let Some(kind) = kind {
                w.submit(Command::Designate {
                    area: Area::single(r),
                    order: DigOrder::new(kind),
                });
                w.apply_pending();
                assert!(w.job_at.contains_key(&r));
            }
            w
        };
        let outlined = |w: &World| w.plan_stamp(&bed, p).steps().iter().any(|&(q, _)| q == r);
        assert!(!outlined(&ordered(None)), "rock that stays is the wall");
        let stairs = ordered(Some(DigKind::Stair));
        assert!(!outlined(&stairs), "a stair is a way in, not a hole");
        let mut w = ordered(Some(DigKind::Floor));
        assert!(outlined(&w));
        let ring = w.plan_stamp(&bed, p);
        let cell = ring.steps().iter().find(|&&(q, _)| q == r).map(|(_, c)| c);
        assert_eq!(
            cell.and_then(|c| c.dig),
            Some(DigKind::Floor),
            "counted as a dig"
        );
        w.map.set(r.up(), rock);
        assert!(!outlined(&w), "floor under rock is left as it is");
        w.map.set(r.up(), Tile::new(material::STONE, Shape::Open));
        w.submit(Command::PlaceStamp {
            stamp: bed.clone(),
            at: p,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        w.apply_pending();
        assert!(w.planned_sites.contains_key(&r));
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        w.map.set(r, floor);
        w.job_at.remove(&r);
        w.settle_planned(r);
        let piece = w.sites.get(&r).map(|s| s.piece);
        assert!(matches!(
            piece,
            Some(Piece::Wall | Piece::Mechanism(MechKind::Door))
        ));
    }

    #[test]
    fn a_tile_is_occupied_by_anything_built_planned_grown_or_farmed_on_it() {
        let p = Pos::new(10, 8, Z);
        assert!(!testkit::hall().occupied(p), "bare floor");
        let puts: [(&str, Put); 6] = [
            ("furniture", |w, p| {
                w.furniture.insert(p, Furniture::Bed);
            }),
            ("mechanism", |w, p| {
                w.mechs.insert(p, Mech::PlumbPipe);
            }),
            ("site", |w, p| {
                w.sites.insert(
                    p,
                    crate::world::build::Site {
                        piece: Piece::Floor,
                        delivered: Default::default(),
                        builder: None,
                        progress: 0,
                        item: None,
                        material: Default::default(),
                        lead: Default::default(),
                    },
                );
            }),
            ("planned site", |w, p| {
                w.planned_sites.insert(p, vec![Piece::Floor]);
            }),
            ("tree", |w, p| {
                w.trees.insert(
                    p,
                    crate::world::trees::Tree {
                        growth: 0,
                        marked: false,
                        feller: None,
                    },
                );
            }),
            ("farm", |w, p| {
                w.farms.insert(p, Default::default());
            }),
        ];
        for (what, put) in puts {
            let mut w = testkit::hall();
            put(&mut w, p);
            assert!(w.occupied(p), "{what}");
            assert!(!w.occupied(p.offset(3, 0, 0)), "{what}: only that tile");
        }
    }

    fn open_cell(z: i32) -> Pos {
        Pos::new(10, 8, z)
    }

    fn cell(set: impl FnOnce(&mut Cell)) -> Cell {
        let mut c = Cell::at(0, 0, 0);
        set(&mut c);
        c
    }

    #[test]
    fn a_door_with_no_floor_spelled_is_not_walled_up_in_open_air() {
        let w = yard();
        let mut plan = StampPlan::default();
        w.plan_cell(open_cell(Z + 3), cell(|c| c.door = true), true, &mut plan);
        assert!(plan.steps().iter().all(|(_, c)| !c.wall));
    }

    #[test]
    fn only_a_tower_puts_a_wall_and_its_floor_in_open_air() {
        let w = yard();
        let both = cell(|c| {
            c.floor = true;
            c.wall = true;
        });
        let mut plan = StampPlan::default();
        w.plan_cell(open_cell(Z + 3), both.clone(), false, &mut plan);
        assert_eq!(plan.refused_at(open_cell(Z + 3)), Some("Needs a floor"));
        let mut plan = StampPlan::default();
        w.plan_cell(open_cell(Z + 3), both, true, &mut plan);
        assert_eq!(plan.refused(), &[]);
    }

    #[test]
    fn a_channel_in_open_air_is_not_turned_into_a_tower_wall() {
        let w = yard();
        for floor in [false, true] {
            let mut plan = StampPlan::default();
            let channel = cell(|c| {
                c.dig = Some(DigKind::Channel);
                c.floor = floor;
            });
            w.plan_cell(open_cell(Z + 3), channel, true, &mut plan);
            assert!(plan.steps().iter().all(|(_, c)| !c.wall), "{floor}");
            assert!(floor || plan.refused().is_empty());
        }
    }

    #[test]
    fn the_preview_counts_stairs_built_in_open_air() {
        let mut plan = StampPlan::default();
        plan.stairs.insert(open_cell(Z + 3));
        plan.count();
        assert_eq!(plan.counts.text(), "stair 1");
        plan.stairs.insert(open_cell(Z + 4));
        plan.count();
        assert_eq!(plan.counts.text(), "stairs 2");
    }

    #[test]
    fn a_wall_or_stair_on_its_way_is_support() {
        let p = open_cell(Z + 3);
        let mut w = yard();
        let mut plan = StampPlan::default();
        assert!(!w.support_coming(p, &plan));
        plan.steps.push((p, cell(|c| c.wall = true)));
        assert!(w.support_coming(p, &plan));
        assert!(!w.support_coming(p.offset(1, 0, 0), &plan));
        plan.steps.clear();
        w.planned_sites.insert(p, vec![Piece::Wall]);
        assert!(w.support_coming(p, &plan));
    }

    #[test]
    fn stairs_that_only_hang_from_each_other_are_refused() {
        let w = yard();
        let stair = cell(|c| c.dig = Some(DigKind::Stair));
        let low = open_cell(Z + 3);
        let mut plan = StampPlan::default();
        plan.steps.push((low.down(), cell(|c| c.floor = true)));
        for p in [low, low.up()] {
            plan.stairs.insert(p);
            plan.steps.push((p, stair.clone()));
        }
        w.hold_stairs(&mut plan);
        assert!(plan.stairs().is_empty());
        assert_eq!(plan.refused().len(), 2);
    }

    #[test]
    fn a_tower_floor_rests_on_a_wall_coming_under_or_beside_it() {
        let w = yard();
        let under = open_cell(Z + 3);
        let beside = under.offset(5, 0, 0);
        let plan = || {
            let mut plan = StampPlan::default();
            plan.steps.push((under.down(), cell(|c| c.wall = true)));
            plan.steps
                .push((beside.offset(1, 0, 0), cell(|c| c.wall = true)));
            plan.steps.push((under, cell(|c| c.floor = true)));
            plan.steps.push((beside, cell(|c| c.floor = true)));
            plan
        };
        let mut tower = plan();
        w.hold_floors(true, &mut tower);
        assert_eq!(tower.refused(), &[]);
        let mut flat = plan();
        w.hold_floors(false, &mut flat);
        assert_eq!(flat.refused().len(), 2);
    }

    #[test]
    fn a_stamp_keeps_off_wet_tiles_only_and_the_auto_fort_keeps_its_gap() {
        use crate::world::testkit::{Z, hall};
        let mut w = hall();
        let low = |x: i32, y: i32| Pos::new(x, y, Z - 1);
        // A flooded room, and a room stamp with one tile of rock between.
        for x in 3..=5 {
            w.map
                .set(low(x, 5), Tile::new(material::STONE, Shape::Floor));
            w.fluid.depth.insert(low(x, 5), 7);
        }
        let cells = (0..3).map(|x| {
            let mut cell = Cell::at(x, 0, 0);
            cell.dig = Some(DigKind::Floor);
            cell
        });
        let stamp = Stamp::new("Row", cells).unwrap();
        let plan = w.plan_stamp(&stamp, low(7, 5));
        assert_eq!(plan.refused(), []);
        assert_eq!(plan.counts.dig, 3);
        assert!(!w.plan_stamp_gapped(&stamp, low(7, 5)).refused().is_empty());
        let touching = w.plan_stamp(&stamp, low(6, 5));
        assert_eq!(touching.refused(), [(low(6, 5), FLOOD_WARNING)]);

        w.map
            .set(low(20, 5), Tile::new(material::WATER, Shape::Liquid));
        let beside = w.plan_stamp(&stamp, low(21, 5));
        assert_eq!(beside.refused(), [(low(21, 5), FLOOD_WARNING)]);

        w.map
            .set(low(28, 5), Tile::new(material::DEEP_ROCK, Shape::Wall));
        let hot = w.plan_stamp(&stamp, low(24, 5));
        assert_eq!(hot.refused(), [(low(26, 5), NEAR_MAGMA)]);
    }
}
