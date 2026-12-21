//! Layout: packs copies of a stamp into an area, with a one-tile corridor
//! between them and a walkable path from each door to the colony. Pure: it
//! reads the world and returns placements, and uses no Rng.

use std::collections::{BTreeMap, BTreeSet};

use super::World;
use crate::{Area, Pos, Shape, Stamp};

/// The most copies one call returns.
const MAX_COPIES: usize = 64;
/// How far past the area a path may wander to reach the colony.
const PATH_MARGIN: i32 = 16;
/// Tiles one path search may look at.
const PATH_BUDGET: usize = 4000;
/// A dug tile costs more than a walked one, so paths follow open ground.
const DIG_COST: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Count(usize),
    AsManyAsFit,
}

/// One copy to place: send `PlaceStamp` with `stamp` at `at`, and dig
/// `corridor` as floor so every door has a way to the colony.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub at: Pos,
    /// The stamp turned or flipped as it fits.
    pub stamp: Stamp,
    /// Tiles to dig, from the door out to open ground.
    pub corridor: Vec<Pos>,
}

/// The box a placement takes, its levels and its one-tile margin.
#[derive(Clone, Copy)]
struct Block {
    min: Pos,
    max: Pos,
}

impl Block {
    fn of(stamp: &Stamp, at: Pos) -> Block {
        let (w, h, d) = stamp.size();
        let m = stamp.margin();
        Block {
            min: at.offset(-m, -m, 1 - d),
            max: at.offset(w - 1 + m, h - 1 + m, 0),
        }
    }

    fn contains(self, p: Pos) -> bool {
        Area::new(self.min, self.max).contains(p)
    }

    fn grown(self) -> Block {
        Block {
            min: self.min.offset(-1, -1, 0),
            max: self.max.offset(1, 1, 0),
        }
    }

    fn touches(self, other: Block) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
            && self.min.z <= other.max.z
            && other.min.z <= self.max.z
    }
}

/// The stamp as placed, then each quarter turn, then each of those
/// flipped, without repeats.
fn orientations(stamp: &Stamp) -> Vec<Stamp> {
    let mut out: Vec<Stamp> = Vec::new();
    let mut turned = stamp.clone();
    for _ in 0..4 {
        for s in [turned.clone(), turned.mirrored()] {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        turned = turned.rotated();
    }
    out
}

/// Copies of `stamp` packed into `area`, scanned by z, y, then x. Each
/// copy stays off rooms, furniture, plans, hand-placed tiles and
/// unexplored tiles, keeps one tile clear of the others, and has a path
/// from every door to ground the colony can walk.
pub fn fill(world: &World, area: Area, stamp: &Stamp, target: Target) -> Vec<Placement> {
    let want = match target {
        Target::Count(n) => n.min(MAX_COPIES),
        Target::AsManyAsFit => MAX_COPIES,
    };
    let regions = world.colony_regions();
    let options = orientations(stamp);
    let mut placed: Vec<Placement> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut dug: BTreeSet<Pos> = BTreeSet::new();
    let (lo, hi) = (area.min(), area.max());
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                if placed.len() >= want {
                    return placed;
                }
                let at = Pos::new(x, y, z);
                for option in &options {
                    let block = Block::of(option, at);
                    let inside = Area::new(block.min, block.max);
                    if !(area.contains(block.min) && area.contains(block.max)) {
                        continue;
                    }
                    if blocks.iter().any(|b| b.grown().touches(block))
                        || inside.positions().any(|p| dug.contains(&p))
                        || !world.stamp_fits(option, at, block)
                    {
                        continue;
                    }
                    let Some(corridor) =
                        world.corridor_for(option, at, &blocks, &dug, area, &regions)
                    else {
                        continue;
                    };
                    dug.extend(corridor.iter().copied());
                    blocks.push(block);
                    placed.push(Placement {
                        at,
                        stamp: option.clone(),
                        corridor,
                    });
                    break;
                }
            }
        }
    }
    placed
}

impl World {
    /// The regions citizens stand in, which count as the colony.
    fn colony_regions(&self) -> BTreeSet<u32> {
        self.citizens
            .iter()
            .filter_map(|(_, c)| self.reach.region(&self.map, c.pos))
            .collect()
    }

    /// Whether every tile of the block is explored, free of anything
    /// placed or planned, and each cell can do its work there.
    fn stamp_fits(&self, stamp: &Stamp, at: Pos, block: Block) -> bool {
        let free = |p: Pos| {
            self.map.get(p).is_some_and(|t| t.revealed())
                && !self.is_manual(p)
                && self.zone_at(p).is_none()
                && !self.furniture.contains_key(&p)
                && !self.sites.contains_key(&p)
                && !self.planned_sites.contains_key(&p)
                && !self.mechs.contains_key(&p)
                && !self.farms.contains_key(&p)
                && !self.trees.contains_key(&p)
                && !self.stockpile.contains(&p)
                && !self.planned_stockpile.contains(&p)
                && !self.job_at.contains_key(&p)
        };
        Area::new(block.min, block.max).positions().all(free)
            && self.plan_stamp(stamp, at).refused().is_empty()
    }

