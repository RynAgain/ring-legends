//! Conveyors and warehouses. A belt tile carries one stack of goods one
//! tile the way it faces, in 10 ticks at full power; a chute drops its
//! stack one level down. Each tile holds one stack, and only tiles that
//! hold one are looked at, so empty belts cost nothing. A belt that
//! ends at a stockpile puts the stack in it, and one that ends at a
//! workshop gives it as input to an order waiting there, so a powered
//! machine can run with no crafter fetching. A stack that cannot go
//! further stays where it is: belts back up, they never drop goods.
//!
//! A warehouse is a zone of 4 tiles or more that is stockpile, with one
//! filter and one priority for the whole of it.

use std::collections::BTreeSet;

use super::haul::STOCKPILE_CAPACITY;
use super::{CitizenId, Furniture, Haul, Store, World, Zone, ZoneKind, material};
use crate::{Area, MaterialId, Pos};

/// Progress, in hundredths of a tile, that moves a stack on. A tile at
/// full power adds 100 each tick.
const STEP: u16 = 1000;
/// Tiles a belt line is followed for before it counts as a loop.
const LINE_REACH: usize = 64;

/// East, west, south, north: the order every facing in the game uses.
pub const BELT_SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Goods a warehouse can be set to take.
pub const WAREHOUSE_FILTERS: [MaterialId; 19] = [
    material::STONE,
    material::ORE,
    material::BLOCK,
    material::METAL,
    material::WOOD,
    material::PLANKS,
    material::FOOD,
    material::DRINK,
    material::MEAL,
    material::GOOD_MEAL,
    material::FINE_MEAL,
    material::EXTRAVAGANT_MEAL,
    material::HAY,
    material::FLOUR,
    material::CLOTH,
    material::LEATHER,
    material::HIDE,
    material::BONE,
    material::BEAST_BONE,
];
/// Warehouse priorities run from 0 to this.
pub const WAREHOUSE_TOP: u8 = 2;

/// The goods on one belt or chute tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BeltLoad {
    pub material: MaterialId,
    pub amount: u16,
    /// Hundredths of a tile moved towards the next one.
    pub progress: u16,
}

/// What the inspect page reads of a belt or chute tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeltInfo {
    pub load: Option<(MaterialId, u16)>,
    /// Why the stack on it is not moving, empty when it is or none is.
    pub stalled: &'static str,
}

/// The warehouse zone `p` is in, if it is in one.
pub(super) fn warehouse_in(zones: &Store<Zone>, p: Pos) -> Option<&Zone> {
    zones
        .iter()
        .map(|(_, z)| z)
        .find(|z| z.kind == ZoneKind::Warehouse && z.area.contains(p))
}

impl World {
    pub fn belt_loads(&self) -> &std::collections::BTreeMap<Pos, BeltLoad> {
        &self.belt_loads
    }

    /// What a belt or chute at `at` carries and why it waits.
    pub fn belt_info(&self, at: Pos) -> Option<BeltInfo> {
        let piece = self.furniture.get(&at)?;
        if !matches!(piece, Furniture::Belt(_) | Furniture::Chute) {
            return None;
        }
        let Some(load) = self.belt_loads.get(&at) else {
            return Some(BeltInfo {
                load: None,
                stalled: "",
            });
        };
        let stalled = match self.belt_next(at) {
            Some(to) => self
                .belt_room(at, to, load.material, load.amount)
                .err()
                .unwrap_or(""),
            None => "",
        };
        Some(BeltInfo {
            load: Some((load.material, load.amount)),
            stalled,
        })
    }

    /// The tile a stack on `at` goes to next.
    fn belt_next(&self, at: Pos) -> Option<Pos> {
        match self.furniture.get(&at)? {
            Furniture::Belt(d) => {
                let (dx, dy) = BELT_SIDES[usize::from(*d % 4)];
                Some(at.offset(dx, dy, 0))
            }
            Furniture::Chute => Some(at.offset(0, 0, -1)),
            _ => None,
        }
    }

