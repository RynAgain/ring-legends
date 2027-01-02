//! Hunting and spoiling food. A citizen with the hunting labor (off by
//! default, since hunters go after any wild animal) is sent to the
//! nearest animal nobody hunts. Each tick the hunter checks the animal:
//! within [`SHOT_RANGE`] tiles on the same level with nothing solid in
//! between, they stop and aim, and after [`AIM_TICKS`] the shot kills it
//! and the carcass drops where it stood. Out of range, the hunter walks
//! after it, finding a new path when the animal has moved off the end of
//! the old one. Shy animals run once a hunter comes close, so hunters
//! shoot from beyond that.
//!
//! Taming works the same way for a citizen with the taming labor, sent
//! to a wild animal marked for taming: the animal waits, lured, and the
//! tamer walks up beside it and works [`TAME_TICKS`] to tame it. Hunters
//! leave animals marked for taming and tame animals alone, unless a tame
//! one is marked for slaughter.
//!
//! A giant (see `animals.rs`) takes several shots, and hunters go after
//! it only in a party: [`Species::party`] of them are sent together, the
//! nearest leading and the rest joining. Taming one takes a tamer of at
//! least [`GIANT_TAMER_LEVEL`], and as many times [`TAME_TICKS`] as it is
//! big.
//!
//! Carcasses and raw meat rot on the ground. Every [`ROT_PERIOD`] ticks a
//! pile of them ages, and once older than [`FRESH_PASSES`] it loses a
//! share of its free units each pass. Goods hauled to a pile bring their
//! age along. Cured meat keeps. A rotted carcass leaves bones (see
//! [`super::bones`]).

use super::animals::{AnimalId, AnimalOrder, Species};
use super::bones::CARCASS_PASSES;
use super::husbandry::TEND_TICKS;
use super::{ASSIGN_PERIOD, CitizenId, World};
use crate::{Event, Labors, MaterialId, Pos, Shape, material};

pub const SHOT_RANGE: i32 = 6;
pub const AIM_TICKS: u32 = 10;
pub const TAME_TICKS: u32 = 60;
/// Taming skill a tamer needs before going after a giant.
pub const GIANT_TAMER_LEVEL: u8 = 5;
/// Hunters one assignment pass sends out.
pub const HUNT_TRIPS_PER_PASS: usize = 4;
/// Ticks between rot passes.
pub const ROT_PERIOD: u64 = 500;
/// Rot passes a pile stays whole.
pub const FRESH_PASSES: u16 = 2;
/// A rot pass takes one unit in this many, and at least one.
pub const ROT_SHARE: u16 = 10;
pub const PERISHABLE: [MaterialId; 7] = [
    material::MILK,
    material::EGGS,
    material::CARCASS,
    material::MEAT,
    material::BERRIES,
    material::APPLES,
    material::PEARS,
];

/// Fruit that falls from trees: hauled only from the Gather zone, and
/// it keeps on a stockpile.
pub const FRUIT: [MaterialId; 2] = [material::APPLES, material::PEARS];

/// A hunter's chase of one animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Hunt {
    pub animal: AnimalId,
    /// Ticks aimed, or spent taming, so far; any tick out of reach
    /// starts over.
    pub aim: u32,
    /// Out to tame the animal rather than kill it.
    pub tame: bool,
    /// Out to milk or shear the animal rather than kill it.
    pub tend: bool,
    /// Backing up the party's lead, which the animal knows as its hunter.
    pub join: bool,
}

/// What an idle citizen is sent after an animal for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Chase {
    Kill,
    Tame,
    Tend,
}

impl World {
    /// Sends idle hunters to the nearest animals nobody hunts, and idle
    /// tamers to animals marked for taming. Regions with no one waiting
    /// are skipped without a search.
    pub(super) fn assign_hunts(&mut self) {
        self.assign_chases(Chase::Kill);
        self.assign_chases(Chase::Tame);
        self.assign_chases(Chase::Tend);
    }

