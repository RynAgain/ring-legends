//! Husbandry. Tame animals get hungry: every look around adds
//! [`THINK_PERIOD`] ticks of hunger. A tame grazer standing in a pasture
//! zone on soil grazes it away. Anything else eats a unit of hay from a
//! stockpile when hungry, walking to the nearest pile, and starves at
//! [`STARVE_AT`]. Hay is what a harvest leaves behind.
//!
//! Tame grazers are led to the nearest pasture and stay in it. A pet, a
//! tame animal that does not graze, follows the citizen who adopted it.
//!
//! Every [`PRODUCE_PERIOD`] ticks each fed tame animal in a pasture gives
//! its species' product: eggs are laid where it stands, while milk and
//! wool wait on the animal until a citizen with the taming labor tends it
//! (see `hunt.rs`).

use super::animals::{Animal, AnimalId, Species, THINK_PERIOD};
use super::{CitizenId, World};
use crate::{Area, Event, MaterialId, Pos, Shape, ZoneKind, material};

pub const HAY_PER_HARVEST: u16 = 2;
/// Ticks without food before a tame animal looks for some.
pub const HUNGRY_AT: u32 = 3_000;
pub const STARVE_AT: u32 = 12_000;
/// Hunger a grazing animal loses at each look around, beside the
/// [`THINK_PERIOD`] it gains.
const GRAZE_RELIEF: u32 = 30;
pub const PRODUCE_PERIOD: u64 = 1_000;
/// Ticks a citizen works to milk or shear.
pub const TEND_TICKS: u32 = 30;
/// A pet this close to its owner stays put.
const PET_DISTANCE: i32 = 2;
/// How far a pet wanders from its owner.
const PET_ROAM: i32 = 4;
const PRODUCT_UNITS: u16 = 2;

impl Species {
    /// Whether the species feeds on grass; the rest need fodder and can
    /// be adopted as pets.
    pub fn grazes(self) -> bool {
        match self.giant() {
            Some(g) => g.grazer,
            None => Species::ALL.contains(&self) && self != Species::Tuskhog,
        }
    }

    /// What a fed animal gives in one cycle, and whether a citizen must
    /// tend it to collect.
    fn product(self, cycle: u64) -> Option<(MaterialId, bool)> {
        match self {
            Species::Fernstag if cycle.is_multiple_of(2) => Some((material::MILK, true)),
            Species::Fernstag => Some((material::WOOL, true)),
            Species::Burrowhop => Some((material::EGGS, false)),
            _ => None,
        }
    }
}

/// Where a tame animal is walking to.
enum Goal<'a> {
    Hay,
    Near(Pos),
    In(&'a [Area]),
}

