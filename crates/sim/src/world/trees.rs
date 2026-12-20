//! Trees. A tree stands on a soil floor open to the sky and does not
//! block walking. A sapling is grown after [`GROWN_AT`] growth passes,
//! and only grown trees spread. Each pass tries a few random surface
//! tiles, and a sapling takes root on one when:
//!
//! - it is soil floor with nothing but air above it,
//! - nothing is on it: no tree, goods, item, stockpile, furniture, site,
//!   designation or citizen,
//! - none of its eight neighbours has a tree, so trees keep room to grow,
//! - the box within [`SEED_RANGE`] tiles holds fewer than [`CROWDED`]
//!   trees, and
//! - a grown tree stands in that box to seed it, or, rarely, a seed blew
//!   in from off the map, so a cleared surface slowly comes back.
//!
//! A citizen with the woodcutting labor fells a marked tree for wood. A
//! grown tree is felled from above: the woodcutter climbs it first (see
//! `perch`), and chopping from the top takes half the time.

use super::{CitizenId, ItemKind, World};
use crate::{Area, Event, Labors, Pos, Rng, Shape, material};

/// Ticks between growth passes.
pub const GROW_PERIOD: u64 = 100;
/// Growth passes until a sapling is grown.
pub const GROWN_AT: u16 = 60;
/// How far a grown tree seeds, in tiles each way.
pub const SEED_RANGE: i32 = 4;
/// Trees in the seed box that stop a new sapling.
pub const CROWDED: usize = 8;
/// Surface tiles each growth pass tries.
pub const SPROUT_TRIES: usize = 24;
/// Chance a tried tile with no grown tree near still gets a sapling.
const WIND_SEED: f32 = 0.02;
pub const FELL_TICKS: u32 = 50;
/// Wood from a felled sapling and a felled grown tree.
pub const SAPLING_WOOD: u16 = 1;
pub const TREE_WOOD: u16 = 4;
/// Woodcutters one assignment pass sends out.
pub const FELL_TRIPS_PER_PASS: usize = 8;
/// Mixed into the tick to seed each growth pass.
const GROW_SALT: u64 = 0x7f4a_7c15_9e37_79b9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tree {
    pub growth: u16,
    /// Marked for felling.
    pub marked: bool,
    pub feller: Option<CitizenId>,
}

impl Tree {
    pub fn grown(&self) -> bool {
        self.growth >= GROWN_AT
    }

    pub fn wood(&self) -> u16 {
        if self.grown() {
            TREE_WOOD
        } else {
            SAPLING_WOOD
        }
    }
}

/// A woodcutter's work on one tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fell {
    pub tree: Pos,
    pub progress: u32,
}

impl World {
    pub fn trees(&self) -> &std::collections::BTreeMap<Pos, Tree> {
        &self.trees
    }

    /// Changes when a tree appears, grows up, is marked or is gone, so
    /// clients know when to redraw.
    pub fn trees_version(&self) -> u64 {
        self.trees_version
    }

