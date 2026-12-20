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
//! Animals step like citizens and climb ramps but never take stairs, so
//! the surface herds roam hills and stay out of the halls below. A tile that stops being walkable under one
//! (a channel, a raised wall) moves it aside like a citizen.
//!
//! Hunting would empty the map, so while there are fewer than
//! [`WILD_CAP`] wild animals a small herd wanders in at the map edge
//! every [`MIGRATE_PERIOD`] ticks.
//!
//! A wild animal marked for taming waits, lured, while a tamer walks up
//! to it (see `hunt.rs`). A tame animal runs from no one and grazes
//! within [`PASTURE_RANGE`] tiles of where it was tamed. Every
//! [`BREED_PERIOD`] ticks each species with two or more tame animals,
//! and fewer than [`HERD_CAP`], has one young beside one of them. Tame
//! animals are hunted only once marked for slaughter.

use super::{CitizenId, World};
use crate::path::for_each_step;
use crate::{Area, Event, Id, MaterialId, Pos, Rng};

/// Ticks between looks around.
pub const THINK_PERIOD: u64 = 10;
/// Offset into the period, away from job assignment at 0.
const THINK_PHASE: u64 = 5;
/// Most steps of one run away from a citizen.
pub const FLEE_STEPS: usize = 6;
/// Mixed into the tick to seed each look around.
const THINK_SALT: u64 = 0x5851_f42d_4c95_7f2d;
pub const MIGRATE_PERIOD: u64 = 2_000;
/// Wild animals below which new ones wander in.
pub const WILD_CAP: usize = 24;
pub const BREED_PERIOD: u64 = 4_000;
/// Tame animals of one species past which they have no more young.
pub const HERD_CAP: usize = 10;
/// How far a tame animal grazes from its home tile.
pub const PASTURE_RANGE: i32 = 8;
const MIGRATE_SALT: u64 = 0x2127_599b_f432_5c37;

/// What the colony wants done with an animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AnimalOrder {
    /// A wild animal to tame.
    Tame,
    /// A tame animal to kill for its carcass.
    Slaughter,
}

pub type AnimalId = Id<Animal>;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Species {
    /// A tall grazer that rests long and bolts from people.
    Fernstag,
    /// A small, quick, very shy runner.
    Burrowhop,
    /// A heavy rooter that does not run from anyone.
    Tuskhog,
    /// A pale, blind cave runner of the upper cavern.
    Pallidhop,
    /// A heavy digger of the middle cavern that does not run.
    Delvehog,
    /// A huge, slow brute of the lower cavern that does not run.
    Gloomback,
}

/// How a species moves. Ranges are `(min, max)` with `max` excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    /// The species of the surface, which herds wander in from the map edge.
    pub const ALL: [Species; 3] = [Species::Fernstag, Species::Burrowhop, Species::Tuskhog];
    /// The species of the caverns, shallowest layer first.
    pub const CAVE: [Species; 3] = [Species::Pallidhop, Species::Delvehog, Species::Gloomback];
    /// Every species, surface then cave.
    pub const EVERY: [Species; 6] = [
        Species::Fernstag,
        Species::Burrowhop,
        Species::Tuskhog,
        Species::Pallidhop,
        Species::Delvehog,
        Species::Gloomback,
    ];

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
            Species::Pallidhop => Habits {
                walk_ticks: 3,
                run_ticks: 1,
                roam: (2, 6),
                rest: (20, 80),
                shy: 4,
            },
            Species::Delvehog => Habits {
                walk_ticks: 5,
                run_ticks: 5,
                roam: (2, 6),
                rest: (60, 200),
                shy: 0,
            },
            Species::Gloomback => Habits {
                walk_ticks: 7,
                run_ticks: 7,
                roam: (1, 5),
                rest: (100, 300),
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
            Species::Pallidhop => 1,
            Species::Delvehog => 4,
            Species::Gloomback => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Species::Fernstag => "fernstag",
            Species::Burrowhop => "burrowhop",
            Species::Tuskhog => "tuskhog",
            Species::Pallidhop => "pallidhop",
            Species::Delvehog => "delvehog",
            Species::Gloomback => "gloomback",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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
    /// The hunter or tamer after it.
    pub hunter: Option<CitizenId>,
    /// Where a tame animal grazes around; wild animals have none.
    pub home: Option<Pos>,
    pub order: Option<AnimalOrder>,
    /// Ticks since a tame animal last ate.
    pub hunger: u32,
    /// The citizen a pet follows.
    pub owner: Option<CitizenId>,
    /// A product waiting for a citizen to milk or shear it.
    pub ready: Option<MaterialId>,
}

