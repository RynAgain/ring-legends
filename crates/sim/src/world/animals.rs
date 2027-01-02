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
//!
//! Megafauna are giant wild animals (see [`Giant`]). At each season's
//! turn, with no wild giant about, one may arrive: on the map edge in a
//! biome it lives in, or on the floor of an opened cavern. An aggressive
//! one, or any that has been hurt, charges a citizen within
//! [`AGGRO_RANGE`] tiles and bites. Hunting one takes several shots, and
//! hunters are only sent in a party (see `hunt.rs`).

use super::blows::Who;
use super::prowl::{Hunter, Killer, Prey};
use super::{CitizenId, LIFT_TICKS, World};
use crate::atlas::Biome;
use crate::path::for_each_step;
use crate::{Area, BodyPart, Death, DeathCause, Event, Id, MaterialId, Pos, Rng, Wound};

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
const GIANT_SALT: u64 = 0x7c0b_52e1_9a3d_46f5;
/// Chance a giant arrives at a season's turn, when none is about.
const GIANT_ODDS: f32 = 0.5;
/// Tiles from which a hostile giant goes for a citizen.
pub const AGGRO_RANGE: i32 = 7;
/// Tiles from a citizen at which a hostile giant is first reported.
const NOTICE_RANGE: i32 = 24;
/// Steps of one charge.
const CHARGE_STEPS: usize = 4;
/// Chance of a bite, each look around beside a citizen.
const BITE_ODDS: f32 = 0.6;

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
    /// A giant, skittish grazer of the open country.
    GiantElk,
    /// A shaggy giant of the cold plains and hills.
    Mammoth,
    /// A bristling giant that charges anything near.
    GreatBoar,
    /// A hunter of the plains and woods, big as a pony.
    DireWolf,
    /// A bear of the hills and mountains that holds its ground.
    CaveBear,
    /// A bird that carries off sheep, shy of crowds.
    GiantEagle,
    /// A giant spider of the middle cavern.
    GiantSpider,
    /// A great, placid beast of the wetlands.
    RiverBehemoth,
}

/// How a giant meets citizens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temper {
    /// Fights only once hurt.
    Calm,
    /// Runs from citizens, and fights once hurt.
    Skittish,
    /// Charges any citizen near.
    Aggressive,
}

impl Temper {
    pub fn name(self) -> &'static str {
        match self {
            Temper::Calm => "calm",
            Temper::Skittish => "skittish",
            Temper::Aggressive => "aggressive",
        }
    }
}

/// What makes a species a giant.
#[derive(Debug, Clone, Copy)]
pub struct Giant {
    /// Scales the sprite, the meat and the time to tame.
    pub size: u8,
    /// Shots it takes to kill.
    pub health: u8,
    /// Damage of a bite.
    pub attack: u8,
    pub temper: Temper,
    /// Weight among the giants that may arrive.
    pub rarity: u8,
    /// Biomes it comes to; empty for the caverns.
    pub biomes: &'static [Biome],
    /// The cavern layer it comes to, if it is a cave giant.
    pub layer: Option<usize>,
    /// Feeds on grass rather than hay and meat.
    pub grazer: bool,
}

