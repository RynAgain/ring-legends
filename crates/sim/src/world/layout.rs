//! Layout: packs copies of a stamp into an area, with a one-tile corridor
//! between them and a walkable path from each door to the colony. Pure: it
//! reads the world and returns placements, and uses no Rng.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use super::World;
use super::stamp_plan::{StampPlan, outline_offsets};
use crate::{Area, Cell, DigKind, DigOrder, Pos, Shape, Stamp};

/// The most copies one call returns.
const MAX_COPIES: usize = 64;
/// How far past the area a path may wander to reach the colony.
const PATH_MARGIN: i32 = 16;
/// How far from a walled-in citizen a way out is looked for.
const WAY_OUT_REACH: i32 = 48;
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

    fn moved(self, at: Pos) -> Block {
        Block {
            min: at.offset(self.min.x, self.min.y, self.min.z),
            max: at.offset(self.max.x, self.max.y, self.max.z),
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

/// The tiles of an area a stamp cannot take, counted as a running sum on
/// each level, so whether a box holds one is a few lookups however big it
/// is. A fill tests every spot and turn, and the boxes overlap.
struct Taken {
    min: Pos,
    width: usize,
    height: usize,
    sums: Vec<u32>,
}

impl Taken {
    fn of(world: &World, area: Area) -> Taken {
        let (min, max) = (area.min(), area.max());
        let width = (max.x - min.x + 1) as usize;
        let height = (max.y - min.y + 1) as usize;
        let row = width + 1;
        let level = row * (height + 1);
        let mut sums = vec![0; level * (max.z - min.z + 1) as usize];
        // Hand-edited tiles and zones are marked by box, not asked of each tile.
        let mut covered = vec![false; width * height * (max.z - min.z + 1) as usize];
        let boxes = world
            .manual_areas()
            .chain(world.zones.iter().map(|(_, z)| &z.area));
        for a in boxes {
            if let Some(hit) = super::autoplan::clip(*a, Some(area)) {
                for p in hit.positions() {
                    let at = (p.z - min.z) as usize * width * height
                        + (p.y - min.y) as usize * width
                        + (p.x - min.x) as usize;
                    covered[at] = true;
                }
            }
        }
        for p in area.positions() {
            let (x, y) = ((p.x - min.x) as usize, (p.y - min.y) as usize);
            let base = level * (p.z - min.z) as usize;
            let at = (p.z - min.z) as usize * width * height + y * width + x;
            let here = u32::from(covered[at] || !world.tile_free_but_boxes(p));
            sums[base + (y + 1) * row + x + 1] =
                here + sums[base + y * row + x + 1] + sums[base + (y + 1) * row + x]
                    - sums[base + y * row + x];
        }
        Taken {
            min,
            width,
            height,
            sums,
        }
    }

    /// Whether `block`, which lies inside the area, holds a taken tile.
    fn any(&self, block: Block) -> bool {
        let row = self.width + 1;
        let level = row * (self.height + 1);
        let (x0, x1) = (
            (block.min.x - self.min.x) as usize,
            (block.max.x - self.min.x + 1) as usize,
        );
        let (y0, y1) = (
            (block.min.y - self.min.y) as usize,
            (block.max.y - self.min.y + 1) as usize,
        );
        (block.min.z..=block.max.z).any(|z| {
            let base = level * (z - self.min.z) as usize;
            let at = |x: usize, y: usize| self.sums[base + y * row + x];
            at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0) > 0
        })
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

/// Makes a fill plan every spot whole, as it once did, for a test to hold
/// the bare plans against.
#[cfg(test)]
pub(super) mod probe {
    use std::cell::Cell;

    thread_local! {
        pub static WHOLE: Cell<bool> = const { Cell::new(false) };
    }
}

/// Copies of `stamp` packed into `area`, scanned by z, y, then x. Each
/// copy stays off rooms, furniture, plans, hand-placed tiles and
/// unexplored tiles, keeps one tile clear of the others, and has a path
/// from every door to ground the colony can walk.
pub fn fill(world: &World, area: Area, stamp: &Stamp, target: Target) -> Vec<Placement> {
    fill_by(world, area, stamp, target, false)
}

/// [`fill`] for the auto fort, which keeps its gap from hazards.
pub(super) fn fill_gapped(
    world: &World,
    area: Area,
    stamp: &Stamp,
    target: Target,
) -> Vec<Placement> {
    fill_by(world, area, stamp, target, true)
}

fn fill_by(
    world: &World,
    area: Area,
    stamp: &Stamp,
    target: Target,
    gapped: bool,
) -> Vec<Placement> {
    let want = match target {
        Target::Count(n) => n.min(MAX_COPIES),
        Target::AsManyAsFit => MAX_COPIES,
    };
    let regions = world.colony_regions();
    let options = orientations(stamp);
    let outlines: Vec<Vec<Pos>> = options.iter().map(outline_offsets).collect();
    // A stamp's box is worked out once, not at every spot.
    let origin = Pos::new(0, 0, 0);
    let shapes: Vec<Block> = options.iter().map(|o| Block::of(o, origin)).collect();
    let boxes: Vec<usize> = shapes
        .iter()
        .map(|b| {
            shapes
                .iter()
                .position(|c| (c.min, c.max) == (b.min, b.max))
                .unwrap_or(0)
        })
        .collect();
    let mut cells = CellChecks::of(&options);
    let mut near: HashMap<Pos, bool> = HashMap::new();
    let mut placed: Vec<Placement> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut dug: BTreeSet<Pos> = BTreeSet::new();
    let search = Area::new(
        area.min().offset(-PATH_MARGIN, -PATH_MARGIN, 0),
        area.max().offset(PATH_MARGIN, PATH_MARGIN, 0),
    );
    let mut joined: HashMap<i32, HashSet<Pos>> = HashMap::new();
    let taken = Taken::of(world, area);
    let (lo, hi) = (area.min(), area.max());
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                if placed.len() >= want {
                    return placed;
                }
                let at = Pos::new(x, y, z);
                // Turns of a stamp with the same box share one taken-tile answer.
                let mut held = [None::<bool>; 8];
                for (i, (option, outline)) in options.iter().zip(&outlines).enumerate() {
                    let block = shapes[i].moved(at);
                    if !(area.contains(block.min) && area.contains(block.max)) {
                        continue;
                    }
                    let same = boxes[i];
                    let holds_taken = *held[same].get_or_insert_with(|| taken.any(block));
                    if holds_taken
                        || blocks.iter().any(|b| b.grown().touches(block))
                        || dug.iter().any(|&p| block.contains(p))
                        || world.outline_over_air(outline, at)
                        || cells.any_refused(world, i, at)
                    {
                        continue;
                    }
                    let Some(plan) = world.spot_plan(option, at, outline, gapped, &mut near) else {
                        continue;
                    };
                    let joined = joined
                        .entry(at.z)
                        .or_insert_with(|| world.joined_to_colony(at.z, search, &regions));
                    let Some(corridor) = world.corridor_for(
                        option,
                        &plan,
                        at,
                        &blocks,
                        &dug,
                        &ColonyReach {
                            search,
                            regions: &regions,
                            joined,
                        },
                    ) else {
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

/// Where the colony is and what joins to it, for a corridor search.
#[derive(Clone, Copy)]
struct ColonyReach<'a> {
    search: Area,
    regions: &'a BTreeSet<u32>,
    joined: &'a HashSet<Pos>,
}

/// Each orientation's cells as offsets with an index into the distinct
/// cells, so a fill plans each kind of cell on each tile once: spots
/// overlap, and most are refused for one cell.
struct CellChecks {
    kinds: Vec<Cell>,
    options: Vec<Vec<(Pos, usize)>>,
    known: HashMap<(Pos, usize), bool>,
}

impl CellChecks {
    fn of(options: &[Stamp]) -> CellChecks {
        let mut index: HashMap<Cell, usize> = HashMap::new();
        let mut kinds = Vec::new();
        let options = options
            .iter()
            .map(|option| {
                option
                    .place(Pos::new(0, 0, 0))
                    .map(|(o, cell)| {
                        let kind = *index.entry(cell.clone()).or_insert_with(|| {
                            kinds.push(cell);
                            kinds.len() - 1
                        });
                        (o, kind)
                    })
                    .collect()
            })
            .collect();
        CellChecks {
            kinds,
            options,
            known: HashMap::new(),
        }
    }

    fn any_refused(&mut self, world: &World, option: usize, at: Pos) -> bool {
        let CellChecks {
            kinds,
            options,
            known,
        } = self;
        options[option].iter().any(|&(o, kind)| {
            let p = at.offset(o.x, o.y, o.z);
            *known
                .entry((p, kind))
                .or_insert_with(|| world.cell_refused(p, &kinds[kind]))
        })
    }
}

impl World {
    /// The regions citizens stand in, which count as the colony.
    fn colony_regions(&self) -> BTreeSet<u32> {
        self.citizens
            .iter()
            .filter_map(|(_, c)| self.reach.region(&self.map, c.pos))
            .collect()
    }

    /// Queues the dig that joins `from` to the nearest region marked in
    /// `relief`: the way out for a citizen walled off from food or drink.
    /// Tiles already queued count as dug, so it asks for nothing twice.
    pub(super) fn dig_way_out(&mut self, from: Pos, relief: &[bool]) {
        let regions: BTreeSet<u32> = (0..)
            .zip(relief)
            .filter(|&(_, &r)| r)
            .map(|(i, _)| i)
            .collect();
        let dug: BTreeSet<Pos> = self.job_at.keys().copied().collect();
        let search = Area::new(
            from.offset(-WAY_OUT_REACH, -WAY_OUT_REACH, 0),
            from.offset(WAY_OUT_REACH, WAY_OUT_REACH, 0),
        );
        let path = self.path_to_colony(&[from], &|_| false, &dug, search, &regions, None);
        for p in path.into_iter().flatten() {
            self.designate(Area::single(p), DigOrder::new(DigKind::Floor));
        }
    }

    /// What a spot would take, or `None` where
    /// [`plan_stamp`](Self::plan_stamp), or its `gapped` form, would refuse
    /// a tile. Neighbouring spots dig the same rock, so a gapped fill asks
    /// for each tile's hazard gap once and keeps it in `near`.
    fn spot_plan(
        &self,
        stamp: &Stamp,
        at: Pos,
        outline: &[Pos],
        gapped: bool,
        near: &mut HashMap<Pos, bool>,
    ) -> Option<StampPlan> {
        #[cfg(test)]
        if probe::WHOLE.get() {
            let whole = if gapped {
                self.plan_stamp_gapped(stamp, at)
            } else {
                self.plan_stamp(stamp, at)
            };
            return whole
                .refused()
                .is_empty()
                .then(|| self.plan_stamp_steps(stamp, at));
        }
        let plan = self.plan_stamp_bare(stamp, at, outline);
        let gapped = gapped || self.is_fort_part(stamp, at);
        let refused = !plan.refused().is_empty()
            || plan.steps().iter().any(|&(p, ref c)| {
                c.dig.is_some_and(|kind| {
                    if gapped {
                        *near.entry(p).or_insert_with(|| self.near_hazard(p))
                    } else {
                        self.dig_unsafe(p, kind).is_some()
                    }
                })
            });
        (!refused).then_some(plan)
    }

    /// Whether an outline tile is open air, which no wall can stand on.
    fn outline_over_air(&self, outline: &[Pos], at: Pos) -> bool {
        outline.iter().any(|o| {
            self.map
                .get(at.offset(o.x, o.y, o.z))
                .is_some_and(|t| t.shape() == Shape::Open)
        })
    }

    /// Whether a stamp can take `p`: explored, and free of anything
    /// placed or planned.
    pub(super) fn tile_free(&self, p: Pos) -> bool {
        !self.is_manual(p) && self.zone_at(p).is_none() && self.tile_free_but_boxes(p)
    }

    /// [`Self::tile_free`] without the hand-edited and zone boxes, which
    /// a scan of many tiles marks box by box.
    fn tile_free_but_boxes(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| t.revealed())
            && !self.furniture.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.farms.contains_key(&p)
            && self.tree_base_at(p).is_none()
            && !self.stockpile.contains(&p)
            && !self.planned_stockpile.contains(&p)
            && !self.job_at.contains_key(&p)
    }

    /// The tiles to dig so each door of the stamp (or, with no door, some
    /// way in) reaches the colony. `None` when one cannot.
    fn corridor_for(
        &self,
        stamp: &Stamp,
        plan: &StampPlan,
        at: Pos,
        blocks: &[Block],
        dug: &BTreeSet<Pos>,
        colony: &ColonyReach,
    ) -> Option<Vec<Pos>> {
        let ColonyReach {
            search,
            regions,
            joined,
        } = *colony;
        let own = Block::of(stamp, at);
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
        let mut out: Vec<Pos> = Vec::new();
        if each {
            for &door in &doors {
                let starts = self.exits(door, &blocked);
                out.extend(self.path_to_colony(
                    &starts,
                    &blocked,
                    dug,
                    search,
                    regions,
                    Some(joined),
                )?);
            }
        } else {
            let foot: BTreeSet<Pos> = stamp.place(at).map(|(p, _)| p).collect();
            let outside = |p: Pos| foot.contains(&p) || blocks.iter().any(|b| b.contains(p));
            let starts: Vec<Pos> = doors
                .iter()
                .flat_map(|&d| self.exits(d, &outside))
                .collect();
            out = self.path_to_colony(&starts, &blocked, dug, search, regions, Some(joined))?;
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
        joined: Option<&HashSet<Pos>>,
    ) -> Option<Vec<Pos>> {
        if let Some(joined) = joined
            && !starts.iter().any(|s| joined.contains(s))
        {
            return None;
        }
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

    /// Every tile of level `z` in `search` that walkable or diggable
    /// ground joins to the colony's walkable tiles, blocks and corridors
    /// aside. A spot whose way out starts elsewhere has no path, which one
    /// sweep shows for all spots; otherwise each would search the whole
    /// level to find that out.
    fn joined_to_colony(&self, z: i32, search: Area, regions: &BTreeSet<u32>) -> HashSet<Pos> {
        let none = BTreeSet::new();
        let mut seen: HashSet<Pos> = HashSet::new();
        let mut queue: VecDeque<Pos> = VecDeque::new();
        let (lo, hi) = (search.min(), search.max());
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let p = Pos::new(x, y, z);
                let on_colony = self
                    .reach
                    .region(&self.map, p)
                    .is_some_and(|r| regions.contains(&r));
                if on_colony
                    && self.map.get(p).is_some_and(|t| t.walkable())
                    && self.step_cost(p, &none, search).is_some()
                {
                    seen.insert(p);
                    queue.push_back(p);
                }
            }
        }
        while let Some(p) = queue.pop_front() {
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let q = p.offset(dx, dy, 0);
                if !seen.contains(&q) && self.step_cost(q, &none, search).is_some() {
                    seen.insert(q);
                    queue.push_back(q);
                }
            }
        }
        seen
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Map, Priority, Tile, material};

    /// Stone with a dug hall, an open pit and a planned store in it, and
    /// open air from z 12 up: spots of every kind a fill passes over.
    fn world() -> World {
        let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
        for z in 12..16 {
            for y in 0..32 {
                for x in 0..32 {
                    map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Open));
                }
            }
        }
        for y in 4..24 {
            for x in 4..24 {
                let shape = if (14..18).contains(&x) && (6..10).contains(&y) {
                    Shape::Open
                } else {
                    Shape::Floor
                };
                map.set(Pos::new(x, y, 10), Tile::new(material::STONE, shape));
            }
        }
        map.reveal_from([Pos::new(5, 5, 10)]);
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(5, 5, 10),
        });
        w.submit(Command::PlaceStamp {
            stamp: Stamp::from_text("stamp Store\nlevel 0\nMMM\nMMM\n").unwrap(),
            at: Pos::new(6, 18, 10),
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
        w.apply_pending();
        w
    }

    /// Zones and hand-edited tiles are marked by box in `Taken`; a tile in
    /// one is taken all the same.
    #[test]
    fn taken_counts_zone_and_hand_edited_tiles() {
        let mut w = world();
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(8, 8, 10), Pos::new(9, 9, 10)),
            zone: Some(crate::ZoneKind::Hospital),
        });
        w.submit(Command::SetStockpile {
            area: Area::new(Pos::new(12, 12, 10), Pos::new(12, 12, 10)),
            on: true,
        });
        w.apply_pending();
        let area = Area::new(Pos::new(4, 4, 10), Pos::new(23, 23, 10));
        let taken = Taken::of(&w, area);
        assert!(w.zone_at(Pos::new(8, 8, 10)).is_some());
        assert!(w.is_manual(Pos::new(12, 12, 10)));
        for p in area.positions() {
            let one = Block { min: p, max: p };
            assert_eq!(taken.any(one), !w.tile_free(p), "{p:?}");
        }
        assert!(taken.any(Block {
            min: Pos::new(8, 8, 10),
            max: Pos::new(8, 8, 10)
        }));
        assert!(taken.any(Block {
            min: Pos::new(12, 12, 10),
            max: Pos::new(12, 12, 10)
        }));
    }

    /// The quick tests a fill runs before planning a spot give the answer
    /// the full checks would: `Taken` the tile-by-tile scan, and an outline
    /// over air or a refused cell a plan with a refusal.
    #[test]
    fn the_quick_tests_agree_with_the_full_checks() {
        let w = world();
        let area = Area::new(Pos::new(0, 0, 8), Pos::new(31, 31, 13));
        let taken = Taken::of(&w, area);
        let mut over_air = 0;
        let mut cell_refused = 0;
        for name in ["family-suite", "dining-hall", "hospital", "store-room"] {
            let path = format!(
                "{}/../../assets/stamps/{name}.txt",
                env!("CARGO_MANIFEST_DIR")
            );
            let stamp = Stamp::from_text(&std::fs::read_to_string(path).unwrap()).unwrap();
            let options = orientations(&stamp);
            let mut cells = CellChecks::of(&options);
            for (i, option) in options.iter().enumerate() {
                let outline = outline_offsets(option);
                for at in area.positions() {
                    let block = Block::of(option, at);
                    if !(area.contains(block.min) && area.contains(block.max)) {
                        continue;
                    }
                    let scan = !Area::new(block.min, block.max)
                        .positions()
                        .all(|p| w.tile_free(p));
                    assert_eq!(taken.any(block), scan, "{name} at {at:?}");
                    let refused = !w.plan_stamp(option, at).refused().is_empty();
                    if w.outline_over_air(&outline, at) {
                        over_air += 1;
                        assert!(refused, "{name} at {at:?}");
                    }
                    if cells.any_refused(&w, i, at) {
                        cell_refused += 1;
                        assert!(refused, "{name} at {at:?}");
                    }
                }
            }
        }
        assert!(over_air > 0, "some outline should sit over air");
        assert!(cell_refused > 0, "some cell should be refused");
    }

    /// One sweep from the colony says which tiles can have a path, so a
    /// spot cut off from it is refused without a search of its own, and
    /// the search gives the same answer for every start.
    #[test]
    fn tiles_cut_off_from_the_colony_are_known_without_a_search() {
        let mut w = world();
        let island = Pos::new(28, 28, 10);
        for y in 26..31 {
            for x in 26..31 {
                let shape = if (x, y) == (28, 28) {
                    Shape::Floor
                } else {
                    Shape::Open
                };
                w.map
                    .set(Pos::new(x, y, 10), Tile::new(material::STONE, shape));
            }
        }
        w.map.reveal_from([island]);
        let regions = w.colony_regions();
        let search = Area::new(Pos::new(0, 0, 10), Pos::new(31, 31, 10));
        let joined = w.joined_to_colony(10, search, &regions);
        assert!(joined.contains(&Pos::new(5, 5, 10)), "the colony itself");
        assert!(joined.contains(&Pos::new(8, 8, 10)), "ground beside it");
        assert!(!joined.contains(&island), "the island has no way over");
        let blocked = |_: Pos| false;
        let dug = BTreeSet::new();
        for start in [island, Pos::new(8, 8, 10), Pos::new(0, 0, 10)] {
            let with = w.path_to_colony(&[start], &blocked, &dug, search, &regions, Some(&joined));
            let without = w.path_to_colony(&[start], &blocked, &dug, search, &regions, None);
            assert_eq!(with, without, "{start:?}");
        }
        assert_eq!(
            w.path_to_colony(&[island], &blocked, &dug, search, &regions, None),
            None
        );
        let nothing = HashSet::new();
        assert_eq!(
            w.path_to_colony(
                &[Pos::new(8, 8, 10)],
                &blocked,
                &dug,
                search,
                &regions,
                Some(&nothing)
            ),
            None,
            "a start the sweep did not reach is refused before any search"
        );
    }

    /// Digging reaches ground in every direction from the colony, so a
    /// chamber behind one rock tile is joined whichever side it lies on.
    #[test]
    fn rock_joins_the_colony_on_every_side() {
        let mut w = world();
        let rock = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        let north = Pos::new(10, 2, 10);
        let west = Pos::new(2, 10, 10);
        for (chamber, plug) in [(north, Pos::new(10, 3, 10)), (west, Pos::new(3, 10, 10))] {
            w.map.set(chamber, floor);
            w.map.set(plug, rock);
        }
        let regions = w.colony_regions();
        let search = Area::new(Pos::new(0, 0, 10), Pos::new(31, 31, 10));
        let joined = w.joined_to_colony(10, search, &regions);
        assert!(joined.contains(&north), "behind the rock to the north");
        assert!(joined.contains(&west), "behind the rock to the west");
    }

    /// A walled cell with its door facing away from the colony: the way out
    /// goes round the cell, never through it.
    #[test]
    fn a_corridor_goes_round_the_placed_copy_and_search_reaches_past_the_area() {
        let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..32 {
            for x in 0..32 {
                let shape = if (2..6).contains(&x) {
                    Shape::Floor
                } else {
                    Shape::Wall
                };
                map.set(
                    Pos::new(x, y, 10),
                    Tile::new(material::STONE, shape).with_revealed(true),
                );
            }
        }
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(3, 3, 10),
        });
        w.apply_pending();
        let cell = Stamp::from_text("stamp Cell\nlevel 0\nmmm\nmmm\nmmm\nwalls 0\nwww\nw.d\nwww\n")
            .unwrap();
        let area = Area::new(Pos::new(8, 10, 10), Pos::new(16, 18, 10));
        let placed = fill(&w, area, &cell, Target::Count(1));
        assert_eq!(placed.len(), 1, "the search runs out past the area");
        let copy = &placed[0];
        let block = Block::of(&copy.stamp, copy.at);
        let door = copy
            .stamp
            .place(copy.at)
            .find(|(_, c)| c.door)
            .map(|(p, _)| p)
            .expect("a door");
        assert!(!copy.corridor.is_empty());
        assert!(
            copy.corridor
                .iter()
                .all(|&p| !block.contains(p) && p.z == 10),
            "{:?} through {:?}",
            copy.corridor,
            copy.at
        );
        assert!(
            copy.corridor
                .iter()
                .any(|p| (p.x - door.x).abs() + (p.y - door.y).abs() == 1),
            "the corridor starts at the door"
        );
    }

    /// A hand-edited tile on a level above the area's lowest is taken, and
    /// only that tile is.
    #[test]
    fn taken_marks_a_hand_edited_tile_on_an_upper_level() {
        let mut w = world();
        let mark = Area::new(Pos::new(20, 20, 10), Pos::new(21, 20, 10));
        assert!(w.tile_free_but_boxes(mark.min()), "plain floor");
        for at in [mark.min(), mark.max()] {
            w.submit(Command::QueueClear { at });
        }
        w.apply_pending();
        let area = Area::new(Pos::new(0, 0, 8), Pos::new(31, 31, 13));
        let taken = Taken::of(&w, area);
        let mut marked = 0;
        for p in area.positions() {
            let one = Block { min: p, max: p };
            assert_eq!(taken.any(one), !w.tile_free(p), "{p:?}");
            marked += usize::from(!w.tile_free_but_boxes(p) || mark.contains(p));
        }
        assert!(taken.any(Block {
            min: Pos::new(20, 20, 10),
            max: Pos::new(20, 20, 10)
        }));
        assert!(marked > 2);
    }

    /// Copies a fill returns keep a tile clear of each other and off the
    /// corridors dug for the earlier ones.
    #[test]
    fn a_fill_keeps_copies_apart_and_off_earlier_corridors() {
        let w = world();
        let stamp = Stamp::from_text("stamp Cell\nlevel 0\n..m..\nMMMMM\nMMMMM\n").unwrap();
        let area = Area::new(Pos::new(4, 4, 10), Pos::new(23, 23, 10));
        let placed = fill(&w, area, &stamp, Target::AsManyAsFit);
        assert!(placed.len() > 2, "{}", placed.len());
        let blocks: Vec<Block> = placed.iter().map(|p| Block::of(&p.stamp, p.at)).collect();
        for (i, a) in blocks.iter().enumerate() {
            for (j, b) in blocks.iter().enumerate().skip(i + 1) {
                assert!(!a.grown().touches(*b), "{i} and {j} touch");
            }
            for earlier in &placed[..i] {
                for &c in &earlier.corridor {
                    assert!(!a.contains(c), "copy {i} sits on a corridor tile {c:?}");
                }
            }
        }
    }

    /// In solid rock the corridor of one copy crosses spots the scan reaches
    /// later, which are then refused.
    #[test]
    fn a_fill_in_rock_never_puts_a_copy_on_an_earlier_corridor() {
        let colony = Pos::new(28, 1, 10);
        let mut map = Map::new(2, 2, 1, Tile::new(material::STONE, Shape::Wall));
        for z in 0..16 {
            for y in 0..32 {
                for x in 0..32 {
                    let room = z == 10 && (x - colony.x).abs() <= 1 && (y - colony.y).abs() <= 1;
                    let shape = if room { Shape::Floor } else { Shape::Wall };
                    let tile = Tile::new(material::STONE, shape).with_revealed(true);
                    map.set(Pos::new(x, y, z), tile);
                }
            }
        }
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen { at: colony });
        w.apply_pending();
        let stamp = Stamp::from_text("stamp Cell\nlevel 0\nm\nM\n").unwrap();
        let area = Area::new(Pos::new(16, 0, 10), Pos::new(31, 31, 10));
        let placed = fill(&w, area, &stamp, Target::AsManyAsFit);
        assert!(placed.len() > 1, "{}", placed.len());
        assert!(
            placed.iter().any(|p| !p.corridor.is_empty()),
            "the rock needs a corridor"
        );
        for (i, copy) in placed.iter().enumerate() {
            let block = Block::of(&copy.stamp, copy.at);
            for &c in placed[..i].iter().flat_map(|e| &e.corridor) {
                assert!(!block.contains(c), "copy {i} sits on a corridor tile {c:?}");
            }
        }
    }
}
