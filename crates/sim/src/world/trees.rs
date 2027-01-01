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
//! A grown tree stands on up to [`TREE_HEIGHT`] levels: base, trunk,
//! branches and a crown, all derived from the one record at its base. It
//! only rises through open air, so a roof leaves it shorter. Felling it
//! at the base (or any of its levels) takes down every level at once, and
//! the wood is one log a level.
//!
//! A cavern floor under a roof bears giant mushroom trees too, grown at
//! worldgen: the same record and the same levels, a stem under a cap, but
//! open air above the floor is only the cavern's headroom, so they stand
//! three levels at most. They never seed saplings, and they fall to the
//! axe for plain wood like any tree.
//!
//! Each tree is of one kind (see [`World::tree_wood`]) and gives that
//! kind of wood. The kinds differ in looks only.
//!
//! A citizen with the woodcutting labor fells the nearest marked tree for
//! wood (marking any level of a tree marks the tree), holding an axe. A
//! grown tree is felled from above: the woodcutter climbs it first (see
//! `perch`), and chopping from the top takes half the time.

use super::{CitizenId, ItemKind, World};
use crate::{Area, Biome, Event, Labors, MaterialId, Pos, Rng, Shape, material};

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
/// Wood from a felled sapling and a felled grown tree: one log a level.
pub const SAPLING_WOOD: u16 = 1;
pub const TREE_WOOD: u16 = TREE_HEIGHT;
/// Levels a grown tree stands on at most, base included.
pub const TREE_HEIGHT: u16 = 4;
/// Woodcutters one assignment pass sends out.
pub const FELL_TRIPS_PER_PASS: usize = 8;
/// Mixed into the tick to seed each growth pass.
/// Levels a sapling stands on.
const SAPLING_LEVELS: u16 = 1;
const GROW_SALT: u64 = 0x7f4a_7c15_9e37_79b9;
/// Mixed into a tile to pick its tree's kind, and whether it goes its
/// grove's way or its own.
const GROVE_SALT: u64 = 0x9ae1_6a3b_2f90_404f;
const STRAY_SALT: u64 = 0xc3a5_c85c_97cb_3127;
/// Tiles across a grove of one kind.
const GROVE: i32 = 5;
/// One tree in this many takes a kind of its own.
const STRAY: i32 = 4;

/// The kinds of tree a site grows, a kind listed twice twice as common.
/// Below -4 degrees only the hardy ones grow.
fn site_kinds(biome: Option<Biome>, temperature: i8) -> &'static [MaterialId] {
    use material::{BIRCH, OAK, PINE, WILLOW};
    if temperature < -4 {
        return &[PINE, PINE, BIRCH];
    }
    match biome {
        Some(Biome::Forest) => &[OAK, OAK, BIRCH, PINE],
        Some(Biome::Meadow) => &[OAK, OAK, BIRCH, WILLOW],
        Some(Biome::Wetland) => &[WILLOW, WILLOW, BIRCH],
        Some(Biome::Steppe) => &[PINE, PINE, OAK],
        Some(Biome::Desert) => &[PINE],
        Some(Biome::Tundra | Biome::Mountains) => &[PINE, PINE, BIRCH],
        Some(Biome::Hills) => &[OAK, PINE, BIRCH],
        _ => &[OAK, BIRCH],
    }
}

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
}

/// What one level of a tree is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreePart {
    /// A young tree, one small tile.
    Sapling,
    /// A grown tree with no air above it to rise into: one tile.
    Whole,
    /// Root and trunk on the ground.
    Base,
    /// Trunk on a level above.
    Trunk,
    /// The trunk's top, with branches.
    Branch,
    /// The crown, topmost level.
    Crown,
}

impl TreePart {
    pub const ALL: [TreePart; 6] = [
        TreePart::Sapling,
        TreePart::Whole,
        TreePart::Base,
        TreePart::Trunk,
        TreePart::Branch,
        TreePart::Crown,
    ];

