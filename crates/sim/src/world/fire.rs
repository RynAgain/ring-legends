//! Fire. A burning tile lasts a few fire steps, longer when there is
//! something to burn on it: a tree, a piece of furniture or a pile of
//! wood. Each step it may light a flammable tile beside it, hurts what
//! stands in it, and is put out by water. When the fuel is spent a tree or
//! a piece of furniture is gone, and a pile of wood loses a unit per step.
//!
//! Only burning tiles are looked at, one pass every `FIRE_PERIOD` ticks,
//! and none when nothing burns. Bare ground burns briefly but never
//! spreads the fire. Nothing lights by itself: the player lights a fire,
//! or the soak does.

use std::collections::BTreeMap;

use super::{BodyPart, Wound};
use super::{Furniture, World};
use crate::{Area, Event, Pos, Rng, Shape, material};

/// Ticks between fire steps.
pub const FIRE_PERIOD: u64 = 10;
/// Fire steps a tile with fuel burns.
pub const FUEL_STEPS: u8 = 8;
/// Fire steps a bare tile burns.
pub const BARE_STEPS: u8 = 2;
/// Chance per step that a burning tile lights each flammable neighbour.
pub const SPREAD: f32 = 0.35;
/// Fire steps in the flames that kill a citizen.
pub const DEADLY_BURN: u8 = 6;

const SALT: u64 = 0x00f1_4e5e_ed0b_a277;
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The tiles on fire and the steps each has left.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Fires {
    pub(super) left: BTreeMap<Pos, u8>,
    /// Some citizen is burnt and still healing.
    hot: bool,
    /// An outbreak not yet announced: the first tile lit. Announced on
    /// the next step, since a step clears the events its commands made.
    pub(super) fresh: Option<Pos>,
}

impl World {
    /// Fire steps left on a tile, 0 when it does not burn.
    pub fn fire_at(&self, p: Pos) -> u8 {
        self.fires.left.get(&p).copied().unwrap_or(0)
    }

    pub fn fires(&self) -> &BTreeMap<Pos, u8> {
        &self.fires.left
    }

    /// Whether something stands on `p` that fire feeds on.
    pub fn flammable(&self, p: Pos) -> bool {
        self.trees.contains_key(&p)
            || self
                .furniture
                .get(&p)
                .is_some_and(|f| *f != Furniture::Well)
            || self
                .piles
                .get(&p)
                .is_some_and(|pile| pile.material == material::WOOD)
    }

    fn can_burn(&self, p: Pos) -> bool {
        self.map
            .get(p)
            .is_some_and(|t| !matches!(t.shape(), Shape::Wall | Shape::Liquid))
            && self.water_depth(p) == 0
    }

    /// Magma that has just flowed: lights what burns on its tile or beside
    /// or above it.
    pub(super) fn ignite_around(&mut self, p: Pos) {
        let sides = SIDES.iter().map(|&(dx, dy)| p.offset(dx, dy, 0));
        let near: Vec<Pos> = std::iter::once(p)
            .chain(sides)
            .chain(std::iter::once(p.up()))
            .collect();
        for n in near {
            if self.flammable(n) && self.can_burn(n) && !self.fires.left.contains_key(&n) {
                self.fires.left.insert(n, FUEL_STEPS);
                self.fires.fresh.get_or_insert(n);
            }
        }
    }

