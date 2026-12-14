//! Wild animals. They cost far less than citizens: no jobs, no needs and
//! no path searches. Every [`THINK_PERIOD`] ticks, half a period after
//! job assignment so the two never share a tick, each animal looks around:
//!
//! - a shy animal with a citizen within its shy range on its level runs
//!   a few steps straight away from them, at its running pace,
//! - an animal with steps left keeps walking,
//! - a resting (grazing) animal rests on, and
//! - otherwise it picks a random direction, walks a few steps in it and
//!   then rests a while.
//!
//! Animals step like citizens but never change level, so the surface
//! herds stay on the surface. A tile that stops being walkable under one
//! (a channel, a raised wall) moves it aside like a citizen.

use super::{CitizenId, World};
use crate::path::for_each_step;
use crate::{Event, Id, Pos, Rng};

/// Ticks between looks around.
pub const THINK_PERIOD: u64 = 10;
/// Offset into the period, away from job assignment at 0.
const THINK_PHASE: u64 = 5;
/// Most steps of one run away from a citizen.
pub const FLEE_STEPS: usize = 6;
/// Mixed into the tick to seed each look around.
const THINK_SALT: u64 = 0x5851_f42d_4c95_7f2d;

pub type AnimalId = Id<Animal>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Species {
    /// A tall grazer that rests long and bolts from people.
    Fernstag,
    /// A small, quick, very shy runner.
    Burrowhop,
    /// A heavy rooter that does not run from anyone.
    Tuskhog,
}

/// How a species moves. Ranges are `(min, max)` with `max` excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Habits {
    pub walk_ticks: u32,
    pub run_ticks: u32,
    /// Steps of one wander.
    pub roam: (i32, i32),
    /// Ticks of rest after a wander.
    pub rest: (i32, i32),
    /// Runs from a citizen this many tiles away or closer; 0 never runs.
    pub shy: i32,
}

impl Species {
    pub const ALL: [Species; 3] = [Species::Fernstag, Species::Burrowhop, Species::Tuskhog];

    pub fn habits(self) -> Habits {
        match self {
            Species::Fernstag => Habits {
                walk_ticks: 4,
                run_ticks: 2,
                roam: (3, 9),
                rest: (40, 160),
                shy: 4,
            },
            Species::Burrowhop => Habits {
                walk_ticks: 3,
                run_ticks: 1,
                roam: (2, 6),
                rest: (20, 80),
                shy: 5,
            },
            Species::Tuskhog => Habits {
                walk_ticks: 5,
                run_ticks: 5,
                roam: (2, 7),
                rest: (60, 240),
                shy: 0,
            },
        }
    }

