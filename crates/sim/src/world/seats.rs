//! Dining seats. A seat is a chair with a table on a tile next to it.
//! A citizen who has taken a meal from a pile carries it to the nearest
//! free seat and eats there. Nobody goes hungry for lack of one: with
//! no free seat in reach they eat where they stand.

use std::collections::BTreeMap;

use super::needs::Need;
use super::{CitizenId, Furniture, World};
use crate::{Event, MaterialId, Pos};

/// How far, in tiles, a diner will look for a seat.
const SEAT_RADIUS: i32 = 24;

/// A citizen walking to a seat with a meal in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Diner {
    pub seat: Pos,
    pub food: MaterialId,
}

pub(super) type Diners = BTreeMap<CitizenId, Diner>;

impl World {
    fn is_seat(&self, p: Pos) -> bool {
        self.furniture.get(&p) == Some(&Furniture::Chair)
            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                let beside = Pos::new(p.x + dx, p.y + dy, p.z);
                self.furniture.get(&beside) == Some(&Furniture::Table)
            })
    }

    fn seat_taken(&self, p: Pos) -> bool {
        self.diners.values().any(|d| d.seat == p)
    }

    /// Dining seats there are.
    pub fn seat_count(&self) -> u16 {
        let count = self.furniture.keys().filter(|&&p| self.is_seat(p)).count();
        u16::try_from(count).unwrap_or(u16::MAX)
    }

    /// For a dining seat, whether it is free; `None` for anything else.
    pub fn seat_free(&self, p: Pos) -> Option<bool> {
        self.is_seat(p).then(|| !self.seat_taken(p))
    }

    /// Lets go of the citizen's seat, and the meal they carried.
    pub(super) fn drop_diner(&mut self, cid: CitizenId) {
        self.diners.remove(&cid);
    }

    /// Sends a citizen who holds `food` to the nearest free seat. False
    /// when there is none in reach.
    pub(super) fn sit_to_eat(&mut self, cid: CitizenId, food: MaterialId) -> bool {
        let start = self.citizens.get(cid).expect("live").pos;
        let near = |p: Pos| (p.x - start.x).abs().max((p.y - start.y).abs()) <= SEAT_RADIUS;
        let free: Vec<Pos> = self
            .furniture
            .keys()
            .copied()
            .filter(|&p| p.z == start.z && near(p) && self.is_seat(p) && !self.seat_taken(p))
            .collect();
        if free.is_empty() {
            return false;
        }
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            free.contains(&p).then_some((0, ()))
        });
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        let Some((seat, _)) = found else {
            return false;
        };
        c.errand = Some(super::needs::Errand {
            need: Need::Hunger,
            at: seat,
        });
        self.diners.insert(cid, Diner { seat, food });
        true
    }

    /// Eats the carried meal if the citizen has reached their seat.
    /// Returns whether the citizen was a diner.
    pub(super) fn eat_at_seat(&mut self, cid: CitizenId) -> bool {
        let Some(&Diner { seat, food }) = self.diners.get(&cid) else {
            return false;
        };
        let c = self.citizens.get_mut(cid).expect("live");
        c.errand = None;
        self.diners.remove(&cid);
        if c.pos != seat {
            return true;
        }
        c.needs.set(Need::Hunger, Need::Hunger.left_after(food));
        self.relish(cid, food);
        self.log_use(Need::Hunger);
        self.events.push(Event::NeedMet {
            citizen: cid,
            need: Need::Hunger,
        });
        true
    }
}
