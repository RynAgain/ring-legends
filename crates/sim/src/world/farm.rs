//! Farm plots. A plot is a floor tile set aside for one crop at a time,
//! and which crop depends on the light:
//!
//! - under the open sky, on soil, a plot grows sunroot,
//! - under a roof, on soil or mud, it grows dimcap, a cave crop.
//!
//! A citizen with the farming labor fetches a seed and plants an empty
//! plot, and once the crop is ripe harvests it, leaving the crop on the
//! plot and its seeds nearby for haulers. Crops grow one step every
//! growth pass, with the trees. A crop in the wrong light stays on its
//! plot and stops growing: a sunroot under a roof waits for the sky.
//! Both crops are eaten as they are.
//!
//! The year has four seasons. Sunroot is planted in spring and summer,
//! and ripens well before winter; dimcap, out of the weather, is planted
//! all year.

use super::{CitizenId, Fetch, World};
use crate::{Area, Event, Labors, MaterialId, Pos, Shape, material};

pub const PLANT_TICKS: u32 = 15;
pub const HARVEST_TICKS: u32 = 15;
/// Farmers one assignment pass sends out.
pub const FARM_TRIPS_PER_PASS: usize = 4;
pub const SEASON_TICKS: u64 = 5_000;
/// Extra growth steps a fertilized crop takes each growth pass.
pub const FERTILIZED_GROWTH: u16 = 1;
/// An irrigated crop skips one growth step in this many.
const IRRIGATED_EVERY: u16 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];

    pub fn at(tick: u64) -> Season {
        Season::ALL[(tick / SEASON_TICKS % 4) as usize]
    }

    /// The year a tick falls in, from 1.
    pub fn year(tick: u64) -> u64 {
        tick / crate::YEAR_TICKS + 1
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum CropKind {
    Sunroot,
    Dimcap,
}

impl CropKind {
    /// Growth passes from planting to ripe.
    pub fn ripe_at(self) -> u16 {
        match self {
            CropKind::Sunroot => 30,
            CropKind::Dimcap => 40,
        }
    }

    pub fn material(self) -> MaterialId {
        match self {
            CropKind::Sunroot => material::SUNROOT,
            CropKind::Dimcap => material::DIMCAP,
        }
    }

    pub fn seed(self) -> MaterialId {
        match self {
            CropKind::Sunroot => material::SUNROOT_SEED,
            CropKind::Dimcap => material::DIMCAP_SEED,
        }
    }

    /// Seeds one harvest gives: one replants the plot at once and the rest
    /// stay spare, so a farm can spread.
    pub fn seeds(self) -> u16 {
        3
    }

    pub fn plants_in(self, season: Season) -> bool {
        match self {
            CropKind::Sunroot => matches!(season, Season::Spring | Season::Summer),
            CropKind::Dimcap => true,
        }
    }

    /// Units one harvest gives.
    pub fn harvest(self) -> u16 {
        match self {
            CropKind::Sunroot => 3,
            CropKind::Dimcap => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crop {
    pub kind: CropKind,
    pub growth: u16,
}

impl Crop {
    pub fn ripe(&self) -> bool {
        self.growth >= self.kind.ripe_at()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Plot {
    pub crop: Option<Crop>,
    pub farmer: Option<CitizenId>,
    /// Tick fertilizer on the plot runs out.
    pub fertilized_until: u64,
    /// Fertilize it again whenever it runs out and a bin has some.
    pub fertilize: bool,
    /// The crop grew under fertilizer and gives more when harvested.
    pub fed: bool,
    /// A citizen on the way to spread fertilizer.
    pub spreader: Option<CitizenId>,
}

/// A farmer's work on one plot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Farm {
    pub plot: Pos,
    pub progress: u32,
    /// The seed being fetched or carried to an empty plot.
    pub seed: Option<Fetch>,
}

impl World {
    pub fn farms(&self) -> &std::collections::BTreeMap<Pos, Plot> {
        &self.farms
    }

    /// Changes when a plot is added or removed, planted, ripens or is
    /// harvested, so clients know when to redraw.
    pub fn farms_version(&self) -> u64 {
        self.farms_version
    }

    pub fn season(&self) -> Season {
        Season::at(self.tick)
    }

    /// The crop a plot on `p` would grow, if `p` can be farmed at all.
    pub fn crop_for(&self, p: Pos) -> Option<CropKind> {
        let t = self.map.get(p)?;
        if !t.revealed() || t.shape() != Shape::Floor {
            return None;
        }
        let (_, _, sz) = self.map.size();
        let sky = (p.z + 1..sz).all(|z| {
            self.map
                .get(Pos::new(p.x, p.y, z))
                .is_some_and(|t| t.shape() == Shape::Open)
        });
        match (sky, t.material()) {
            (true, material::SOIL) => Some(CropKind::Sunroot),
            (false, m) if material::kind(m) == material::Kind::Soil => Some(CropKind::Dimcap),
            _ => None,
        }
    }

    pub(super) fn set_farm(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            if !on {
                self.drop_plot(p);
                continue;
            }
            let free = !self.farms.contains_key(&p)
                && !self.stockpile.contains(&p)
                && !self.furniture.contains_key(&p)
                && !self.mechs.contains_key(&p)
                && !self.sites.contains_key(&p)
                && !self.planned_sites.contains_key(&p)
                && !self.trees.contains_key(&p);
            if free && self.crop_for(p).is_some() {
                self.farms.insert(p, Plot::default());
                self.farms_version += 1;
            }
        }
    }

    /// Drops plots that a dig at `p` left unfarmable: on `p` itself, or
    /// below it when the dig opened their roof to the sky.
    pub(super) fn drop_unfit_plots(&mut self, p: Pos) {
        for z in (0..=p.z).rev() {
            let q = Pos::new(p.x, p.y, z);
            if self.farms.contains_key(&q) && self.crop_for(q).is_none() {
                self.drop_plot(q);
            }
        }
    }

    /// Removes the plot on `p` and any crop on it.
    pub(super) fn drop_plot(&mut self, p: Pos) {
        let Some(plot) = self.farms.remove(&p) else {
            return;
        };
        self.farms_version += 1;
        if let Some(cid) = plot.farmer {
            self.drop_farm(cid);
        }
        if let Some(cid) = plot.spreader {
            self.drop_compost(cid);
        }
    }

    /// Whether the crop on `p` is in the wrong light for its kind, a
    /// sunroot under a roof or a dimcap in the open, and so does not grow.
    pub fn crop_stalled(&self, p: Pos) -> bool {
        self.farms
            .get(&p)
            .and_then(|plot| plot.crop)
            .is_some_and(|c| {
                self.crop_for(p) != Some(c.kind)
                    || (c.kind == CropKind::Sunroot && self.ground_frozen(p))
            })
    }

    pub(super) fn grow_crops(&mut self) {
        let growing: Vec<Pos> = self
            .farms
            .iter()
            .filter(|&(&p, plot)| plot.crop.is_some_and(|c| !c.ripe()) && !self.crop_stalled(p))
            .map(|(&p, _)| p)
            .collect();
        let tick = self.tick;
        for p in growing {
            let watered = self.irrigated(p);
            let plot = self.farms.get_mut(&p).expect("listed");
            let fertilized = plot.fertilized_until > tick;
            plot.fed |= fertilized;
            let crop = plot.crop.as_mut().expect("listed");
            crop.growth += 1 + if fertilized { FERTILIZED_GROWTH } else { 0 };
            // Every fourth step an irrigated crop takes a second one, a
            // quarter off its time.
            if watered && crop.growth.is_multiple_of(IRRIGATED_EVERY) {
                crop.growth += 1;
            }
            crop.growth = crop.growth.min(crop.kind.ripe_at());
            if crop.ripe() {
                self.farms_version += 1;
            }
        }
    }

    /// Sends idle farmers to harvest ripe plots, and to fetch a seed for
    /// empty plots whose crop is planted this season. Regions with no
    /// farmer waiting, or no seed for the crop, are skipped without a
    /// search.
    pub(super) fn assign_farms(&mut self) {
        let season = self.season();
        let work: Vec<(Pos, Option<CropKind>)> = self
            .farms
            .iter()
            .filter(|(_, plot)| plot.farmer.is_none() && plot.spreader.is_none())
            .filter_map(|(&p, plot)| match plot.crop {
                Some(c) => c.ripe().then_some((p, None)),
                None => self
                    .crop_for(p)
                    .filter(|k| k.plants_in(season))
                    .map(|k| (p, Some(k))),
            })
            .collect();
        if work.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::FARMING);
        if waiting.is_empty() {
            return;
        }
        let mut supplies = None;
        let mut trips = 0;
        for (p, sow) in work {
            if waiting.is_empty() || trips == FARM_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let seed = match sow {
                None => None,
                Some(kind) => {
                    let supplies = supplies.get_or_insert_with(|| self.unreserved_by_region());
                    let left = supplies.entry((region, kind.seed())).or_default();
                    if *left == 0 {
                        continue;
                    }
                    *left -= 1;
                    let mut path = std::mem::take(&mut self.scratch_path);
                    let want = kind.seed();
                    let found = self.supply_for(p, |m| u16::from(m == want), |_| true, &mut path);
                    self.scratch_path = path;
                    Some(found.expect("the region has a seed"))
                }
            };
            let meet = seed.map_or(p, |s| s.from);
            let Some((cid, path)) = self.nearest_waiting_for(p, meet, &mut waiting) else {
                continue;
            };
            trips += 1;
            if let Some(seed) = seed {
                self.reserve(seed);
            }
            self.farms.get_mut(&p).expect("listed").farmer = Some(cid);
            let c = self.citizens.get_mut(cid).expect("live");
            c.path = path;
            c.farm = Some(Farm {
                plot: p,
                progress: 0,
                seed,
            });
        }
    }

    /// Picks up a seed, or plants or harvests the plot under a farmer.
    pub(super) fn work_farm(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let (at, farm) = (c.pos, c.farm.expect("called for farmers"));
        if let Some(seed) = farm.seed
            && !seed.carrying
        {
            if at != seed.from {
                self.drop_farm(cid);
                return;
            }
            let found = self.pick_up(cid, seed, farm.plot);
            self.citizens.get_mut(cid).expect("live").farm = Some(Farm {
                seed: Some(Fetch {
                    carrying: true,
                    ..seed
                }),
                ..farm
            });
            if !found {
                self.drop_farm(cid);
            }
            return;
        }
        if at != farm.plot {
            self.drop_farm(cid);
            return;
        }
        let crop = self.farms.get(&at).expect("farms keep their plot").crop;
        let base = if crop.is_some() {
            HARVEST_TICKS
        } else {
            PLANT_TICKS
        };
        let ticks = self.work_ticks(cid, Labors::FARMING, base);
        let c = self.citizens.get_mut(cid).expect("live");
        c.skills.practice(Labors::FARMING);
        if farm.progress + 1 < ticks {
            c.farm = Some(Farm {
                progress: farm.progress + 1,
                ..farm
            });
            return;
        }
        c.farm = None;
        if crop.is_none() && farm.seed.is_none() {
            // Assigned to harvest, but the crop is gone.
            self.farms.get_mut(&at).expect("listed").farmer = None;
            return;
        }
        let kind = self.crop_for(at).expect("unfarmable plots are dropped");
        let plot = self.farms.get_mut(&at).expect("listed");
        plot.farmer = None;
        self.farms_version += 1;
        match crop {
            None => {
                plot.fed = false;
                plot.crop = Some(Crop { kind, growth: 0 });
                self.events.push(Event::Planted { at, crop: kind });
            }
            Some(crop) => {
                plot.crop = None;
                let bonus = if std::mem::take(&mut plot.fed) {
                    crop.kind.harvest().div_ceil(2)
                } else {
                    0
                };
                let amount = crop.kind.harvest() + bonus;
                self.drop_goods(at, crop.kind.material(), amount);
                self.drop_goods(at, crop.kind.seed(), crop.kind.seeds());
                self.drop_goods(at, material::HAY, super::husbandry::HAY_PER_HARVEST);
                self.goods_version += 1;
                self.events.push(Event::Harvested {
                    at,
                    crop: crop.kind,
                    amount,
                });
            }
        }
    }

    pub(super) fn drop_farm(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let Some(farm) = c.farm.take() else {
            return;
        };
        c.path.clear();
        let at = c.pos;
        if let Some(plot) = self.farms.get_mut(&farm.plot) {
            plot.farmer = None;
        }
        if let Some(seed) = farm.seed {
            self.release_fetch(at, seed);
        }
    }

    pub(super) fn release_farms(&mut self, affected: impl Fn(&Farm) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.farm.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_farm(cid);
        }
    }

    /// Plots on farmable floor with nothing built on them, crops that fit
    /// their plot, each farmer and plot pointing at each other.
    pub(super) fn farms_consistent(&self) -> Result<(), Pos> {
        for (&p, plot) in &self.farms {
            // A crop planted before the light changed keeps growing.
            let fits = self.crop_for(p).is_some()
                && plot.crop.is_none_or(|c| c.growth <= c.kind.ripe_at());
            let built = self.furniture.contains_key(&p)
                || self.sites.contains_key(&p)
                || self.mechs.contains_key(&p)
                || self.stockpile.contains(&p)
                || self.trees.contains_key(&p);
            let farmer = plot.farmer.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.farm)
                    .is_some_and(|f| f.plot == p)
            });
            if !fits || built || !farmer {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(f) = c.farm
                && self
                    .farms
                    .get(&f.plot)
                    .is_none_or(|p| p.farmer != Some(cid))
            {
                return Err(f.plot);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tile;
    use crate::world::fight::tests::{M, Z, scene};

    #[test]
    fn frost_stalls_sunroots_under_the_open_sky_only() {
        let mut w = scene(1, 0);
        let p = Pos::new(M, M + 3, Z);
        w.map.set(
            p,
            Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
        );
        let crop = Crop {
            kind: CropKind::Sunroot,
            growth: 0,
        };
        w.farms.insert(
            p,
            Plot {
                crop: Some(crop),
                ..Plot::default()
            },
        );
        assert_eq!(w.crop_for(p), Some(CropKind::Sunroot));
        assert!(!w.crop_stalled(p));
        w.ice.frozen = true;
        assert!(w.crop_stalled(p));
        w.ice.frozen = false;
        assert!(!w.crop_stalled(p));
    }
}
