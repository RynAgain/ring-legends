//! Flatten. The player drags a box on the level wanted as ground; the
//! colony works each column of it until the tile on that level is floor
//! with open air above. The plan only orders what the colony already
//! does, one step at a time, and looks again every assignment pass:
//!
//! - trees in the box are marked for felling and built things come down,
//! - rock above the level is cut from the top of each column down, the
//!   dig channel's own ramp being removed in turn,
//! - a tile below the level is filled from the ground up, a wall on the
//!   floor and a floor on the wall, until the floor on the level.
//!
//! A column that holds water, magma or rock that would flood is blocked,
//! and says why, while the rest goes on.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{World, neighbours_3d};
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
use crate::{Area, DigKind, DigOrder, Piece, Pos, Shape, material};

/// Why a column cannot be flattened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlatBlock {
    Water,
    Magma,
    Flood,
    DeepRock,
}

impl FlatBlock {
    pub fn reason(self) -> &'static str {
        match self {
            FlatBlock::Water => "water in the way",
            FlatBlock::Magma => "magma in the way",
            FlatBlock::Flood => "digging would let water in",
            FlatBlock::DeepRock => "rock too deep to dig",
        }
    }
}

/// What the plan needs next in one column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Done,
    Blocked(FlatBlock),
    Dig(Pos, DigKind),
    Floor(Pos),
    Wall(Pos),
    /// Something already ordered or growing is in the way.
    Hold,
}

impl World {
    /// The columns being flattened: the tile on the level wanted as
    /// ground.
    pub fn flattens(&self) -> &BTreeSet<Pos> {
        &self.flatten
    }