    /// The part at `level` (0 is the base) of a grown tree `levels` high.
    pub fn at_level(level: u16, levels: u16) -> TreePart {
        match (level, levels) {
            (_, 0 | 1) => TreePart::Whole,
            (0, _) => TreePart::Base,
            (l, n) if l + 1 == n => TreePart::Crown,
            (l, n) if l + 2 == n && n > 2 => TreePart::Branch,
            _ => TreePart::Trunk,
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

    /// The wood of a tree based at `base`: fungus wood for a mushroom on
    /// a cavern floor, else one of the kinds the site's climate grows, by
    /// where it stands. Plain wood with no climate to go by. Nothing about
    /// it is saved: it follows from the tile and the site.
    pub fn tree_wood(&self, base: Pos) -> MaterialId {
        if self.cave_ground(base) {
            return material::FUNGUS_WOOD;
        }
        let Some(climate) = self.world_map.climate else {
            return material::WOOD;
        };
        let (sx, sy) = self.world_map.site;
        let kinds = site_kinds(self.world_map.biome(sx, sy), climate.temperature);
        let roll = |x: i32, y: i32, salt: u64| {
            let site = u64::from(sx) << 48 | u64::from(sy) << 32;
            Rng::mixed(salt ^ site ^ (u64::from(x as u32) << 16) ^ u64::from(y as u32))
        };
        let stray = roll(base.x, base.y, STRAY_SALT).range_i32(0, STRAY) == 0;
        let (x, y) = if stray {
            (base.x, base.y)
        } else {
            (base.x.div_euclid(GROVE), base.y.div_euclid(GROVE))
        };
        let salt = if stray { STRAY_SALT } else { GROVE_SALT };
        let mut rng = roll(x, y, salt);
        kinds[rng.range_i32(0, kinds.len() as i32) as usize]
    }

    /// Changes when a tree appears, grows up, is marked or is gone, so
    /// clients know when to redraw.
    pub fn trees_version(&self) -> u64 {
        self.trees_version
    }

    /// Levels the tree based at `base` stands on, 0 with none there: a
    /// sapling one, a grown tree up through the open air above it.
    pub fn tree_levels(&self, base: Pos) -> u16 {
        let Some(tree) = self.trees.get(&base) else {
            return 0;
        };
        if !tree.grown() {
            return SAPLING_LEVELS;
        }
        let open = (1..TREE_HEIGHT)
            .take_while(|&k| {
                self.map
                    .get(base.offset(0, 0, i32::from(k)))
                    .is_some_and(|t| t.shape() == Shape::Open)
            })
            .count();
        1 + open as u16
    }

    /// The base of the tree that stands on level `p`, whichever level of
    /// it that is.
    pub fn tree_base_at(&self, p: Pos) -> Option<Pos> {
        (0..TREE_HEIGHT).find_map(|k| {
            let base = p.offset(0, 0, -i32::from(k));
            (k < self.tree_levels(base)).then_some(base)
        })
    }

    /// Every level of every tree: where it is, what part, and whether
    /// the tree is marked for felling.
    pub fn tree_parts(&self) -> impl Iterator<Item = (Pos, TreePart, bool)> + '_ {
        self.trees.iter().flat_map(move |(&base, tree)| {
            let levels = self.tree_levels(base);
            (0..levels).map(move |l| {
                let part = if tree.grown() {
                    TreePart::at_level(l, levels)
                } else {
                    TreePart::Sapling
                };
                (base.offset(0, 0, i32::from(l)), part, tree.marked)
            })
        })
    }

    fn soil_floor(&self, p: Pos) -> bool {
        self.map
            .get(p)
            .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor)
    }

    /// Soil floor with only air above, the one tile a tree can stand on.
    fn under_sky(&self, p: Pos) -> bool {
        let sz = self.map.size().2;
        self.soil_floor(p)
            && (p.z + 1..sz).all(|z| {
                self.map
                    .get(Pos::new(p.x, p.y, z))
                    .is_some_and(|t| t.shape() == Shape::Open)
            })
    }

