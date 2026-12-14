//! Farm plots. A plot is a floor tile set aside for one crop at a time,
//! and which crop depends on the light:
//!
//! - under the open sky, on soil, a plot grows sunroot,
//! - under a roof, on soil or stone, it grows dimcap, a cave crop.
//!
//! A citizen with the farming labor plants an empty plot, and once the
//! crop is ripe harvests it, leaving the crop on the plot for haulers.
//! Crops grow one step every growth pass, with the trees. Both crops are
//! eaten as they are. Seeds and seasons come later, so planting needs
//! nothing and a plot grows all year.

use super::{CitizenId, World};
use crate::{Area, Event, Labors, MaterialId, Pos, Shape, material};

pub const PLANT_TICKS: u32 = 15;
pub const HARVEST_TICKS: u32 = 15;
/// Farmers one assignment pass sends out.
pub const FARM_TRIPS_PER_PASS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

    /// Units one harvest gives.
    pub fn harvest(self) -> u16 {
        match self {
            CropKind::Sunroot => 3,
            CropKind::Dimcap => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub kind: CropKind,
    pub growth: u16,
}

impl Crop {
    pub fn ripe(&self) -> bool {
        self.growth >= self.kind.ripe_at()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plot {
    pub crop: Option<Crop>,
    pub farmer: Option<CitizenId>,
}

impl Plot {
    fn needs_work(&self) -> bool {
        self.farmer.is_none() && self.crop.is_none_or(|c| c.ripe())
    }
}

/// A farmer's work on one plot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Farm {
    pub plot: Pos,
    pub progress: u32,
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
            (false, material::SOIL | material::STONE) => Some(CropKind::Dimcap),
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
            let c = self.citizens.get_mut(cid).expect("farmers are live");
            c.farm = None;
            c.path.clear();
        }
    }

    pub(super) fn grow_crops(&mut self) {
        for plot in self.farms.values_mut() {
            if let Some(crop) = &mut plot.crop
                && !crop.ripe()
            {
                crop.growth += 1;
                if crop.ripe() {
                    self.farms_version += 1;
                }
            }
        }
    }

    /// Sends idle farmers to the nearest plots to plant or harvest.
    /// Regions with no farmer waiting are skipped without a search.
    pub(super) fn assign_farms(&mut self) {
        let work: Vec<Pos> = self
            .farms
            .iter()
            .filter(|(_, plot)| plot.needs_work())
            .map(|(&p, _)| p)
            .collect();
        if work.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::FARMING);
        let mut trips = 0;
        for p in work {
            if waiting.is_empty() || trips == FARM_TRIPS_PER_PASS {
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
            self.farms.get_mut(&p).expect("listed").farmer = Some(cid);
            let c = self.citizens.get_mut(cid).expect("live");
            c.path = path;
            c.farm = Some(Farm {
                plot: p,
                progress: 0,
            });
        }
    }

    /// Plants or harvests the plot under a farmer.
    pub(super) fn work_farm(&mut self, cid: CitizenId) {
        let c = self.citizens.get_mut(cid).expect("live");
        let (at, farm) = (c.pos, c.farm.expect("called for farmers"));
        if at != farm.plot {
            self.drop_farm(cid);
            return;
        }
        let crop = self.farms.get(&at).expect("farms keep their plot").crop;
        let ticks = if crop.is_some() {
            HARVEST_TICKS
        } else {
            PLANT_TICKS
        };
        if farm.progress + 1 < ticks {
            c.farm = Some(Farm {
                progress: farm.progress + 1,
                ..farm
            });
            return;
        }
        c.farm = None;
        let kind = self.crop_for(at).expect("unfarmable plots are dropped");
        let plot = self.farms.get_mut(&at).expect("listed");
        plot.farmer = None;
        self.farms_version += 1;
        match crop {
            None => {
                plot.crop = Some(Crop { kind, growth: 0 });
                self.events.push(Event::Planted { at, crop: kind });
            }
            Some(crop) => {
                plot.crop = None;
                let amount = crop.kind.harvest();
                self.drop_goods(at, crop.kind.material(), amount);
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
        if let Some(plot) = self.farms.get_mut(&farm.plot) {
            plot.farmer = None;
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