impl Animal {
    pub fn tame(&self) -> bool {
        self.home.is_some()
    }

    /// Held still by a tamer on the way.
    pub fn lured(&self) -> bool {
        self.order == Some(AnimalOrder::Tame) && self.hunter.is_some()
    }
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

/// A legal step from `from` to `to`. Animals only ever head across the
/// map, so a stair, which stays in its column, is never one they try.
fn can_step(map: &crate::Map, from: Pos, to: Pos) -> bool {
    let mut ok = false;
    for_each_step(map, from, |n| ok |= n == to);
    ok
}

/// The tile one step from `at` in a direction: level, or up or down a ramp.
fn step_toward(map: &crate::Map, at: Pos, (dx, dy): (i32, i32)) -> Option<Pos> {
    [0, 1, -1]
        .into_iter()
        .map(|dz| at.offset(dx, dy, dz))
        .find(|&next| can_step(map, at, next))
}

impl World {
    pub fn animals(&self) -> &crate::Store<Animal> {
        &self.animals
    }

    pub(super) fn spawn_animal(&mut self, at: Pos, species: Species, tame: bool) {
        if !self.map.walkable(at) {
            self.events.push(Event::SpawnRejected { at });
            return;
        }
        let animal = self.add_animal(at, species, tame.then_some(at));
        self.events.push(Event::AnimalSpawned { animal, at });
    }

    fn add_animal(&mut self, at: Pos, species: Species, home: Option<Pos>) -> AnimalId {
        self.animals.insert(Animal {
            species,
            pos: at,
            path: Vec::new(),
            move_cooldown: 0,
            rest: 0,
            fleeing: false,
            hunter: None,
            home,
            order: None,
            hunger: 0,
            owner: None,
            ready: None,
        })
    }

    pub(super) fn mark_animals(&mut self, area: Area, order: Option<AnimalOrder>) {
        let hit: Vec<AnimalId> = self
            .animals
            .iter()
            .filter(|(_, a)| area.contains(a.pos))
            .map(|(id, _)| id)
            .collect();
        for id in hit {
            let a = self.animals.get_mut(id).expect("listed");
            let fits = match order {
                Some(AnimalOrder::Tame) => !a.tame(),
                Some(AnimalOrder::Slaughter) => a.tame(),
                None => true,
            };
            if !fits || a.order == order {
                continue;
            }
            a.order = order;
            // Whoever was after it worked the old order.
            if let Some(cid) = a.hunter {
                self.drop_hunt(cid);
            }
        }
    }

    /// Brings a herd in at the map edge while wild animals are few.
    pub(super) fn migrate(&mut self) {
        let wild = self.animals.iter().filter(|(_, a)| !a.tame()).count();
        if wild >= WILD_CAP {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ MIGRATE_SALT);
        let (sx, sy, _) = self.map.size();
        let edge = rng.range_i32(0, 2 * (sx + sy));
        let (x, y) = edge_tile(edge, sx, sy);
        let Some(at) = self.ground(x, y) else {
            return;
        };
        let species = Species::ALL[rng.range_i32(0, Species::ALL.len() as i32) as usize];
        let count = rng.range_i32(2, 5) as u16;
        for _ in 0..count {
            self.add_animal(at, species, None);
        }
        self.events
            .push(Event::AnimalsArrived { species, at, count });
    }