    fn assign_chases(&mut self, kind: Chase) {
        // A giant on the attack comes first: it is the danger.
        let mut prey: Vec<(AnimalId, Pos, Species)> = self
            .animals
            .iter()
            .filter(|(_, a)| {
                a.hunter.is_none()
                    && match (kind, a.order) {
                        (Chase::Tend, order) => a.ready.is_some() && order.is_none(),
                        (Chase::Tame, Some(AnimalOrder::Tame)) => true,
                        (Chase::Kill, Some(AnimalOrder::Slaughter)) => true,
                        (Chase::Kill, None) => !a.tame(),
                        _ => false,
                    }
            })
            .map(|(id, a)| (id, a.pos, a.species))
            .collect();
        if prey.is_empty() {
            return;
        }
        if kind == Chase::Kill {
            prey.sort_by_key(|&(id, _, _)| !self.animals.get(id).is_some_and(|a| a.fights()));
        }
        let labor = if kind == Chase::Kill {
            Labors::HUNTING
        } else {
            Labors::TAMING
        };
        let mut waiting = if kind == Chase::Kill {
            self.waiting_where(|cid, c| {
                self.takes(c, labor) && !self.sheltered(cid) && !self.is_keeper(cid)
            })
        } else {
            self.waiting(labor)
        };
        let mut trips = 0;
        for (id, p, species) in prey {
            if waiting.is_empty() || trips == HUNT_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let party = if kind == Chase::Kill {
                species.party()
            } else {
                1
            };
            let found = if kind == Chase::Tame && species.is_giant() {
                let trained = |_, c: &crate::Citizen| c.skills.level(labor) >= GIANT_TAMER_LEVEL;
                let tamer = self.nearest_fit(p, p, &mut waiting, trained);
                tamer.into_iter().collect()
            } else {
                self.nearest_waiting(p, party, &mut waiting)
            };
            if found.len() < party {
                continue;
            }
            trips += 1;
            for (i, (cid, path)) in found.into_iter().enumerate() {
                if i == 0 {
                    self.animals.get_mut(id).expect("listed").hunter = Some(cid);
                }
                let citizen = self.citizens.get_mut(cid).expect("live");
                citizen.path = path;
                citizen.hunt = Some(Hunt {
                    animal: id,
                    aim: 0,
                    tame: kind == Chase::Tame,
                    tend: kind == Chase::Tend,
                    join: i > 0,
                });
            }
        }
    }

