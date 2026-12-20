//! Gore. A mark left where folk were crushed fades after a season. A
//! Clean order on marked tiles sends citizens with the hauling labor to
//! scrub them off, one citizen to a tile.

use std::collections::BTreeSet;

use super::{CitizenId, World};
use crate::{Area, Labors, Pos, SEASON_TICKS};

/// Ticks a gore mark lasts if nobody cleans it: a season.
pub const GORE_FADE: u64 = SEASON_TICKS;
/// Ticks of work to scrub one tile clean.
pub const CLEAN_TICKS: u32 = 20;
/// Cleaners one assignment pass sends out.
const CLEAN_TRIPS_PER_PASS: usize = 8;

/// A citizen scrubbing a gore mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Clean {
    pub at: Pos,
    pub progress: u32,
}

impl World {
    /// Orders the gore in the area cleaned, or takes the order back.
    pub(super) fn mark_gore(&mut self, area: Area, on: bool) {
        let hit: Vec<Pos> = self
            .gore
            .keys()
            .copied()
            .filter(|&p| area.contains(p))
            .collect();
        for p in hit {
            if on {
                self.scrub.insert(p);
            } else if self.scrub.remove(&p) {
                self.drop_cleaners_at(p);
            }
        }
    }

    /// The gore tiles ordered cleaned.
    pub fn scrub_marks(&self) -> &BTreeSet<Pos> {
        &self.scrub
    }

    /// Washes away the marks that have lasted a season. Runs daily.
    pub(super) fn fade_gore(&mut self) {
        let tick = self.tick;
        let gone: Vec<Pos> = self
            .gore
            .iter()
            .filter(|&(_, &t)| tick.saturating_sub(t) >= GORE_FADE)
            .map(|(&p, _)| p)
            .collect();
        for p in gone {
            self.wipe_gore(p);
        }
    }

    /// Removes the mark at `p` with any order for it.
    pub(super) fn wipe_gore(&mut self, p: Pos) {
        self.gore.remove(&p);
        if self.scrub.remove(&p) {
            self.drop_cleaners_at(p);
        }
    }

