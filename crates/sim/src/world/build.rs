//! Constructions. Planned furniture is a site. A builder fetches stone or
//! ore to it a load at a time, in any mix, reserving each load at its
//! pile like a haul, then puts the piece together standing on the site.

use std::collections::BTreeMap;

use super::{CARRY, CitizenId, Furniture, World};
use crate::{Area, Event, Labors, MaterialId, Pos, Shape, material};

/// Units a piece takes.
pub const BUILD_COST: u16 = 3;
/// What pieces are built from.
pub const BUILD_MATERIALS: [MaterialId; 2] = [material::STONE, material::ORE];
/// Ticks of work to put a supplied piece together.
pub const BUILD_TICKS: u32 = 40;
/// Builders one assignment pass sends out.
pub const BUILD_TRIPS_PER_PASS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub furniture: Furniture,
    /// Units brought of each of [`BUILD_MATERIALS`].
    pub delivered: [u16; BUILD_MATERIALS.len()],
    pub builder: Option<CitizenId>,
    pub progress: u32,
}

impl Site {
    pub fn brought(&self) -> u16 {
        self.delivered.iter().sum()
    }

    pub fn supplied(&self) -> bool {
        self.brought() >= BUILD_COST
    }

    fn wanted(&self) -> u16 {
        BUILD_COST - self.brought()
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

fn slot(m: MaterialId) -> Option<usize> {
    BUILD_MATERIALS.iter().position(|&b| b == m)
}

fn is_build_material(m: MaterialId) -> bool {
    slot(m).is_some()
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
                    delivered: [0; BUILD_MATERIALS.len()],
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
        for (m, amount) in BUILD_MATERIALS.into_iter().zip(site.delivered) {
            self.drop_goods(p, m, amount);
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
        if let Some(fetch) = build.fetch {
            self.release_fetch(at, fetch);
        }
    }

    /// Puts a carried load down at `at`, or frees the units a load still
    /// to be picked up reserved.
    pub(super) fn release_fetch(&mut self, at: Pos, fetch: Fetch) {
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

    /// A load of up to `want` units from the nearest pile from `start`
    /// whose material `accepts` takes, with the path to it.
    pub(super) fn supply_for(
        &mut self,
        start: Pos,
        want: u16,
        accepts: impl Fn(MaterialId) -> bool,
        path: &mut Vec<Pos>,
    ) -> Option<Fetch> {
        let piles = &self.piles;
        let found = self.search.best(&self.map, start, path, 0, |p| {
            let pile = piles.get(&p)?;
            (accepts(pile.material) && pile.amount > pile.reserved).then_some((
                0,
                (
                    pile.material,
                    (pile.amount - pile.reserved).min(want).min(CARRY),
                ),
            ))
        });
        found.map(|(from, (_, (material, amount)))| Fetch {
            from,
            material,
            amount,
            carrying: false,
        })
    }

    /// Unreserved goods by region label and material.
    pub(super) fn unreserved_by_region(&self) -> BTreeMap<(u32, MaterialId), u32> {
        let mut out = BTreeMap::new();
        for (&p, pile) in &self.piles {
            if pile.amount > pile.reserved
                && let Some(region) = self.reach.region(&self.map, p)
            {
                *out.entry((region, pile.material)).or_default() +=
                    u32::from(pile.amount - pile.reserved);
            }
        }
        out
    }

    /// Takes a reserved load off its pile and sends the citizen with it to
    /// `to`. False if `to` cannot be reached from here.
    pub(super) fn pick_up(&mut self, cid: CitizenId, fetch: Fetch, to: Pos) -> bool {
        let src = self
            .piles
            .get_mut(&fetch.from)
            .expect("reserved piles stay");
        src.amount -= fetch.amount;
        src.reserved -= fetch.amount;
        self.prune(fetch.from);
        self.goods_version += 1;
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == to).then_some((0, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        found.is_some()
    }

    pub(super) fn reserve(&mut self, fetch: Fetch) {
        self.piles.get_mut(&fetch.from).expect("found").reserved += fetch.amount;
        self.goods_version += 1;
    }

    /// Sends idle builders to sites nobody works. A supplied site gets its
    /// nearest builder. One still short looks for its nearest usable pile,
    /// and the builder nearest that pile fetches from it. Regions with no
    /// builder or no material left are skipped without a search, so a
    /// pass costs a few short searches however many sites wait.
    pub(super) fn assign_builds(&mut self) {
        if self.sites.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::BUILDING);
        if waiting.is_empty() {
            return;
        }
        let mut supplies = self.unreserved_by_region();
        let open: Vec<Pos> = self
            .sites
            .iter()
            .filter(|(_, s)| s.builder.is_none())
            .map(|(&p, _)| p)
            .collect();
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == BUILD_TRIPS_PER_PASS {
                break;
            }
            let site = self.sites[&p];
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let (meet, fetch) = if site.supplied() {
                (p, None)
            } else {
                let left: u32 = BUILD_MATERIALS
                    .iter()
                    .filter_map(|&m| supplies.get(&(region, m)))
                    .sum();
                if left == 0 {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.supply_for(p, site.wanted(), is_build_material, &mut path);
                self.scratch_path = path;
                let fetch = found.expect("the region has unreserved material");
                *supplies
                    .get_mut(&(region, fetch.material))
                    .expect("counted") -= u32::from(fetch.amount);
                (fetch.from, Some(fetch))
            };
            let (cid, path) = self
                .nearest_waiting(meet, 1, &mut waiting)
                .pop()
                .expect("the region has a builder waiting");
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
                let found = self.pick_up(cid, fetch, build.site);
                self.citizens.get_mut(cid).expect("live").build = Some(Build {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..build
                });
                if !found {
                    self.drop_build(cid);
                }
            }
            _ if at != build.site => self.drop_build(cid),
            Some(fetch) => {
                let site = self
                    .sites
                    .get_mut(&build.site)
                    .expect("builds keep their site");
                site.delivered[slot(fetch.material).expect("fetches carry building material")] +=
                    fetch.amount;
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
                    let found = self.supply_for(at, site.wanted(), is_build_material, &mut path);
                    let citizen = self.citizens.get_mut(cid).expect("live");
                    citizen.path = path;
                    match found {
                        Some(fetch) => {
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
                self.add_workshop(build.site, furniture);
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
            let supplies = site.brought() <= BUILD_COST;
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
                        f.amount > 0
                            && slot(f.material).is_some()
                            && s.brought() + f.amount <= BUILD_COST
                    })
            });
            if !fits {
                return Err(b.site);
            }
        }
        Ok(())
    }
}