    /// Carcass units a kill leaves.
    pub fn carcass(self) -> u16 {
        match self {
            Species::Fernstag => 3,
            Species::Burrowhop => 1,
            Species::Tuskhog => 4,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Species::Fernstag => "fernstag",
            Species::Burrowhop => "burrowhop",
            Species::Tuskhog => "tuskhog",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Animal {
    pub species: Species,
    pub pos: Pos,
    /// Remaining steps in reverse order: the next step is the last element.
    pub path: Vec<Pos>,
    pub move_cooldown: u32,
    /// Ticks of rest left.
    pub rest: u32,
    /// Running from a citizen, at the running pace.
    pub fleeing: bool,
    pub hunter: Option<CitizenId>,
}

const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// A legal step from `from` to `to` on the same level.
fn can_step(map: &crate::Map, from: Pos, to: Pos) -> bool {
    let mut ok = false;
    for_each_step(map, from, |n| ok |= n == to && n.z == from.z);
    ok
}

impl World {
    pub fn animals(&self) -> &crate::Store<Animal> {
        &self.animals
    }

    pub(super) fn spawn_animal(&mut self, at: Pos, species: Species) {
        if !self.map.walkable(at) {
            self.events.push(Event::SpawnRejected { at });
            return;
        }
        let animal = self.animals.insert(Animal {
            species,
            pos: at,
            path: Vec::new(),
            move_cooldown: 0,
            rest: 0,
            fleeing: false,
            hunter: None,
        });
        self.events.push(Event::AnimalSpawned { animal, at });
    }

    pub(super) fn think_animals(&mut self) {
        if self.tick % THINK_PERIOD != THINK_PHASE || self.animals.is_empty() {
            return;
        }
        let mut rng = Rng::new(self.tick ^ THINK_SALT);
        let mut watchers = std::mem::take(&mut self.watchers);
        watchers.clear();
        watchers.extend(self.citizens.iter().map(|(_, c)| c.pos));
        for index in 0..self.animals.slot_count() {
            let Some(id) = self.animals.id_at(index) else {
                continue;
            };
            let a = self.animals.get(id).expect("live");
            let habits = a.species.habits();
            let threat = (habits.shy > 0)
                .then(|| {
                    watchers
                        .iter()
                        .filter(|w| w.z == a.pos.z)
                        .map(|&w| (chebyshev(w, a.pos), w))
                        .filter(|&(d, _)| d <= habits.shy)
                        .min()
                })
                .flatten();
            if let Some((_, from)) = threat {
                if !(a.fleeing && !a.path.is_empty()) {
                    self.flee(id, from);
                }
                continue;
            }
            let a = self.animals.get_mut(id).expect("live");
            if !a.path.is_empty() {
                continue;
            }
            a.fleeing = false;
            if a.rest > 0 {
                a.rest = a.rest.saturating_sub(THINK_PERIOD as u32);
                continue;
            }
            let steps = rng.range_i32(habits.roam.0, habits.roam.1);
            let rest = rng.range_i32(habits.rest.0, habits.rest.1) as u32;
            let mut dir = DIRECTIONS[rng.range_i32(0, 8) as usize];
            let mut path = std::mem::take(&mut a.path);
            let mut at = a.pos;
            let mut turns = 0;
            while path.len() < steps as usize && turns < 3 {
                let next = at.offset(dir.0, dir.1, 0);
                if can_step(&self.map, at, next) {
                    path.push(next);
                    at = next;
                } else {
                    dir = DIRECTIONS[rng.range_i32(0, 8) as usize];
                    turns += 1;
                }
            }
            path.reverse();
            let a = self.animals.get_mut(id).expect("live");
            a.path = path;
            a.rest = rest;
        }
        self.watchers = watchers;
    }

    /// Runs straight away from `from`, each step the one that gains the
    /// most distance, until no step gains any.
    fn flee(&mut self, id: AnimalId, from: Pos) {
        let a = self.animals.get_mut(id).expect("live");
        let mut path = std::mem::take(&mut a.path);
        path.clear();
        let mut at = a.pos;
        let far = |p: Pos| {
            let (dx, dy) = (p.x - from.x, p.y - from.y);
            dx * dx + dy * dy
        };
        while path.len() < FLEE_STEPS {
            let mut best = (far(at), at);
            for_each_step(&self.map, at, |n| {
                if n.z == at.z && far(n) > best.0 {
                    best = (far(n), n);
                }
            });
            if best.1 == at {
                break;
            }
            at = best.1;
            path.push(at);
        }
        path.reverse();
        let a = self.animals.get_mut(id).expect("live");
        a.path = path;
        a.fleeing = true;
        a.rest = 0;
    }

    pub(super) fn move_animals(&mut self) {
        for index in 0..self.animals.slot_count() {
            let Some(id) = self.animals.id_at(index) else {
                continue;
            };
            let a = self.animals.get_mut(id).expect("live");
            let Some(&next) = a.path.last() else {
                continue;
            };
            if a.move_cooldown > 0 {
                a.move_cooldown -= 1;
                continue;
            }
            if can_step(&self.map, a.pos, next) {
                let habits = a.species.habits();
                a.pos = next;
                a.path.pop();
                a.move_cooldown = if a.fleeing {
                    habits.run_ticks
                } else {
                    habits.walk_ticks
                } - 1;
            } else {
                a.path.clear();
            }
        }
    }

    /// Moves every animal on `at` to `landing`, which a caller found
    /// walkable, when `at` stopped being walkable.
    pub(super) fn displace_animals(&mut self, at: Pos, landing: Pos) {
        for index in 0..self.animals.slot_count() {
            let Some(id) = self.animals.id_at(index) else {
                continue;
            };
            let a = self.animals.get_mut(id).expect("live");
            if a.pos == at {
                a.pos = landing;
                a.path.clear();
            }
        }
    }
}

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}
