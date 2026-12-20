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

use super::{CitizenId, LIFT_TICKS, World};
use crate::atlas::Biome;
use crate::path::for_each_step;
use crate::{Area, Death, Event, Id, MaterialId, Pos, Rng};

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
    size: u8,
    health: u8,
    attack: u8,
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
            Species::GiantElk => {
                giant(3, 3, 0, Skittish, 10, &[Meadow, Forest, Steppe], None, true)
            }
            Species::Mammoth => giant(5, 6, 3, Calm, 4, &[Tundra, Steppe, Hills], None, true),
            Species::GreatBoar => giant(
                3,
                4,
                2,
                Aggressive,
                8,
                &[Forest, Wetland, Meadow],
                None,
                false,
            ),
            Species::DireWolf => giant(
                2,
                3,
                2,
                Aggressive,
                8,
                &[Steppe, Tundra, Forest, Hills],
                None,
                false,
            ),
            Species::CaveBear => giant(
                4,
                5,
                3,
                Aggressive,
                5,
                &[Hills, Mountains, Forest],
                None,
                false,
            ),
            Species::GiantEagle => giant(
                2,
                3,
                1,
                Skittish,
                6,
                &[Mountains, Hills, Desert],
                None,
                false,
            ),
            Species::GiantSpider => giant(3, 4, 2, Aggressive, 6, &[], Some(1), false),
            Species::RiverBehemoth => giant(6, 7, 3, Calm, 3, &[Wetland, Meadow], None, true),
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
        let (x, y) = if edge < sx {
            (edge, 0)
        } else if edge < 2 * sx {
            (edge - sx, sy - 1)
        } else if edge < 2 * sx + sy {
            (0, edge - 2 * sx)
        } else {
            (sx - 1, edge - 2 * sx - sy)
        };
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
        let prey = self
            .citizens
            .iter()
            .filter(|(_, c)| c.pos.z == at.z && chebyshev(c.pos, at) <= AGGRO_RANGE)
            .map(|(cid, c)| (chebyshev(c.pos, at), cid.index(), cid, c.pos))
            .min();
        let Some((near, _, cid, p)) = prey else {
            return false;
        };
        if near > 1 {
            self.run(id, p, true);
            return true;
        }
        let a = self.animals.get_mut(id).expect("live");
        a.path.clear();
        a.rest = 0;
        let name = a.species.name();
        if rng.chance(BITE_ODDS) {
            let text = format!("A {name} mauls a citizen");
            self.log_combat(text);
            self.wound_citizen(cid, def.attack.max(1), Death::Mauled);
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

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}