    /// Soil floor with only air above, the one tile a tree can stand on.
    fn under_sky(&self, p: Pos) -> bool {
        let sz = self.map.size().2;
        self.map
            .get(p)
            .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor)
            && (p.z + 1..sz).all(|z| {
                self.map
                    .get(Pos::new(p.x, p.y, z))
                    .is_some_and(|t| t.shape() == Shape::Open)
            })
    }

    /// Nothing on `p` that a sapling would take the place of.
    fn bare(&self, p: Pos) -> bool {
        !self.trees.contains_key(&p)
            && !self.farms.contains_key(&p)
            && !self.piles.contains_key(&p)
            && !self.item_at.contains_key(&p)
            && !self.stockpile.contains(&p)
            && !self.furniture.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
            && !self.job_at.contains_key(&p)
    }

    pub(super) fn plant_tree(&mut self, at: Pos, grown: bool) {
        if self.under_sky(at) && self.bare(at) && self.map.get(at).is_some_and(|t| t.revealed()) {
            self.trees.insert(
                at,
                Tree {
                    growth: if grown { GROWN_AT } else { 0 },
                    marked: false,
                    feller: None,
                },
            );
            self.trees_version += 1;
        }
    }

    /// Marks or unmarks every tree in the area for felling.
    pub(super) fn mark_trees(&mut self, area: Area, on: bool) {
        let hit: Vec<Pos> = self
            .trees
            .keys()
            .copied()
            .filter(|&p| area.contains(p))
            .collect();
        for p in hit {
            let tree = self.trees.get_mut(&p).expect("listed");
            if tree.marked == on {
                continue;
            }
            tree.marked = on;
            let feller = tree.feller;
            self.trees_version += 1;
            if let Some(cid) = feller.filter(|_| !on) {
                self.drop_fell(cid);
            }
        }
    }

    /// Removes the tree at `p`, which is no longer soil open to the sky.
    pub(super) fn drop_tree(&mut self, p: Pos) {
        let Some(tree) = self.trees.get(&p).copied() else {
            return;
        };
        if let Some(cid) = tree.feller {
            self.drop_fell(cid);
        }
        self.trees.remove(&p);
        self.trees_version += 1;
        self.drop_perches_at(p);
    }

    pub(super) fn drop_fell(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(fell) = citizen.fell.take() else {
            return;
        };
        citizen.path.clear();
        if let Some(tree) = self.trees.get_mut(&fell.tree) {
            tree.feller = None;
        }
    }

    /// Grows every tree one step and tries a few tiles for new saplings.
    /// Runs every [`GROW_PERIOD`] ticks.
    pub(super) fn grow_trees(&mut self) {
        for tree in self.trees.values_mut() {
            if tree.growth < GROWN_AT {
                tree.growth += 1;
                if tree.growth == GROWN_AT {
                    self.trees_version += 1;
                }
            }
        }
        let (sx, sy, sz) = self.map.size();
        let mut rng = Rng::new(self.tick ^ GROW_SALT);
        let mut standing: Option<std::collections::BTreeSet<Pos>> = None;
        for _ in 0..SPROUT_TRIES {
            let (x, y) = (rng.range_i32(0, sx), rng.range_i32(0, sy));
            let wind = rng.chance(WIND_SEED);
            // The first tile that is not air from the top is under the sky.
            let Some(p) = (0..sz)
                .rev()
                .map(|z| Pos::new(x, y, z))
                .find(|&p| self.map.get(p).is_some_and(|t| t.shape() != Shape::Open))
            else {
                continue;
            };
            if !self.under_sky(p) || !self.bare(p) || !self.map.get(p).is_some_and(|t| t.revealed())
            {
                continue;
            }
            let (mut near, mut seeded, mut cramped) = (0, false, false);
            for dy in -SEED_RANGE..=SEED_RANGE {
                for dx in -SEED_RANGE..=SEED_RANGE {
                    if let Some(t) = self.trees.get(&p.offset(dx, dy, 0)) {
                        near += 1;
                        seeded |= t.grown();
                        cramped |= dx.abs() <= 1 && dy.abs() <= 1;
                    }
                }
            }
            if cramped || near >= CROWDED || !(seeded || wind) {
                continue;
            }
            let standing =
                standing.get_or_insert_with(|| self.citizens.iter().map(|(_, c)| c.pos).collect());
            if standing.contains(&p) {
                continue;
            }
            self.trees.insert(
                p,
                Tree {
                    growth: 0,
                    marked: false,
                    feller: None,
                },
            );
            self.trees_version += 1;
        }
    }

    /// Sends idle woodcutters to the nearest marked trees nobody fells.
    /// Regions with no woodcutter waiting are skipped without a search.
    pub(super) fn assign_fells(&mut self) {
        let marked: Vec<Pos> = self
            .trees
            .iter()
            .filter(|(_, t)| t.marked && t.feller.is_none())
            .map(|(&p, _)| p)
            .collect();
        if marked.is_empty() {
            return;
        }
        let mut waiting = self.waiting_where(|cid, c| {
            self.takes(c, Labors::WOODCUTTING)
                && !self.sheltered(cid)
                && self.holds(cid, ItemKind::Axe)
        });
        let mut trips = 0;
        for p in marked {
            if waiting.is_empty() || trips == FELL_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some((cid, path)) = self.nearest_waiting(p, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            self.trees.get_mut(&p).expect("listed").feller = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.fell = Some(Fell {
                tree: p,
                progress: 0,
            });
        }
    }

    /// Chops at the tree under a woodcutter, felling it when done.
    pub(super) fn work_fell(&mut self, cid: CitizenId) {
        let needed = self.work_ticks(cid, Labors::WOODCUTTING, FELL_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (at, fell) = (citizen.pos, citizen.fell.expect("called for woodcutters"));
        if at != fell.tree {
            self.drop_fell(cid);
            return;
        }
        let grown = self.trees.get(&at).is_some_and(Tree::grown);
        if grown && !self.reach_up(cid) {
            return;
        }
        let needed = if grown { needed.div_ceil(2) } else { needed };
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.skills.practice(Labors::WOODCUTTING);
        if fell.progress + 1 < needed {
            citizen.fell = Some(Fell {
                progress: fell.progress + 1,
                ..fell
            });
            return;
        }
        citizen.fell = None;
        let tree = self.trees.remove(&at).expect("fells keep their tree");
        self.trees_version += 1;
        self.goods_version += 1;
        let wood = tree.wood();
        self.drop_goods(at, material::WOOD, wood);
        self.events.push(Event::TreeFelled { at, wood });
        self.drop_perches_at(at);
    }

    /// Trees only on soil open to the sky with nothing built on them,
    /// fellers only on marked trees, each feller and tree pointing at
    /// each other.
    pub(super) fn trees_consistent(&self) -> Result<(), Pos> {
        for (&p, tree) in &self.trees {
            let feller = tree.feller.is_none_or(|cid| {
                tree.marked
                    && self
                        .citizens
                        .get(cid)
                        .and_then(|c| c.fell)
                        .is_some_and(|f| f.tree == p)
            });
            let built = self.furniture.contains_key(&p)
                || self.sites.contains_key(&p)
                || self.mechs.contains_key(&p);
            if !self.under_sky(p) || built || !feller || tree.growth > GROWN_AT {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(fell) = c.fell
                && self
                    .trees
                    .get(&fell.tree)
                    .is_none_or(|t| t.feller != Some(cid))
            {
                return Err(fell.tree);
            }
        }
        Ok(())
    }
}