    /// The first tile past the belts and chutes that start at `from`.
    fn belt_end(&self, from: Pos) -> Option<Pos> {
        let mut at = from;
        for _ in 0..LINE_REACH {
            match self.belt_next(at) {
                Some(next) => at = next,
                None => return Some(at),
            }
        }
        None
    }

    /// The warehouse zone `p` is in.
    fn warehouse_at(&self, p: Pos) -> Option<&Zone> {
        warehouse_in(&self.zones, p)
    }

    /// The one material the stockpile tile `p` takes, if it is in a
    /// warehouse with a filter.
    pub(super) fn tile_filter(&self, p: Pos) -> Option<MaterialId> {
        self.warehouse_at(p).and_then(|z| z.filter)
    }

    /// The area of the warehouse holding `p`, if it is in one.
    pub(super) fn warehouse_area(&self, p: Pos) -> Option<Area> {
        self.warehouse_at(p).map(|z| z.area)
    }

    /// Whether any warehouse is set, so hauling must look at filters.
    pub(super) fn has_warehouse(&self) -> bool {
        self.zones
            .iter()
            .any(|(_, z)| z.kind == ZoneKind::Warehouse)
    }

    /// Sets what the warehouse at `at` takes and how early it is filled.
    pub(super) fn set_warehouse(&mut self, at: Pos, filter: Option<MaterialId>, priority: u8) {
        let Some((id, _)) = self
            .zone_at(at)
            .filter(|(_, z)| z.kind == ZoneKind::Warehouse)
        else {
            return;
        };
        let zone = self.zones.get_mut(id).expect("live");
        zone.filter = filter;
        zone.priority = priority.min(WAREHOUSE_TOP);
        self.rooms_version += 1;
        self.goods_version += 1;
    }