    /// Aims, shoots or follows for every hunter. Runs each tick before
    /// anyone moves, so a hunter stops as soon as the animal is in sight.
    pub(super) fn track_hunts(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            let Some(hunt) = c.hunt else {
                continue;
            };
            let Some((prey, species)) = self.animals.get(hunt.animal).map(|a| (a.pos, a.species))
            else {
                self.drop_hunt(cid);
                continue;
            };
            let at = c.pos;
            let (reached, base, labor) = if hunt.tame || hunt.tend {
                (
                    at.z == prey.z && chebyshev(at, prey) <= 1,
                    if hunt.tame {
                        TAME_TICKS * species.giant().map_or(1, |g| u32::from(g.size))
                    } else {
                        TEND_TICKS
                    },
                    Labors::TAMING,
                )
            } else {
                (self.in_shot(at, prey), AIM_TICKS, Labors::HUNTING)
            };
            if reached {
                let ticks = self.work_ticks(cid, labor, base);
                let c = self.citizens.get_mut(cid).expect("live");
                c.path.clear();
                c.skills.practice(labor);
                if hunt.aim + 1 < ticks {
                    c.hunt = Some(Hunt {
                        aim: hunt.aim + 1,
                        ..hunt
                    });
                } else if hunt.tame {
                    self.tame(cid, hunt.animal);
                } else if hunt.tend {
                    self.citizens.get_mut(cid).expect("live").hunt = None;
                    self.collect_product(hunt.animal);
                } else {
                    self.shoot(cid, hunt.animal);
                }
                continue;
            }
            let stale = c.path.first().is_none_or(|&end| {
                self.tick.is_multiple_of(ASSIGN_PERIOD) && chebyshev(end, prey) > 2
            });
            self.citizens.get_mut(cid).expect("live").hunt = Some(Hunt { aim: 0, ..hunt });
            if stale && !self.chase(cid, at, prey) {
                self.drop_hunt(cid);
            }
        }
    }

    /// A new path from `at` to the animal's tile, if it can be reached.
    fn chase(&mut self, cid: CitizenId, at: Pos, prey: Pos) -> bool {
        let same = self.reach.region(&self.map, at).is_some()
            && self.reach.region(&self.map, at) == self.reach.region(&self.map, prey);
        if !same {
            return false;
        }
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == prey).then_some((0, ()))
        });
        if found.is_none() {
            path.clear();
        }
        self.citizens.get_mut(cid).expect("live").path = path;
        found.is_some()
    }

    /// Within range on the same level, with no wall on the line between.
    fn in_shot(&self, from: Pos, to: Pos) -> bool {
        self.clear_line(from, to, SHOT_RANGE)
    }

    /// Within `range` on the same level, with no wall on the line between.
    pub(super) fn clear_line(&self, from: Pos, to: Pos, range: i32) -> bool {
        if from.z != to.z || chebyshev(from, to) > range {
            return false;
        }
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let steps = dx.abs().max(dy.abs());
        (1..steps).all(|i| {
            // Rounded to the nearest tile along the line.
            let x = from.x + (2 * dx * i + steps * dx.signum()) / (2 * steps);
            let y = from.y + (2 * dy * i + steps * dy.signum()) / (2 * steps);
            self.map
                .get(Pos::new(x, y, from.z))
                .is_some_and(|t| t.shape() != Shape::Wall)
        })
    }

    fn shoot(&mut self, cid: CitizenId, id: AnimalId) {
        if !self.wound_animal(id, cid) {
            let c = self.citizens.get_mut(cid).expect("live");
            c.hunt = c.hunt.map(|h| Hunt { aim: 0, ..h });
        }
    }

    /// One wound to the animal from `cid`, by shot or blow. A giant takes
    /// [`super::animals::Giant::health`] wounds; anything else dies at the
    /// first. Whether it died.
    pub(super) fn wound_animal(&mut self, id: AnimalId, cid: CitizenId) -> bool {
        let a = self.animals.get_mut(id).expect("a live animal");
        if let Some(g) = a.species.giant() {
            a.wounds += 1;
            if a.wounds < g.health {
                self.giant_bleeds(id, 1);
                return false;
            }
        }
        let c = self.citizens.get_mut(cid).expect("live");
        if c.hunt.is_some_and(|h| h.animal == id) {
            c.hunt = None;
        }
        let (species, at) = self.kill_animal(id);
        self.events.push(Event::AnimalKilled {
            species,
            at,
            by: cid,
        });
        true
    }

    /// A trap sprung under wild giants gives each `wounds`; one that has
    /// taken its health falls.
    pub(super) fn trap_giants(&mut self, p: Pos, wounds: u8) {
        let hit: Vec<AnimalId> = self
            .animals
            .iter()
            .filter(|(_, a)| a.pos == p && a.species.is_giant() && !a.tame())
            .map(|(id, _)| id)
            .collect();
        for id in hit {
            let a = self.animals.get_mut(id).expect("live");
            let health = a.species.giant().expect("a giant").health;
            a.wounds = a.wounds.saturating_add(wounds);
            if a.wounds >= health {
                let (species, _) = self.kill_animal(id);
                self.log_combat(format!("The {} falls in a trap", species.name()));
            } else {
                self.giant_bleeds(id, wounds);
            }
        }
    }

    /// Takes a dead animal off the map: its hunters stand down, and its
    /// carcass and hide drop where it fell.
    pub(super) fn kill_animal(&mut self, id: AnimalId) -> (Species, Pos) {
        let animal = self.animals.remove(id).expect("live");
        let party: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.hunt.is_some_and(|h| h.animal == id))
            .map(|(cid, _)| cid)
            .collect();
        for member in party {
            self.drop_hunt(member);
        }
        let units = animal.species.carcass();
        self.drop_goods(animal.pos, material::CARCASS, units);
        if animal.species.hide() > 0 {
            self.drop_goods(animal.pos, material::HIDE, animal.species.hide());
        }
        self.goods_version += 1;
        self.carcass_blood(animal.pos, units);
        (animal.species, animal.pos)
    }

    fn tame(&mut self, cid: CitizenId, id: AnimalId) {
        self.citizens.get_mut(cid).expect("live").hunt = None;
        let a = self.animals.get_mut(id).expect("hunts keep their animal");
        a.hunter = None;
        a.order = None;
        a.home = Some(a.pos);
        self.events.push(Event::AnimalTamed {
            species: a.species,
            at: a.pos,
            by: cid,
        });
    }

    pub(super) fn drop_hunt(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(hunt) = citizen.hunt.take() else {
            return;
        };
        citizen.path.clear();
        if let Some(a) = self.animals.get_mut(hunt.animal)
            && a.hunter == Some(cid)
        {
            a.hunter = None;
        }
    }

    /// Takes a share of the free units of every perishable pile.
    pub(super) fn rot(&mut self) {
        let mut emptied = Vec::new();
        let mut rotted = Vec::new();
        let slow = self.tick / ROT_PERIOD % 2 == 1;
        for (&p, pile) in self.piles.iter_mut() {
            if !PERISHABLE.contains(&pile.material) {
                continue;
            }
            // Fruit keeps on a stockpile tile.
            if FRUIT.contains(&pile.material) && self.stockpile.contains(&p) {
                continue;
            }
            // A cold pile rots on every other pass.
            if slow && self.heat.cold_at(self.map.size(), p) {
                continue;
            }
            pile.age = pile.age.saturating_add(1);
            if pile.age <= FRESH_PASSES {
                continue;
            }
            let bare = pile.material == material::CARCASS
                && pile.age >= CARCASS_PASSES
                && !self.stockpile.contains(&p);
            let share = if bare {
                pile.amount
            } else {
                pile.amount / ROT_SHARE
            };
            let lost = share.max(1).min(pile.amount - pile.reserved);
            if lost > 0 {
                pile.amount -= lost;
                emptied.push(p);
                rotted.push((p, pile.material, lost));
            }
        }
        if !emptied.is_empty() {
            self.goods_version += 1;
        }
        for p in emptied {
            self.prune(p);
        }
        for (p, material, lost) in rotted {
            self.leave_scraps(p, lost);
            if material == material::CARCASS {
                self.drop_goods(p, material::BONE, lost);
            }
        }
        self.crumble_bones();
    }

    /// Hunters and their animals point at each other, and orders fit
    /// the animals they are on.
    pub(super) fn hunts_consistent(&self) -> Result<(), Pos> {
        for (id, a) in self.animals.iter() {
            let fits = match a.order {
                Some(AnimalOrder::Tame) => !a.tame(),
                Some(AnimalOrder::Slaughter) => a.tame(),
                None => true,
            };
            let chase = a.hunter.and_then(|cid| self.citizens.get(cid)?.hunt);
            if chase.is_some_and(|h| h.join) {
                return Err(a.pos);
            }
            let wants = |h: Hunt| {
                h.tame == (a.order == Some(AnimalOrder::Tame))
                    && (h.tame || h.tend || !a.tame() || a.order == Some(AnimalOrder::Slaughter))
            };
            if !fits || chase.is_some_and(|h| !wants(h)) {
                return Err(a.pos);
            }
            if let Some(cid) = a.hunter
                && self
                    .citizens
                    .get(cid)
                    .and_then(|c| c.hunt)
                    .is_none_or(|h| h.animal != id)
            {
                return Err(a.pos);
            }
        }
        for (cid, c) in self.citizens.iter() {
            if let Some(h) = c.hunt
                && self
                    .animals
                    .get(h.animal)
                    .is_none_or(|a| a.hunter != Some(cid) && !h.join)
            {
                return Err(c.pos);
            }
        }
        Ok(())
    }
}

