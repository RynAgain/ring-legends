//! Bulk goods on the ground, floor stockpiles and hauling.
//!
//! Goods are quantities of one material per tile, not items. A haul is
//! owned by the citizen doing it. It reserves the amount it will take at
//! the source and the room it will fill at the stockpile, so two haulers
//! never plan on the same units or the same space.

use super::{CitizenId, World};
use crate::{Area, Event, Labors, MaterialId, Pos};

/// Units a citizen carries in one trip.
pub const CARRY: u16 = 10;
/// Units one stockpile tile holds.
pub const STOCKPILE_CAPACITY: u16 = 40;
/// Path searches one assignment pass may spend on hauls. When a lot of
/// goods appear at once, the haulers past this wait for a later pass
/// instead of all searching in one tick.
pub const HAUL_SEARCHES_PER_PASS: u32 = 12;

/// Bulk goods of one material lying on a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pile {
    pub material: MaterialId,
    pub amount: u16,
    /// Units a hauler has claimed and will pick up.
    pub reserved: u16,
    /// Units haulers are bringing here.
    pub incoming: u16,
}

impl Pile {
    fn idle(&self) -> bool {
        self.amount == 0 && self.reserved == 0 && self.incoming == 0
    }

    fn accepts(&self, material: MaterialId) -> bool {
        self.material == material || self.idle()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Haul {
    pub from: Pos,
    pub to: Pos,
    pub material: MaterialId,
    pub amount: u16,
    /// Picked up and on the way to `to`.
    pub carrying: bool,
}

impl World {
    pub fn piles(&self) -> &std::collections::BTreeMap<Pos, Pile> {
        &self.piles
    }

    pub fn stockpile(&self) -> &std::collections::BTreeSet<Pos> {
        &self.stockpile
    }

    /// Changes whenever goods or stockpiles change, so clients know when
    /// to redraw.
    pub fn goods_version(&self) -> u64 {
        self.goods_version
    }

    /// Units on the ground outside stockpiles.
    pub fn loose_goods(&self) -> u32 {
        self.piles
            .iter()
            .filter(|(p, _)| !self.stockpile.contains(p))
            .map(|(_, pile)| u32::from(pile.amount))
            .sum()
    }

    /// Adds goods to the pile at `p`. Fails when a different material
    /// already lies or is expected there.
    pub(super) fn add_goods(&mut self, p: Pos, material: MaterialId, amount: u16) -> bool {
        if amount == 0 {
            return true;
        }
        let pile = self.piles.entry(p).or_insert(Pile {
            material,
            amount: 0,
            reserved: 0,
            incoming: 0,
        });
        if !pile.accepts(material) {
            return false;
        }
        pile.material = material;
        pile.amount = pile.amount.saturating_add(amount);
        self.goods_version += 1;
        true
    }

    /// Adds goods at `p`, or at the nearest walkable tile that takes them.
    /// Goods with nowhere to go are lost.
    pub(super) fn drop_goods(&mut self, p: Pos, material: MaterialId, amount: u16) {
        if self.map.walkable(p) && self.add_goods(p, material, amount) {
            return;
        }
        let mut path = std::mem::take(&mut self.scratch_path);
        let piles = &self.piles;
        let found = self.search.best(&self.map, p, &mut path, 0, |q| {
            piles
                .get(&q)
                .is_none_or(|pile| pile.accepts(material))
                .then_some((0, ()))
        });
        self.scratch_path = path;
        if let Some((q, _)) = found {
            self.add_goods(q, material, amount);
        }
    }

    pub(super) fn prune(&mut self, p: Pos) {
        if self.piles.get(&p).is_some_and(Pile::idle) {
            self.piles.remove(&p);
        }
    }

    pub(super) fn set_stockpile(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let changed = if on {
                self.map
                    .get(p)
                    .is_some_and(|t| t.walkable() && t.revealed())
                    && self.stockpile.insert(p)
            } else {
                self.stockpile.remove(&p)
            };
            if changed {
                self.goods_version += 1;
            }
        }
        if !on {
            self.release_hauls(|h| area.contains(h.to));
        }
    }

    /// Drops every haul that `affected` picks out. Carried goods go down
    /// where the hauler stands.
    pub(super) fn release_hauls(&mut self, affected: impl Fn(&Haul) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.haul.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_haul(cid);
        }
    }

    /// Ends a citizen's haul, releasing its reservations.
    pub(super) fn drop_haul(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(haul) = citizen.haul.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(dest) = self.piles.get_mut(&haul.to) {
            dest.incoming -= haul.amount;
        }
        self.prune(haul.to);
        if haul.carrying {
            self.drop_goods(at, haul.material, haul.amount);
        } else {
            if let Some(src) = self.piles.get_mut(&haul.from) {
                src.reserved -= haul.amount;
            }
            self.prune(haul.from);
        }
        self.goods_version += 1;
    }

    /// Moves the goods on `p` to `to`, cancelling hauls that touch `p`.
    /// Used when the tile under them disappears.
    pub(super) fn displace_goods(&mut self, p: Pos, to: Pos) {
        self.release_hauls(|h| h.from == p || h.to == p);
        if self.stockpile.remove(&p) {
            self.goods_version += 1;
        }
        if let Some(pile) = self.piles.remove(&p) {
            self.goods_version += 1;
            self.drop_goods(to, pile.material, pile.amount);
        }
    }