    fn drop_cleaners_at(&mut self, p: Pos) {
        let cleaners: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.clean.is_some_and(|k| k.at == p))
            .map(|(id, _)| id)
            .collect();
        for cid in cleaners {
            self.drop_clean(cid);
        }
    }

    pub(super) fn drop_clean(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        if citizen.clean.take().is_some() {
            citizen.path.clear();
        }
    }

    /// Sends idle haulers to the nearest ordered gore nobody is scrubbing.
    /// Gore inside any zone is ordinary work; gore outside every zone is the
    /// lowest work there is, so it is handed out last (`in_zones` false),
    /// after every other kind of work has had its turn.
    pub(super) fn assign_cleans(&mut self, in_zones: bool) {
        if self.scrub.is_empty() {
            return;
        }
        let taken: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| c.clean.map(|k| k.at))
            .collect();
        let open: Vec<Pos> = self
            .scrub
            .iter()
            .copied()
            .filter(|p| !taken.contains(p) && self.in_any_zone(*p) == in_zones)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::HAULING);
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == CLEAN_TRIPS_PER_PASS {
                break;
            }
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some((cid, path)) = self.nearest_waiting(p, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.clean = Some(Clean { at: p, progress: 0 });
        }
    }

    /// Scrubs the tile under a cleaner, wiping the mark when done.
    pub(super) fn work_clean(&mut self, cid: CitizenId) {
        let needed = self.work_ticks(cid, Labors::HAULING, CLEAN_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (at, clean) = (citizen.pos, citizen.clean.expect("called for cleaners"));
        if at != clean.at || !self.scrub.contains(&clean.at) {
            self.drop_clean(cid);
            return;
        }
        citizen.skills.practice(Labors::HAULING);
        if clean.progress + 1 < needed {
            citizen.clean = Some(Clean {
                progress: clean.progress + 1,
                ..clean
            });
            return;
        }
        citizen.clean = None;
        self.wipe_gore(at);
    }

    pub(super) fn hash_gore(&self, h: &mut super::Fnv) {
        for (&p, &t) in &self.gore {
            h.pos(p);
            h.write(t);
        }
        for &p in &self.scrub {
            h.pos(p);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(k) = c.clean {
                h.pos(k.at);
                h.write(u64::from(k.progress));
            }
        }
    }

    /// Cleaners only on tiles still ordered cleaned, and orders only on
    /// tiles that still hold gore.
    pub(super) fn gore_consistent(&self) -> Result<(), Pos> {
        if let Some(&p) = self.scrub.iter().find(|p| !self.gore.contains_key(p)) {
            return Err(p);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(k) = c.clean
                && !self.scrub.contains(&k.at)
            {
                return Err(k.at);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Map, Pos, Shape, Tile, World, material};

    #[test]
    fn a_cleaners_progress_is_part_of_the_state_hash() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let at = Pos::new(1, 1, 5);
        map.set(at, Tile::new(material::STONE, Shape::Floor));
        map.reveal_from([at]);
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen { at });
        w.apply_pending();
        w.gore.insert(at, 0);
        w.scrub.insert(at);
        let (cid, _) = w.citizens.iter().next().unwrap();
        w.citizens.get_mut(cid).unwrap().clean = Some(Clean { at, progress: 3 });
        let before = w.state_hash();
        w.citizens.get_mut(cid).unwrap().clean = Some(Clean { at, progress: 4 });
        assert_ne!(w.state_hash(), before);
    }

    /// A strip of floor with a citizen at the west end, a dig order two
    /// tiles away, gore ordered cleaned at x 8, and the citizen holding
    /// hauling at a better priority than mining, so a clean that counts as
    /// ordinary work comes first.
    fn clean_or_dig(zone: Option<Painted>) -> World {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for x in 1..=10 {
            map.set(Pos::new(x, 1, 5), Tile::new(material::STONE, Shape::Floor));
        }
        map.set(Pos::new(3, 2, 5), Tile::new(material::STONE, Shape::Wall));
        map.reveal_from([Pos::new(1, 1, 5)]);
        let mut w = World::new(map);
        w.set_migration(false);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(1, 1, 5),
        });
        w.apply_pending();
        let (cid, _) = w.citizens.iter().next().unwrap();
        w.equip(cid, crate::ItemKind::Pick);
        for (labor, level) in [(Labors::HAULING, 2), (Labors::MINING, 5)] {
            w.submit(Command::SetLaborPriority {
                citizen: cid,
                labor,
                priority: crate::Priority::new(level),
            });
        }
        w.apply_pending();
        w.submit(Command::Designate {
            area: Area::single(Pos::new(3, 2, 5)),
            order: crate::DigOrder::new(crate::DigKind::Floor),
        });
        let gore = Pos::new(8, 1, 5);
        if let Some(kind) = zone {
            kind.paint(&mut w, gore);
        }
        w.apply_pending();
        w.gore.insert(gore, 0);
        w.scrub.insert(gore);
        w
    }

    /// Every kind of area the player can paint.
    #[derive(Debug, Clone, Copy)]
    enum Painted {
        Bedroom,
        Dormitory,
        Stockpile,
        Farm,
        Gather,
        Burrow,
    }

    impl Painted {
        const ALL: [Painted; 6] = [
            Painted::Bedroom,
            Painted::Dormitory,
            Painted::Stockpile,
            Painted::Farm,
            Painted::Gather,
            Painted::Burrow,
        ];

        fn paint(self, w: &mut World, at: Pos) {
            let area = Area::single(at);
            match self {
                Painted::Bedroom => w.submit(Command::SetZone {
                    area,
                    zone: Some(crate::ZoneKind::Bedroom),
                }),
                Painted::Dormitory => w.submit(Command::SetZone {
                    area,
                    zone: Some(crate::ZoneKind::Dormitory),
                }),
                Painted::Stockpile => w.submit(Command::SetStockpile { area, on: true }),
                Painted::Gather => w.submit(Command::SetGather { area, on: true }),
                Painted::Farm => {
                    w.farms.insert(at, crate::world::farm::Plot::default());
                }
                Painted::Burrow => {
                    w.submit(Command::AddBurrow);
                    w.apply_pending();
                    let burrow = *w.burrows.keys().next().unwrap();
                    w.submit(Command::PaintBurrow {
                        burrow,
                        area,
                        on: true,
                    });
                }
            }
        }
    }

    fn what_the_citizen_took(w: &mut World) -> (bool, bool) {
        w.assign_work();
        let (_, c) = w.citizens.iter().next().unwrap();
        (c.clean.is_some(), c.job.is_some())
    }

    #[test]
    fn cleaning_outside_every_zone_waits_for_other_work() {
        let mut w = clean_or_dig(None);
        assert_eq!(what_the_citizen_took(&mut w), (false, true));
    }

    #[test]
    fn cleaning_outside_every_zone_is_taken_when_nothing_else_waits() {
        let mut w = clean_or_dig(None);
        let dig = Pos::new(3, 2, 5);
        w.submit(Command::CancelDesignation {
            area: Area::single(dig),
        });
        w.apply_pending();
        assert_eq!(what_the_citizen_took(&mut w), (true, false));
    }

    #[test]
    fn cleaning_inside_any_kind_of_zone_is_ordinary_work() {
        for kind in Painted::ALL {
            let mut w = clean_or_dig(Some(kind));
            assert_eq!(what_the_citizen_took(&mut w), (true, false), "{kind:?}");
        }
    }

    #[test]
    fn cleaning_next_to_a_zone_is_still_lowest() {
        for kind in Painted::ALL {
            let mut w = clean_or_dig(Some(kind));
            let gore = Pos::new(8, 1, 5);
            let beside = Pos::new(9, 1, 5);
            w.gore.remove(&gore);
            w.scrub.remove(&gore);
            w.gore.insert(beside, 0);
            w.scrub.insert(beside);
            assert_eq!(what_the_citizen_took(&mut w), (false, true), "{kind:?}");
        }
    }
}