    /// Cavern floor, where a giant mushroom stands.
    fn cave_ground(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| {
            t.shape() == Shape::Floor && material::cavern_layer(t.material()).is_some()
        })
    }

    /// Something solid lies above `p` somewhere: not under the sky.
    pub(super) fn roofed(&self, p: Pos) -> bool {
        let sz = self.map.size().2;
        (p.z + 1..sz).any(|z| {
            self.map
                .get(Pos::new(p.x, p.y, z))
                .is_some_and(|t| t.shape() != Shape::Open)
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
            && !self.planned_farms.contains(&p)
            && !self.orchard.contains_key(&p)
            && self.planned_bench_over(p).is_none()
            && !self.job_at.contains_key(&p)
    }

    pub(super) fn plant_tree(&mut self, at: Pos, grown: bool) {
        let cave = self.cave_ground(at) && self.roofed(at);
        let seen = cave || self.map.get(at).is_some_and(|t| t.revealed());
        if (self.under_sky(at) || cave) && self.bare(at) && seen {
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

    /// Marks or unmarks every tree in the area for felling. A tree counts
    /// when the area touches any of its levels, so a player looking at the
    /// crown can mark it.
    pub(super) fn mark_trees(&mut self, area: Area, on: bool) {
        let hit: Vec<Pos> = self
            .trees
            .keys()
            .copied()
            .filter(|&base| {
                (0..self.tree_levels(base)).any(|k| area.contains(base.offset(0, 0, i32::from(k))))
            })
            .collect();
        let awaited = self.awaited_trees();
        for p in hit {
            // A tree an order waits for stays marked, now for the order.
            if !on && (self.dig_waits_on_tree(p) || awaited.contains(&p)) {
                self.order_marks.insert(p);
                continue;
            }
            // Marked or unmarked by hand, the mark is the player's.
            self.order_marks.remove(&p);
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
        self.mark_orchard(area, on, &awaited);
    }

    /// Takes down the whole tree that stands on `p`, base or any level
    /// above it: every level goes at once, its feller stops and anyone up
    /// it comes down. Returns the base and how many levels stood, or
    /// `None` with no tree there. The one way a tree leaves the world.
    pub(super) fn remove_tree(&mut self, p: Pos) -> Option<(Pos, u16)> {
        let base = self.tree_base_at(p)?;
        let levels = self.tree_levels(base);
        let tree = self.trees.remove(&base)?;
        if let Some(cid) = tree.feller {
            self.drop_fell(cid);
        }
        self.trees_version += 1;
        self.drop_perches_at(base);
        self.settle_felled(base);
        Some((base, levels))
    }

    /// Removes the tree standing on `p` for no wood, as a dig, a fire or
    /// a roof does.
    pub(super) fn drop_tree(&mut self, p: Pos) {
        self.remove_tree(p);
    }

    pub(super) fn drop_fell(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(fell) = citizen.fell.take() else {
            return;
        };
        citizen.path.clear();
        if let Some(tree) = self.trees.get_mut(&fell.tree) {
            tree.feller = None;
        } else if let Some(feller) = self.orchard.get_mut(&fell.tree) {
            *feller = None;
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

    /// Sends each idle woodcutter to a marked tree nobody fells: the
    /// nearest one a dig or order is waiting on, else the nearest of any. One search
    /// from the woodcutter. Regions with no marked tree are skipped without
    /// a search.
    pub(super) fn assign_fells(&mut self) {
        let mut regions = std::collections::BTreeSet::new();
        let mut waited = std::collections::BTreeMap::new();
        let awaited = self.awaited_trees();
        let trees = self.trees.iter();
        let free = trees
            .filter(|(_, t)| t.marked && t.feller.is_none())
            .map(|(&p, _)| p);
        let fruit = self.orchard.iter().filter(|(_, f)| f.is_none());
        for p in free.chain(fruit.map(|(&p, _)| p)) {
            if let Some(r) = self.reach.region(&self.map, p) {
                regions.insert(r);
                if self.dig_waits_on_tree(p) || awaited.contains(&p) {
                    waited.insert(p, r);
                }
            }
        }
        if regions.is_empty() {
            return;
        }
        let cutters: Vec<(CitizenId, Pos)> = self
            .citizens
            .iter()
            .filter(|&(cid, c)| {
                c.idle()
                    && self.takes(c, Labors::WOODCUTTING)
                    && !self.sheltered(cid)
                    && self.holds(cid, ItemKind::Axe)
            })
            .map(|(cid, c)| (cid, c.pos))
            .collect();
        let mut trips = 0;
        for (cid, from) in cutters {
            if trips == FELL_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self
                .reach
                .region(&self.map, from)
                .filter(|r| regions.contains(r))
            else {
                continue;
            };
            let mut path = std::mem::take(&mut self.scratch_path);
            let (trees, orchard) = (&self.trees, &self.orchard);
            let (citizens, burrows, alert) = (&self.citizens, &self.burrows, &self.alert);
            let citizen = citizens.get(cid).expect("live");
            // Without a waited tree in reach, the first marked tree ends the
            // search as before.
            let wanted = waited
                .iter()
                .any(|(&p, &r)| r == region && alert.may_work(cid, citizen, burrows, p));
            let found = self.search.best(&self.map, from, &mut path, 0, |p| {
                let free = (trees
                    .get(&p)
                    .is_some_and(|t| t.marked && t.feller.is_none())
                    || orchard.get(&p) == Some(&None))
                    && alert.may_work(cid, citizen, burrows, p);
                free.then(|| (u8::from(wanted && !waited.contains_key(&p)), ()))
            });
            let Some((p, _)) = found else {
                self.scratch_path = path;
                continue;
            };
            trips += 1;
            waited.remove(&p);
            match self.trees.get_mut(&p) {
                Some(tree) => tree.feller = Some(cid),
                None => {
                    self.orchard.insert(p, Some(cid));
                }
            }
            let citizen = self.citizens.get_mut(cid).expect("live");
            std::mem::swap(&mut citizen.path, &mut path);
            citizen.fell = Some(Fell {
                tree: p,
                progress: 0,
            });
            self.scratch_path = path;
        }
    }

    /// Chops at the tree under a woodcutter, felling it when done.
    pub(super) fn work_fell(&mut self, cid: CitizenId) {
        let needed = self.work_ticks(cid, Labors::WOODCUTTING, FELL_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (here, fell) = (citizen.pos, citizen.fell.expect("called for woodcutters"));
        let (at, by_hand) = (fell.tree, citizen.played);
        if here != at && !(by_hand && here.touches_horizontally(at)) {
            self.drop_fell(cid);
            return;
        }
        let fruit = self.orchard.contains_key(&at);
        // The player chops from the ground, which takes the whole time.
        let grown = !by_hand && (fruit || self.trees.get(&at).is_some_and(Tree::grown));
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
        if fruit {
            self.fell_fruit_tree(at);
            return;
        }
        // Read before the tree is down: what waited for it may change the tile.
        let kind = self.tree_wood(at);
        let (_, levels) = self.remove_tree(at).expect("fells keep their tree");
        self.goods_version += 1;
        let wood = levels;
        self.drop_goods(at, kind, wood);
        self.events.push(Event::TreeFelled { at, wood });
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
            if !(self.soil_floor(p) || self.cave_ground(p))
                || built
                || !feller
                || tree.growth > GROWN_AT
            {
                return Err(p);
            }
        }
        for (&p, &feller) in &self.orchard {
            let fells = |cid| {
                let c = self.citizens.get(cid);
                c.and_then(|c| c.fell).is_some_and(|f| f.tree == p)
            };
            let grown = self.plants.get(&p).is_some_and(|b| b.grown());
            if !grown || !feller.is_none_or(fells) {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(fell) = c.fell
                && self
                    .trees
                    .get(&fell.tree)
                    .is_none_or(|t| t.feller != Some(cid))
                && self.orchard.get(&fell.tree) != Some(&Some(cid))
            {
                return Err(fell.tree);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, DigKind, Map};

    const GROUND: i32 = 5;
    const AT: Pos = Pos::new(3, 3, GROUND);

    fn yard() -> World {
        World::new(Map::layered(1, 1, 1, GROUND, &mut Rng::new(3)))
    }

    fn planted(grown: bool) -> World {
        let mut w = yard();
        w.submit(Command::PlantTree { at: AT, grown });
        w.apply_pending();
        w
    }

    #[test]
    fn a_tree_under_a_roof_stays_short() {
        for (roof, levels) in [(1, 1), (2, 2), (3, 3), (4, 4)] {
            let mut w = planted(true);
            w.map.set(
                AT.offset(0, 0, roof),
                crate::Tile::new(material::BLOCK, Shape::Floor),
            );
            assert_eq!(w.tree_levels(AT), levels, "roof {roof} up");
            assert_eq!(
                w.tree_parts().filter(|t| t.0.x == AT.x).count() as u16,
                levels
            );
        }
    }

    fn cavern(w: &mut World) {
        w.map
            .set(AT, crate::Tile::new(material::CAVERN_UPPER, Shape::Floor));
        for up in [1, 2] {
            w.map.set(
                AT.offset(0, 0, up),
                crate::Tile::new(material::AIR, Shape::Open),
            );
        }
        w.map.set(
            AT.offset(0, 0, 3),
            crate::Tile::new(material::STONE, Shape::Wall),
        );
    }

    #[test]
    fn a_cavern_floor_under_a_roof_bears_a_mushroom_tree_of_several_levels() {
        let mut w = yard();
        cavern(&mut w);
        w.map.set(
            AT,
            crate::Tile::new(material::CAVERN_UPPER, Shape::Floor).with_revealed(false),
        );
        w.submit(Command::PlantTree {
            at: AT,
            grown: true,
        });
        w.apply_pending();
        assert!(w.trees.contains_key(&AT), "unseen caverns are planted too");
        assert_eq!(w.tree_levels(AT), 3);
        let parts: Vec<TreePart> = w
            .tree_parts()
            .filter(|t| t.0.x == AT.x && t.0.y == AT.y)
            .map(|t| t.1)
            .collect();
        assert_eq!(parts, [TreePart::Base, TreePart::Branch, TreePart::Crown]);
        assert_eq!(w.trees_consistent(), Ok(()));
        assert!(
            w.tree_parts().all(|(p, ..)| w.cavern_of(p).is_some()),
            "every level of a mushroom is in the cavern"
        );
        let (base, levels) = w.remove_tree(AT.offset(0, 0, 2)).expect("a tree");
        assert_eq!((base, levels), (AT, 3));
    }

    #[test]
    fn a_cavern_floor_open_to_the_sky_or_a_stone_floor_underground_bears_no_tree() {
        let mut w = yard();
        cavern(&mut w);
        w.map.set(
            AT.offset(0, 0, 3),
            crate::Tile::new(material::AIR, Shape::Open),
        );
        w.submit(Command::PlantTree {
            at: AT,
            grown: true,
        });
        w.apply_pending();
        assert!(w.trees.is_empty(), "no roof, no mushroom");
        cavern(&mut w);
        w.map
            .set(AT, crate::Tile::new(material::STONE, Shape::Floor));
        w.submit(Command::PlantTree {
            at: AT,
            grown: true,
        });
        w.apply_pending();
        assert!(w.trees.is_empty(), "rock floor is not mushroom ground");
    }

    #[test]
    fn a_roof_over_a_sapling_only_caps_the_tree_it_grows_into() {
        let mut w = planted(false);
        w.lay_floor(AT.offset(0, 0, 3), material::WOOD);
        assert!(w.trees.contains_key(&AT), "above a sapling is no loss");
        w.trees.get_mut(&AT).expect("tree").growth = GROWN_AT;
        assert_eq!(w.tree_levels(AT), 3, "it grows up to the roof");
        w.lay_floor(AT.offset(0, 0, 1), material::WOOD);
        assert!(w.trees.is_empty(), "a floor in the trunk's way takes it");
    }

    #[test]
    fn a_roof_above_the_crown_leaves_a_grown_tree_standing() {
        let mut w = planted(true);
        w.lay_floor(AT.offset(0, 0, i32::from(TREE_HEIGHT)), material::WOOD);
        assert_eq!(w.tree_levels(AT), TREE_HEIGHT);
    }

    #[test]
    fn a_floor_on_a_trunk_level_takes_the_whole_tree() {
        let mut w = planted(true);
        w.lay_floor(AT.offset(0, 0, 2), material::WOOD);
        assert_eq!(w.tree_parts().count(), 0);
    }

    #[test]
    fn removing_from_any_level_takes_the_whole_tree() {
        for level in 0..i32::from(TREE_HEIGHT) {
            let mut w = planted(true);
            let version = w.trees_version();
            let gone = w.remove_tree(AT.offset(0, 0, level));
            assert_eq!(gone, Some((AT, TREE_HEIGHT)), "level {level}");
            assert!(w.trees.is_empty() && w.trees_version() > version);
            assert_eq!(w.tree_base_at(AT.offset(0, 0, level)), None);
        }
        assert_eq!(planted(true).remove_tree(AT.offset(0, 0, 4)), None);
        assert_eq!(planted(true).remove_tree(AT.offset(1, 0, 1)), None);
    }

    #[test]
    fn the_level_parts_run_base_to_crown() {
        let part = |levels| {
            (0..levels)
                .map(|l| TreePart::at_level(l, levels))
                .collect::<Vec<_>>()
        };
        assert_eq!(part(1), [TreePart::Whole]);
        assert_eq!(part(2), [TreePart::Base, TreePart::Crown]);
        assert_eq!(part(3), [TreePart::Base, TreePart::Branch, TreePart::Crown]);
        assert_eq!(
            part(4),
            [
                TreePart::Base,
                TreePart::Trunk,
                TreePart::Branch,
                TreePart::Crown
            ]
        );
    }

    #[test]
    fn felling_a_tree_changes_the_goods_and_leaves_its_wood() {
        let mut w = planted(false);
        w.submit(Command::SpawnCitizen { at: AT });
        w.apply_pending();
        let cid = w
            .citizens
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("a citizen");
        let tree = w.trees.get_mut(&AT).expect("tree");
        tree.marked = true;
        tree.feller = Some(cid);
        w.citizens.get_mut(cid).unwrap().fell = Some(Fell {
            tree: AT,
            progress: 0,
        });
        let before = w.goods_version;
        for _ in 0..1000 {
            if w.citizens.get(cid).unwrap().fell.is_none() {
                break;
            }
            w.work_fell(cid);
        }
        assert!(w.trees.is_empty(), "felled");
        assert_eq!(w.goods_version, before + 2, "the tree and its wood");
        assert!(w.trees_consistent().is_ok());
    }

    #[test]
    fn ordering_a_stair_or_channel_marks_the_tree_under_it_once() {
        for kind in [DigKind::Stair, DigKind::Channel] {
            let mut w = planted(true);
            let version = w.trees_version();
            w.mark_tree_under_dig(AT, kind);
            assert!(w.trees[&AT].marked);
            assert_eq!(w.trees_version(), version + 1, "{kind:?}");
            w.mark_tree_under_dig(AT, kind);
            assert_eq!(w.trees_version(), version + 1, "already marked");
        }
        let mut w = planted(true);
        w.mark_tree_under_dig(AT, DigKind::Floor);
        assert!(!w.trees[&AT].marked, "a floor dig leaves it");
    }

    fn site() -> crate::world::build::Site {
        crate::world::build::Site {
            piece: crate::Piece::Floor,
            delivered: Default::default(),
            builder: None,
            progress: 0,
            item: None,
            material: Default::default(),
            lead: Default::default(),
        }
    }

    type Break = fn(&mut World);

    #[test]
    fn trees_are_consistent_only_bare_on_soil_with_a_matching_feller() {
        assert_eq!(planted(true).trees_consistent(), Ok(()));
        assert_eq!(planted(false).trees_consistent(), Ok(()));
        let broken: [(&str, Break); 8] = [
            ("furniture", |w| {
                w.furniture.insert(AT, crate::Furniture::Bed);
            }),
            ("site", |w| {
                w.sites.insert(AT, site());
            }),
            ("mechanism", |w| {
                w.mechs.insert(AT, crate::world::mechanism::Mech::PlumbPipe);
            }),
            ("rock", |w| {
                w.map
                    .set(AT, crate::Tile::new(material::STONE, Shape::Floor));
            }),
            ("overgrown", |w| {
                w.trees.get_mut(&AT).unwrap().growth = GROWN_AT + 1;
            }),
            ("feller on an unmarked tree", |w| {
                let cid = w.add_citizen(AT, None);
                w.trees.get_mut(&AT).unwrap().feller = Some(cid);
                w.citizens.get_mut(cid).unwrap().fell = Some(Fell {
                    tree: AT,
                    progress: 0,
                });
            }),
            ("feller who is not felling", |w| {
                let cid = w.add_citizen(AT, None);
                let tree = w.trees.get_mut(&AT).unwrap();
                tree.marked = true;
                tree.feller = Some(cid);
            }),
            ("felling a tree that is not theirs", |w| {
                let cid = w.add_citizen(AT, None);
                w.citizens.get_mut(cid).unwrap().fell = Some(Fell {
                    tree: AT,
                    progress: 0,
                });
            }),
        ];
        for (what, spoil) in broken {
            let mut w = planted(true);
            spoil(&mut w);
            assert_eq!(w.trees_consistent(), Err(AT), "{what}");
        }
        let mut w = planted(true);
        let cid = w.add_citizen(AT, None);
        let tree = w.trees.get_mut(&AT).unwrap();
        tree.marked = true;
        tree.feller = Some(cid);
        w.citizens.get_mut(cid).unwrap().fell = Some(Fell {
            tree: AT,
            progress: 0,
        });
        assert_eq!(w.trees_consistent(), Ok(()), "a feller at work");
    }

    fn cutter(w: &mut World, x: i32) -> CitizenId {
        let cid = w.add_citizen(Pos::new(x, 3, GROUND), None);
        w.citizens.get_mut(cid).unwrap().labors = Labors::WOODCUTTING;
        w.equip(cid, ItemKind::Axe);
        cid
    }

    fn marked_at(w: &mut World, x: i32) -> Pos {
        let p = Pos::new(x, 3, GROUND);
        w.plant_tree(p, false);
        w.trees.get_mut(&p).expect("planted").marked = true;
        p
    }

    #[test]
    fn a_woodcutter_goes_for_the_nearest_marked_tree_not_the_first_in_order() {
        let mut w = yard();
        let far = marked_at(&mut w, 1);
        let near = marked_at(&mut w, 12);
        let cid = cutter(&mut w, 11);
        w.assign_fells();
        assert_eq!(
            w.citizens.get(cid).unwrap().fell.map(|f| f.tree),
            Some(near)
        );
        assert_eq!(w.trees[&near].feller, Some(cid));
        assert_eq!(w.trees[&far].feller, None);
        assert_eq!(w.trees_consistent(), Ok(()));
    }

    fn stair_on(w: &mut World, p: Pos) {
        w.submit(Command::Designate {
            area: Area::single(p),
            order: crate::DigOrder::new(DigKind::Stair),
        });
        w.apply_pending();
        assert!(w.dig_waits_on_tree(p));
    }

    #[test]
    fn a_tree_a_dig_waits_on_is_felled_before_a_nearer_one() {
        let mut w = yard();
        let waited = marked_at(&mut w, 1);
        let near = marked_at(&mut w, 12);
        let mid = marked_at(&mut w, 6);
        stair_on(&mut w, waited);
        let (a, b) = (cutter(&mut w, 11), cutter(&mut w, 10));
        w.assign_fells();
        let tree = |c| w.citizens.get(c).unwrap().fell.map(|f| f.tree);
        assert_eq!(tree(a), Some(waited));
        assert_eq!(tree(b), Some(near), "then the nearest of the rest");
        assert_eq!(w.trees[&mid].feller, None);
        assert_eq!(w.trees_consistent(), Ok(()));
    }

    #[test]
    fn a_waited_tree_outside_a_woodcutters_burrow_does_not_stop_him_felling() {
        let mut w = yard();
        let waited = marked_at(&mut w, 1);
        let near = marked_at(&mut w, 12);
        stair_on(&mut w, waited);
        let cid = cutter(&mut w, 11);
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let id = *w.burrows.keys().next().expect("made");
        let tiles = &mut w.burrows.get_mut(&id).unwrap().tiles;
        tiles.extend((10..=12).map(|x| Pos::new(x, 3, GROUND)));
        w.citizens.get_mut(cid).unwrap().burrow = Some(id);
        w.assign_fells();
        assert_eq!(
            w.citizens.get(cid).unwrap().fell.map(|f| f.tree),
            Some(near)
        );
    }

    #[test]
    fn woodcutters_in_turn_take_different_trees() {
        let mut w = yard();
        let far = marked_at(&mut w, 1);
        let near = marked_at(&mut w, 12);
        let (a, b) = (cutter(&mut w, 11), cutter(&mut w, 10));
        w.assign_fells();
        let tree = |c| w.citizens.get(c).unwrap().fell.map(|f| f.tree);
        let mut got = [tree(a), tree(b)];
        got.sort();
        assert_eq!(got, [Some(far), Some(near)]);
        assert_eq!(w.trees_consistent(), Ok(()));
    }

    #[test]
    fn a_sapling_does_not_root_on_a_dug_designation() {
        let seeded = |designate: bool| {
            let mut w = yard();
            w.plant_tree(Pos::new(3, 3, GROUND), true);
            let area = Area::new(Pos::new(5, 1, GROUND), Pos::new(7, 5, GROUND));
            if designate {
                w.submit(Command::Designate {
                    area,
                    order: crate::DigOrder::new(DigKind::Channel),
                });
                w.apply_pending();
                assert!(!w.job_at.is_empty());
            }
            for t in 0..400 {
                w.tick = t;
                w.grow_trees();
            }
            w.trees.keys().filter(|&&p| area.contains(p)).count()
        };
        assert!(seeded(false) > 0, "the tiles are open to saplings");
        assert_eq!(seeded(true), 0);
    }

    #[test]
    fn one_pass_sends_out_no_more_than_the_trip_cap() {
        let mut w = yard();
        let n = FELL_TRIPS_PER_PASS as i32 + 2;
        for x in 0..n {
            marked_at(&mut w, x);
        }
        let cutters: Vec<_> = (0..n).map(|x| cutter(&mut w, x)).collect();
        w.assign_fells();
        let sent = cutters
            .iter()
            .filter(|&&c| w.citizens.get(c).unwrap().fell.is_some())
            .count();
        assert_eq!(sent, FELL_TRIPS_PER_PASS);
    }
}