    /// Gives idle haulers a haul: the nearest loose pile with unclaimed
    /// goods, taken to the nearest stockpile tile with room for them.
    pub(super) fn assign_hauls(&mut self) {
        if self.stockpile.is_empty() || self.piles.is_empty() {
            return;
        }
        let has_goods = self.regions_with(|w, mark| {
            for (&p, pile) in &w.piles {
                if pile.amount > pile.reserved && !w.stockpile.contains(&p) {
                    mark(p);
                }
            }
        });
        let has_room = self.regions_with(|w, mark| {
            for &p in &w.stockpile {
                mark(p);
            }
        });
        let mut no_room: Vec<MaterialId> = Vec::new();
        let mut empty_regions: Vec<u32> = Vec::new();
        let mut budget = HAUL_SEARCHES_PER_PASS;
        // Start each pass at a different citizen, so the budget does not
        // always favour the same ones.
        let slots = self.citizens.slot_count();
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % slots.max(1);
        for index in (first..slots).chain(0..first) {
            if budget == 0 {
                break;
            }
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get(cid).expect("live");
            if !citizen.idle() || !citizen.labors.contains(Labors::HAULING) {
                continue;
            }
            let start = citizen.pos;
            if !self.in_regions(&has_goods, start) || !self.in_regions(&has_room, start) {
                continue;
            }
            if empty_regions
                .iter()
                .any(|&s| self.search.visited_by(&self.map, start, s))
            {
                continue;
            }
            budget -= 1;
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let (piles, stockpile) = (&self.piles, &self.stockpile);
            let source = self.search.best(&self.map, start, &mut path, 0, |p| {
                let pile = piles.get(&p)?;
                (pile.amount > pile.reserved
                    && !stockpile.contains(&p)
                    && !no_room.contains(&pile.material))
                .then_some((0, (pile.material, pile.amount - pile.reserved)))
            });
            let Some((from, (_, (material, available)))) = source else {
                if self.search.exhausted() {
                    empty_regions.push(self.search.last_stamp());
                }
                self.citizens.get_mut(cid).expect("live").path = path;
                continue;
            };

            let mut to_path = std::mem::take(&mut self.scratch_path);
            let dest = self.search.best(&self.map, from, &mut to_path, 0, |p| {
                if !stockpile.contains(&p) {
                    return None;
                }
                let room = match piles.get(&p) {
                    Some(pile) if !pile.accepts(material) => 0,
                    Some(pile) => STOCKPILE_CAPACITY.saturating_sub(pile.amount + pile.incoming),
                    None => STOCKPILE_CAPACITY,
                };
                (room > 0).then_some((0, room))
            });
            self.scratch_path = to_path;
            let Some((to, (_, room))) = dest else {
                no_room.push(material);
                self.citizens.get_mut(cid).expect("live").path = path;
                continue;
            };

            let amount = available.min(room).min(CARRY);
            self.piles.get_mut(&from).expect("found").reserved += amount;
            let dest = self.piles.entry(to).or_insert(Pile {
                material,
                amount: 0,
                reserved: 0,
                incoming: 0,
            });
            dest.material = material;
            dest.incoming += amount;
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.haul = Some(Haul {
                from,
                to,
                material,
                amount,
                carrying: false,
            });
        }
    }

    /// Picks up or delivers for a hauler who has reached the end of a path.
    pub(super) fn work_haul(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, haul) = (citizen.pos, citizen.haul.expect("called for haulers"));
        if !haul.carrying {
            if at != haul.from {
                self.drop_haul(cid);
                return;
            }
            let src = self.piles.get_mut(&haul.from).expect("reserved piles stay");
            src.amount -= haul.amount;
            src.reserved -= haul.amount;
            self.prune(haul.from);
            self.goods_version += 1;
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = haul.to;
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.haul = Some(Haul {
                carrying: true,
                ..haul
            });
            if found.is_none() {
                self.drop_haul(cid);
            }
        } else if at == haul.to {
            let dest = self.piles.get_mut(&haul.to).expect("expected piles stay");
            dest.amount += haul.amount;
            dest.incoming -= haul.amount;
            self.goods_version += 1;
            self.citizens.get_mut(cid).expect("live").haul = None;
            self.events.push(Event::Hauled {
                to: haul.to,
                material: haul.material,
                amount: haul.amount,
            });
        } else {
            self.drop_haul(cid);
        }
    }

    /// Checks pile reservations against the hauls that hold them.
    pub(super) fn goods_consistent(&self) -> Result<(), Pos> {
        let mut expect: std::collections::BTreeMap<Pos, (u16, u16)> = Default::default();
        for (_, c) in self.citizens.iter() {
            let Some(h) = c.haul else { continue };
            if c.job.is_some() || h.amount == 0 {
                return Err(c.pos);
            }
            if !h.carrying {
                expect.entry(h.from).or_default().0 += h.amount;
            }
            expect.entry(h.to).or_default().1 += h.amount;
            if self
                .piles
                .get(&h.to)
                .is_none_or(|p| p.material != h.material)
                || (!h.carrying
                    && self
                        .piles
                        .get(&h.from)
                        .is_none_or(|p| p.material != h.material))
            {
                return Err(h.to);
            }
        }
        for (&p, pile) in &self.piles {
            let (reserved, incoming) = expect.get(&p).copied().unwrap_or_default();
            if pile.idle()
                || pile.reserved > pile.amount
                || (pile.reserved, pile.incoming) != (reserved, incoming)
                || !self.map.walkable(p)
            {
                return Err(p);
            }
        }
        if let Some(&p) = expect.keys().find(|p| !self.piles.contains_key(p)) {
            return Err(p);
        }
        if let Some(&p) = self.stockpile.iter().find(|&&p| !self.map.walkable(p)) {
            return Err(p);
        }
        Ok(())
    }
}