impl World {
    pub(super) fn pasture_areas(&self) -> Vec<Area> {
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Pasture)
            .map(|(_, z)| z.area)
            .collect()
    }

    fn grass_at(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| {
            t.shape() == Shape::Floor && matches!(t.material(), material::SOIL | material::MUD)
        })
    }

    fn grazing(&self, a: &Animal, pastures: &[Area]) -> bool {
        a.tame()
            && a.species.grazes()
            && pastures.iter().any(|z| z.contains(a.pos))
            && self.grass_at(a.pos)
    }

    /// Ages the hunger of every tame animal, feeds it from grass or
    /// the hay under it, and lets the starving die.
    pub(super) fn feed_herd(&mut self, pastures: &[Area]) {
        let herd: Vec<AnimalId> = self
            .animals
            .iter()
            .filter(|(_, a)| a.tame())
            .map(|(id, _)| id)
            .collect();
        for id in herd {
            let a = self.animals.get(id).expect("listed");
            let (pos, grazing) = (a.pos, self.grazing(a, pastures));
            let lost = a.owner.is_some_and(|o| !self.citizens.contains(o));
            let hungry = a.hunger >= HUNGRY_AT;
            let ate = hungry && !grazing && self.eat_hay(pos);
            let a = self.animals.get_mut(id).expect("listed");
            if lost {
                a.owner = None;
            }
            a.hunger += THINK_PERIOD as u32;
            if grazing {
                a.hunger = a.hunger.saturating_sub(GRAZE_RELIEF);
            }
            if ate {
                a.hunger = 0;
            }
            if a.hunger >= STARVE_AT {
                self.starve(id);
            }
        }
    }

    /// Takes one free unit of hay from the stockpile pile on `at`.
    fn eat_hay(&mut self, at: Pos) -> bool {
        if !self.stockpile.contains(&at) {
            return false;
        }
        let Some(pile) = self
            .piles
            .get_mut(&at)
            .filter(|p| p.material == material::HAY && p.amount > p.reserved)
        else {
            return false;
        };
        pile.amount -= 1;
        self.prune(at);
        self.goods_version += 1;
        true
    }

    fn starve(&mut self, id: AnimalId) {
        let animal = self.animals.remove(id).expect("listed");
        if let Some(cid) = animal.hunter {
            self.drop_hunt(cid);
        }
        self.events.push(Event::AnimalStarved {
            species: animal.species,
            at: animal.pos,
        });
    }

    /// Sends a tame animal that is hungry, far from its owner or out of
    /// its pasture on its way. False when it has nothing to walk to.
    pub(super) fn steer_tame(&mut self, id: AnimalId, pastures: &[Area]) -> bool {
        let a = self.animals.get(id).expect("live");
        let (pos, grazes) = (a.pos, a.species.grazes());
        if a.hunger >= HUNGRY_AT && !self.grazing(a, pastures) && self.walk_animal(id, Goal::Hay) {
            return true;
        }
        let a = self.animals.get(id).expect("live");
        let owner = a.owner.and_then(|o| self.citizens.get(o)).map(|c| c.pos);
        if let Some(at) = owner
            && (at.z != pos.z || chebyshev(at, pos) > PET_DISTANCE)
            && self.walk_animal(id, Goal::Near(at))
        {
            return true;
        }
        let outside = !pastures.iter().any(|z| z.contains(pos));
        grazes && !pastures.is_empty() && outside && self.walk_animal(id, Goal::In(pastures))
    }

    fn walk_animal(&mut self, id: AnimalId, goal: Goal) -> bool {
        let a = self.animals.get(id).expect("live");
        let (from, home) = (a.pos, a.home);
        let mut path = std::mem::take(&mut self.scratch_path);
        let (piles, stockpile) = (&self.piles, &self.stockpile);
        let found = self.search.best(&self.map, from, &mut path, 0, |q| {
            let hit = match goal {
                // Hay out of its range would take a tame animal off its pasture.
                Goal::Hay => {
                    home.is_none_or(|h| chebyshev(h, q) <= super::animals::PASTURE_RANGE)
                        && stockpile.contains(&q)
                        && piles
                            .get(&q)
                            .is_some_and(|p| p.material == material::HAY && p.amount > p.reserved)
                }
                Goal::Near(o) => q.z == o.z && chebyshev(q, o) <= 1,
                Goal::In(areas) => areas.iter().any(|z| z.contains(q)),
            };
            hit.then_some((0, ()))
        });
        let walks = found.is_some() && !path.is_empty();
        if walks {
            let a = self.animals.get_mut(id).expect("live");
            a.path.clear();
            a.path.extend_from_slice(&path);
            a.fleeing = false;
        }
        self.scratch_path = path;
        walks
    }

    /// Where a pet may roam: near its owner.
    pub(super) fn leash_of(&self, a: &Animal) -> Option<Pos> {
        a.owner.and_then(|o| self.citizens.get(o)).map(|c| c.pos)
    }

    /// Whether a tame animal may roam to `next` from `at`: pets stay near
    /// their owner and pastured grazers in the pasture.
    pub(super) fn may_roam(
        &self,
        a: &Animal,
        pastures: &[Area],
        leash: Option<Pos>,
        at: Pos,
        next: Pos,
    ) -> bool {
        let pastured = a.species.grazes() && pastures.iter().any(|z| z.contains(a.pos));
        if pastured {
            return pastures.iter().any(|z| z.contains(next));
        }
        if let Some(o) = leash {
            return chebyshev(o, next) <= PET_ROAM || chebyshev(o, next) < chebyshev(o, at);
        }
        a.home.is_none_or(|h| {
            chebyshev(h, next) <= super::animals::PASTURE_RANGE
                || chebyshev(h, next) < chebyshev(h, at)
        })
    }

    /// Once a cycle, each fed animal in a pasture gives what its species
    /// gives.
    pub(super) fn produce(&mut self) {
        let pastures = self.pasture_areas();
        if pastures.is_empty() {
            return;
        }
        let cycle = self.tick / PRODUCE_PERIOD;
        let herd: Vec<AnimalId> = self
            .animals
            .iter()
            .filter(|(_, a)| a.tame() && a.hunger < HUNGRY_AT && a.ready.is_none())
            .filter(|(_, a)| pastures.iter().any(|z| z.contains(a.pos)))
            .map(|(id, _)| id)
            .collect();
        for id in herd {
            let a = self.animals.get(id).expect("listed");
            let Some((good, tended)) = a.species.product(cycle) else {
                continue;
            };
            if tended {
                self.animals.get_mut(id).expect("listed").ready = Some(good);
            } else {
                self.drop_goods(a.pos, good, 1);
                self.goods_version += 1;
            }
        }
    }

    /// A tender collects what the animal has ready.
    pub(super) fn collect_product(&mut self, id: AnimalId) {
        let a = self.animals.get_mut(id).expect("hunts keep their animal");
        a.hunter = None;
        let (at, ready) = (a.pos, a.ready.take());
        if let Some(good) = ready {
            self.drop_goods(at, good, PRODUCT_UNITS);
            self.goods_version += 1;
        }
    }

    /// Makes the first free pet of the area the citizen's, or frees the
    /// pets in the area when there is no citizen.
    pub(super) fn adopt_pets(&mut self, area: Area, citizen: Option<CitizenId>) {
        let hit: Vec<AnimalId> = self
            .animals
            .iter()
            .filter(|(_, a)| area.contains(a.pos) && a.tame() && !a.species.grazes())
            .map(|(id, _)| id)
            .collect();
        let Some(cid) = citizen else {
            for id in hit {
                self.animals.get_mut(id).expect("listed").owner = None;
            }
            return;
        };
        if !self.citizens.contains(cid) {
            return;
        }
        let free = hit
            .into_iter()
            .find(|&id| self.animals.get(id).is_some_and(|a| a.owner.is_none()));
        if let Some(id) = free {
            self.animals.get_mut(id).expect("listed").owner = Some(cid);
        }
    }

    /// What a hovering player reads of a tame animal: hunger, place, what
    /// is wrong and what waits to be collected, each led by a comma.
    pub fn animal_words(&self, a: &Animal) -> String {
        if !a.tame() {
            return a.species.risk_words();
        }
        let pastures = self.pasture_areas();
        let mut s = String::new();
        let hungry = a.hunger >= HUNGRY_AT;
        if a.hunger >= STARVE_AT / 2 {
            s += ", starving";
        } else if hungry {
            s += ", hungry";
        }
        let in_pasture = pastures.iter().any(|z| z.contains(a.pos));
        if a.species.grazes() && !pastures.is_empty() {
            s += if in_pasture {
                ", in pasture"
            } else {
                ", outside pasture"
            };
        }
        if hungry && self.stock(material::HAY) == 0 {
            if !a.species.grazes() {
                s += ", no fodder";
            } else if pastures.is_empty() {
                s += ", no pasture or fodder";
            } else if in_pasture && !self.grass_at(a.pos) {
                s += ", no grass or fodder";
            }
        }
        match a.ready {
            Some(material::MILK) => s += ", ready to milk",
            Some(_) => s += ", ready to shear",
            None => {}
        }
        s
    }
}

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}
