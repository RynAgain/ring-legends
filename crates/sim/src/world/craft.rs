//! Workshops. A workshop is furniture, planned and built like a bed. It
//! holds a count of orders. A citizen with the crafting labor fetches the
//! recipe's input a load at a time, works it at the bench and leaves the
//! product there, where haulers pick it up like any loose goods.

use std::collections::BTreeMap;

use super::{CitizenId, Fetch, Furniture, World};
use crate::{Event, Labors, MaterialId, Pos, material};

/// Crafters one assignment pass sends out.
pub const CRAFT_TRIPS_PER_PASS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkshopKind {
    Stonecutter,
    Smelter,
}

/// What one order takes and makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
    pub input: MaterialId,
    pub cost: u16,
    pub ticks: u32,
    pub output: MaterialId,
    pub makes: u16,
}

impl WorkshopKind {
    pub const ALL: [WorkshopKind; 2] = [WorkshopKind::Stonecutter, WorkshopKind::Smelter];

    pub fn recipe(self) -> Recipe {
        match self {
            WorkshopKind::Stonecutter => Recipe {
                input: material::STONE,
                cost: 2,
                ticks: 60,
                output: material::BLOCK,
                makes: 2,
            },
            WorkshopKind::Smelter => Recipe {
                input: material::ORE,
                cost: 2,
                ticks: 80,
                output: material::METAL,
                makes: 1,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workshop {
    pub kind: WorkshopKind,
    /// Orders still to make.
    pub orders: u16,
    /// Input brought for the current order.
    pub held: u16,
    pub worker: Option<CitizenId>,
    pub progress: u32,
}

impl Workshop {
    fn new(kind: WorkshopKind) -> Workshop {
        Workshop {
            kind,
            orders: 0,
            held: 0,
            worker: None,
            progress: 0,
        }
    }

    pub fn supplied(&self) -> bool {
        self.held >= self.kind.recipe().cost
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Craft {
    pub shop: Pos,
    pub fetch: Option<Fetch>,
}

impl World {
    pub fn workshops(&self) -> &BTreeMap<Pos, Workshop> {
        &self.workshops
    }

    /// Adds the workshop record for a piece put at `at`.
    pub(super) fn add_workshop(&mut self, at: Pos, piece: Furniture) {
        if let Furniture::Workshop(kind) = piece {
            self.workshops.insert(at, Workshop::new(kind));
        }
    }

    /// Removes the workshop at `at`, sending its crafter off and putting
    /// the input it held back on the ground.
    pub(super) fn drop_workshop(&mut self, at: Pos) {
        let Some(shop) = self.workshops.get(&at).copied() else {
            return;
        };
        if let Some(cid) = shop.worker {
            self.drop_craft(cid);
        }
        self.workshops.remove(&at);
        self.drop_goods(at, shop.kind.recipe().input, shop.held);
    }

    pub(super) fn set_orders(&mut self, at: Pos, orders: u16) {
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        shop.orders = orders;
        let worker = shop.worker.filter(|_| orders == 0);
        self.rooms_version += 1;
        if let Some(cid) = worker {
            self.drop_craft(cid);
        }
    }

    /// Ends a citizen's craft, releasing the workshop and any load.
    pub(super) fn drop_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(craft) = citizen.craft.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(shop) = self.workshops.get_mut(&craft.shop) {
            shop.worker = None;
        }
        if let Some(fetch) = craft.fetch {
            self.release_fetch(at, fetch);
        }
    }

    pub(super) fn release_crafts(&mut self, affected: impl Fn(&Craft) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.craft.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_craft(cid);
        }
    }

    /// Sends idle crafters to workshops with orders and nobody working.
    /// A supplied workshop gets its nearest crafter. One still short
    /// looks for its nearest pile of input, and the crafter nearest that
    /// pile fetches from it. As with builds, regions with no crafter or
    /// no input left are skipped without a search.
    pub(super) fn assign_crafts(&mut self) {
        if self.workshops.is_empty() {
            return;
        }
        let open: Vec<Pos> = self
            .workshops
            .iter()
            .filter(|(_, w)| w.orders > 0 && w.worker.is_none())
            .map(|(&p, _)| p)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::CRAFTING);
        if waiting.is_empty() {
            return;
        }
        let mut supplies = self.unreserved_by_region();
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == CRAFT_TRIPS_PER_PASS {
                break;
            }
            let shop = self.workshops[&p];
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let recipe = shop.kind.recipe();
            let (meet, fetch) = if shop.supplied() {
                (p, None)
            } else {
                let Some(left) = supplies
                    .get_mut(&(region, recipe.input))
                    .filter(|l| **l > 0)
                else {
                    continue;
                };
                let mut path = std::mem::take(&mut self.scratch_path);
                let input = recipe.input;
                let want = recipe.cost - shop.held;
                let found = self.supply_for(p, |m| if m == input { want } else { 0 }, &mut path);
                self.scratch_path = path;
                let fetch = found.expect("the region has unreserved input");
                *left -= u32::from(fetch.amount);
                (fetch.from, Some(fetch))
            };
            let (cid, path) = self
                .nearest_waiting(meet, 1, &mut waiting)
                .pop()
                .expect("the region has a crafter waiting");
            trips += 1;
            if let Some(fetch) = fetch {
                self.reserve(fetch);
            }
            self.workshops.get_mut(&p).expect("open").worker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft { shop: p, fetch });
        }
    }

    /// Picks up, delivers, fetches again or works for a crafter at the
    /// end of a path.
    pub(super) fn work_craft(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, craft) = (citizen.pos, citizen.craft.expect("called for crafters"));
        match craft.fetch {
            Some(fetch) if !fetch.carrying => {
                if at != fetch.from {
                    self.drop_craft(cid);
                    return;
                }
                let found = self.pick_up(cid, fetch, craft.shop);
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..craft
                });
                if !found {
                    self.drop_craft(cid);
                }
            }
            _ if at != craft.shop => self.drop_craft(cid),
            Some(fetch) => {
                let shop = self
                    .workshops
                    .get_mut(&craft.shop)
                    .expect("crafts keep their workshop");
                shop.held += fetch.amount;
                self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                    fetch: None,
                    ..craft
                });
            }
            None => {
                let shop = self.workshops[&craft.shop];
                let recipe = shop.kind.recipe();
                if !shop.supplied() {
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let input = recipe.input;
                    let want = recipe.cost - shop.held;
                    let found =
                        self.supply_for(at, |m| if m == input { want } else { 0 }, &mut path);
                    self.citizens.get_mut(cid).expect("live").path = path;
                    match found {
                        Some(fetch) => {
                            self.reserve(fetch);
                            self.citizens.get_mut(cid).expect("live").craft = Some(Craft {
                                fetch: Some(fetch),
                                ..craft
                            });
                        }
                        None => self.drop_craft(cid),
                    }
                    return;
                }
                let shop = self.workshops.get_mut(&craft.shop).expect("live");
                shop.progress += 1;
                if shop.progress < recipe.ticks {
                    return;
                }
                shop.progress = 0;
                shop.held -= recipe.cost;
                shop.orders -= 1;
                shop.worker = None;
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").craft = None;
                self.goods_version += 1;
                self.drop_goods(craft.shop, recipe.output, recipe.makes);
                self.events.push(Event::Crafted {
                    at: craft.shop,
                    material: recipe.output,
                    amount: recipe.makes,
                });
            }
        }
    }

    /// A workshop record for every workshop piece and no other, input
    /// within the recipe, each crafter and workshop pointing at each
    /// other.
    pub(super) fn workshops_consistent(&self) -> Result<(), Pos> {
        for (&p, piece) in &self.furniture {
            let kind = match piece {
                Furniture::Workshop(kind) => Some(*kind),
                _ => None,
            };
            if self.workshops.get(&p).map(|w| w.kind) != kind {
                return Err(p);
            }
        }
        for (&p, shop) in &self.workshops {
            let recipe = shop.kind.recipe();
            let worker = shop.worker.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.craft)
                    .is_some_and(|c| c.shop == p)
            });
            if !self.furniture.contains_key(&p) || shop.held > recipe.cost || !worker {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            let Some(craft) = c.craft else { continue };
            let fits = self.workshops.get(&craft.shop).is_some_and(|w| {
                let recipe = w.kind.recipe();
                w.worker == Some(cid)
                    && w.orders > 0
                    && craft.fetch.is_none_or(|f| {
                        f.amount > 0
                            && f.material == recipe.input
                            && w.held + f.amount <= recipe.cost
                    })
            });
            if !fits {
                return Err(craft.shop);
            }
        }
        Ok(())
    }
}