    /// Plans the columns of `area` to be level with its own level.
    pub(super) fn plan_flatten(&mut self, area: Area) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let level = area.min().z;
        for p in area.positions().filter(|p| p.z == level) {
            self.drop_flatten_column(p.x, p.y);
            self.flatten.insert(p);
        }
        self.advance_flattens();
    }

    fn drop_flatten_column(&mut self, x: i32, y: i32) {
        let gone: Vec<Pos> = self
            .flatten
            .range(Pos::new(x, y, i32::MIN)..=Pos::new(x, y, i32::MAX))
            .copied()
            .collect();
        for p in gone {
            self.flatten.remove(&p);
        }
    }

    /// Forgets the flatten plans over the columns of `area`.
    pub(super) fn cancel_flattens(&mut self, area: Area) {
        let gone: Vec<Pos> = self
            .flatten
            .iter()
            .copied()
            .filter(|p| {
                (area.min().x..=area.max().x).contains(&p.x)
                    && (area.min().y..=area.max().y).contains(&p.y)
            })
            .collect();
        let top = self.map.size().2 - 1;
        for p in gone {
            self.flatten.remove(&p);
            self.cancel(Area::new(Pos::new(p.x, p.y, 0), Pos::new(p.x, p.y, top)));
        }
    }

    /// The level a flatten plan holds the column of `p` to, if any.
    pub fn flatten_level(&self, p: Pos) -> Option<i32> {
        self.flatten
            .range(Pos::new(p.x, p.y, i32::MIN)..=Pos::new(p.x, p.y, i32::MAX))
            .next()
            .map(|q| q.z)
    }

    /// What to tell of the flatten plan over the column of `p`: its
    /// level and, when it has to, why it is blocked or waiting.
    pub fn flatten_note(&self, p: Pos) -> Option<String> {
        let level = self.flatten_level(p)?;
        let next = self.flatten_next(p.x, p.y, level);
        let tail = match next {
            Next::Blocked(why) => format!(", blocked: {}", why.reason()),
            Next::Floor(_) | Next::Wall(_) if !self.free_build_material() => {
                ", Waiting for material".to_string()
            }
            Next::Hold
                if !self.free_build_material()
                    && self
                        .sites
                        .range(Pos::new(p.x, p.y, 0)..=Pos::new(p.x, p.y, level))
                        .next()
                        .is_some() =>
            {
                ", Waiting for material".to_string()
            }
            _ => String::new(),
        };
        Some(format!("flatten to level {level}{tail}"))
    }

    /// Whether `p` lies in a column being flattened, where the ramp a cut
    /// leaves gives its stone back as it is taken down.
    pub(super) fn flattening(&self, p: Pos) -> bool {
        self.flatten.iter().any(|c| (c.x, c.y) == (p.x, p.y))
    }

    /// Whether any unreserved building material lies on the ground.
    fn free_build_material(&self) -> bool {
        self.piles.values().any(|pile| {
            (super::build::BUILD_MATERIALS.contains(&pile.material)
                || crate::material::wood_kind(pile.material).is_some())
                && pile.amount > pile.reserved
        })
    }

    /// Works each plan one step: marks the trees, then orders the next
    /// dig, take-down or site of each column, and forgets the columns
    /// that are done.
    pub(super) fn advance_flattens(&mut self) {
        if self.flatten.is_empty() {
            return;
        }
        let columns: BTreeSet<(i32, i32)> = self.flatten.iter().map(|p| (p.x, p.y)).collect();
        let mut marked = false;
        for (base, tree) in self.trees.iter_mut() {
            if columns.contains(&(base.x, base.y)) && !tree.marked {
                tree.marked = true;
                marked = true;
            }
        }
        if marked {
            self.trees_version += 1;
        }
        let plan: Vec<Pos> = self.flatten.iter().copied().collect();
        let edge = |p: &Pos| {
            let (lo, hi) = plan.iter().fold(
                (
                    Pos::new(i32::MAX, i32::MAX, 0),
                    Pos::new(i32::MIN, i32::MIN, 0),
                ),
                |(lo, hi), q| {
                    (
                        Pos::new(lo.x.min(q.x), lo.y.min(q.y), 0),
                        Pos::new(hi.x.max(q.x), hi.y.max(q.y), 0),
                    )
                },
            );
            (p.x - lo.x).min(hi.x - p.x).min(p.y - lo.y).min(hi.y - p.y)
        };
        let mut order = plan.clone();
        order.sort_by_key(|p| (edge(p), p.x, p.y));
        let mut cuts: BTreeSet<Pos> = BTreeSet::new();
        let mut digs: Vec<(Pos, DigKind)> = Vec::new();
        let mut fills: Vec<(Pos, Piece)> = Vec::new();
        for p in order {
            match self.flatten_next(p.x, p.y, p.z) {
                Next::Done => {
                    self.flatten.remove(&p);
                }
                Next::Dig(at, DigKind::Channel) => {
                    cuts.insert(at);
                }
                Next::Dig(at, kind) => digs.push((at, kind)),
                Next::Floor(at) => fills.push((at, Piece::Floor)),
                Next::Wall(at) => fills.push((at, Piece::Wall)),
                Next::Blocked(_) | Next::Hold => {}
            }
        }
        digs.retain(|&(at, _)| self.workable_spot(at));
        cuts.retain(|&at| self.workable_spot(at));
        self.order_fills(&fills);
        let top = digs
            .iter()
            .map(|&(at, _)| at.z)
            .chain(cuts.iter().map(|at| at.z))
            .max();
        let Some(top) = top else {
            return;
        };
        for (at, kind) in digs.into_iter().filter(|(at, _)| at.z == top) {
            self.designate(Area::single(at), DigOrder::new(kind));
        }
        cuts.retain(|at| at.z == top);
        for at in self.next_cuts(&cuts) {
            self.designate(Area::single(at), DigOrder::new(DigKind::Channel));
        }
    }

    /// The floors to channel now: on each level, the ones farthest in
    /// from the ground beside them, so each is worked from a floor that
    /// stays until the end and the last is worked from outside. Floors
    /// no ground leads to are all let go once nothing else is under way,
    /// to be worked from a step.
    fn next_cuts(&self, cuts: &BTreeSet<Pos>) -> Vec<Pos> {
        let mut out = Vec::new();
        let levels: BTreeSet<i32> = cuts.iter().map(|p| p.z).collect();
        for z in levels {
            let level: BTreeSet<Pos> = cuts.iter().copied().filter(|p| p.z == z).collect();
            out.extend(self.farthest_in(&level, self.jobs.iter().next().is_none()));
        }
        out
    }

    /// Orders the floors and walls to build, bottom level first. A wall
    /// stands in the way once built, so on a level the ones farthest in
    /// go first; a floor is laid from a floor beside it, so the ones
    /// next to ground go first and the rest follow as it is laid.
    fn order_fills(&mut self, fills: &[(Pos, Piece)]) {
        let Some(bottom) = fills.iter().map(|&(at, _)| at.z).min() else {
            return;
        };
        let walls: BTreeSet<Pos> = fills
            .iter()
            .filter(|&&(at, piece)| at.z == bottom && piece == Piece::Wall)
            .map(|&(at, _)| at)
            .chain(
                self.sites
                    .iter()
                    .filter(|&(at, site)| at.z == bottom && site.piece == Piece::Wall)
                    .map(|(&at, _)| at),
            )
            .collect();
        let idle = self.jobs.iter().next().is_none() && self.sites.is_empty();
        let mut now = self.farthest_in(&walls, idle);
        for &(at, piece) in fills {
            if at.z == bottom
                && piece == Piece::Floor
                && SIDES
                    .iter()
                    .any(|&(dx, dy)| self.map.walkable(at.offset(dx, dy, 0)))
            {
                now.push(at);
            }
        }
        now.retain(|at| !self.sites.contains_key(at));
        for at in now {
            let piece = if walls.contains(&at) {
                Piece::Wall
            } else {
                Piece::Floor
            };
            self.add_site(at, piece);
        }
    }

    /// The tiles of `level` farthest in from the ground beside it, or
    /// all of them when no ground leads to them and `idle`.
    fn farthest_in(&self, level: &BTreeSet<Pos>, idle: bool) -> Vec<Pos> {
        let mut dist: BTreeMap<Pos, u32> = BTreeMap::new();
        let mut queue = VecDeque::new();
        for &p in level {
            let ground = SIDES.iter().any(|&(dx, dy)| {
                let n = p.offset(dx, dy, 0);
                !level.contains(&n) && self.map.walkable(n)
            });
            if ground {
                dist.insert(p, 1);
                queue.push_back(p);
            }
        }
        while let Some(p) = queue.pop_front() {
            let d = dist[&p] + 1;
            for (dx, dy) in SIDES {
                let n = p.offset(dx, dy, 0);
                if level.contains(&n) && !dist.contains_key(&n) {
                    dist.insert(n, d);
                    queue.push_back(n);
                }
            }
        }
        match dist.values().max().copied() {
            Some(far) => dist
                .iter()
                .filter(|&(_, &d)| d == far)
                .map(|(&p, _)| p)
                .collect(),
            None if idle => level.iter().copied().collect(),
            None => Vec::new(),
        }
    }

    /// Whether a digger could stand beside `p`: on its level, or one or
    /// two levels below it, from a step.
    fn workable_spot(&self, p: Pos) -> bool {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                (dx, dy) != (0, 0) && (0..=2).any(|down| self.map.walkable(p.offset(dx, dy, -down)))
            })
        })
    }

    /// Why digging or standing in `tile` at `p` is out of the question.
    fn flatten_block(&self, p: Pos) -> Option<FlatBlock> {
        let tile = self.map.get(p)?;
        if tile.shape() == Shape::Liquid {
            return Some(FlatBlock::Water);
        }
        if tile.material() == material::DEEP_ROCK {
            return Some(FlatBlock::DeepRock);
        }
        if self.fluid.magma.contains_key(&p)
            || neighbours_3d(p).any(|q| self.fluid.magma.contains_key(&q))
        {
            return Some(FlatBlock::Magma);
        }
        if tile.aquifer() != crate::Aquifer::None || self.open_water_beside(p) {
            return Some(FlatBlock::Flood);
        }
        None
    }

    fn flatten_next(&self, x: i32, y: i32, level: i32) -> Next {
        let at = |z: i32| Pos::new(x, y, z);
        let top = self.map.size().2 - 1;
        let built = |p: Pos| self.furniture.contains_key(&p) || self.mechs.contains_key(&p);
        if self.trees.keys().any(|b| (b.x, b.y) == (x, y)) {
            return Next::Hold;
        }
        for z in (level + 1..=top).rev() {
            let Some(tile) = self.map.get(at(z)) else {
                continue;
            };
            if tile.shape() == Shape::Open {
                continue;
            }
            if let Some(why) = self.flatten_block(at(z)) {
                return Next::Blocked(why);
            }
            if built(at(z)) {
                return if self.can_take_down(at(z)) {
                    Next::Dig(at(z), DigKind::Deconstruct)
                } else {
                    Next::Hold
                };
            }
            return match tile.shape() {
                Shape::Wall => Next::Dig(at(z), DigKind::Floor),
                Shape::Floor => Next::Dig(at(z), DigKind::Channel),
                Shape::Stair | Shape::Ramp => Next::Dig(at(z), DigKind::Remove),
                _ => Next::Hold,
            };
        }
        let Some(tile) = self.map.get(at(level)) else {
            return Next::Hold;
        };
        if self.sites.contains_key(&at(level)) {
            return Next::Hold;
        }
        match tile.shape() {
            Shape::Floor if built(at(level)) => {
                if self.can_take_down(at(level)) {
                    Next::Dig(at(level), DigKind::Deconstruct)
                } else {
                    Next::Hold
                }
            }
            Shape::Floor => Next::Done,
            Shape::Wall | Shape::Stair | Shape::Ramp => {
                if let Some(why) = self.flatten_block(at(level)) {
                    return Next::Blocked(why);
                }
                let kind = if tile.shape() == Shape::Wall {
                    DigKind::Floor
                } else {
                    DigKind::Remove
                };
                Next::Dig(at(level), kind)
            }
            Shape::Open => self.flatten_fill(x, y, level),
            _ => Next::Blocked(FlatBlock::Water),
        }
    }

    /// The next piece to build under an open tile on the level: a floor
    /// on solid ground, a wall on a floor.
    fn flatten_fill(&self, x: i32, y: i32, level: i32) -> Next {
        let at = |z: i32| Pos::new(x, y, z);
        let Some(zs) = (0..level).rev().find(|&z| {
            self.map
                .get(at(z))
                .is_some_and(|t| t.shape() != Shape::Open)
        }) else {
            return Next::Hold;
        };
        let tile = self.map.get(at(zs)).expect("found above");
        if self.sites.contains_key(&at(zs)) || self.sites.contains_key(&at(zs + 1)) {
            return Next::Hold;
        }
        match tile.shape() {
            Shape::Liquid => Next::Blocked(FlatBlock::Water),
            Shape::Wall | Shape::Stair | Shape::Ramp => Next::Floor(at(zs + 1)),
            Shape::Floor => {
                let p = at(zs);
                if self.furniture.contains_key(&p) || self.mechs.contains_key(&p) {
                    if self.can_take_down(p) {
                        Next::Dig(p, DigKind::Deconstruct)
                    } else {
                        Next::Hold
                    }
                } else {
                    Next::Wall(p)
                }
            }
            _ => Next::Hold,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Site;
    use crate::world::haul::Pile;
    use crate::{Aquifer, Furniture, Map, Rng, Tile};

    const GROUND: i32 = 5;
    const X: i32 = 10;
    const Y: i32 = 10;

    fn at(z: i32) -> Pos {
        Pos::new(X, Y, z)
    }

    fn yard() -> World {
        World::new(Map::layered(1, 1, 1, GROUND, &mut Rng::new(3)))
    }

    fn set(w: &mut World, p: Pos, mat: crate::MaterialId, shape: Shape) {
        w.map.set(p, Tile::new(mat, shape).with_revealed(true));
    }

    fn pile(w: &mut World, mat: crate::MaterialId, amount: u16, reserved: u16) {
        w.piles.insert(
            Pos::new(1, 1, GROUND),
            Pile {
                material: mat,
                amount,
                reserved,
                incoming: 0,
                age: 0,
            },
        );
    }

    #[test]
    fn a_new_flatten_replaces_the_old_one_over_the_same_column() {
        let mut w = yard();
        set(&mut w, at(GROUND), material::STONE, Shape::Wall);
        w.plan_flatten(Area::single(at(GROUND)));
        assert_eq!(w.flatten_level(at(0)), Some(GROUND));
        w.plan_flatten(Area::single(at(GROUND + 2)));
        assert_eq!(w.flatten_level(at(0)), Some(GROUND + 2));
        assert_eq!(w.flattens().len(), 1);
    }

    #[test]
    fn a_flatten_says_it_waits_for_material_only_when_it_does() {
        let mut w = yard();
        let note = |w: &World| w.flatten_note(at(0)).expect("a plan");
        let waiting = format!("flatten to level {}, Waiting for material", GROUND + 1);
        let plain = format!("flatten to level {}", GROUND + 1);

        // A wall is next to be built.
        w.flatten.insert(at(GROUND + 1));
        assert_eq!(note(&w), waiting);
        pile(&mut w, material::STONE, 1, 0);
        assert_eq!(note(&w), plain);

        // Its site is planned.
        w.add_site(at(GROUND), Piece::Wall);
        assert!(w.sites.contains_key(&at(GROUND)));
        w.flatten = BTreeSet::from([at(GROUND)]);
        let plain = format!("flatten to level {GROUND}");
        assert_eq!(note(&w), plain);
        w.piles.clear();
        assert_eq!(note(&w), format!("{plain}, Waiting for material"));

        // Held up by something else: a tree, with nothing to be built.
        w.sites.clear();
        w.plant_tree(at(GROUND), true);
        assert!(w.trees.contains_key(&at(GROUND)));
        assert_eq!(note(&w), plain);
    }

    #[test]
    fn only_unclaimed_building_stone_counts_as_material_on_hand() {
        let mut w = yard();
        assert!(!w.free_build_material());
        pile(&mut w, material::STONE, 3, 0);
        assert!(w.free_build_material());
        pile(&mut w, material::STONE, 3, 3);
        assert!(!w.free_build_material());
        pile(&mut w, material::SOIL, 3, 0);
        assert!(!w.free_build_material());
    }

    #[test]
    fn only_a_column_under_a_plan_is_being_flattened() {
        let mut w = yard();
        assert!(!w.flattening(at(GROUND)));
        w.flatten.insert(at(GROUND));
        assert!(w.flattening(at(GROUND + 3)));
        assert!(!w.flattening(Pos::new(X + 1, Y, GROUND)));
    }

    #[test]
    fn marking_the_trees_of_a_flatten_redraws_them() {
        let mut w = yard();
        set(&mut w, at(GROUND), material::SOIL, Shape::Floor);
        w.plant_tree(at(GROUND), true);
        let before = w.trees_version;
        w.flatten.insert(at(GROUND));
        w.advance_flattens();
        assert!(w.trees[&at(GROUND)].marked);
        assert_eq!(w.trees_version, before + 1);
    }

    #[test]
    fn a_flatten_is_ordered_from_the_rim_inwards() {
        let mut w = yard();
        for y in 10..15 {
            for x in [10, 12, 14] {
                set(&mut w, Pos::new(x, y, GROUND), material::STONE, Shape::Wall);
            }
        }
        w.plan_flatten(Area::new(
            Pos::new(10, 10, GROUND),
            Pos::new(14, 14, GROUND),
        ));
        let rim = |p: &Pos| (p.x - 10).min(14 - p.x).min(p.y - 10).min(14 - p.y);
        let ordered: Vec<Pos> = w.jobs.iter().map(|(_, job)| job.target).collect();
        let mut want = ordered.clone();
        want.sort_by_key(|p| (rim(p), p.x, p.y));
        assert_eq!(ordered.len(), 15);
        assert_eq!(ordered, want);
    }

    #[test]
    fn a_tile_is_worked_only_from_ground_beside_it() {
        let mut w = yard();
        let p = at(2);
        assert!(!w.workable_spot(p));
        set(&mut w, p, material::SOIL, Shape::Floor);
        assert!(!w.workable_spot(p), "standing on the tile itself");
        set(&mut w, Pos::new(X + 1, Y, 1), material::SOIL, Shape::Floor);
        assert!(w.workable_spot(p), "from a step below, beside it");
    }

    #[test]
    fn water_magma_aquifers_and_deep_rock_block_a_column() {
        let p = at(2);
        let beside = Pos::new(X + 1, Y, 2);
        let why = |f: &dyn Fn(&mut World)| {
            let mut w = yard();
            set(&mut w, p, material::STONE, Shape::Wall);
            set(&mut w, beside, material::STONE, Shape::Wall);
            f(&mut w);
            w.flatten_block(p)
        };
        assert_eq!(why(&|_| {}), None);
        assert_eq!(
            why(&|w| set(w, p, material::WATER, Shape::Liquid)),
            Some(FlatBlock::Water)
        );
        assert_eq!(
            why(&|w| set(w, p, material::DEEP_ROCK, Shape::Wall)),
            Some(FlatBlock::DeepRock)
        );
        for q in [p, beside] {
            assert_eq!(
                why(&|w| {
                    w.fluid.magma.insert(q, 7);
                }),
                Some(FlatBlock::Magma)
            );
        }
        assert_eq!(
            why(&|w| {
                let wet = w.map.get(p).expect("tile").with_aquifer(Aquifer::Light);
                w.map.set(p, wet);
            }),
            Some(FlatBlock::Flood)
        );
        assert_eq!(
            why(&|w| set(w, beside, material::WATER, Shape::Liquid)),
            Some(FlatBlock::Flood)
        );
    }

    #[test]
    fn walls_above_and_built_things_on_the_level_come_down() {
        let mut w = yard();
        let next = |w: &World| w.flatten_next(X, Y, GROUND);
        set(&mut w, at(GROUND), material::SOIL, Shape::Floor);
        assert_eq!(next(&w), Next::Done);
        w.furniture.insert(at(GROUND), Furniture::Bed);
        assert_eq!(next(&w), Next::Dig(at(GROUND), DigKind::Deconstruct));
        set(&mut w, at(GROUND + 2), material::STONE, Shape::Wall);
        assert_eq!(next(&w), Next::Dig(at(GROUND + 2), DigKind::Floor));
    }

    #[test]
    fn a_hole_is_filled_from_the_bottom_one_piece_at_a_time() {
        let level = GROUND + 3;
        let mut w = yard();
        set(&mut w, at(GROUND), material::SOIL, Shape::Floor);
        assert_eq!(w.flatten_fill(X, Y, level), Next::Wall(at(GROUND)));
        // Nothing more is ordered while a piece is being built.
        for z in [GROUND, GROUND + 1] {
            w.sites.clear();
            w.sites.insert(
                at(z),
                Site {
                    piece: Piece::Wall,
                    delivered: Default::default(),
                    builder: None,
                    progress: 0,
                    item: None,
                    material: Default::default(),
                    lead: Default::default(),
                },
            );
            assert_eq!(w.flatten_fill(X, Y, level), Next::Hold);
        }
        w.sites.clear();
        w.furniture.insert(at(GROUND), Furniture::Bed);
        assert_eq!(
            w.flatten_fill(X, Y, level),
            Next::Dig(at(GROUND), DigKind::Deconstruct)
        );
        w.furniture.clear();
        set(&mut w, at(GROUND), material::WATER, Shape::Liquid);
        assert_eq!(w.flatten_fill(X, Y, level), Next::Blocked(FlatBlock::Water));
    }

    #[test]
    fn a_ramp_gives_stone_back_only_while_its_column_is_flattened() {
        let gained = |shape: Shape, flat: bool| {
            let mut w = yard();
            set(&mut w, at(GROUND), material::STONE, shape);
            if flat {
                w.flatten.insert(at(GROUND));
            }
            assert!(w.add_job(at(GROUND), DigOrder::new(DigKind::Remove)));
            let job = w.job_at[&at(GROUND)];
            let cid = w.add_citizen(Pos::new(X + 1, Y, GROUND), None);
            w.finish(cid, job);
            w.piles.values().map(|p| u32::from(p.amount)).sum::<u32>()
        };
        assert_eq!(gained(Shape::Ramp, false), 0);
        assert_eq!(gained(Shape::Ramp, true), 1);
        // A stair taken out of the same column gives nothing.
        assert_eq!(gained(Shape::Stair, true), 0);
    }
}
