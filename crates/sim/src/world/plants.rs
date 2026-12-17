//! Wild plants: grass, shrubs, berry bushes and fruit trees. They stand
//! on soil open to the sky, never block walking, and live by the seasons.
//! The site's biome and climate decide which kinds the ground starts with
//! (`Ground::plants`); after that a plant only ever comes from a plant
//! already on the map, which drops a seedling a few tiles away.
//!
//! Everything runs on the daily step:
//!
//! - a young plant ages until it is grown,
//! - a grown berry bush or fruit tree ripens in its season and a bush
//!   that is picked ripens again after [`REGROW_DAYS`],
//! - fruit left on the plant is gone when its season ends, and the plant
//!   is bare (bushes) or brown (grass) in winter,
//! - grown plants seed a free soil tile within their reach, except in
//!   winter,
//! - a plant whose tile was built on, farmed, dug or roofed is gone.
//!
//! A citizen with the farming labor picks the ripe berries of bushes
//! marked with the Gather order. Fruit on trees is ripe to see but
//! cannot be picked until ladders (03).

use super::{CitizenId, World};
use crate::{Area, Labors, Pos, Rng, Season, Shape, material};

/// Days after being picked before a bush has ripe berries again.
pub const REGROW_DAYS: u8 = 6;
/// Berries one picking gives.
pub const BERRIES_PER_PICK: u16 = 3;
pub const PICK_TICKS: u32 = 15;
/// Pickers one assignment pass sends out.
pub const PICK_TRIPS_PER_PASS: usize = 6;
/// Mixed into the tick to seed each day's seeding.
const SEED_SALT: u64 = 0x2545_f491_4f6c_dd1d;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum PlantKind {
    Grass,
    Shrub,
    Berrybush,
    Apple,
    Pear,
}