fn chebyshev(a: Pos, b: Pos) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{Z, citizen, hall};
    use crate::{Species, material};

    #[test]
    fn a_tender_is_sent_to_an_animal_with_goods_ready() {
        let mut w = hall();
        let c = citizen(&mut w, 2, 2);
        w.citizens.get_mut(c).expect("live").labors = Labors::TAMING;
        w.spawn_animal(Pos::new(8, 2, Z), Species::Fernstag, true);
        let (id, _) = w.animals.iter().next().expect("one");
        w.animals.get_mut(id).expect("live").ready = Some(material::STONE);
        w.assign_hunts();
        let h = w.citizens.get(c).expect("live").hunt.expect("sent");
        assert!(h.tend && !h.tame && h.animal == id);
        assert_eq!(w.animals.get(id).expect("live").hunter, Some(c));
        assert_eq!(w.hunts_consistent(), Ok(()));
    }

    #[test]
    fn a_tender_skips_animals_with_nothing_ready_or_ordered() {
        let mut w = hall();
        let c = citizen(&mut w, 2, 2);
        w.citizens.get_mut(c).expect("live").labors = Labors::TAMING;
        w.spawn_animal(Pos::new(8, 2, Z), Species::Fernstag, true);
        w.assign_hunts();
        assert!(w.citizens.get(c).expect("live").hunt.is_none());
        let (id, _) = w.animals.iter().next().expect("one");
        let a = w.animals.get_mut(id).expect("live");
        a.ready = Some(material::STONE);
        a.order = Some(AnimalOrder::Slaughter);
        w.assign_hunts();
        assert!(w.citizens.get(c).expect("live").hunt.is_none());
    }

    fn hunted() -> (World, CitizenId, AnimalId) {
        let mut w = hall();
        let c = citizen(&mut w, 2, 2);
        w.citizens.get_mut(c).expect("live").labors = Labors::HUNTING;
        w.spawn_animal(Pos::new(8, 2, Z), Species::Fernstag, false);
        let (id, _) = w.animals.iter().next().expect("one");
        w.assign_hunts();
        assert_eq!(w.hunts_consistent(), Ok(()));
        (w, c, id)
    }

    #[test]
    fn a_hunt_pairs_the_hunter_and_the_animal() {
        let (mut w, c, id) = hunted();
        assert_eq!(w.animals.get(id).expect("live").hunter, Some(c));
        w.animals.get_mut(id).expect("live").hunter = None;
        assert_eq!(w.hunts_consistent(), Err(Pos::new(2, 2, Z)));
        w.animals.get_mut(id).expect("live").hunter = Some(c);
        w.citizens.get_mut(c).expect("live").hunt = None;
        assert_eq!(w.hunts_consistent(), Err(Pos::new(8, 2, Z)));
    }

    #[test]
    fn a_hunt_must_suit_the_animal() {
        let (mut w, c, id) = hunted();
        let at = Pos::new(8, 2, Z);
        w.citizens
            .get_mut(c)
            .expect("live")
            .hunt
            .as_mut()
            .expect("on")
            .tame = true;
        assert_eq!(w.hunts_consistent(), Err(at));
        w.citizens
            .get_mut(c)
            .expect("live")
            .hunt
            .as_mut()
            .expect("on")
            .tame = false;
        w.animals.get_mut(id).expect("live").home = Some(at);
        w.animals.get_mut(id).expect("live").order = Some(AnimalOrder::Slaughter);
        assert_eq!(w.hunts_consistent(), Ok(()));
        w.animals.get_mut(id).expect("live").home = None;
        w.animals.get_mut(id).expect("live").order = Some(AnimalOrder::Tame);
        assert_eq!(w.hunts_consistent(), Err(at));
    }

    #[test]
    fn a_hunter_may_not_kill_a_tame_animal_unordered() {
        let (mut w, c, id) = hunted();
        let at = Pos::new(8, 2, Z);
        w.animals.get_mut(id).expect("live").home = Some(at);
        assert_eq!(w.hunts_consistent(), Err(at));
        w.citizens
            .get_mut(c)
            .expect("live")
            .hunt
            .as_mut()
            .expect("on")
            .tend = true;
        assert_eq!(w.hunts_consistent(), Ok(()));
    }

    #[test]
    fn orders_must_fit_the_animal() {
        let (mut w, c, id) = hunted();
        let at = Pos::new(8, 2, Z);
        w.animals.get_mut(id).expect("live").hunter = None;
        w.citizens.get_mut(c).expect("live").hunt = None;
        w.animals.get_mut(id).expect("live").order = Some(AnimalOrder::Slaughter);
        assert_eq!(w.hunts_consistent(), Err(at));
        w.animals.get_mut(id).expect("live").order = Some(AnimalOrder::Tame);
        assert_eq!(w.hunts_consistent(), Ok(()));
    }
}
