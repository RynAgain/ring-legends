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
//! worked from outside the area.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::trees::Tree;
use super::{Job, Store, World};
use crate::{DigKind, JobId, Map, Pos};

/// Where a dig waits on a tree or on its neighbours, from the pieces of
/// the world a job search already holds.
pub(super) struct Waits<'a> {
    trees: &'a BTreeMap<Pos, Tree>,
    depth: Option<&'a BTreeMap<Pos, u16>>,
    pub job_at: &'a BTreeMap<Pos, JobId>,
}

impl<'a> Waits<'a> {
    pub fn new(
        trees: &'a BTreeMap<Pos, Tree>,
        depth: &'a Option<BTreeMap<Pos, u16>>,
        job_at: &'a BTreeMap<Pos, JobId>,
    ) -> Self {
        Waits {
            trees,
            job_at,
            depth: depth.as_ref(),
        }
    }

    pub fn holds(&self, job: &Job) -> bool {
        let at = job.target;
        if matches!(job.kind, DigKind::Stair | DigKind::Channel) && self.trees.contains_key(&at) {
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
        if let Some(tree) = self.trees.get_mut(&p)
            && !tree.marked
        {
            tree.marked = true;
            self.trees_version += 1;
        }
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
/// for a tile beside ground that stays, one more for each tile further
/// in. A tile with no ground beside the area counts as 1, so it is no
/// worse off than before.
fn dig_depth(map: &Map, jobs: &Store<Job>) -> BTreeMap<Pos, u16> {
    let cuts: BTreeSet<Pos> = jobs
        .iter()
        .filter(|(_, j)| j.kind == DigKind::Channel && !j.blueprint && map.walkable(j.target))
        .map(|(_, j)| j.target)
        .collect();
    let mut depth = BTreeMap::new();
    let mut queue = VecDeque::new();
    for &p in &cuts {
        let ground = (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let n = p.offset(dx, dy, 0);
                (dx, dy) != (0, 0) && map.walkable(n) && !cuts.contains(&n)
            })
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