impl PlantKind {
    pub const ALL: [PlantKind; 5] = [
        PlantKind::Grass,
        PlantKind::Shrub,
        PlantKind::Berrybush,
        PlantKind::Apple,
        PlantKind::Pear,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PlantKind::Grass => "grass",
            PlantKind::Shrub => "shrub",
            PlantKind::Berrybush => "berry bush",
            PlantKind::Apple => "apple tree",
            PlantKind::Pear => "pear tree",
        }
    }

    /// Days from seedling to grown.
    pub fn grown_at(self) -> u16 {
        match self {
            PlantKind::Grass => 4,
            PlantKind::Shrub => 20,
            PlantKind::Berrybush => 30,
            PlantKind::Apple | PlantKind::Pear => 120,
        }
    }

    /// Whether the plant bears fruit in `season`.
    pub fn bears_in(self, season: Season) -> bool {
        match self {
            PlantKind::Grass | PlantKind::Shrub => false,
            PlantKind::Berrybush | PlantKind::Pear => {
                matches!(season, Season::Summer | Season::Autumn)
            }
            PlantKind::Apple => season == Season::Autumn,
        }
    }

    /// Days into a fruiting season before the first fruit is ripe.
    fn first_ripe(self) -> u8 {
        match self {
            PlantKind::Berrybush => 4,
            _ => 8,
        }
    }

    /// Whether a citizen can pick the fruit now. Tree fruit is out of
    /// reach until ladders (03).
    pub fn pickable(self) -> bool {
        self == PlantKind::Berrybush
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

    /// Bushes marked with the Gather order.
    pub fn marked_plants(&self) -> &std::collections::BTreeSet<Pos> {
        &self.forage_marks
    }

    /// Changes when a plant appears, grows up, ripens, is picked or is
    /// gone, and at each season turn, so clients know when to redraw.
    pub fn plants_version(&self) -> u64 {
        self.plants_version
    }

    /// Soil floor with open air above, where a plant can stand.
    fn plantable(&self, p: Pos) -> bool {
        self.map
            .get(p)
            .is_some_and(|t| t.material() == material::SOIL && t.shape() == Shape::Floor)
            && self
                .map
                .get(p.up())
                .is_some_and(|t| t.shape() == Shape::Open)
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
        if self.plantable(at)
            && self.plant_room(at)
            && !self.plants.contains_key(&at)
            && self.map.get(at).is_some_and(|t| t.revealed())
        {
            self.plants.insert(at, Plant::new(kind, grown));
            self.plants_version += 1;
        }
    }

    /// Marks the pickable bushes in the area for gathering, or unmarks
    /// every bush in it.
    pub(super) fn mark_forage(&mut self, area: Area, on: bool) {
        let hit: Vec<Pos> = self
            .plants
            .iter()
            .filter(|(p, plant)| area.contains(**p) && (!on || plant.kind.pickable()))
            .map(|(&p, _)| p)
            .collect();
        for p in hit {
            if on {
                self.forage_marks.insert(p);
            } else if self.forage_marks.remove(&p)
                && let Some(cid) = self.plants[&p].picker
            {
                self.drop_forage(cid);
            }
            self.plants_version += 1;
        }
    }

    fn drop_plant(&mut self, p: Pos) {
        let Some(plant) = self.plants.remove(&p) else {
            return;
        };
        if let Some(cid) = plant.picker {
            self.drop_forage(cid);
        }
        self.forage_marks.remove(&p);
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
        if self.plants.is_empty() {
            return;
        }
        let season = self.season();
        let mut changed = self.tick.is_multiple_of(crate::SEASON_TICKS);
        let gone: Vec<Pos> = self
            .plants
            .keys()
            .copied()
            .filter(|&p| !self.plantable(p) || !self.plant_room(p))
            .collect();
        changed |= !gone.is_empty();
        for p in gone {
            self.drop_plant(p);
        }
        for plant in self.plants.values_mut() {
            changed |= plant.step(season);
        }
        changed |= self.seed_plants(season);
        if changed {
            self.plants_version += 1;
        }
    }

    /// Each grown plant may drop a seedling on a free tile near it. Winter
    /// is too hard for seedlings.
    fn seed_plants(&mut self, season: Season) -> bool {
        if season == Season::Winter {
            return false;
        }
        let mut rng = Rng::mixed(self.tick ^ SEED_SALT);
        let mut born = Vec::new();
        for (&p, plant) in &self.plants {
            let (odds, reach) = plant.kind.seeding();
            if !plant.grown() || !rng.chance(odds) {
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
            let Some(at) = self.map.top(at.x, at.y) else {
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

    /// Sends idle pickers to the nearest marked bush with ripe berries
    /// that nobody picks.
    pub(super) fn assign_forage(&mut self) {
        let ripe: Vec<Pos> = self
            .forage_marks
            .iter()
            .copied()
            .filter(|p| {
                self.plants
                    .get(p)
                    .is_some_and(|b| b.ripe && b.picker.is_none())
            })
            .collect();
        if ripe.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::FARMING);
        let mut trips = 0;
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
            let Some((cid, path)) = self.nearest_waiting(p, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            self.plants.get_mut(&p).expect("listed").picker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.forage = Some(Forage {
                bush: p,
                progress: 0,
            });
        }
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
        bush.rest = REGROW_DAYS;
        bush.picker = None;
        self.plants_version += 1;
        self.goods_version += 1;
        self.drop_goods(at, material::BERRIES, BERRIES_PER_PICK);
    }

    /// Marks only on pickable plants, pickers and bushes pointing at each
    /// other.
    pub(super) fn plants_consistent(&self) -> Result<(), Pos> {
        for &p in &self.forage_marks {
            if self.plants.get(&p).is_none_or(|b| !b.kind.pickable()) {
                return Err(p);
            }
        }
        for (&p, plant) in &self.plants {
            let picker = plant.picker.is_none_or(|cid| {
                self.forage_marks.contains(&p)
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