const fn giant(
    (size, health, attack): (u8, u8, u8),
    temper: Temper,
    rarity: u8,
    biomes: &'static [Biome],
    layer: Option<usize>,
    grazer: bool,
) -> Giant {
    Giant {
        size,
        health,
        attack,
        temper,
        rarity,
        biomes,
        layer,
        grazer,
    }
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
    /// The giants, which arrive one at a time and rarely.
    pub const GIANTS: [Species; 8] = [
        Species::GiantElk,
        Species::Mammoth,
        Species::GreatBoar,
        Species::DireWolf,
        Species::CaveBear,
        Species::GiantEagle,
        Species::GiantSpider,
        Species::RiverBehemoth,
    ];
    /// Every species, surface, then cave, then the giants.
    pub const EVERY: [Species; 14] = [
        Species::Fernstag,
        Species::Burrowhop,
        Species::Tuskhog,
        Species::Pallidhop,
        Species::Delvehog,
        Species::Gloomback,
        Species::GiantElk,
        Species::Mammoth,
        Species::GreatBoar,
        Species::DireWolf,
        Species::CaveBear,
        Species::GiantEagle,
        Species::GiantSpider,
        Species::RiverBehemoth,
    ];

    /// What makes this species a giant, if it is one.
    pub fn giant(self) -> Option<Giant> {
        use Biome::*;
        use Temper::*;
        Some(match self {
            Species::GiantElk => giant(
                (3, 3, 0),
                Skittish,
                10,
                &[Meadow, Forest, Steppe],
                None,
                true,
            ),
            Species::Mammoth => giant((5, 6, 3), Calm, 4, &[Tundra, Steppe, Hills], None, true),
            Species::GreatBoar => giant(
                (3, 4, 2),
                Aggressive,
                8,
                &[Forest, Wetland, Meadow],
                None,
                false,
            ),
            Species::DireWolf => giant(
                (2, 3, 2),
                Aggressive,
                8,
                &[Steppe, Tundra, Forest, Hills],
                None,
                false,
            ),
            Species::CaveBear => giant(
                (4, 5, 3),
                Aggressive,
                5,
                &[Hills, Mountains, Forest],
                None,
                false,
            ),
            Species::GiantEagle => giant(
                (2, 3, 1),
                Skittish,
                6,
                &[Mountains, Hills, Desert],
                None,
                false,
            ),
            Species::GiantSpider => giant((3, 4, 2), Aggressive, 6, &[], Some(1), false),
            Species::RiverBehemoth => giant((6, 7, 3), Calm, 3, &[Wetland, Meadow], None, true),
            _ => return None,
        })
    }

    pub fn is_giant(self) -> bool {
        self.giant().is_some()
    }

    /// Hunters sent together after one.
    pub fn party(self) -> usize {
        self.giant().map_or(1, |g| if g.size >= 5 { 3 } else { 2 })
    }

    /// What a hunt order should say of the risk, for a wild giant.
    pub fn risk_words(self) -> String {
        let Some(g) = self.giant() else {
            return String::new();
        };
        format!(
            ", giant, {}, needs {} hunters, bites for {}",
            g.temper.name(),
            self.party(),
            g.attack
        )
    }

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
            giant => {
                let g = giant.giant().expect("the rest are giants");
                Habits {
                    walk_ticks: 3 + u32::from(g.size) / 2,
                    run_ticks: 2 + u32::from(g.size) / 3,
                    roam: (3, 9),
                    rest: (60, 220),
                    shy: if g.temper == Temper::Skittish { 7 } else { 0 },
                }
            }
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
            giant => 3 * u16::from(giant.giant().expect("giant").size),
        }
    }

    /// Hide units a kill leaves; only giants leave any.
    pub fn hide(self) -> u16 {
        self.giant().map_or(0, |g| u16::from(g.size))
    }

    pub fn name(self) -> &'static str {
        match self {
            Species::Fernstag => "fernstag",
            Species::Burrowhop => "burrowhop",
            Species::Tuskhog => "tuskhog",
            Species::Pallidhop => "pallidhop",
            Species::Delvehog => "delvehog",
            Species::Gloomback => "gloomback",
            Species::GiantElk => "giant elk",
            Species::Mammoth => "mammoth",
            Species::GreatBoar => "great boar",
            Species::DireWolf => "dire wolf",
            Species::CaveBear => "cave bear",
            Species::GiantEagle => "giant eagle",
            Species::GiantSpider => "giant spider",
            Species::RiverBehemoth => "river behemoth",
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
    /// Shots a giant has taken.
    pub wounds: u8,
    /// A hostile giant was reported to the colony.
    pub noted: bool,
}