    /// Units of `material` that the tile `to` takes from a stack on
    /// `from`, or why it takes none.
    pub(super) fn belt_room(
        &self,
        from: Pos,
        to: Pos,
        material: MaterialId,
        amount: u16,
    ) -> Result<u16, &'static str> {
        if matches!(
            self.furniture.get(&to),
            Some(Furniture::Belt(_) | Furniture::Chute)
        ) {
            return if self.belt_next(to) == Some(from) {
                Err("Faces back at the belt")
            } else if self.belt_loads.contains_key(&to) {
                Err("Next tile is full")
            } else {
                Ok(amount)
            };
        }
        if self.stockpile.contains(&to) {
            if self
                .tile_filter(to)
                .is_some_and(|f| !material::matches(f, material))
            {
                return Err("Warehouse takes other goods");
            }
            let room = match self.piles.get(&to) {
                Some(pile) if !pile.accepts(material) => {
                    return Err("Stockpile holds other goods");
                }
                Some(pile) => STOCKPILE_CAPACITY.saturating_sub(pile.amount + pile.incoming),
                None => STOCKPILE_CAPACITY,
            };
            return match room.min(amount) {
                0 => Err("Stockpile is full"),
                n => Ok(n),
            };
        }
        if let Some(shop) = self.workshop_at(to).and_then(|p| self.workshops.get(&p)) {
            let recipe = shop.recipe();
            return if shop.worker.is_some() {
                Err("A crafter is at the bench")
            } else if shop.orders == 0 {
                Err("Workshop has no orders")
            } else if !recipe.uses(material) || shop.refuses(material) {
                Err("Workshop wants other input")
            } else {
                let left = if recipe.mixed() {
                    shop.want(0, false).of(material)
                } else {
                    recipe.cost.saturating_sub(shop.held)
                };
                match left.min(amount) {
                    0 => Err("Workshop has its input"),
                    n => Ok(n),
                }
            };
        }
        if self.furniture.get(&from) == Some(&Furniture::Chute) {
            let free = self.piles.get(&to).is_none_or(|p| p.accepts(material));
            return if self.map.walkable(to) && free {
                Ok(amount)
            } else {
                Err("Nothing to land on")
            };
        }
        Err("Ends at nothing")
    }

    /// Moves belts along. Only tiles holding goods are looked at.
    pub(super) fn run_belts(&mut self) {
        if self.belt_loads.is_empty() {
            return;
        }
        let tiles: Vec<Pos> = self.belt_loads.keys().copied().collect();
        let mut ready = Vec::new();
        for p in tiles {
            let rate = match self.furniture.get(&p) {
                Some(Furniture::Belt(_)) => u16::from(self.power_ratio(p)),
                Some(Furniture::Chute) => 100,
                _ => 0,
            };
            let load = self.belt_loads.get_mut(&p).expect("listed");
            load.progress = (load.progress + rate).min(STEP);
            if load.progress >= STEP {
                ready.push(p);
            }
        }
        for p in ready {
            self.advance_load(p);
        }
    }

    /// Passes the stack on `p` to the next tile, as much as it takes.
    fn advance_load(&mut self, p: Pos) {
        let load = self.belt_loads[&p];
        let Some(to) = self.belt_next(p) else {
            return;
        };
        let taken = match self.belt_room(p, to, load.material, load.amount) {
            Ok(n) => n,
            Err(_) => {
                self.belt_loads.get_mut(&p).expect("listed").progress = 0;
                return;
            }
        };
        self.receive_load(to, load.material, taken);
        if taken == load.amount {
            self.belt_loads.remove(&p);
        } else {
            let left = self.belt_loads.get_mut(&p).expect("listed");
            left.amount -= taken;
            left.progress = 0;
        }
        self.goods_version += 1;
    }

    /// Puts `amount` units on the tile `to`, which has said it takes them.
    pub(super) fn receive_load(&mut self, to: Pos, material: MaterialId, amount: u16) {
        if matches!(
            self.furniture.get(&to),
            Some(Furniture::Belt(_) | Furniture::Chute)
        ) {
            self.belt_loads.insert(
                to,
                BeltLoad {
                    material,
                    amount,
                    progress: 0,
                },
            );
        } else if self.stockpile.contains(&to) {
            self.add_goods(to, material, amount);
        } else if let Some(origin) = self.workshop_at(to) {
            let shop = self.workshops.get_mut(&origin).expect("listed");
            if shop.recipe().mixed() {
                shop.add_mix(material, amount);
            } else {
                // A wood batch is of the kind it started with.
                if shop.held == 0 && super::craft::woody(material) {
                    shop.held_as = material;
                }
                shop.held += amount;
            }
        } else {
            self.add_goods(to, material, amount);
        }
    }

    /// Lays a hauler's load on a powered belt beside it, or under it,
    /// whose line ends at the stockpile tile the haul was bound for.
    /// Returns whether it did, ending the haul.
    pub(super) fn lay_on_belt(&mut self, cid: CitizenId, haul: &Haul) -> bool {
        let at = self.citizens.get(cid).expect("live").pos;
        let starts =
            std::iter::once(at).chain(BELT_SIDES.iter().map(|&(dx, dy)| at.offset(dx, dy, 0)));
        let start = starts.into_iter().find(|&q| {
            matches!(self.furniture.get(&q), Some(Furniture::Belt(_)))
                && !self.belt_loads.contains_key(&q)
                && self.power_ratio(q) > 0
                && self.belt_end(q) == Some(haul.to)
        });
        let Some(start) = start else {
            return false;
        };
        self.belt_loads.insert(
            start,
            BeltLoad {
                material: haul.material,
                amount: haul.amount,
                progress: 0,
            },
        );
        if let Some(dest) = self.piles.get_mut(&haul.to) {
            dest.incoming -= haul.amount;
        }
        self.prune(haul.to);
        self.goods_version += 1;
        true
    }

    /// Gives a removed belt's goods back to the ground.
    pub(super) fn drop_belt(&mut self, at: Pos) {
        if let Some(load) = self.belt_loads.remove(&at) {
            self.drop_goods(at, load.material, load.amount);
        }
    }

    /// Belt stacks sit on belts or chutes.
    pub(super) fn belts_consistent(&self) -> Result<(), Pos> {
        let bad: BTreeSet<Pos> = self
            .belt_loads
            .keys()
            .copied()
            .filter(|p| {
                !matches!(
                    self.furniture.get(p),
                    Some(Furniture::Belt(_) | Furniture::Chute)
                )
            })
            .collect();
        bad.into_iter().next().map_or(Ok(()), Err)
    }
}