    pub(super) fn light_fire(&mut self, area: Area, on: bool) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let outbreak = on && self.fires.left.is_empty();
        let mut first = None;
        for p in area.positions() {
            if !on {
                self.fires.left.remove(&p);
            } else if self.can_burn(p) && !self.fires.left.contains_key(&p) {
                let steps = if self.flammable(p) {
                    FUEL_STEPS
                } else {
                    BARE_STEPS
                };
                self.fires.left.insert(p, steps);
                first.get_or_insert(p);
            }
        }
        if let (true, Some(at)) = (outbreak, first) {
            self.fires.fresh = Some(at);
        }
    }

    pub(super) fn announce_fire(&mut self) {
        if let Some(at) = self.fires.fresh.take() {
            self.events.push(Event::FireStarted { at });
        }
    }

    /// Takes the fire off a tile that became a wall.
    pub(super) fn smother(&mut self, p: Pos) {
        self.fires.left.remove(&p);
    }

    pub(super) fn burn(&mut self) {
        if self.fires.left.is_empty() {
            self.cool_citizens();
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ SALT);
        let lit: Vec<Pos> = self.fires.left.keys().copied().collect();
        let mut spread = Vec::new();
        for p in lit {
            if !self.can_burn(p) {
                self.fires.left.remove(&p);
                continue;
            }
            if rng.chance(self.douse_at(p)) {
                self.fires.left.remove(&p);
                continue;
            }
            self.burn_books_at(p);
            if self.flammable(p) {
                self.consume(p);
            }
            for (dx, dy) in SIDES {
                let n = p.offset(dx, dy, 0);
                if self.flammable(n)
                    && self.can_burn(n)
                    && !self.fires.left.contains_key(&n)
                    && rng.chance(SPREAD * self.spread_left_at(n))
                {
                    spread.push(n);
                }
            }
            let steps = self.fires.left.get_mut(&p).expect("lit");
            *steps -= 1;
            if *steps == 0 {
                self.fires.left.remove(&p);
            }
        }
        for n in spread {
            self.fires.left.entry(n).or_insert(FUEL_STEPS);
        }
        self.scorch();
    }

    /// What a burning tile does to what it holds. A tree or a piece of
    /// furniture is spent on the last step, a pile of wood loses a unit
    /// on each.
    fn consume(&mut self, p: Pos) {
        let last = self.fires.left.get(&p) == Some(&1);
        if let Some(pile) = self.piles.get_mut(&p)
            && pile.material == material::WOOD
            && pile.amount > pile.reserved
        {
            pile.amount -= 1;
            self.goods_version += 1;
            self.prune(p);
        }
        if last {
            if self.trees.contains_key(&p) {
                self.drop_tree(p);
            }
            if self
                .furniture
                .get(&p)
                .is_some_and(|f| *f != Furniture::Well)
            {
                self.drop_furniture(p);
            }
            self.events.push(Event::BurntOut { at: p });
        }
    }

    /// Hurts the citizens and animals standing in flames. Citizens drop
    /// their work and die once they have burned for `DEADLY_BURN` steps
    /// running; animals die at once.
    fn scorch(&mut self) {
        let mut doomed = Vec::new();
        for (cid, c) in self.citizens.iter() {
            if self.fires.left.contains_key(&c.pos) {
                doomed.push(cid);
            }
        }
        for cid in doomed {
            self.abandon(cid);
            let c = self.citizens.get_mut(cid).expect("live");
            c.burn += 1;
            let burnt = c.burn;
            self.fires.hot = true;
            if burnt >= DEADLY_BURN {
                self.kill(cid, crate::Death::Fire);
                continue;
            }
            let mut rng = Rng::mixed(self.tick ^ SALT ^ u64::from(cid.index()));
            let part = [BodyPart::Leg, BodyPart::Leg, BodyPart::Arm, BodyPart::Torso]
                [rng.range_i32(0, 4) as usize];
            self.injure(cid, part, Wound::Burn, 1, crate::Death::Fire);
        }
        self.cool_citizens();
        let hit: Vec<_> = self
            .animals
            .iter()
            .filter(|(_, a)| self.fires.left.contains_key(&a.pos))
            .map(|(id, _)| id)
            .collect();
        for id in hit {
            let hunter = self.animals.get(id).and_then(|a| a.hunter);
            if let Some(cid) = hunter {
                self.drop_hunt(cid);
            }
            let a = self.animals.remove(id).expect("listed");
            self.events.push(Event::AnimalBurnt {
                species: a.species,
                at: a.pos,
            });
        }
    }

    /// Citizens out of the flames heal a step.
    fn cool_citizens(&mut self) {
        if !self.fires.hot {
            return;
        }
        let mut any = false;
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(cid).expect("live");
            if c.burn > 0 && !self.fires.left.contains_key(&c.pos) {
                c.burn -= 1;
            }
            any |= c.burn > 0;
        }
        self.fires.hot = any;
    }

    pub(super) fn fire_ok(&self) -> Result<(), Pos> {
        for (&p, &steps) in &self.fires.left {
            let on = self.map.get(p).map(|t| t.shape());
            if steps == 0 || steps > FUEL_STEPS || !on.is_some_and(|s| s != Shape::Wall) {
                return Err(p);
            }
        }
        Ok(())
    }
}
