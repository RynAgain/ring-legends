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

#[cfg(test)]
mod tests {
    use super::super::rooms::Zone;
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{Tile, ZoneKind};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn zone(w: &mut World, kind: ZoneKind, a: Pos, b: Pos) {
        w.zones.insert(Zone {
            kind,
            area: Area::new(a, b),
            owner: None,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
    }

    fn herd(w: &mut World, p: Pos, species: Species, tame: bool) -> AnimalId {
        w.spawn_animal(p, species, tame);
        w.animals.iter().map(|(id, _)| id).last().unwrap()
    }

    fn soil(w: &mut World, p: Pos) {
        w.map.set(p, Tile::new(material::SOIL, Shape::Floor));
    }

    #[test]
    fn only_some_species_graze() {
        assert!(Species::Fernstag.grazes());
        assert!(Species::Burrowhop.grazes());
        assert!(!Species::Tuskhog.grazes());
        assert!(!Species::Pallidhop.grazes());
        assert!(!Species::Delvehog.grazes());
        assert!(!Species::Gloomback.grazes());
    }

    #[test]
    fn each_species_gives_its_own_product() {
        assert_eq!(Species::Fernstag.product(0), Some((material::MILK, true)));
        assert_eq!(Species::Fernstag.product(1), Some((material::WOOL, true)));
        assert_eq!(Species::Fernstag.product(2), Some((material::MILK, true)));
        assert_eq!(Species::Burrowhop.product(0), Some((material::EGGS, false)));
        assert_eq!(Species::Burrowhop.product(1), Some((material::EGGS, false)));
        for s in [
            Species::Tuskhog,
            Species::Pallidhop,
            Species::Delvehog,
            Species::Gloomback,
        ] {
            assert_eq!(s.product(0), None);
            assert_eq!(s.product(1), None);
        }
    }

    #[test]
    fn pastures_are_the_pasture_zones_only() {
        let mut w = testkit::hall();
        assert!(w.pasture_areas().is_empty());
        zone(&mut w, ZoneKind::Dormitory, at(1, 1), at(2, 2));
        assert!(w.pasture_areas().is_empty());
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        zone(&mut w, ZoneKind::Hospital, at(20, 5), at(21, 5));
        assert_eq!(w.pasture_areas(), vec![Area::new(at(5, 5), at(8, 8))]);
    }

    #[test]
    fn grass_is_soil_or_mud_floor() {
        let mut w = testkit::hall();
        assert!(!w.grass_at(at(3, 3)));
        soil(&mut w, at(3, 3));
        assert!(w.grass_at(at(3, 3)));
        w.map.set(at(4, 3), Tile::new(material::MUD, Shape::Floor));
        assert!(w.grass_at(at(4, 3)));
        w.map.set(at(5, 3), Tile::new(material::SOIL, Shape::Wall));
        assert!(!w.grass_at(at(5, 3)));
        w.map
            .set(at(6, 3), Tile::new(material::STONE, Shape::Floor));
        assert!(!w.grass_at(at(6, 3)));
        assert!(!w.grass_at(Pos::new(-1, 0, Z)));
    }

    #[test]
    fn a_tame_grazer_grazes_on_grass_inside_a_pasture() {
        let pastures = vec![Area::new(at(5, 5), at(8, 8))];
        let cases = [
            (at(6, 6), Species::Fernstag, true, true, true),
            (at(6, 6), Species::Fernstag, false, true, false),
            (at(6, 6), Species::Tuskhog, true, true, false),
            (at(6, 6), Species::Fernstag, true, false, false),
            (at(12, 6), Species::Fernstag, true, true, false),
        ];
        for (p, species, tame, grass, want) in cases {
            let mut w2 = testkit::hall();
            zone(&mut w2, ZoneKind::Pasture, at(5, 5), at(8, 8));
            if grass {
                soil(&mut w2, p);
            }
            let id = herd(&mut w2, p, species, tame);
            assert_eq!(w2.grazing(w2.animals.get(id).unwrap(), &pastures), want);
        }
    }

    fn words(w: &World, id: AnimalId) -> String {
        w.animal_words(w.animals.get(id).unwrap())
    }

    #[test]
    fn a_wild_animal_has_no_words() {
        let mut w = testkit::hall();
        let id = herd(&mut w, at(5, 5), Species::Fernstag, false);
        assert_eq!(words(&w, id), "");
    }

    #[test]
    fn hunger_pasture_and_fodder_are_told_in_order() {
        let mut w = testkit::hall();
        let id = herd(&mut w, at(5, 5), Species::Fernstag, true);
        assert_eq!(words(&w, id), "");
        w.animals.get_mut(id).unwrap().hunger = HUNGRY_AT;
        assert_eq!(words(&w, id), ", hungry, no pasture or fodder");
        w.animals.get_mut(id).unwrap().hunger = STARVE_AT / 2;
        assert_eq!(words(&w, id), ", starving, no pasture or fodder");
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        assert_eq!(words(&w, id), ", starving, in pasture, no grass or fodder");
        soil(&mut w, at(5, 5));
        assert_eq!(words(&w, id), ", starving, in pasture");
        w.animals.get_mut(id).unwrap().pos = at(15, 5);
        assert_eq!(words(&w, id), ", starving, outside pasture");
        w.animals.get_mut(id).unwrap().hunger = 0;
        assert_eq!(words(&w, id), ", outside pasture");
    }

    #[test]
    fn fodder_in_store_and_other_species_change_the_words() {
        let mut w = testkit::hall();
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        let id = herd(&mut w, at(6, 6), Species::Fernstag, true);
        w.animals.get_mut(id).unwrap().hunger = HUNGRY_AT;
        assert_eq!(words(&w, id), ", hungry, in pasture, no grass or fodder");
        w.stockpile.insert(at(2, 2));
        w.drop_goods(at(2, 2), material::HAY, 1);
        assert_eq!(w.stock(material::HAY), 1);
        assert_eq!(words(&w, id), ", hungry, in pasture");
        let hog = herd(&mut w, at(6, 7), Species::Tuskhog, true);
        w.animals.get_mut(hog).unwrap().hunger = HUNGRY_AT;
        assert_eq!(words(&w, hog), ", hungry");
        w.piles.clear();
        assert_eq!(words(&w, hog), ", hungry, no fodder");
        let hop = herd(&mut w, at(6, 8), Species::Burrowhop, true);
        w.animals.get_mut(hop).unwrap().ready = Some(material::WOOL);
        assert_eq!(words(&w, hop), ", in pasture, ready to shear");
        w.animals.get_mut(hop).unwrap().ready = Some(material::MILK);
        assert_eq!(words(&w, hop), ", in pasture, ready to milk");
    }

    #[test]
    fn distance_is_the_longer_side() {
        assert_eq!(chebyshev(at(0, 0), at(3, 1)), 3);
        assert_eq!(chebyshev(at(0, 0), at(1, 3)), 3);
        assert_eq!(chebyshev(at(5, 5), at(1, 2)), 4);
        assert_eq!(chebyshev(at(1, 2), at(5, 5)), 4);
    }

    fn tame(w: &mut World, p: Pos, species: Species) -> AnimalId {
        herd(w, p, species, true)
    }

    fn hay_at(w: &mut World, p: Pos, amount: u16) {
        w.stockpile.insert(p);
        w.add_goods(p, material::HAY, amount);
    }

    fn hunger(w: &World, id: AnimalId) -> u32 {
        w.animals.get(id).unwrap().hunger
    }

    #[test]
    fn every_look_ages_hunger_and_grazing_relieves_it() {
        let mut w = testkit::hall();
        let pastures = vec![Area::new(at(5, 5), at(8, 8))];
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        soil(&mut w, at(6, 6));
        let wild = herd(&mut w, at(2, 2), Species::Fernstag, false);
        let idle = tame(&mut w, at(2, 3), Species::Tuskhog);
        let grazer = tame(&mut w, at(6, 6), Species::Fernstag);
        for id in [idle, grazer] {
            w.animals.get_mut(id).unwrap().hunger = 100;
        }
        w.feed_herd(&pastures);
        assert_eq!(hunger(&w, wild), 0);
        assert_eq!(hunger(&w, idle), 100 + THINK_PERIOD as u32);
        assert_eq!(hunger(&w, grazer), 100 + THINK_PERIOD as u32 - GRAZE_RELIEF);
    }

    #[test]
    fn a_hungry_animal_eats_hay_where_it_stands_unless_it_grazes() {
        let mut w = testkit::hall();
        let pastures = vec![Area::new(at(5, 5), at(8, 8))];
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        soil(&mut w, at(6, 6));
        hay_at(&mut w, at(2, 2), 5);
        hay_at(&mut w, at(6, 6), 5);
        hay_at(&mut w, at(3, 3), 5);
        let eater = tame(&mut w, at(2, 2), Species::Tuskhog);
        let grazer = tame(&mut w, at(6, 6), Species::Fernstag);
        let full = tame(&mut w, at(3, 3), Species::Tuskhog);
        w.animals.get_mut(eater).unwrap().hunger = HUNGRY_AT;
        w.animals.get_mut(grazer).unwrap().hunger = HUNGRY_AT;
        w.animals.get_mut(full).unwrap().hunger = HUNGRY_AT - 1;
        w.feed_herd(&pastures);
        assert_eq!(hunger(&w, eater), 0);
        assert_eq!(w.piles[&at(2, 2)].amount, 4);
        assert_eq!(
            hunger(&w, grazer),
            HUNGRY_AT + THINK_PERIOD as u32 - GRAZE_RELIEF
        );
        assert_eq!(w.piles[&at(6, 6)].amount, 5);
        assert_eq!(hunger(&w, full), HUNGRY_AT - 1 + THINK_PERIOD as u32);
        assert_eq!(w.piles[&at(3, 3)].amount, 5);
    }

    #[test]
    fn an_animal_whose_owner_is_gone_is_free() {
        let mut w = testkit::hall();
        let kept = testkit::citizen(&mut w, 1, 1);
        let gone = testkit::citizen(&mut w, 2, 2);
        let a = tame(&mut w, at(5, 5), Species::Tuskhog);
        let b = tame(&mut w, at(6, 5), Species::Tuskhog);
        w.animals.get_mut(a).unwrap().owner = Some(kept);
        w.animals.get_mut(b).unwrap().owner = Some(gone);
        w.citizens.remove(gone);
        w.feed_herd(&[]);
        assert_eq!(w.animals.get(a).unwrap().owner, Some(kept));
        assert_eq!(w.animals.get(b).unwrap().owner, None);
    }

    #[test]
    fn an_animal_starves_when_hunger_reaches_the_limit() {
        let mut w = testkit::hall();
        let ok = tame(&mut w, at(5, 5), Species::Tuskhog);
        let doomed = tame(&mut w, at(6, 5), Species::Tuskhog);
        w.animals.get_mut(ok).unwrap().hunger = STARVE_AT - THINK_PERIOD as u32 - 1;
        w.animals.get_mut(doomed).unwrap().hunger = STARVE_AT - THINK_PERIOD as u32;
        w.events.clear();
        w.feed_herd(&[]);
        assert!(w.animals.get(ok).is_some());
        assert!(w.animals.get(doomed).is_none());
        assert!(w.events.contains(&Event::AnimalStarved {
            species: Species::Tuskhog,
            at: at(6, 5),
        }));
    }

    #[test]
    fn hay_is_eaten_only_from_a_stockpile_pile_with_a_free_unit() {
        let mut w = testkit::hall();
        assert!(!w.eat_hay(at(2, 2)), "no pile");
        w.add_goods(at(2, 2), material::HAY, 3);
        assert!(!w.eat_hay(at(2, 2)), "not a stockpile");
        w.stockpile.insert(at(3, 3));
        w.add_goods(at(3, 3), material::STONE, 3);
        assert!(!w.eat_hay(at(3, 3)), "not hay");
        hay_at(&mut w, at(4, 4), 1);
        w.piles.get_mut(&at(4, 4)).unwrap().reserved = 1;
        assert!(!w.eat_hay(at(4, 4)), "all of it is claimed");
        hay_at(&mut w, at(5, 5), 2);
        let version = w.goods_version;
        assert!(w.eat_hay(at(5, 5)));
        assert_eq!(w.piles[&at(5, 5)].amount, 1);
        assert_eq!(w.goods_version, version + 1);
        assert!(w.eat_hay(at(5, 5)));
        assert!(!w.piles.contains_key(&at(5, 5)), "an empty pile goes");
    }

    #[test]
    fn a_hunter_loses_the_animal_that_starves() {
        let mut w = testkit::hall();
        let id = tame(&mut w, at(6, 5), Species::Tuskhog);
        let cid = testkit::citizen(&mut w, 1, 1);
        w.animals.get_mut(id).unwrap().hunter = Some(cid);
        w.citizens.get_mut(cid).unwrap().hunt = Some(super::super::hunt::Hunt {
            animal: id,
            aim: 0,
            tame: false,
            tend: false,
            join: false,
        });
        w.starve(id);
        assert!(w.citizens.get(cid).unwrap().hunt.is_none());
    }

    #[test]
    fn a_hungry_animal_walks_to_hay_it_may_eat() {
        let mut w = testkit::hall();
        hay_at(&mut w, at(18, 8), 2);
        let id = tame(&mut w, at(10, 8), Species::Tuskhog);
        w.animals.get_mut(id).unwrap().hunger = HUNGRY_AT;
        assert!(w.steer_tame(id, &[]));
        let path = &w.animals.get(id).unwrap().path;
        assert_eq!(path.first(), Some(&at(18, 8)));
        assert_eq!(path.len(), 8);
    }

    #[test]
    fn hay_out_of_stock_or_claimed_is_no_goal() {
        let mut w = testkit::hall();
        let id = tame(&mut w, at(10, 8), Species::Tuskhog);
        assert!(!w.walk_animal(id, Goal::Hay), "no hay anywhere");
        w.add_goods(at(14, 8), material::HAY, 2);
        assert!(!w.walk_animal(id, Goal::Hay), "hay outside a stockpile");
        w.stockpile.insert(at(15, 8));
        assert!(!w.walk_animal(id, Goal::Hay), "a bare stockpile tile");
        w.stockpile.insert(at(16, 8));
        w.add_goods(at(16, 8), material::STONE, 4);
        assert!(!w.walk_animal(id, Goal::Hay), "stone is no fodder");
        hay_at(&mut w, at(17, 8), 1);
        w.piles.get_mut(&at(17, 8)).unwrap().reserved = 1;
        assert!(!w.walk_animal(id, Goal::Hay), "claimed hay");
        w.piles.get_mut(&at(17, 8)).unwrap().reserved = 0;
        assert!(w.walk_animal(id, Goal::Hay));
    }

    #[test]
    fn walking_to_a_goal_already_reached_goes_nowhere() {
        let mut w = testkit::hall();
        hay_at(&mut w, at(10, 8), 2);
        let id = tame(&mut w, at(10, 8), Species::Tuskhog);
        assert!(!w.walk_animal(id, Goal::Hay));
        assert!(w.animals.get(id).unwrap().path.is_empty());
    }

    #[test]
    fn walking_sets_the_path_and_stops_fleeing() {
        let mut w = testkit::hall();
        let id = tame(&mut w, at(10, 8), Species::Tuskhog);
        w.animals.get_mut(id).unwrap().fleeing = true;
        w.animals.get_mut(id).unwrap().path = vec![at(1, 1), at(2, 2)];
        assert!(w.walk_animal(id, Goal::Near(at(16, 8))));
        let a = w.animals.get(id).unwrap();
        assert!(!a.fleeing);
        assert_eq!(a.path.first(), Some(&at(15, 8)));
        assert_eq!(a.path.len(), 5);
    }

    #[test]
    fn a_pet_far_from_its_owner_walks_to_it_and_one_near_stays() {
        let mut w = testkit::hall();
        let owner = testkit::citizen(&mut w, 20, 8);
        let pet = tame(&mut w, at(17, 8), Species::Tuskhog);
        w.animals.get_mut(pet).unwrap().owner = Some(owner);
        assert!(w.steer_tame(pet, &[]), "three away");
        w.animals.get_mut(pet).unwrap().path.clear();
        w.animals.get_mut(pet).unwrap().pos = at(18, 8);
        assert!(!w.steer_tame(pet, &[]), "two away is near enough");
        assert!(w.animals.get(pet).unwrap().path.is_empty());
        w.animals.get_mut(pet).unwrap().pos = at(20, 8);
        assert!(!w.steer_tame(pet, &[]));
        w.animals.get_mut(pet).unwrap().pos = at(20, 12);
        assert!(w.steer_tame(pet, &[]));
        let path = &w.animals.get(pet).unwrap().path;
        assert_eq!(chebyshev(path[0], at(20, 8)), 1);
    }

    #[test]
    fn a_pet_on_another_level_walks_to_its_owner_up_the_stairs() {
        let mut w = testkit::hall();
        for z in [Z, Z + 1] {
            w.map
                .set(Pos::new(20, 8, z), Tile::new(material::STONE, Shape::Stair));
        }
        let owner = w.add_citizen(Pos::new(21, 8, Z + 1), None);
        let pet = tame(&mut w, at(19, 8), Species::Tuskhog);
        w.animals.get_mut(pet).unwrap().owner = Some(owner);
        assert!(w.steer_tame(pet, &[]));
        let path = &w.animals.get(pet).unwrap().path;
        assert_eq!(path.first().map(|p| p.z), Some(Z + 1));
    }

    #[test]
    fn a_grazer_outside_the_pasture_is_led_in_and_others_are_not() {
        let mut w = testkit::hall();
        let pastures = vec![Area::new(at(5, 5), at(8, 8))];
        let grazer = tame(&mut w, at(12, 6), Species::Fernstag);
        let hog = tame(&mut w, at(12, 7), Species::Tuskhog);
        let inside = tame(&mut w, at(6, 6), Species::Fernstag);
        assert!(w.steer_tame(grazer, &pastures));
        assert!(pastures[0].contains(w.animals.get(grazer).unwrap().path[0]));
        assert!(!w.steer_tame(hog, &pastures));
        assert!(!w.steer_tame(inside, &pastures));
        let loose = tame(&mut w, at(12, 8), Species::Fernstag);
        assert!(!w.steer_tame(loose, &[]), "no pasture to go to");
    }

    #[test]
    fn a_pets_leash_is_its_owners_place() {
        let mut w = testkit::hall();
        let owner = testkit::citizen(&mut w, 7, 9);
        let pet = tame(&mut w, at(5, 5), Species::Tuskhog);
        assert_eq!(w.leash_of(w.animals.get(pet).unwrap()), None);
        w.animals.get_mut(pet).unwrap().owner = Some(owner);
        assert_eq!(w.leash_of(w.animals.get(pet).unwrap()), Some(at(7, 9)));
    }

    #[test]
    fn a_leashed_pet_roams_near_its_owner_or_back_toward_it() {
        let mut w = testkit::hall();
        let pet = tame(&mut w, at(5, 5), Species::Tuskhog);
        let a = w.animals.get(pet).unwrap().clone();
        let o = at(20, 8);
        let roam =
            |at_x: i32, next_x: i32| w.may_roam(&a, &[], Some(o), at(at_x, 8), at(next_x, 8));
        assert!(roam(16, 16));
        assert!(roam(16, 24), "edge of the range");
        assert!(!roam(24, 25), "out of range and not closer");
        assert!(roam(26, 25), "out of range but closer");
        assert!(!roam(25, 25), "no closer than before");
        assert!(!roam(25, 26), "farther");
        assert!(roam(26, 25));
    }

    #[test]
    fn a_pastured_grazer_roams_in_the_pasture_only() {
        let mut w = testkit::hall();
        let pastures = vec![Area::new(at(5, 5), at(8, 8))];
        let g = tame(&mut w, at(6, 6), Species::Fernstag);
        let a = w.animals.get(g).unwrap().clone();
        assert!(w.may_roam(&a, &pastures, None, at(6, 6), at(7, 7)));
        assert!(!w.may_roam(&a, &pastures, None, at(8, 8), at(9, 9)));
    }

    #[test]
    fn a_tame_animal_without_a_leash_roams_near_home_or_back_toward_it() {
        let mut w = testkit::hall();
        let hog = tame(&mut w, at(10, 8), Species::Tuskhog);
        let a = w.animals.get(hog).unwrap().clone();
        let range = super::super::animals::PASTURE_RANGE;
        let roam = |from: i32, next: i32| w.may_roam(&a, &[], None, at(from, 8), at(next, 8));
        assert!(roam(10, 10 + range), "edge of the range");
        assert!(!roam(10 + range, 11 + range), "farther out");
        assert!(!roam(11 + range, 11 + range), "no closer");
        assert!(roam(12 + range, 11 + range), "closer");
        assert!(!roam(11 + range, 12 + range));
    }

    fn pasture_world() -> World {
        let mut w = testkit::hall();
        zone(&mut w, ZoneKind::Pasture, at(5, 5), at(8, 8));
        w
    }

    #[test]
    fn a_cow_gives_milk_then_wool_on_alternate_cycles() {
        for (cycle, wanted) in [
            (1, material::WOOL),
            (2, material::MILK),
            (3, material::WOOL),
        ] {
            let mut w = pasture_world();
            let id = tame(&mut w, at(6, 6), Species::Fernstag);
            w.tick = cycle * PRODUCE_PERIOD;
            w.produce();
            assert_eq!(w.animals.get(id).unwrap().ready, Some(wanted), "{cycle}");
            assert!(w.piles.is_empty());
        }
    }

    #[test]
    fn a_hen_lays_where_it_stands() {
        let mut w = pasture_world();
        tame(&mut w, at(6, 6), Species::Burrowhop);
        let version = w.goods_version;
        w.produce();
        assert_eq!(w.piles[&at(6, 6)].material, material::EGGS);
        assert_eq!(w.piles[&at(6, 6)].amount, 1);
        assert_eq!(w.goods_version, version + 2, "laid, then counted");
    }

    #[test]
    fn nothing_is_made_without_a_pasture() {
        let mut w = testkit::hall();
        tame(&mut w, at(6, 6), Species::Burrowhop);
        w.produce();
        assert!(w.piles.is_empty());
    }

    #[test]
    fn only_fed_tame_animals_in_the_pasture_with_nothing_waiting_give() {
        let mut w = pasture_world();
        let hungry = tame(&mut w, at(5, 5), Species::Burrowhop);
        w.animals.get_mut(hungry).unwrap().hunger = HUNGRY_AT;
        let nearly = tame(&mut w, at(6, 5), Species::Burrowhop);
        w.animals.get_mut(nearly).unwrap().hunger = HUNGRY_AT - 1;
        let waiting = tame(&mut w, at(7, 5), Species::Fernstag);
        w.animals.get_mut(waiting).unwrap().ready = Some(material::WOOL);
        w.tick = 2 * PRODUCE_PERIOD;
        herd(&mut w, at(8, 5), Species::Burrowhop, false);
        herd(&mut w, at(9, 5), Species::Burrowhop, true);
        w.produce();
        assert_eq!(w.piles.len(), 1);
        assert!(w.piles.contains_key(&at(6, 5)));
        assert_eq!(w.animals.get(waiting).unwrap().ready, Some(material::WOOL));
    }

    #[test]
    fn a_tender_takes_what_is_ready() {
        let mut w = testkit::hall();
        let id = tame(&mut w, at(6, 6), Species::Fernstag);
        w.animals.get_mut(id).unwrap().ready = Some(material::MILK);
        w.animals.get_mut(id).unwrap().hunter = Some(testkit::citizen(&mut w, 1, 1));
        let version = w.goods_version;
        w.collect_product(id);
        let a = w.animals.get(id).unwrap();
        assert!(a.ready.is_none() && a.hunter.is_none());
        assert_eq!(w.piles[&at(6, 6)].material, material::MILK);
        assert_eq!(w.piles[&at(6, 6)].amount, PRODUCT_UNITS);
        assert_eq!(w.goods_version, version + 2, "dropped, then counted");
        w.collect_product(id);
        assert_eq!(w.goods_version, version + 2, "nothing ready");
        assert_eq!(w.piles[&at(6, 6)].amount, PRODUCT_UNITS);
    }

    #[test]
    fn the_first_free_pet_of_the_area_is_adopted() {
        let mut w = testkit::hall();
        let owner = testkit::citizen(&mut w, 1, 1);
        let other = testkit::citizen(&mut w, 2, 1);
        herd(&mut w, at(2, 6), Species::Tuskhog, true);
        let far = tame(&mut w, at(12, 6), Species::Tuskhog);
        let wild = herd(&mut w, at(6, 5), Species::Tuskhog, false);
        let cow = tame(&mut w, at(6, 6), Species::Fernstag);
        let taken = tame(&mut w, at(6, 7), Species::Tuskhog);
        let free = tame(&mut w, at(7, 7), Species::Tuskhog);
        w.animals.get_mut(taken).unwrap().owner = Some(other);
        let area = Area::new(at(5, 5), at(8, 8));
        w.adopt_pets(area, Some(owner));
        assert_eq!(w.animals.get(free).unwrap().owner, Some(owner));
        for id in [far, wild, cow] {
            assert_eq!(w.animals.get(id).unwrap().owner, None);
        }
        assert_eq!(w.animals.get(taken).unwrap().owner, Some(other));
    }

    #[test]
    fn nobody_adopts_for_a_citizen_who_is_gone() {
        let mut w = testkit::hall();
        let owner = testkit::citizen(&mut w, 1, 1);
        let pet = tame(&mut w, at(6, 6), Species::Tuskhog);
        w.citizens.remove(owner);
        w.adopt_pets(Area::new(at(5, 5), at(8, 8)), Some(owner));
        assert_eq!(w.animals.get(pet).unwrap().owner, None);
    }

    #[test]
    fn no_citizen_frees_the_pets_of_the_area() {
        let mut w = testkit::hall();
        let owner = testkit::citizen(&mut w, 1, 1);
        let a = tame(&mut w, at(6, 6), Species::Tuskhog);
        let b = tame(&mut w, at(20, 6), Species::Tuskhog);
        w.animals.get_mut(a).unwrap().owner = Some(owner);
        w.animals.get_mut(b).unwrap().owner = Some(owner);
        w.adopt_pets(Area::new(at(5, 5), at(8, 8)), None);
        assert_eq!(w.animals.get(a).unwrap().owner, None);
        assert_eq!(w.animals.get(b).unwrap().owner, Some(owner));
    }
}
