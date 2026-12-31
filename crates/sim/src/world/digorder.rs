//! Which designated digs wait their turn.
//!
//! A stair or channel on a tile with a tree waits for the woodcutters to
//! fell it (the tree is marked when the dig is ordered), so the wood is
//! kept instead of lost under the dig.
//!
//! A channel on floor takes the tile out from under the digger's
//! neighbours, who work it from the floor beside it. So a channelled area
//! is dug deepest tile first: each floor channel is given its distance in
//! tiles from the first ground beside the area, and one waits while a tile
//! next to it that is farther in is still to dig. Every tile left then has
//! a nearer tile still standing to be worked from, and the last ones are
//! worked from outside the area. Ground beside a tile means orthogonally:
//! a diagonal step needs both tiles between to stand, so ground at a
//! corner is no way out, and counting it cut off a marked tree and left it
//! and its dig waiting for good.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::trees::Tree;
use super::{CitizenId, Job, Store, World};
use crate::{DigKind, JobId, Map, Pos};

/// Where a dig waits on a tree or on its neighbours, from the pieces of
/// the world a job search already holds.
pub(super) struct Waits<'a> {
    trees: &'a BTreeMap<Pos, Tree>,
    orchard: &'a BTreeMap<Pos, Option<CitizenId>>,
    depth: Option<&'a BTreeMap<Pos, u16>>,
    pub job_at: &'a BTreeMap<Pos, JobId>,
}

impl<'a> Waits<'a> {
    pub fn new(
        trees: &'a BTreeMap<Pos, Tree>,
        orchard: &'a BTreeMap<Pos, Option<CitizenId>>,
        depth: &'a Option<BTreeMap<Pos, u16>>,
        job_at: &'a BTreeMap<Pos, JobId>,
    ) -> Self {
        Waits {
            orchard,
            trees,
            job_at,
            depth: depth.as_ref(),
        }
    }

    pub fn holds(&self, job: &Job) -> bool {
        let at = job.target;
        if matches!(job.kind, DigKind::Stair | DigKind::Channel)
            && (self.trees.contains_key(&at) || self.orchard.contains_key(&at))
        {
            return true;
        }
        let Some(depth) = self.depth else {
            return false;
        };
        let Some(&here) = depth.get(&at) else {
            return false;
        };
        ORTHOGONAL.iter().any(|&(dx, dy)| {
            let n = at.offset(dx, dy, 0);
            depth.get(&n).is_some_and(|&d| d > here) && self.job_at.contains_key(&n)
        })
    }
}

const ORTHOGONAL: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

impl World {
    /// Works out the dig depths again if a job came or went since.
    pub(super) fn ensure_dig_depth(&mut self) {
        if self.dig_depth.is_none() {
            self.dig_depth = Some(dig_depth(&self.map, &self.jobs));
        }
    }

    /// Marks the tree under a new stair or channel for felling.
    pub(super) fn mark_tree_under_dig(&mut self, p: Pos, kind: DigKind) {
        if !matches!(kind, DigKind::Stair | DigKind::Channel) {
            return;
        }
        self.order_mark(p);
    }

    /// Whether a stair or channel is ordered on `p`, which keeps the tree
    /// there marked.
    pub(super) fn dig_waits_on_tree(&self, p: Pos) -> bool {
        self.job_at
            .get(&p)
            .and_then(|&id| self.jobs.get(id))
            .is_some_and(|j| matches!(j.kind, DigKind::Stair | DigKind::Channel))
    }
}

