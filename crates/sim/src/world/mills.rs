//! Powered workshops. A millstone, a saw and a trip-hammer are workshops
//! that are loads on a power network. A citizen with the crafting labor
//! loads the input as at any bench and then leaves; the machine works
//! the order alone, three times as fast as a hand at full power, slower
//! as the network falls short and not at all with no power. It takes no
//! skill and gives no practice, and what it makes is never better than
//! its cap. A bellows beside a forge or smelter, with power, speeds that
//! bench up by half.

use super::items::Quality;
use super::{Furniture, World};
use crate::{Pos, WorkshopKind, material};

/// Hundredths of a tick of work a machine does per tick at full power.
const MACHINE_SPEED: u32 = 300;
/// Extra speed, in percent, a bellows at full power gives.
const BELLOWS_PERCENT: u32 = 50;

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

impl WorkshopKind {
    /// Whether the workshop is a machine that runs on power.
    pub fn powered(self) -> bool {
        matches!(
            self,
            WorkshopKind::Millstone | WorkshopKind::Saw | WorkshopKind::TripHammer
        )
    }

    /// The best quality a machine of this kind makes.
    fn machine_cap(self) -> Quality {
        match self {
            WorkshopKind::TripHammer => Quality::Fine,
            _ => Quality::Plain,
        }
    }

    /// Whether a bellows speeds the bench up, and magma.
    pub(super) fn blown(self) -> bool {
        matches!(
            self,
            WorkshopKind::Forge
                | WorkshopKind::Smelter
                | WorkshopKind::MagmaForge
                | WorkshopKind::MagmaSmelter
        )
    }
}

impl World {
    /// Works every powered workshop that holds its input and has orders.
    pub(super) fn run_machines(&mut self) {
        let ready: Vec<Pos> = self
            .workshops
            .iter()
            .filter(|(_, w)| w.kind.powered() && w.orders > 0 && w.supplied())
            .map(|(&p, _)| p)
            .collect();
        for p in ready {
            let ratio = u32::from(self.power_ratio(p));
            if ratio == 0 {
                continue;
            }
            let shop = self.workshops.get_mut(&p).expect("listed");
            shop.progress += MACHINE_SPEED * ratio / 100;
            let recipe = shop.recipe();
            if shop.progress < recipe.ticks * 100 {
                continue;
            }
            // A trip-hammer shares the forge's list, casting included, so
            // it must spend the magma and water a hand cast does.
            let cast = recipe.input == material::WATER;
            if cast && !self.can_cast(p) {
                continue;
            }
            let shop = self.workshops.get_mut(&p).expect("listed");
            shop.progress = 0;
            // Planks are of the logs' kind.
            let stuff = if super::craft::woody(recipe.input) {
                shop.stuff()
            } else {
                recipe.input
            };
            shop.held -= recipe.cost;
            let lines = shop.queue.len();
            let ended = shop.finish_one();
            let cap = shop.kind.machine_cap();
            if let Some(i) = ended {
                self.drop_queue_kind(p, lines, i);
            }
            self.rooms_version += 1;
            if cast {
                self.draw_cast(p);
            }
            self.deliver_of(p, recipe, stuff, (0, 0), None, cap);
        }
    }

    /// `ticks` of hand work at the bench at `at`, shortened by a powered
    /// bellows beside it.
    pub(super) fn blown_ticks(&self, at: Pos, ticks: u32) -> u32 {
        let Some(shop) = self.workshops.get(&at).filter(|w| w.kind.blown()) else {
            return ticks;
        };
        let best = shop
            .kind
            .footprint(at)
            .into_iter()
            .flat_map(|q| SIDES.map(|(dx, dy)| q.offset(dx, dy, 0)))
            .filter(|q| self.furniture.get(q) == Some(&Furniture::Bellows))
            .map(|q| u32::from(self.power_ratio(q)))
            .max()
            .unwrap_or(0);
        ticks * 100 / (100 + BELLOWS_PERCENT * best / 100)
    }

    /// Whether the bellows at `at` stands beside a forge or smelter.
    fn bellows_has_bench(&self, at: Pos) -> bool {
        SIDES.iter().any(|&(dx, dy)| {
            self.workshop_at(at.offset(dx, dy, 0))
                .and_then(|p| self.workshops.get(&p))
                .is_some_and(|w| w.kind.blown())
        })
    }

    /// Why a piece that has power is or is not working, for the pieces
    /// that are machines; `base` for the rest.
    pub(super) fn load_why(&self, piece: Furniture, at: Pos, base: &'static str) -> &'static str {
        match piece {
            Furniture::Bellows if !self.bellows_has_bench(at) => "No forge or smelter beside",
            Furniture::Belt(_) => match self.belt_info(at) {
                Some(info) if info.load.is_none() => "Empty",
                Some(info) if !info.stalled.is_empty() => info.stalled,
                _ => base,
            },
            Furniture::Workshop(kind) if kind.powered() => match self.workshops.get(&at) {
                Some(w) if w.orders == 0 => "No orders",
                Some(w) if !w.supplied() => "Waiting for input",
                _ => base,
            },
            _ => base,
        }
    }
}
