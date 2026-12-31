//! Wild plants: grass, shrubs, berry bushes and fruit trees. They stand
//! on soil open to the sky, never block walking, and live by the seasons.
//! The site's biome and climate decide which kinds the ground starts with
//! (`Ground::plants`); after that a plant only ever comes from a plant
//! already on the map, which drops a seedling a few tiles away.
//!
//! Everything runs on the daily step:
//!
//! - a young plant ages until it is grown,
//! - a grown berry bush ripens in summer and autumn, a fruit tree in
//!   summer only, and a bush that is picked ripens again after
//!   [`REGROW_DAYS`],
//! - on the first day of autumn the ripe fruit of a tree falls to the
//!   ground under it as apples or pears,
//! - fruit left on the plant is gone when its season ends, and the plant
//!   is bare (bushes) or brown (grass) in winter,
//! - grown plants seed a free soil tile within their reach, except in
//!   winter,
//! - once the colony has broken into any cavern, wild dimcaps sprout on
//!   rough underground floor: cavern floor or bare rock floor under a
//!   roof that nobody has smoothed, a few tries a day and never in a
//!   crowd. Before a breach no cave plant seeds or sprouts, and a
//!   smoothed floor loses its dimcap,
//! - a plant whose tile was built on, farmed, dug or roofed is gone.
//!
//! Citizens with the farming labor work the Gather zone: they pick the
//! ripe berries of bushes in it and carry the berries and fallen fruit
//! lying in it to a stockpile, and the ripe fruit of fruit trees in it:
//! a picker takes a free stool or ladder to the tree if there is one,
//! else climbs the tree (see `perch`). Fruit nobody picks falls in autumn.

use super::climb::lift_of;
use super::{CitizenId, Climb, Haul, World};
use crate::{Area, Labors, Pos, Rng, Season, Shape, material};

/// Days after being picked before a bush has ripe berries again.
pub const REGROW_DAYS: u8 = 6;
/// Berries one picking gives.
pub const BERRIES_PER_PICK: u16 = 3;
pub const PICK_TICKS: u32 = 15;
/// Days a picked fruit tree waits, which is longer than any season, so it
/// bears again only next year (an out-of-season day resets it).
const BARE_TILL_NEXT_YEAR: u8 = u8::MAX;
/// Fruit one tree lets fall in autumn, or gives when picked in summer.
pub const FRUIT_PER_TREE: u16 = 6;
/// What the Gather zone carries off the ground.
const GATHERED: [crate::MaterialId; 4] = [
    material::BERRIES,
    material::APPLES,
    material::PEARS,
    material::DIMCAP,
];
/// Pickers one assignment pass sends out.
pub const PICK_TRIPS_PER_PASS: usize = 6;
/// Mixed into the tick to seed each day's seeding.
const SEED_SALT: u64 = 0x2545_f491_4f6c_dd1d;
/// Mixed into the tick to seed each day's mushroom sprouting.
const SPROUT_SALT: u64 = 0x3c6e_f372_fe94_f82b;
/// Underground tiles tried each day for a new wild dimcap.
const MUSHROOM_TRIES: usize = 24;
/// A new dimcap needs fewer than this many cave plants within
/// [`MUSHROOM_ROOM`] tiles each way.
const MUSHROOM_CROWD: usize = 3;
const MUSHROOM_ROOM: i32 = 2;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum PlantKind {
    Grass,
    Shrub,
    Berrybush,
    Apple,
    Pear,
    /// Grows wild in the dark of a cavern, in any season.
    Dimcap,
}