impl Animal {
    /// A wild giant that goes for citizens: aggressive, or hurt.
    pub fn fights(&self) -> bool {
        !self.tame()
            && !self.lured()
            && self
                .species
                .giant()
                .is_some_and(|g| g.temper == Temper::Aggressive || self.wounds > 0)
    }

    pub fn tame(&self) -> bool {
        self.home.is_some()
    }

    /// Held still by a tamer on the way.
    pub fn lured(&self) -> bool {
        self.order == Some(AnimalOrder::Tame) && self.hunter.is_some()
    }
}

pub(super) const DIRECTIONS: [(i32, i32); 8] = [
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
pub(super) fn step_toward(map: &crate::Map, at: Pos, (dx, dy): (i32, i32)) -> Option<Pos> {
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

    pub(super) fn add_animal(&mut self, at: Pos, species: Species, home: Option<Pos>) -> AnimalId {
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
            wounds: 0,
            noted: false,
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
        let wild = self
            .animals
            .iter()
            .filter(|(_, a)| !a.tame() && !a.species.is_giant())
            .count();
        if wild >= WILD_CAP {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ MIGRATE_SALT);
        let Some(at) = self.edge_ground(&mut rng) else {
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

    /// The open ground at a random spot on the map edge, if there is any.
    fn edge_ground(&self, rng: &mut Rng) -> Option<Pos> {
        let (sx, sy, _) = self.map.size();
        let edge = rng.range_i32(0, 2 * (sx + sy));
        let (x, y) = edge_tile(edge, sx, sy);
        self.ground(x, y)
    }

    /// The walkable tile open to the sky in a column, if any.
    pub(super) fn ground(&self, x: i32, y: i32) -> Option<Pos> {
        self.map.top(x, y)
    }

    /// At a season's turn, with no wild giant about, one may arrive in a
    /// biome it lives in or on the floor of a cavern already opened.
    pub(super) fn arrive_giant(&mut self) {
        if self
            .animals
            .iter()
            .any(|(_, a)| !a.tame() && a.species.is_giant())
        {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ GIANT_SALT);
        if !rng.chance(GIANT_ODDS) {
            return;
        }
        let here = self
            .world_map
            .biome(self.world_map.site.0, self.world_map.site.1);
        let fits: Vec<(Species, Giant)> = Species::GIANTS
            .into_iter()
            .filter_map(|s| Some((s, s.giant()?)))
            .filter(|(_, g)| match g.layer {
                Some(layer) => self.caverns_found.get(layer).copied().unwrap_or(false),
                None => here.is_some_and(|b| g.biomes.contains(&b)),
            })
            .collect();
        let total: i32 = fits.iter().map(|(_, g)| i32::from(g.rarity)).sum();
        if total == 0 {
            return;
        }
        let mut roll = rng.range_i32(0, total);
        let Some(&(species, def)) = fits.iter().find(|(_, g)| {
            roll -= i32::from(g.rarity);
            roll < 0
        }) else {
            return;
        };
        let Some(at) = (match def.layer {
            Some(layer) => self.cavern_spot(layer, &mut rng),
            None => self.edge_ground(&mut rng),
        }) else {
            return;
        };
        let count = if species == Species::DireWolf { 2 } else { 1 };
        for _ in 0..count {
            self.add_animal(at, species, None);
        }
        self.events
            .push(Event::AnimalsArrived { species, at, count });
    }

    /// A walkable tile of a cavern layer's floor.
    fn cavern_spot(&self, layer: usize, rng: &mut Rng) -> Option<Pos> {
        let floor = crate::material::CAVERN_FLOORS[layer];
        let spots: Vec<Pos> = (0..self.map.tiles().len())
            .filter(|&i| self.map.tiles()[i].material() == floor)
            .map(|i| self.map.pos_of(i))
            .filter(|&p| self.map.walkable(p))
            .collect();
        (!spots.is_empty()).then(|| spots[rng.range_i32(0, spots.len() as i32) as usize])
    }

    /// One young for each species with a tame pair and room in its herd.
    pub(super) fn breed(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ MIGRATE_SALT.rotate_left(17));
        for species in Species::EVERY.into_iter().filter(|s| !s.is_giant()) {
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
        let slots = self.animals.slot_count();
        let phase = (THINK_PHASE + THINK_PERIOD - self.tick % THINK_PERIOD) % THINK_PERIOD;
        if self.animals.is_empty() || phase as usize >= slots {
            return;
        }
        let pastures = self.pasture_areas();
        if self.tick % THINK_PERIOD == THINK_PHASE {
            self.feed_herd(&pastures);
        }
        let mut rng = Rng::new(self.tick ^ THINK_SALT);
        let mut watchers = std::mem::take(&mut self.watchers);
        watchers.clear();
        watchers.extend(self.citizens.iter().map(|(_, c)| c.pos));
        // Each animal thinks once a period, on a tick of its own.
        for index in (phase as usize..slots).step_by(THINK_PERIOD as usize) {
            let Some(id) = self.animals.id_at(index) else {
                continue;
            };
            if !self.monsters.list.is_empty() {
                let a = self.animals.get(id).expect("live");
                let (pos, running) = (a.pos, a.fleeing && !a.path.is_empty());
                if let Some(from) = self.monster_seen(Prey::Animal(id), pos) {
                    if !running {
                        self.run(id, from, false);
                    }
                    continue;
                }
            }
            let a = self.animals.get(id).expect("live");
            if a.lured() {
                let a = self.animals.get_mut(id).expect("live");
                a.path.clear();
                a.fleeing = false;
                continue;
            }
            if a.species.is_giant() && self.giant_look(id, &mut rng, &watchers) {
                continue;
            }
            let a = self.animals.get(id).expect("live");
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
                    self.run(id, from, false);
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

    /// A wild giant that fights within [`NOTICE_RANGE`] of a citizen and
    /// a level or two of them: one a hunting party should go after.
    pub(super) fn giant_menace(&self) -> Option<Species> {
        self.giant_menaces(None).first().copied()
    }

    /// Every such giant, one entry each.
    pub(super) fn giant_menaces(&self, within: Option<(Pos, i32)>) -> Vec<Species> {
        self.menacing(within).map(|a| a.species).collect()
    }

    pub(super) fn menacing(&self, within: Option<(Pos, i32)>) -> impl Iterator<Item = &Animal> {
        self.animals
            .iter()
            .map(|(_, a)| a)
            .filter(|a| a.fights() && !a.tame())
            .filter(move |a| within.is_none_or(|(at, r)| chebyshev(at, a.pos) <= r))
            .filter(|a| {
                self.citizens.iter().any(|(_, c)| {
                    (c.pos.z - a.pos.z).abs() <= 2 && chebyshev(c.pos, a.pos) <= NOTICE_RANGE
                })
            })
    }

    /// What a giant does at a look around: report itself near the
    /// colony, and when it fights, bite a citizen beside it or charge
    /// the nearest in range. Whether it acted.
    fn giant_look(&mut self, id: AnimalId, rng: &mut Rng, watchers: &[Pos]) -> bool {
        let a = self.animals.get(id).expect("live");
        let (at, def) = (a.pos, a.species.giant().expect("a giant"));
        if def.temper == Temper::Aggressive
            && !a.noted
            && !a.tame()
            && watchers.iter().any(|&w| chebyshev(w, at) <= NOTICE_RANGE)
        {
            let species = a.species;
            self.animals.get_mut(id).expect("live").noted = true;
            self.events.push(Event::GiantSeen { species, at });
        }
        if !self.animals.get(id).expect("live").fights() {
            return false;
        }
        let hunter = Hunter::Giant {
            aggressive: def.temper == Temper::Aggressive,
        };
        let prey = self
            .quarry_about()
            .into_iter()
            .filter(|&q| {
                q.pos.z == at.z
                    && chebyshev(q.pos, at) <= AGGRO_RANGE
                    && q.who != Prey::Animal(id)
                    && self.hunts(hunter, q)
            })
            .min_by_key(|&q| self.quarry_rank(at, q));
        let Some(prey) = prey else {
            return false;
        };
        if chebyshev(prey.pos, at) > 1 {
            self.run(id, prey.pos, true);
            return true;
        }
        let a = self.animals.get_mut(id).expect("live");
        a.path.clear();
        a.rest = 0;
        let name = a.species.name();
        if !rng.chance(BITE_ODDS) {
            return true;
        }
        let points = def.attack.max(1);
        match prey.who {
            Prey::Citizen(cid) => {
                self.log_combat(format!("A {name} mauls a citizen"));
                self.wound_citizen(cid, Wound::Cut, points, Death::Mauled);
            }
            Prey::Raider(raider) => {
                let who = self.fighter_name(Who::Raider(raider));
                self.log_combat(format!("A {name} mauls {who}"));
                let killer = Killer {
                    name: format!("A {name}"),
                    cause: DeathCause::Raiding,
                    beast: None,
                    threat: usize::from(def.size) / 2 + 1,
                };
                self.maul_raider(raider, &killer, BodyPart::Torso, Wound::Cut, points);
            }
            Prey::Animal(other) => {
                self.maul_animal(other, &format!("A {name}"));
            }
            Prey::Monster(_) => {}
        }
        true
    }

    /// Runs straight away from `from`, or charges at it, each step the
    /// one that gains the most distance (or loses the most), until no
    /// step does.
    fn run(&mut self, id: AnimalId, from: Pos, charge: bool) {
        let a = self.animals.get_mut(id).expect("live");
        let mut path = std::mem::take(&mut a.path);
        path.clear();
        let mut at = a.pos;
        let far = |p: Pos| {
            let (dx, dy) = (p.x - from.x, p.y - from.y);
            if charge {
                -(dx * dx + dy * dy)
            } else {
                dx * dx + dy * dy
            }
        };
        let steps = if charge { CHARGE_STEPS } else { FLEE_STEPS };
        while path.len() < steps {
            let mut best = (far(at), at);
            for_each_step(&self.map, at, |n| {
                if far(n) > best.0 && n != from {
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
                let on_lift = super::carts::is_lift_step(&self.map, a.pos, next);
                a.pos = next;
                a.path.pop();
                a.move_cooldown = if on_lift {
                    LIFT_TICKS
                } else if a.fleeing {
                    habits.run_ticks - 1
                } else {
                    habits.walk_ticks - 1
                };
            } else {
                a.path.clear();
            }
        }
    }

    /// Moves every animal, raider and monster on `at` to `landing`, which a
    /// caller found walkable, when `at` stopped being walkable.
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
        for m in self.monsters.list.iter_mut().filter(|m| m.pos == at) {
            m.pos = landing;
            m.path.clear();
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
        assert_eq!(names.len(), 14);
        assert!(names.iter().all(|n| !n.is_empty() && n.is_ascii()));
        assert_eq!(Species::Fernstag.name(), "fernstag");
        assert_eq!(Species::Gloomback.name(), "gloomback");
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 14);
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
        let cs: Vec<u16> = Species::EVERY[..6].iter().map(|s| s.carcass()).collect();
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
            join: false,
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

    #[test]
    fn a_dire_wolf_does_not_go_for_a_citizen_up_a_tree() {
        let mut w = crate::world::fight::tests::scene(1, 0);
        let cid = w.citizens.iter().next().expect("someone").0;
        let at = w.citizens.get(cid).unwrap().pos;
        w.citizens.get_mut(cid).unwrap().perch = Some(super::super::Perch {
            height: super::super::TREE_TOP,
            down: false,
        });
        let beside = at.offset(1, 0, 0);
        w.spawn_animal(beside, Species::DireWolf, false);
        let id = w
            .animals
            .iter()
            .find(|(_, a)| a.pos == beside)
            .expect("spawned")
            .0;
        let mut rng = Rng::new(0);
        assert!(!w.giant_look(id, &mut rng, &[at]), "nobody in reach");
    }
}
