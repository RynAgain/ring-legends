//! Constructions. Planned furniture is a site. A builder fetches stone or
//! ore to it a load at a time, reserving each load at its pile like a
//! haul, then puts the piece together standing on the site.

use std::collections::BTreeSet;

use super::{CARRY, CitizenId, Furniture, World};
use crate::{Area, Event, Labors, MaterialId, Pos, Shape, material};

/// Units of one material a piece takes.
pub const BUILD_COST: u16 = 3;
/// Ticks of work to put a supplied piece together.
pub const BUILD_TICKS: u32 = 40;
/// Builders one assignment pass sends out.
pub const BUILD_TRIPS_PER_PASS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub furniture: Furniture,
    /// Set by the first load delivered. Later loads match it.
    pub material: Option<MaterialId>,
    pub delivered: u16,
    pub builder: Option<CitizenId>,
    pub progress: u32,
}

impl Site {
    pub fn supplied(&self) -> bool {
        self.delivered >= BUILD_COST
    }

    fn takes(&self, m: MaterialId) -> bool {
        builds_with(m) && self.material.is_none_or(|own| own == m)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Build {
    pub site: Pos,
    pub fetch: Option<Fetch>,
}

/// A load on its way from a pile to a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fetch {
    pub from: Pos,
    pub material: MaterialId,
    pub amount: u16,
    pub carrying: bool,
}

fn builds_with(m: MaterialId) -> bool {
    matches!(m, material::STONE | material::ORE)
}

impl World {
    pub fn sites(&self) -> &std::collections::BTreeMap<Pos, Site> {
        &self.sites
    }

    fn fits_site(&self, p: Pos) -> bool {
        self.map
            .get(p)
            .is_some_and(|t| t.revealed() && t.shape() == Shape::Floor)
            && !self.furniture.contains_key(&p)
            && !self.sites.contains_key(&p)
    }

    pub(super) fn add_site(&mut self, p: Pos, furniture: Furniture) {
        if self.fits_site(p) {
            self.sites.insert(
                p,
                Site {
                    furniture,
                    material: None,
                    delivered: 0,
                    builder: None,
                    progress: 0,
                },
            );
            self.rooms_version += 1;
        }
    }