/// Steps from the first standing ground for each channel job on floor: 1
/// for a tile orthogonally beside ground that stays, one more for each
/// tile further in. A tile with no such ground anywhere in its patch
/// counts as 1.
fn dig_depth(map: &Map, jobs: &Store<Job>) -> BTreeMap<Pos, u16> {
    let cuts: BTreeSet<Pos> = jobs
        .iter()
        .filter(|(_, j)| j.kind == DigKind::Channel && !j.blueprint && map.walkable(j.target))
        .map(|(_, j)| j.target)
        .collect();
    let mut depth = BTreeMap::new();
    let mut queue = VecDeque::new();
    for &p in &cuts {
        let ground = ORTHOGONAL.iter().any(|&(dx, dy)| {
            let n = p.offset(dx, dy, 0);
            map.walkable(n) && !cuts.contains(&n)
        });
        if ground {
            depth.insert(p, 1);
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        let next = depth[&p] + 1;
        for (dx, dy) in ORTHOGONAL {
            let n = p.offset(dx, dy, 0);
            if cuts.contains(&n) && !depth.contains_key(&n) {
                depth.insert(n, next);
                queue.push_back(n);
            }
        }
    }
    for &p in &cuts {
        depth.entry(p).or_insert(1);
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{self, Z};
    use crate::{Area, Command, DigOrder, ItemKind, Labors, Shape, Tile, material};

    /// Channels out a 5 by 5 patch with marked trees at `trees`, beside
    /// the tiles at `air` which are open already. The woodcutter turns up
    /// after the miners have dug all they can, and it runs until no job is
    /// left or a long time is up.
    fn channel_patch(trees: &[(i32, i32)], air: &[(i32, i32)]) {
        let mut w = testkit::hall();
        // Floor under the patch, so no ramp is left to walk back up.
        for y in 0..16 {
            for x in 0..40 {
                let floor = Tile::new(material::STONE, Shape::Floor);
                w.map.set(Pos::new(x, y, Z - 1), floor);
            }
        }
        let at = Pos::new(10, 5, Z);
        for &(x, y) in air {
            let open = Tile::new(material::STONE, Shape::Open);
            w.map.set(at.offset(x, y, 0), open.with_revealed(true));
        }
        w.reach.rebuild(&w.map);
        let worker = |w: &mut World, x, labor, tool| {
            let cid = testkit::citizen(w, x, 3);
            w.citizens.get_mut(cid).expect("live").labors = labor;
            w.equip(cid, tool);
        };
        worker(&mut w, 2, Labors::MINING, ItemKind::Pick);
        worker(&mut w, 3, Labors::MINING, ItemKind::Pick);
        for &(x, y) in trees {
            // A tree takes root in soil with only air over it.
            let soil = Tile::new(material::SOIL, Shape::Floor).with_revealed(true);
            let p = at.offset(x, y, 0);
            w.map.set(p, soil);
            for z in Z + 1..w.map.size().2 {
                let air = Tile::new(material::STONE, Shape::Open);
                w.map.set(Pos::new(p.x, p.y, z), air);
            }
            w.plant_tree(at.offset(x, y, 0), false);
            assert!(w.trees.contains_key(&at.offset(x, y, 0)));
        }
        let patch = Area::new(at, at.offset(4, 4, 0));
        w.submit(Command::Designate {
            area: patch,
            order: DigOrder::new(DigKind::Channel),
        });
        // Long enough to dig every tile no tree holds, and not so long
        // that the miners drop from hunger.
        for _ in 0..3_000 {
            w.step();
        }
        worker(&mut w, 4, Labors::WOODCUTTING, ItemKind::Axe);
        for _ in 0..30_000 {
            w.step();
            if w.jobs.is_empty() {
                break;
            }
        }
        assert_eq!(w.jobs.len(), 0, "jobs left, trees at {trees:?}");
        assert!(w.trees.is_empty(), "trees left at {trees:?}");
        for p in patch.positions() {
            let shape = w.map.get(p).map(|t| t.shape());
            assert_eq!(shape, Some(Shape::Open), "{p:?}, trees at {trees:?}");
        }
    }

    #[test]
    fn a_channelled_patch_does_not_cut_off_a_tree_anywhere_in_it() {
        for y in 0..5 {
            for x in 0..5 {
                channel_patch(&[(x, y)], &[]);
            }
        }
    }

    #[test]
    fn a_channelled_patch_does_not_cut_off_either_of_two_trees() {
        for trees in [[(0, 0), (4, 4)], [(1, 1), (2, 1)], [(1, 2), (3, 2)]] {
            channel_patch(&trees, &[]);
        }
    }

    /// Open air east of the corner tree and south of the patch, with one
    /// floor tile left diagonal to the tree.
    #[test]
    fn ground_at_a_corner_is_not_counted_as_a_way_to_a_tree() {
        let mut air: Vec<(i32, i32)> = (-1..=5).map(|x| (x, 5)).collect();
        air.push((5, 4));
        channel_patch(&[(4, 4)], &air);
    }
}