    /// The walkable tile open to the sky in a column, if any.
    pub(super) fn ground(&self, x: i32, y: i32) -> Option<Pos> {
        self.map.top(x, y)
    }

    /// One young for each species with a tame pair and room in its herd.
    pub(super) fn breed(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ MIGRATE_SALT.rotate_left(17));
        for species in Species::EVERY {
            let herd: Vec<(Pos, Pos)> = self
                .animals
                .iter()
                .filter(|(_, a)| a.species == species)
                .filter_map(|(_, a)| a.home.map(|h| (a.pos, h)))
                .collect();
            if herd.len() < 2 || herd.len() >= HERD_CAP {
                continue;
            }
            let (at, home) = herd[rng.range_i32(0, herd.len() as i32) as usize];
            self.add_animal(at, species, Some(home));
            self.events.push(Event::AnimalBorn { species, at });
        }
    }

    pub(super) fn think_animals(&mut self) {
        if self.tick % THINK_PERIOD != THINK_PHASE || self.animals.is_empty() {
            return;
        }
        let pastures = self.pasture_areas();
        self.feed_herd(&pastures);
        let mut rng = Rng::new(self.tick ^ THINK_SALT);
        let mut watchers = std::mem::take(&mut self.watchers);
        watchers.clear();
        watchers.extend(self.citizens.iter().map(|(_, c)| c.pos));
        for index in 0..self.animals.slot_count() {
            let Some(id) = self.animals.id_at(index) else {
                continue;
            };
            let a = self.animals.get(id).expect("live");
            if a.lured() {
                let a = self.animals.get_mut(id).expect("live");
                a.path.clear();
                a.fleeing = false;
                continue;
            }
            let habits = a.species.habits();
            let threat = (habits.shy > 0 && !a.tame())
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
            if a.tame() && self.steer_tame(id, &pastures) {
                continue;
            }
            let mut path = std::mem::take(&mut self.animals.get_mut(id).expect("live").path);
            let a = self.animals.get(id).expect("live");
            let leash = self.leash_of(a);
            let steps = rng.range_i32(habits.roam.0, habits.roam.1);
            let rest = rng.range_i32(habits.rest.0, habits.rest.1) as u32;
            let mut dir = DIRECTIONS[rng.range_i32(0, 8) as usize];
            let mut at = a.pos;
            let mut turns = 0;
            while path.len() < steps as usize && turns < 3 {
                let next = step_toward(&self.map, at, dir);
                // A tame animal left outside its range may still head back.
                let roams = |next: Pos| !a.tame() || self.may_roam(a, &pastures, leash, at, next);
                if let Some(next) = next.filter(|&n| roams(n)) {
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
                if far(n) > best.0 {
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
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            let r = self.raiders.get_mut(id).expect("live");
            if r.pos == at {
                r.pos = landing;
                r.path.clear();
            }
        }
    }
}

/// The `edge`th tile walking the map's rim: top row, bottom row, left
/// column, right column.
fn edge_tile(edge: i32, sx: i32, sy: i32) -> (i32, i32) {
    if edge < sx {
        (edge, 0)
    } else if edge < 2 * sx {
        (edge - sx, sy - 1)
    } else if edge < 2 * sx + sy {
        (0, edge - 2 * sx)
    } else {
        (sx - 1, edge - 2 * sx - sy)
    }
}

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_have_their_names() {
        let names = Species::EVERY.map(Species::name);
        assert_eq!(names.len(), 6);
        assert!(names.iter().all(|n| !n.is_empty() && n.is_ascii()));
        assert_eq!(Species::Fernstag.name(), "fernstag");
        assert_eq!(Species::Gloomback.name(), "gloomback");
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 6);
    }

    #[test]
    fn young_are_born_to_a_tame_herd_at_a_rolled_member() {
        let mut born = Vec::new();
        for t in 0..24u64 {
            let mut w = crate::world::testkit::hall();
            for x in 0..4 {
                let p = Pos::new(2 + 3 * x, 2, crate::world::testkit::Z);
                w.spawn_animal(p, Species::Fernstag, true);
            }
            w.tick = t * 977;
            w.breed();
            let (_, last) = w.animals.iter().last().expect("some");
            assert_eq!(w.animals.iter().count(), 5);
            born.push(last.pos.x);
        }
        assert_eq!(
            born,
            [
                11, 5, 8, 2, 8, 5, 8, 11, 8, 8, 11, 2, 5, 2, 5, 8, 8, 5, 2, 2, 2, 2, 11, 2
            ]
        );
    }

    #[test]
    fn a_tame_animal_roams_when_it_thinks() {
        let mut w = crate::world::testkit::hall();
        let p = Pos::new(10, 8, crate::world::testkit::Z);
        w.spawn_animal(p, Species::Fernstag, true);
        let mut walked = 0;
        for t in 0..20 {
            w.tick = THINK_PHASE + t * THINK_PERIOD;
            w.think_animals();
            let (_, a) = w.animals.iter().next().expect("one");
            walked += usize::from(!a.path.is_empty());
        }
        assert_eq!(walked, 20);
    }

    const GOLD_MIGRATE: [usize; 32] = [
        4, 4, 2, 2, 3, 2, 4, 3, 4, 3, 2, 4, 4, 2, 2, 3, 3, 3, 4, 4, 3, 2, 3, 3, 4, 2, 2, 4, 3, 4,
        2, 2,
    ];

    fn meadow() -> World {
        let (z, air) = (
            crate::world::testkit::Z,
            crate::Tile::new(0, crate::Shape::Open),
        );
        let mut map = crate::Map::new(4, 4, 1, air);
        let (sx, sy, _) = map.size();
        for y in 0..sy {
            for x in 0..sx {
                map.set(
                    Pos::new(x, y, z),
                    crate::Tile::new(crate::material::STONE, crate::Shape::Floor),
                );
            }
        }
        World::new(map)
    }

    fn herd(w: &mut World) -> (AnimalId, AnimalId) {
        let z = crate::world::testkit::Z;
        w.spawn_animal(Pos::new(10, 8, z), Species::Fernstag, false);
        w.spawn_animal(Pos::new(12, 8, z), Species::Fernstag, true);
        let mut ids = w.animals.iter().map(|(id, _)| id);
        (ids.next().expect("wild"), ids.next().expect("tame"))
    }

    #[test]
    fn carcasses_and_lures() {
        let cs: Vec<u16> = Species::EVERY.map(Species::carcass).to_vec();
        assert_eq!(cs.iter().sum::<u16>(), 21);
        assert_eq!(Species::Fernstag.carcass(), 3);
        assert_eq!(Species::Burrowhop.carcass(), 1);
        assert_eq!(Species::Gloomback.carcass(), 8);
        let mut w = crate::world::testkit::hall();
        let (wild, _) = herd(&mut w);
        let c = crate::world::testkit::citizen(&mut w, 1, 1);
        let a = w.animals.get_mut(wild).expect("a");
        assert!(!a.lured());
        a.order = Some(AnimalOrder::Tame);
        assert!(!a.lured());
        a.hunter = Some(c);
        assert!(a.lured());
        a.order = Some(AnimalOrder::Slaughter);
        assert!(!a.lured());
        a.order = None;
        assert!(!a.lured());
    }

    #[test]
    fn steps_go_level_or_down_a_ramp() {
        assert_eq!(
            DIRECTIONS,
            [
                (1, 0),
                (1, 1),
                (0, 1),
                (-1, 1),
                (-1, 0),
                (-1, -1),
                (0, -1),
                (1, -1)
            ]
        );
        let z = crate::world::testkit::Z;
        let mut w = crate::world::testkit::hall();
        let at = Pos::new(10, 8, z);
        for (dx, dy) in DIRECTIONS {
            assert_eq!(
                step_toward(&w.map, at, (dx, dy)),
                Some(at.offset(dx, dy, 0))
            );
        }
        let top = Pos::new(10, 8, z + 1);
        let low = Pos::new(11, 8, z);
        w.map.set(
            low,
            crate::Tile::new(crate::material::STONE, crate::Shape::Ramp),
        );
        w.map.set(
            low.up(),
            crate::Tile::new(crate::material::STONE, crate::Shape::Open),
        );
        assert_eq!(step_toward(&w.map, top, (1, 0)), Some(low));
        assert_eq!(
            step_toward(&w.map, top, (-1, 0)),
            Some(Pos::new(9, 8, z + 1))
        );
        assert!(can_step(&w.map, top, low));
        assert!(!can_step(&w.map, top, Pos::new(12, 8, z + 1)));
    }

    #[test]
    fn marking_picks_the_animals_the_order_fits() {
        let z = crate::world::testkit::Z;
        let all = Area::new(Pos::new(0, 0, z), Pos::new(39, 15, z));
        let mut w = crate::world::testkit::hall();
        let (wild, tame) = herd(&mut w);
        let order = |w: &World, id| w.animals.get(id).expect("a").order;
        w.mark_animals(Area::single(Pos::new(30, 1, z)), Some(AnimalOrder::Tame));
        assert_eq!((order(&w, wild), order(&w, tame)), (None, None));
        w.mark_animals(all, Some(AnimalOrder::Tame));
        assert_eq!(
            (order(&w, wild), order(&w, tame)),
            (Some(AnimalOrder::Tame), None)
        );
        w.mark_animals(all, Some(AnimalOrder::Slaughter));
        assert_eq!(
            (order(&w, wild), order(&w, tame)),
            (Some(AnimalOrder::Tame), Some(AnimalOrder::Slaughter))
        );
        w.mark_animals(Area::single(Pos::new(10, 8, z)), None);
        assert_eq!(
            (order(&w, wild), order(&w, tame)),
            (None, Some(AnimalOrder::Slaughter))
        );
        w.mark_animals(all, None);
        assert_eq!((order(&w, wild), order(&w, tame)), (None, None));
    }

    #[test]
    fn a_new_order_calls_off_the_hunter_but_the_same_one_does_not() {
        let z = crate::world::testkit::Z;
        let all = Area::new(Pos::new(0, 0, z), Pos::new(39, 15, z));
        let mut w = crate::world::testkit::hall();
        let (wild, _) = herd(&mut w);
        let c = crate::world::testkit::citizen(&mut w, 1, 1);
        w.mark_animals(all, Some(AnimalOrder::Tame));
        w.animals.get_mut(wild).expect("a").hunter = Some(c);
        w.citizens.get_mut(c).expect("c").hunt = Some(crate::Hunt {
            animal: wild,
            aim: 0,
            tame: true,
            tend: false,
        });
        w.mark_animals(all, Some(AnimalOrder::Tame));
        assert_eq!(w.animals.get(wild).expect("a").hunter, Some(c));
        assert!(w.citizens.get(c).expect("c").hunt.is_some());
        w.mark_animals(all, None);
        assert_eq!(w.animals.get(wild).expect("a").hunter, None);
        assert!(w.citizens.get(c).expect("c").hunt.is_none());
    }

    #[test]
    fn herds_come_in_at_the_edge_until_the_wild_are_many() {
        let mut log = Vec::new();
        let mut spots = Vec::new();
        for t in 0..32u64 {
            let mut w = meadow();
            w.tick = t * 977;
            w.migrate();
            log.push(w.animals.iter().count());
            let (_, a) = w.animals.iter().next().expect("arrived");
            spots.push((a.pos.x, a.pos.y));
        }
        let gold = [
            (33, 63),
            (44, 0),
            (61, 0),
            (62, 63),
            (9, 63),
            (63, 23),
            (0, 35),
            (29, 0),
            (14, 63),
            (0, 37),
            (0, 43),
            (0, 29),
            (0, 23),
            (63, 29),
            (63, 52),
            (63, 29),
            (26, 63),
            (0, 38),
            (0, 39),
            (63, 24),
            (4, 0),
            (63, 22),
            (13, 63),
            (57, 63),
            (0, 54),
            (0, 53),
            (57, 0),
            (49, 0),
            (0, 55),
            (63, 60),
            (42, 0),
            (34, 0),
        ];
        assert_eq!(spots, gold);
        assert_eq!(log, GOLD_MIGRATE);
        let z = crate::world::testkit::Z;
        for (wild, tame) in [(WILD_CAP - 1, 0), (WILD_CAP, 0), (WILD_CAP - 1, 9)] {
            let mut grew = 0;
            for t in 0..32u64 {
                let mut w = meadow();
                for i in 0..wild {
                    w.spawn_animal(Pos::new(i as i32, 3, z), Species::Fernstag, false);
                }
                for i in 0..tame {
                    w.spawn_animal(Pos::new(i, 5, z), Species::Fernstag, true);
                }
                w.tick = t * 977;
                let before = w.animals.iter().count();
                w.migrate();
                grew += usize::from(w.animals.iter().count() > before);
            }
            assert_eq!(grew, usize::from(wild < WILD_CAP) * 32, "{wild} {tame}");
        }
    }

    #[test]
    fn the_rim_is_walked_row_row_column_column() {
        let (sx, sy) = (5, 3);
        let rim: Vec<(i32, i32)> = (0..2 * (sx + sy)).map(|e| edge_tile(e, sx, sy)).collect();
        assert_eq!(
            rim,
            [
                (0, 0),
                (1, 0),
                (2, 0),
                (3, 0),
                (4, 0),
                (0, 2),
                (1, 2),
                (2, 2),
                (3, 2),
                (4, 2),
                (0, 0),
                (0, 1),
                (0, 2),
                (4, 0),
                (4, 1),
                (4, 2),
            ]
        );
    }

    #[test]
    fn breeding_needs_a_pair_and_room() {
        let z = crate::world::testkit::Z;
        for (tame, born) in [(1, 0), (2, 1), (HERD_CAP - 1, 1), (HERD_CAP, 0)] {
            let mut w = crate::world::testkit::hall();
            for i in 0..tame {
                w.spawn_animal(Pos::new(i as i32, 2, z), Species::Fernstag, true);
            }
            w.breed();
            assert_eq!(w.animals.iter().count(), tame + born, "{tame}");
        }
    }

    #[test]
    fn animals_think_only_in_their_phase_and_roam_by_the_tick() {
        let z = crate::world::testkit::Z;
        let mut w = crate::world::testkit::hall();
        w.spawn_animal(Pos::new(10, 8, z), Species::Fernstag, true);
        for t in [
            THINK_PHASE + 1,
            THINK_PHASE + THINK_PERIOD - 1,
            THINK_PHASE + 2,
        ] {
            w.tick = t;
            w.think_animals();
            let (_, a) = w.animals.iter().next().expect("one");
            assert!(a.path.is_empty(), "{t}");
        }
        let mut ends = Vec::new();
        for t in 0..12 {
            let mut w = crate::world::testkit::hall();
            w.spawn_animal(Pos::new(10, 8, z), Species::Fernstag, true);
            w.tick = THINK_PHASE + t * THINK_PERIOD;
            w.think_animals();
            let (_, a) = w.animals.iter().next().expect("one");
            let end = a.path.last().copied().expect("walks");
            ends.push((end.x, end.y));
        }
        let gold = [(11, 9), (9, 9), (9, 7), (11, 7)];
        assert_eq!(ends, gold.repeat(3));
    }
}
