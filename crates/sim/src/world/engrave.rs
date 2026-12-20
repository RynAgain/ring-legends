//! Engravings. An Engrave order on a stone wall or floor sends a citizen
//! with the crafting labor to cut a record of what the colony knows into
//! it: one known history entry, kept as a short line on the tile, cut as
//! well as the engraver's skill allows.

use std::collections::BTreeSet;

use super::{CitizenId, Quality, World};
use crate::{Area, Known, Labors, Names, Pos, Rng, Shape, material, plain, shift_roll};

/// Ticks of work to cut one tile.
pub const ENGRAVE_TICKS: u32 = 40;
/// Engravers one assignment pass sends out.
const ENGRAVE_TRIPS_PER_PASS: usize = 4;
/// Longest subject kept on a tile.
const SUBJECT_LEN: usize = 72;
const ENGRAVE_SALT: u64 = 0x9b05_688c_2b3e_6c1f;

/// A citizen cutting a tile from `stand`, the tile or one beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Engrave {
    pub at: Pos,
    pub stand: Pos,
    pub progress: u32,
}

/// What a finished engraving says and how well it is cut.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Engraving {
    pub subject: String,
    pub quality: Quality,
}

impl World {
    /// Orders the stone in the area engraved, or takes the order back.
    pub(super) fn mark_engrave(&mut self, area: Area, on: bool) {
        for p in area.positions() {
            if !on {
                if self.engrave.remove(&p) {
                    self.drop_engravers_at(p);
                }
            } else if self.engravable(p) && !self.engravings.contains_key(&p) {
                self.engrave.insert(p);
                self.mark_smooth(Area::single(p), true);
            }
        }
    }

    /// Whether `p` is a wall or floor of natural stone.
    pub(super) fn engravable(&self, p: Pos) -> bool {
        self.map.get(p).is_some_and(|t| {
            matches!(t.shape(), Shape::Wall | Shape::Floor) && material::is_rock(t.material())
        })
    }

    /// Where a citizen stands to cut `p`: on a floor, else beside a wall.
    pub(super) fn engrave_stand(&self, p: Pos) -> Option<Pos> {
        if self.map.walkable(p) {
            return Some(p);
        }
        [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .map(|(dx, dy)| p.offset(dx, dy, 0))
            .find(|&q| self.map.walkable(q))
    }

    /// The tiles ordered engraved.
    pub fn engrave_marks(&self) -> &BTreeSet<Pos> {
        &self.engrave
    }

    /// What is engraved on a tile, if anything.
    pub fn engraving(&self, p: Pos) -> Option<&Engraving> {
        self.engravings.get(&p)
    }

    fn drop_engravers_at(&mut self, p: Pos) {
        let engravers: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.engrave.is_some_and(|e| e.at == p))
            .map(|(id, _)| id)
            .collect();
        for cid in engravers {
            self.drop_engrave(cid);
        }
    }

    pub(super) fn drop_engrave(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        if citizen.engrave.take().is_some() {
            citizen.path.clear();
        }
    }

    /// Sends idle crafters to the nearest ordered tile nobody is cutting.
    pub(super) fn assign_engraves(&mut self) {
        if self.engrave.is_empty() {
            return;
        }
        let taken: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| c.engrave.map(|e| e.at))
            .collect();
        let open: Vec<Pos> = self
            .engrave
            .iter()
            .copied()
            .filter(|p| !taken.contains(p) && self.smoothed.contains(p))
            .collect();
        let mut waiting = self.waiting(Labors::CRAFTING);
        let mut trips = 0;
        for at in open {
            if waiting.is_empty() || trips == ENGRAVE_TRIPS_PER_PASS {
                break;
            }
            let Some(stand) = self.engrave_stand(at) else {
                continue;
            };
            let Some(region) = self.reach.region(&self.map, stand) else {
                continue;
            };
            if !waiting.any_in(region) {
                continue;
            }
            let Some((cid, path)) = self.nearest_waiting(stand, 1, &mut waiting).pop() else {
                continue;
            };
            trips += 1;
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.engrave = Some(Engrave {
                at,
                stand,
                progress: 0,
            });
        }
    }

    /// Cuts the tile an engraver stands at, leaving the record when done.
    pub(super) fn work_engrave(&mut self, cid: CitizenId) {
        let needed = self.work_ticks(cid, Labors::CRAFTING, ENGRAVE_TICKS);
        let citizen = self.citizens.get_mut(cid).expect("live");
        let (pos, job) = (citizen.pos, citizen.engrave.expect("called for engravers"));
        if pos != job.stand || !self.engrave.contains(&job.at) || !self.smoothed.contains(&job.at) {
            self.drop_engrave(cid);
            return;
        }
        citizen.skills.practice(Labors::CRAFTING);
        if job.progress + 1 < needed {
            citizen.engrave = Some(Engrave {
                progress: job.progress + 1,
                ..job
            });
            return;
        }
        let level = citizen.skills.level(Labors::CRAFTING);
        citizen.engrave = None;
        self.engrave.remove(&job.at);
        self.cut(job.at, level);
    }

    /// Records a known history entry on `at`, cut to the engraver's skill.
    fn cut(&mut self, at: Pos, level: u8) {
        let place = (at.x as u64) << 40 ^ (at.y as u64) << 20 ^ at.z as u64;
        let mut rng = Rng::new(self.tick ^ place ^ ENGRAVE_SALT);
        let quality = Quality::from_roll(shift_roll((rng.next_u64() % 100) as u32, level));
        let subject = self.engraved_subject(&mut rng);
        self.engravings.insert(at, Engraving { subject, quality });
    }

    /// A short line about a record the colony knows.
    fn engraved_subject(&self, rng: &mut Rng) -> String {
        let map = &self.world_map;
        let names = Names {
            people: &self.people,
            settlements: &map.settlements,
            factions: &map.factions,
            first_king: map.first_elven_king,
            length: map.history_years,
            history_seed: map.history_seed,
        };
        let known = Known::of(&names, true);
        let told: Vec<_> = self
            .people
            .history
            .entries()
            .iter()
            .filter(|e| known.sees(e))
            .collect();
        if told.is_empty() {
            return "The colony was founded here".to_owned();
        }
        let entry = told[(rng.next_u64() % told.len() as u64) as usize];
        let line: String = plain(&entry.sentence(&names))
            .chars()
            .map(|c| if c.is_ascii() { c } else { '?' })
            .collect();
        line.chars().take(SUBJECT_LEN).collect()
    }

    pub(super) fn hash_engravings(&self, h: &mut super::Fnv) {
        for &p in &self.engrave {
            h.pos(p);
        }
        for (&p, e) in &self.engravings {
            h.pos(p);
            h.write(e.quality as u64);
            for b in e.subject.bytes() {
                h.write(u64::from(b));
            }
        }
        for (_, c) in self.citizens.iter() {
            if let Some(e) = c.engrave {
                h.pos(e.at);
                h.write(u64::from(e.progress));
            }
        }
    }

    /// Engravers only on tiles still ordered engraved.
    pub(super) fn engrave_consistent(&self) -> Result<(), Pos> {
        for (_, c) in self.citizens.iter() {
            if let Some(e) = c.engrave
                && !self.engrave.contains(&e.at)
            {
                return Err(e.at);
            }
        }
        Ok(())
    }
}