impl PlantKind {
    pub const ALL: [PlantKind; 6] = [
        PlantKind::Grass,
        PlantKind::Shrub,
        PlantKind::Berrybush,
        PlantKind::Apple,
        PlantKind::Pear,
        PlantKind::Dimcap,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PlantKind::Grass => "grass",
            PlantKind::Shrub => "shrub",
            PlantKind::Berrybush => "berry bush",
            PlantKind::Apple => "apple tree",
            PlantKind::Pear => "pear tree",
            PlantKind::Dimcap => "dimcap",
        }
    }

    /// Days from seedling to grown.
    pub fn grown_at(self) -> u16 {
        match self {
            PlantKind::Grass => 4,
            PlantKind::Dimcap => 10,
            PlantKind::Shrub => 20,
            PlantKind::Berrybush => 30,
            PlantKind::Apple | PlantKind::Pear => 120,
        }
    }

    /// Whether the plant bears fruit in `season`.
    pub fn bears_in(self, season: Season) -> bool {
        match self {
            PlantKind::Grass | PlantKind::Shrub => false,
            PlantKind::Dimcap => true,
            PlantKind::Berrybush => matches!(season, Season::Summer | Season::Autumn),
            PlantKind::Apple | PlantKind::Pear => season == Season::Summer,
        }
    }

    /// Days into a fruiting season before the first fruit is ripe.
    fn first_ripe(self) -> u8 {
        match self {
            PlantKind::Berrybush => 4,
            PlantKind::Dimcap => 3,
            _ => 8,
        }
    }

    /// The wood of a fruit tree; other plants give none.
    pub fn wood(self) -> Option<crate::MaterialId> {
        match self {
            PlantKind::Apple => Some(material::APPLEWOOD),
            PlantKind::Pear => Some(material::PEARWOOD),
            _ => None,
        }
    }

    /// What falls from the tree in autumn.
    pub fn windfall(self) -> Option<crate::MaterialId> {
        match self {
            PlantKind::Apple => Some(material::APPLES),
            PlantKind::Pear => Some(material::PEARS),
            _ => None,
        }
    }

    /// What picking one gives.
    fn picked(self) -> crate::MaterialId {
        match self {
            PlantKind::Dimcap => material::DIMCAP,
            _ => material::BERRIES,
        }
    }

    /// Grows on cavern floor under a roof, not on soil under the sky.
    pub fn cave(self) -> bool {
        self == PlantKind::Dimcap
    }

    /// Whether the plant is a tree, which keeps room around it.
    fn spaced(self) -> bool {
        matches!(
            self,
            PlantKind::Berrybush | PlantKind::Apple | PlantKind::Pear
        )
    }

    /// Chance each day that a grown plant seeds one tile, and how far.
    fn seeding(self) -> (f32, i32) {
        match self {
            PlantKind::Grass => (0.1, 2),
            PlantKind::Shrub => (0.012, 3),
            PlantKind::Berrybush => (0.006, 3),
            PlantKind::Dimcap => (0.004, 2),
            PlantKind::Apple | PlantKind::Pear => (0.003, 4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plant {
    pub kind: PlantKind,
    /// Days lived, up to when it is grown.
    pub age: u16,
    /// Days until fruit ripens, while it bears.
    pub rest: u8,
    /// Ripe fruit on the plant.
    pub ripe: bool,
    pub picker: Option<CitizenId>,
}

impl Plant {
    pub fn grown(&self) -> bool {
        self.age >= self.kind.grown_at()
    }

    fn new(kind: PlantKind, grown: bool) -> Plant {
        Plant {
            kind,
            age: if grown { kind.grown_at() } else { 0 },
            rest: kind.first_ripe(),
            ripe: false,
            picker: None,
        }
    }

    /// Lives one day. True when what is drawn changed.
    fn step(&mut self, season: Season) -> bool {
        if !self.grown() {
            self.age += 1;
            return self.grown();
        }
        if !self.kind.bears_in(season) {
            self.rest = self.kind.first_ripe();
            return std::mem::take(&mut self.ripe);
        }
        if self.ripe {
            return false;
        }
        if self.rest > 0 {
            self.rest -= 1;
            return false;
        }
        self.ripe = true;
        true
    }
}

/// A citizen's trip to pick one bush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Forage {
    pub bush: Pos,
    pub progress: u32,
}

impl World {
    pub fn plants(&self) -> &std::collections::BTreeMap<Pos, Plant> {
        &self.plants
    }

    /// The tiles of the Gather zone.
    pub fn gather_zone(&self) -> &std::collections::BTreeSet<Pos> {
        &self.gather_zone
    }

    /// Changes when a plant appears, grows up, ripens, is picked or is
    /// gone, and at each season turn, so clients know when to redraw.
    pub fn plants_version(&self) -> u64 {
        self.plants_version
    }

    /// Soil floor with open air above, where a plant can stand; for a
    /// cave plant, rough floor (cavern or bare rock, not smoothed) with a
    /// roof somewhere over it.
    fn plantable(&self, p: Pos, kind: PlantKind) -> bool {
        let Some(floor) = self.map.get(p).filter(|t| t.shape() == Shape::Floor) else {
            return false;
        };
        if kind.cave() {
            let rough = material::cavern_layer(floor.material()).is_some()
                || material::is_rock(floor.material());
            rough && self.roofed(p) && !self.smoothed.contains(&p)
        } else {
            let open = self
                .map
                .get(p.up())
                .is_some_and(|t| t.shape() == Shape::Open);
            floor.material() == material::SOIL && open
        }
    }

    /// Nothing on `p` that a plant would share the tile with.
    fn plant_room(&self, p: Pos) -> bool {
        !self.trees.contains_key(&p)
            && !self.farms.contains_key(&p)
            && !self.stockpile.contains(&p)
            && !self.furniture.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.planned_sites.contains_key(&p)
    }

    pub(super) fn plant_wild(&mut self, at: Pos, kind: PlantKind, grown: bool) {
        if self.plantable(at, kind)
            && self.plant_room(at)
            && !self.plants.contains_key(&at)
            && (kind.cave() || self.map.get(at).is_some_and(|t| t.revealed()))
        {
            self.plants.insert(at, Plant::new(kind, grown));
            self.plants_version += 1;
        }
    }

    /// Adds the walkable tiles of the area to the Gather zone (farmed ones too:
    /// a plant there is cleared, but fallen fruit lying there is carried),
    /// or takes every tile of the area out of it.
    pub(super) fn set_gather(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let changed = if on {
                self.map
                    .get(p)
                    .is_some_and(|t| t.walkable() && t.revealed())
                    && self.gather_zone.insert(p)
            } else {
                self.gather_zone.remove(&p)
            };
            if !changed {
                continue;
            }
            self.plants_version += 1;
            if !on && let Some(cid) = self.plants.get(&p).and_then(|b| b.picker) {
                self.drop_forage(cid);
            }
        }
    }

    pub(super) fn drop_plant(&mut self, p: Pos) {
        let Some(plant) = self.plants.remove(&p) else {
            return;
        };
        if let Some(cid) = plant.picker {
            self.drop_forage(cid);
        }
        self.drop_perches_at(p);
        if let Some(feller) = self.orchard.remove(&p) {
            if let Some(cid) = feller {
                self.drop_fell(cid);
            }
            self.settle_felled(p);
        }
    }

    pub(super) fn drop_forage(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(forage) = citizen.forage.take() else {
            return;
        };
        citizen.path.clear();
        if let Some(plant) = self.plants.get_mut(&forage.bush) {
            plant.picker = None;
        }
    }

    /// The daily step of the plants.
    pub(super) fn grow_plants(&mut self) {
        self.sprout_mushrooms();
        if self.plants.is_empty() {
            return;
        }
        let season = self.season();
        let mut changed = self.tick.is_multiple_of(crate::SEASON_TICKS);
        let gone: Vec<Pos> = self
            .plants
            .iter()
            // A marked fruit tree waits for its feller, whatever is planned.
            .filter(|&(&p, plant)| {
                !self.plantable(p, plant.kind)
                    || !(self.plant_room(p) || self.orchard.contains_key(&p))
            })
            .map(|(&p, _)| p)
            .collect();
        changed |= !gone.is_empty();
        for p in gone {
            self.drop_plant(p);
        }
        if season == Season::Autumn {
            changed |= self.drop_fruit();
        }
        for plant in self.plants.values_mut() {
            changed |= plant.step(season);
        }
        changed |= self.seed_plants(season);
        if changed {
            self.plants_version += 1;
        }
    }

    /// The ripe fruit of every tree falls to the ground under it. What
    /// is not ripe by now never will be, so only a tree that bore fruit
    /// drops any.
    fn drop_fruit(&mut self) -> bool {
        let ripe: Vec<(Pos, crate::MaterialId)> = self
            .plants
            .iter()
            .filter(|(_, plant)| plant.ripe)
            .filter_map(|(&p, plant)| Some((p, plant.kind.windfall()?)))
            .collect();
        for &(p, material) in &ripe {
            self.plants.get_mut(&p).expect("listed").ripe = false;
            self.drop_goods(p, material, FRUIT_PER_TREE);
        }
        if !ripe.is_empty() {
            self.goods_version += 1;
        }
        !ripe.is_empty()
    }

    /// Each grown plant may drop a seedling on a free tile near it. Winter
    /// is too hard for seedlings.
    fn seed_plants(&mut self, season: Season) -> bool {
        let mut rng = Rng::mixed(self.tick ^ SEED_SALT);
        let mut born = Vec::new();
        for (&p, plant) in &self.plants {
            let (odds, reach) = plant.kind.seeding();
            let hard = season == Season::Winter && !plant.kind.cave();
            let sealed = plant.kind.cave() && !self.breached();
            if hard || sealed || !plant.grown() || !rng.chance(odds) {
                continue;
            }
            let (dx, dy) = (
                rng.range_i32(-reach, reach + 1),
                rng.range_i32(-reach, reach + 1),
            );
            born.push((p.offset(dx, dy, 0), plant.kind));
        }
        let mut changed = false;
        for (at, kind) in born {
            let Some(at) = (if kind.cave() {
                Some(at)
            } else {
                self.map.top(at.x, at.y)
            }) else {
                continue;
            };
            if self.plants.contains_key(&at) || (kind.spaced() && self.crowded(at)) {
                continue;
            }
            let before = self.plants.len();
            self.plant_wild(at, kind, false);
            changed |= self.plants.len() != before;
        }
        changed
    }

    /// The colony has broken into some cavern.
    fn breached(&self) -> bool {
        self.caverns_found.iter().any(|&found| found)
    }

    /// Once the colony has broken into a cavern, tries a few random
    /// underground tiles for a new wild dimcap: revealed, rough floor with
    /// room, not crowded by other cave plants.
    fn sprout_mushrooms(&mut self) {
        if !self.breached() {
            return;
        }
        let (sx, sy, sz) = self.map.size();
        let mut rng = Rng::mixed(self.tick ^ SPROUT_SALT);
        for _ in 0..MUSHROOM_TRIES {
            let p = Pos::new(
                rng.range_i32(0, sx),
                rng.range_i32(0, sy),
                rng.range_i32(0, sz),
            );
            if self.plants.contains_key(&p)
                || !self.map.get(p).is_some_and(|t| t.revealed())
                || !self.plantable(p, PlantKind::Dimcap)
                || !self.plant_room(p)
                || self.cave_crowd(p) >= MUSHROOM_CROWD
            {
                continue;
            }
            self.plant_wild(p, PlantKind::Dimcap, false);
        }
    }

    /// Cave plants within [`MUSHROOM_ROOM`] tiles of `p` on its level.
    fn cave_crowd(&self, p: Pos) -> usize {
        let mut near = 0;
        for dy in -MUSHROOM_ROOM..=MUSHROOM_ROOM {
            for dx in -MUSHROOM_ROOM..=MUSHROOM_ROOM {
                near += usize::from(
                    self.plants
                        .get(&p.offset(dx, dy, 0))
                        .is_some_and(|n| n.kind.cave()),
                );
            }
        }
        near
    }

    /// A bush or tree stands in the eight tiles around `p`.
    fn crowded(&self, p: Pos) -> bool {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                self.plants
                    .get(&p.offset(dx, dy, 0))
                    .is_some_and(|n| n.kind.spaced())
            })
        })
    }

    /// Sends idle pickers to the nearest bush in the Gather zone with
    /// ripe berries that nobody picks, then sends the rest to carry the
    /// berries and fallen fruit lying in the zone to a stockpile.
    pub(super) fn assign_forage(&mut self) {
        if self.gather_zone.is_empty() {
            return;
        }
        let ripe: Vec<Pos> = self
            .gather_zone
            .iter()
            .copied()
            .filter(|p| {
                self.plants
                    .get(p)
                    .is_some_and(|b| b.ripe && b.picker.is_none())
            })
            .collect();
        let loose = self.loose_gatherables();
        if ripe.is_empty() && loose.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::FARMING);
        let mut trips = 0;
        let mut stock: Option<Vec<[u32; 2]>> = None;
        for p in ripe {
            if waiting.is_empty() || trips == PICK_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some((cid, mut path)) = self.nearest_waiting(p, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            let mut climb = None;
            if self.plants[&p].kind.windfall().is_some() {
                let stock = stock.get_or_insert_with(|| self.free_steps());
                if lift_of(stock[region as usize]) != 0 {
                    let start = self.citizens.get(cid).expect("live").pos;
                    let mut to_step = path.clone();
                    if let Some(item) = self.claim_step(cid, start, 1, &mut to_step) {
                        self.take_stock(stock, item);
                        path = to_step;
                        climb = Some(Climb::fetching(item, p));
                    }
                }
            }
            self.plants.get_mut(&p).expect("listed").picker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.climb = climb;
            citizen.forage = Some(Forage {
                bush: p,
                progress: 0,
            });
        }
        for from in loose {
            if waiting.is_empty() || trips == PICK_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, from) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let pile = self.piles[&from];
            let free = pile.amount - pile.reserved;
            let (plan, _) = self.plan_trips(from, pile.material, free, 1, None);
            let Some(&(to, amount)) = plan.first() else {
                continue;
            };
            let Some((cid, path)) = self.nearest_waiting(from, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            self.begin_haul(cid, path, Haul::single(from, to, pile.material, amount));
        }
    }

    /// Piles of berries and fallen fruit in the Gather zone, outside any
    /// stockpile, with goods nobody has claimed.
    fn loose_gatherables(&self) -> Vec<Pos> {
        self.gather_zone
            .iter()
            .copied()
            .filter(|p| {
                !self.stockpile.contains(p)
                    && self.piles.get(p).is_some_and(|pile| {
                        GATHERED.contains(&pile.material) && pile.amount > pile.reserved
                    })
            })
            .collect()
    }

    /// Picks the bush under a citizen, leaving the berries on the ground.
    pub(super) fn work_forage(&mut self, cid: CitizenId) {
        let needed = self.work_ticks(cid, Labors::FARMING, PICK_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (at, forage) = (citizen.pos, citizen.forage.expect("called for pickers"));
        let ripe = self.plants.get(&at).is_some_and(|b| b.ripe);
        if at != forage.bush || !ripe {
            self.drop_forage(cid);
            return;
        }
        let fruit = self.plants[&at].kind.windfall();
        if fruit.is_some() && !self.reach_up(cid) {
            return;
        }
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.skills.practice(Labors::FARMING);
        if forage.progress + 1 < needed {
            citizen.forage = Some(Forage {
                progress: forage.progress + 1,
                ..forage
            });
            return;
        }
        citizen.forage = None;
        let bush = self.plants.get_mut(&at).expect("checked");
        bush.ripe = false;
        bush.rest = if fruit.is_some() {
            BARE_TILL_NEXT_YEAR
        } else {
            REGROW_DAYS
        };
        bush.picker = None;
        self.plants_version += 1;
        self.goods_version += 1;
        match fruit {
            Some(material) => self.drop_goods(at, material, FRUIT_PER_TREE),
            None => {
                let kind = self.plants[&at].kind;
                self.drop_goods(at, kind.picked(), BERRIES_PER_PICK)
            }
        }
    }

    /// Pickers only on bushes in the Gather zone, pickers and bushes
    /// pointing at each other.
    pub(super) fn plants_consistent(&self) -> Result<(), Pos> {
        for (&p, plant) in &self.plants {
            let picker = plant.picker.is_none_or(|cid| {
                self.gather_zone.contains(&p)
                    && self
                        .citizens
                        .get(cid)
                        .and_then(|c| c.forage)
                        .is_some_and(|f| f.bush == p)
            });
            if !picker {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(f) = c.forage
                && self
                    .plants
                    .get(&f.bush)
                    .is_none_or(|b| b.picker != Some(cid))
            {
                return Err(f.bush);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::Tile as T;

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn meadow() -> World {
        let mut w = testkit::hall();
        for y in 0..16 {
            for x in 0..40 {
                w.map.set(at(x, y), T::new(material::SOIL, Shape::Floor));
                for z in Z + 1..w.map.size().2 {
                    w.map
                        .set(Pos::new(x, y, z), T::new(material::AIR, Shape::Open));
                }
            }
        }
        w.map.reveal_from([at(0, 0), Pos::new(0, 0, Z + 1)]);
        w
    }

    #[test]
    fn each_plant_has_its_name_age_and_fruit() {
        let names = PlantKind::ALL.map(PlantKind::name);
        assert_eq!(
            names,
            [
                "grass",
                "shrub",
                "berry bush",
                "apple tree",
                "pear tree",
                "dimcap"
            ]
        );
        let ages = PlantKind::ALL.map(PlantKind::grown_at);
        assert_eq!(ages, [4, 20, 30, 120, 120, 10]);
        let ripe = PlantKind::ALL.map(PlantKind::first_ripe);
        assert_eq!(ripe, [8, 8, 4, 8, 8, 3]);
        assert_eq!(PlantKind::Dimcap.picked(), material::DIMCAP);
        assert_eq!(PlantKind::Berrybush.picked(), material::BERRIES);
        assert!(PlantKind::Dimcap.cave());
        assert!(!PlantKind::Apple.cave());
        let seeding = PlantKind::ALL.map(PlantKind::seeding);
        assert_eq!(
            seeding,
            [
                (0.1, 2),
                (0.012, 3),
                (0.006, 3),
                (0.003, 4),
                (0.003, 4),
                (0.004, 2)
            ]
        );
    }

    #[test]
    fn plants_stand_on_soil_under_the_sky_and_cave_plants_on_cavern_floor_under_a_roof() {
        let mut w = meadow();
        assert!(w.plantable(at(3, 3), PlantKind::Grass));
        assert!(!w.plantable(at(3, 3), PlantKind::Dimcap));
        w.map.set(at(4, 3), T::new(material::STONE, Shape::Floor));
        assert!(!w.plantable(at(4, 3), PlantKind::Grass));
        w.map
            .set(Pos::new(3, 3, Z + 1), T::new(material::STONE, Shape::Wall));
        assert!(!w.plantable(at(3, 3), PlantKind::Grass));
        w.map
            .set(at(5, 3), T::new(material::CAVERN_UPPER, Shape::Floor));
        assert!(!w.plantable(at(5, 3), PlantKind::Dimcap));
        w.map
            .set(Pos::new(5, 3, Z + 1), T::new(material::STONE, Shape::Wall));
        assert!(w.plantable(at(5, 3), PlantKind::Dimcap));
        assert!(!w.plantable(at(5, 3), PlantKind::Grass));
        w.map.set(at(6, 3), T::new(material::SOIL, Shape::Wall));
        assert!(!w.plantable(at(6, 3), PlantKind::Grass));
    }

    #[test]
    fn a_wild_plant_needs_room_and_a_revealed_tile_unless_it_is_a_cave_plant() {
        let mut w = meadow();
        w.plant_wild(at(3, 3), PlantKind::Grass, false);
        assert!(w.plants.contains_key(&at(3, 3)));
        let v = w.plants_version;
        w.plant_wild(at(3, 3), PlantKind::Grass, true);
        assert!(!w.plants[&at(3, 3)].grown());
        assert_eq!(w.plants_version, v);
        w.stockpile.insert(at(4, 3));
        w.plant_wild(at(4, 3), PlantKind::Grass, false);
        assert!(!w.plants.contains_key(&at(4, 3)));
        let hidden = at(5, 3);
        w.map.set(
            hidden,
            T::new(material::SOIL, Shape::Floor).with_revealed(false),
        );
        w.plant_wild(hidden, PlantKind::Grass, false);
        assert!(!w.plants.contains_key(&hidden));
        let cave = at(6, 3);
        w.map.set(
            cave,
            T::new(material::CAVERN_UPPER, Shape::Floor).with_revealed(false),
        );
        w.map
            .set(Pos::new(6, 3, Z + 1), T::new(material::STONE, Shape::Wall));
        w.plant_wild(cave, PlantKind::Dimcap, false);
        assert!(w.plants.contains_key(&cave));
    }

    fn seeded(kind: PlantKind, grown: bool, season: Season, days: u64) -> usize {
        let mut w = meadow();
        w.plant_wild(at(20, 8), kind, grown);
        for d in 0..days {
            w.tick = d * 7919;
            w.seed_plants(season);
        }
        w.plants.len()
    }

    #[test]
    fn grown_plants_seed_outside_winter_and_seedlings_never() {
        assert!(seeded(PlantKind::Grass, true, Season::Summer, 100) > 1);
        assert_eq!(seeded(PlantKind::Grass, true, Season::Winter, 100), 1);
        assert_eq!(seeded(PlantKind::Grass, false, Season::Summer, 100), 1);
        assert_eq!(seeded(PlantKind::Grass, false, Season::Winter, 100), 1);
    }

    #[test]
    fn seeding_follows_the_daily_odds() {
        let days = 10;
        assert_eq!(seeded(PlantKind::Pear, true, Season::Summer, days), 1);
        assert!(seeded(PlantKind::Grass, true, Season::Summer, days) <= 5);
    }

    #[test]
    fn a_cave_plant_seeds_in_winter() {
        let mut w = meadow();
        for x in 0..40 {
            for y in 0..16 {
                w.map
                    .set(at(x, y), T::new(material::CAVERN_UPPER, Shape::Floor));
                w.map
                    .set(Pos::new(x, y, Z + 1), T::new(material::STONE, Shape::Wall));
            }
        }
        w.plant_wild(at(20, 8), PlantKind::Dimcap, true);
        for d in 0..3000 {
            w.tick = d * 7919;
            w.seed_plants(Season::Winter);
        }
        assert_eq!(w.plants.len(), 1, "sealed caverns seed nothing");
        w.caverns_found[0] = true;
        for d in 0..3000 {
            w.tick = d * 7919;
            w.seed_plants(Season::Winter);
        }
        assert!(w.plants.len() > 1);
    }

    /// The meadow's east half made rough rock floor under a roof, with the
    /// last column smoothed; the west half stays soil under the sky.
    fn underground() -> World {
        let mut w = meadow();
        for y in 0..16 {
            for x in 20..40 {
                let floor = T::new(material::STONE, Shape::Floor).with_revealed(true);
                w.map.set(at(x, y), floor);
                w.map
                    .set(Pos::new(x, y, Z + 2), T::new(material::STONE, Shape::Wall));
            }
            w.smoothed.insert(at(39, y));
        }
        w
    }

    fn sprout(w: &mut World, days: u64) {
        for d in 0..days {
            w.tick = d * 7919;
            w.sprout_mushrooms();
        }
    }

    #[test]
    fn no_mushroom_sprouts_before_a_cavern_is_broken_into() {
        let mut w = underground();
        sprout(&mut w, 400);
        assert!(w.plants.is_empty());
    }

    #[test]
    fn after_a_breach_mushrooms_sprout_on_rough_underground_floor_only() {
        let mut w = underground();
        w.caverns_found[1] = true;
        sprout(&mut w, 400);
        assert!(w.plants.len() > 5, "{}", w.plants.len());
        for (&p, plant) in &w.plants {
            assert_eq!(plant.kind, PlantKind::Dimcap);
            assert!((20..39).contains(&p.x), "{p:?} is not rough floor");
            assert_eq!(p.z, Z);
            assert!(!plant.grown(), "a sprout starts young");
        }
        for &p in w.plants.keys() {
            let near = w
                .plants
                .keys()
                .filter(|q| {
                    (q.x - p.x).abs() <= MUSHROOM_ROOM && (q.y - p.y).abs() <= MUSHROOM_ROOM
                })
                .count();
            assert!(near <= MUSHROOM_CROWD + 2, "{p:?} stands in a crowd");
        }
    }

    #[test]
    fn a_built_wooden_floor_underground_grows_no_mushrooms() {
        let mut w = underground();
        w.caverns_found[0] = true;
        for y in 0..16 {
            for x in 20..40 {
                let floor = T::new(material::WOOD, Shape::Floor).with_revealed(true);
                w.map.set(at(x, y), floor);
            }
        }
        sprout(&mut w, 400);
        assert!(w.plants.is_empty());
    }

    #[test]
    fn mushrooms_skip_unseen_and_occupied_floor() {
        let mut w = underground();
        w.caverns_found[0] = true;
        for y in 0..16 {
            for x in 20..39 {
                if x % 2 == 0 {
                    w.map.set(
                        at(x, y),
                        T::new(material::STONE, Shape::Floor).with_revealed(false),
                    );
                } else {
                    w.stockpile.insert(at(x, y));
                }
            }
        }
        sprout(&mut w, 400);
        assert!(w.plants.is_empty());
    }

    #[test]
    fn smoothing_the_floor_takes_its_mushroom() {
        let mut w = underground();
        let p = at(25, 5);
        w.plant_wild(p, PlantKind::Dimcap, true);
        assert!(w.plants.contains_key(&p));
        w.grow_plants();
        assert!(w.plants.contains_key(&p), "rough floor keeps it");
        w.smoothed.insert(p);
        w.grow_plants();
        assert!(!w.plants.contains_key(&p));
        assert!(!w.plantable(p, PlantKind::Dimcap));
    }

    #[test]
    fn a_wild_mushroom_is_gathered_into_mushroom_food() {
        let mut w = underground();
        w.caverns_found[0] = true;
        let p = at(25, 5);
        w.plant_wild(p, PlantKind::Dimcap, true);
        w.plants.get_mut(&p).unwrap().ripe = true;
        w.gather_zone.insert(p);
        let c = testkit::citizen(&mut w, 25, 5);
        w.citizens.get_mut(c).unwrap().labors = Labors::FARMING;
        w.assign_forage();
        for _ in 0..200 {
            w.work_forage(c);
            if w.citizens.get(c).unwrap().forage.is_none() {
                break;
            }
        }
        let pile = w.piles[&p];
        assert_eq!(pile.material, material::DIMCAP);
        assert_eq!(pile.amount, BERRIES_PER_PICK);
        assert_eq!(material::food_group(pile.material), 3);
        assert!(material::is_base_food(pile.material));
    }

    #[test]
    fn picking_takes_the_ticks_it_needs_then_leaves_the_fruit() {
        let mut w = meadow();
        w.plant_wild(at(5, 5), PlantKind::Berrybush, true);
        w.plants.get_mut(&at(5, 5)).unwrap().ripe = true;
        w.gather_zone.insert(at(5, 5));
        let c = testkit::citizen(&mut w, 5, 5);
        w.citizens.get_mut(c).unwrap().labors = Labors::FARMING;
        w.assign_forage();
        let need = w.work_ticks(c, Labors::FARMING, PICK_TICKS);
        assert!(need > 1);
        for i in 1..need {
            w.work_forage(c);
            assert_eq!(w.citizens.get(c).unwrap().forage.unwrap().progress, i);
        }
        assert!(w.plants[&at(5, 5)].ripe);
        let (goods, plants) = (w.goods_version, w.plants_version);
        w.work_forage(c);
        assert_eq!(w.goods_version, goods + 2, "picked and dropped");
        assert_eq!(w.plants_version, plants + 1);
        assert!(w.citizens.get(c).unwrap().forage.is_none());
        assert!(!w.plants[&at(5, 5)].ripe);
        assert_eq!(w.plants[&at(5, 5)].rest, REGROW_DAYS);
        assert_eq!(w.piles[&at(5, 5)].amount, BERRIES_PER_PICK);
    }

    #[test]
    fn mushrooms_come_up_somewhere_else_every_time() {
        let came_up: std::collections::BTreeSet<Vec<Pos>> = (0..1024)
            .map(|tick| {
                let mut w = underground();
                w.caverns_found[1] = true;
                w.tick = tick;
                w.sprout_mushrooms();
                w.plants.keys().copied().collect()
            })
            .collect();
        assert!(came_up.len() > 64, "{}", came_up.len());
    }
}