    /// A site on every free plain floor tile of the area.
    pub(super) fn plan_furniture(&mut self, area: Area, piece: Furniture) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            self.add_site(p, piece);
        }
    }

    /// Removes the sites in `area`. What was delivered goes back on the
    /// ground.
    pub(super) fn cancel_sites(&mut self, area: Area) {
        let hit: Vec<Pos> = self
            .sites
            .keys()
            .copied()
            .filter(|&p| area.contains(p))
            .collect();
        for p in hit {
            self.drop_site(p);
        }
    }

    pub(super) fn drop_site(&mut self, p: Pos) {
        let Some(site) = self.sites.get(&p).copied() else {
            return;
        };
        if let Some(cid) = site.builder {
            self.drop_build(cid);
        }
        self.sites.remove(&p);
        self.rooms_version += 1;
        if let Some(m) = site.material {
            self.drop_goods(p, m, site.delivered);
        }
    }

    /// Ends a citizen's build, releasing the site and any load. A carried
    /// load goes down where they stand.
    pub(super) fn drop_build(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(build) = citizen.build.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(site) = self.sites.get_mut(&build.site) {
            site.builder = None;
        }
        let Some(fetch) = build.fetch else {
            return;
        };
        if fetch.carrying {
            self.drop_goods(at, fetch.material, fetch.amount);
        } else if let Some(src) = self.piles.get_mut(&fetch.from) {
            src.reserved -= fetch.amount;
            self.prune(fetch.from);
        }
        self.goods_version += 1;
    }

    pub(super) fn release_builds(&mut self, affected: impl Fn(&Build) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.build.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_build(cid);
        }
    }

    /// The nearest pile from `start` the site at `site` can use, with the
    /// path to it, its material and the load to take.
    fn supply_for(&mut self, start: Pos, site: Site, path: &mut Vec<Pos>) -> Option<(Pos, Fetch)> {
        let want = BUILD_COST - site.delivered;
        let piles = &self.piles;
        let found = self.search.best(&self.map, start, path, 0, |p| {
            let pile = piles.get(&p)?;
            (site.takes(pile.material) && pile.amount > pile.reserved).then_some((
                0,
                (
                    pile.material,
                    (pile.amount - pile.reserved).min(want).min(CARRY),
                ),
            ))
        });
        found.map(|(from, (_, (material, amount)))| {
            (
                from,
                Fetch {
                    from,
                    material,
                    amount,
                    carrying: false,
                },
            )
        })
    }

    fn reserve(&mut self, fetch: Fetch) {
        self.piles.get_mut(&fetch.from).expect("found").reserved += fetch.amount;
        self.goods_version += 1;
    }

    /// Sends idle builders to sites nobody works. A supplied site gets its
    /// nearest builder. One still short looks for its nearest usable pile,
    /// and the builder nearest that pile fetches from it.
    pub(super) fn assign_builds(&mut self) {
        if self.sites.is_empty() {
            return;
        }
        let mut waiting = std::collections::BTreeMap::<Pos, Vec<CitizenId>>::new();
        for (cid, c) in self.citizens.iter() {
            if c.idle() && c.labors.contains(Labors::BUILDING) {
                waiting.entry(c.pos).or_default().push(cid);
            }
        }
        if waiting.is_empty() {
            return;
        }
        let has_builder = self.regions_with(|_, mark| {
            for &p in waiting.keys() {
                mark(p);
            }
        });
        let mut stocked: BTreeSet<(u32, MaterialId)> = BTreeSet::new();
        for (&p, pile) in &self.piles {
            if builds_with(pile.material)
                && pile.amount > pile.reserved
                && let Some(region) = self.reach.region(&self.map, p)
            {
                stocked.insert((region, pile.material));
            }
        }
        let open: Vec<Pos> = self
            .sites
            .iter()
            .filter(|(_, s)| s.builder.is_none())
            .map(|(&p, _)| p)
            .filter(|&p| self.in_regions(&has_builder, p))
            .collect();
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == BUILD_TRIPS_PER_PASS {
                break;
            }
            let site = self.sites[&p];
            let region = self.reach.region(&self.map, p).expect("in a region");
            let (meet, fetch) = if site.supplied() {
                (p, None)
            } else {
                let can = stocked.iter().any(|&(r, m)| r == region && site.takes(m));
                if !can {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.supply_for(p, site, &mut path);
                self.scratch_path = path;
                let Some((from, fetch)) = found else {
                    continue;
                };
                (from, Some(fetch))
            };
            let Some((cid, path)) = self.nearest_waiting(meet, &mut waiting) else {
                continue;
            };
            trips += 1;
            if let Some(fetch) = fetch {
                self.reserve(fetch);
            }
            self.sites.get_mut(&p).expect("open").builder = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.build = Some(Build { site: p, fetch });
        }
    }

    /// Picks up, delivers, fetches again or builds for a builder at the
    /// end of a path.
    pub(super) fn work_build(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, build) = (citizen.pos, citizen.build.expect("called for builders"));
        match build.fetch {
            Some(fetch) if !fetch.carrying => {
                if at != fetch.from {
                    self.drop_build(cid);
                    return;
                }
                let src = self
                    .piles
                    .get_mut(&fetch.from)
                    .expect("reserved piles stay");
                src.amount -= fetch.amount;
                src.reserved -= fetch.amount;
                self.prune(fetch.from);
                self.goods_version += 1;
                let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                let to = build.site;
                let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                    (p == to).then_some((0, ()))
                });
                let citizen = self.citizens.get_mut(cid).expect("live");
                citizen.path = path;
                citizen.build = Some(Build {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..build
                });
                if found.is_none() {
                    self.drop_build(cid);
                }
            }
            _ if at != build.site => self.drop_build(cid),
            Some(fetch) => {
                let site = self
                    .sites
                    .get_mut(&build.site)
                    .expect("builds keep their site");
                site.delivered += fetch.amount;
                site.material = Some(fetch.material);
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").build = Some(Build {
                    fetch: None,
                    ..build
                });
            }
            None => {
                let site = self.sites[&build.site];
                if !site.supplied() {
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let found = self.supply_for(at, site, &mut path);
                    let citizen = self.citizens.get_mut(cid).expect("live");
                    citizen.path = path;
                    match found {
                        Some((_, fetch)) => {
                            self.reserve(fetch);
                            self.citizens.get_mut(cid).expect("live").build = Some(Build {
                                fetch: Some(fetch),
                                ..build
                            });
                        }
                        None => self.drop_build(cid),
                    }
                    return;
                }
                let site = self.sites.get_mut(&build.site).expect("live");
                site.progress += 1;
                if site.progress < BUILD_TICKS {
                    return;
                }
                let furniture = site.furniture;
                self.sites.remove(&build.site);
                self.furniture.insert(build.site, furniture);
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").build = None;
                self.events.push(Event::Built {
                    at: build.site,
                    furniture,
                });
            }
        }
    }

    /// Sites on free plain floor with sound supplies, each builder and
    /// site pointing at each other.
    pub(super) fn sites_consistent(&self) -> Result<(), Pos> {
        for (&p, site) in &self.sites {
            let on_floor = self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor);
            let supplies = site.delivered <= BUILD_COST
                && site.material.is_some() == (site.delivered > 0)
                && site.material.is_none_or(builds_with);
            let builder = site.builder.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.build)
                    .is_some_and(|b| b.site == p)
            });
            if !on_floor || self.furniture.contains_key(&p) || !supplies || !builder {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            let Some(b) = c.build else { continue };
            let site = self.sites.get(&b.site);
            let fits = site.is_some_and(|s| {
                s.builder == Some(cid)
                    && b.fetch.is_none_or(|f| {
                        f.amount > 0 && s.takes(f.material) && s.delivered + f.amount <= BUILD_COST
                    })
            });
            if !fits {
                return Err(b.site);
            }
        }
        Ok(())
    }
}