    /// The tiles to dig so each door of the stamp (or, with no door, some
    /// way in) reaches the colony. `None` when one cannot.
    fn corridor_for(
        &self,
        stamp: &Stamp,
        at: Pos,
        blocks: &[Block],
        dug: &BTreeSet<Pos>,
        area: Area,
        regions: &BTreeSet<u32>,
    ) -> Option<Vec<Pos>> {
        let own = Block::of(stamp, at);
        let plan = self.plan_stamp_steps(stamp, at);
        let mut doors: Vec<Pos> = plan
            .steps()
            .iter()
            .filter(|(p, c)| c.door && p.z == at.z)
            .map(|&(p, _)| p)
            .collect();
        let each = !doors.is_empty();
        if !each {
            doors = stamp
                .place(at)
                .filter(|(p, c)| !c.wall && p.z == at.z && own.contains(*p))
                .map(|(p, _)| p)
                .collect();
        }
        let blocked = |p: Pos| own.contains(p) || blocks.iter().any(|b| b.contains(p));
        let search = Area::new(
            area.min().offset(-PATH_MARGIN, -PATH_MARGIN, 0),
            area.max().offset(PATH_MARGIN, PATH_MARGIN, 0),
        );
        let mut out: Vec<Pos> = Vec::new();
        if each {
            for &door in &doors {
                let starts = self.exits(door, &blocked);
                out.extend(self.path_to_colony(&starts, &blocked, dug, search, regions)?);
            }
        } else {
            let foot: BTreeSet<Pos> = stamp.place(at).map(|(p, _)| p).collect();
            let outside = |p: Pos| foot.contains(&p) || blocks.iter().any(|b| b.contains(p));
            let starts: Vec<Pos> = doors
                .iter()
                .flat_map(|&d| self.exits(d, &outside))
                .collect();
            out = self.path_to_colony(&starts, &blocked, dug, search, regions)?;
        }
        out.sort();
        out.dedup();
        Some(out)
    }

    /// The tiles beside `p` that are outside every block.
    fn exits(&self, p: Pos, blocked: &impl Fn(Pos) -> bool) -> Vec<Pos> {
        [(0, -1), (-1, 0), (1, 0), (0, 1)]
            .into_iter()
            .map(|(dx, dy)| p.offset(dx, dy, 0))
            .filter(|&q| !blocked(q))
            .collect()
    }

    /// Cheapest way from any of `starts` over walkable or diggable ground
    /// to a walkable tile of the colony. Returns the tiles that need a dig.
    fn path_to_colony(
        &self,
        starts: &[Pos],
        blocked: &impl Fn(Pos) -> bool,
        dug: &BTreeSet<Pos>,
        search: Area,
        regions: &BTreeSet<u32>,
    ) -> Option<Vec<Pos>> {
        let mut best: BTreeMap<Pos, u32> = BTreeMap::new();
        let mut from: BTreeMap<Pos, Pos> = BTreeMap::new();
        let mut queue: BTreeSet<(u32, Pos)> = BTreeSet::new();
        for &s in starts {
            if let Some(cost) = self.step_cost(s, dug, search) {
                best.insert(s, cost);
                queue.insert((cost, s));
            }
        }
        let mut seen = 0;
        while let Some((cost, p)) = queue.pop_first() {
            seen += 1;
            if seen > PATH_BUDGET {
                return None;
            }
            let on_colony = self
                .reach
                .region(&self.map, p)
                .is_some_and(|r| regions.contains(&r));
            if on_colony && self.map.get(p).is_some_and(|t| t.walkable()) {
                return Some(self.dig_tiles(p, &from, dug));
            }
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let q = p.offset(dx, dy, 0);
                if blocked(q) {
                    continue;
                }
                let Some(step) = self.step_cost(q, dug, search) else {
                    continue;
                };
                let next = cost + step;
                if best.get(&q).is_none_or(|&c| next < c) {
                    best.insert(q, next);
                    from.insert(q, p);
                    queue.insert((next, q));
                }
            }
        }
        None
    }

    /// What it costs to cross `p`: little on open floor, more where a dig
    /// is needed, nothing where a corridor is already planned. `None` where
    /// it cannot be crossed.
    fn step_cost(&self, p: Pos, dug: &BTreeSet<Pos>, search: Area) -> Option<u32> {
        if !search.contains(p) {
            return None;
        }
        if dug.contains(&p) {
            return Some(1);
        }
        let tile = self.map.get(p).filter(|t| t.revealed())?;
        if tile.walkable() {
            return Some(1);
        }
        let free = !self.is_manual(p)
            && self.zone_at(p).is_none()
            && !self.job_at.contains_key(&p)
            && !self.planned_sites.contains_key(&p);
        (tile.shape() == Shape::Wall && free).then_some(DIG_COST)
    }

    /// The tiles on the path back from `end` that are not yet walkable.
    fn dig_tiles(&self, end: Pos, from: &BTreeMap<Pos, Pos>, dug: &BTreeSet<Pos>) -> Vec<Pos> {
        let mut out = Vec::new();
        let mut p = end;
        loop {
            let walkable = self.map.get(p).is_some_and(|t| t.walkable());
            if !walkable && !dug.contains(&p) {
                out.push(p);
            }
            match from.get(&p) {
                Some(&q) => p = q,
                None => return out,
            }
        }
    }
}
