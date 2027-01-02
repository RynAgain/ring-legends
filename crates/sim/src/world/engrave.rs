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

/// A citizen cutting a tile from `stand`, the tile or one next to it.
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

    /// Where a citizen can stand to work on `p`: on a floor, else beside a
    /// wall, else corner to corner with it, as the corner of a dug room is
    /// only reached that way. Best first.
    pub(super) fn engrave_stands(&self, p: Pos) -> impl Iterator<Item = Pos> + '_ {
        let on = self.map.walkable(p);
        let wall = self.map.get(p).is_some_and(|t| t.shape() == Shape::Wall);
        let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
        let beside = sides
            .into_iter()
            .chain(corners.into_iter().filter(move |_| wall))
            .map(move |(dx, dy)| p.offset(dx, dy, 0))
            .filter(move |&q| !on && self.map.walkable(q));
        on.then_some(p).into_iter().chain(beside)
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
            let Some(stand) = self.engrave_stands(at).find(|&s| {
                let region = self.reach.region(&self.map, s);
                region.is_some_and(|r| waiting.any_in(r))
            }) else {
                continue;
            };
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

    /// The names the records are told with.
    pub(super) fn record_names(&self) -> Names<'_> {
        let map = &self.world_map;
        Names {
            people: &self.people,
            settlements: &map.settlements,
            factions: &map.factions,
            first_king: map.first_elven_king,
            length: map.history_years,
            history_seed: map.history_seed,
        }
    }

    /// A short line about a record the colony knows.
    fn engraved_subject(&self, rng: &mut Rng) -> String {
        let names = self.record_names();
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

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{ATLAS_SIZES, Atlas, WorldMap};

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn order(w: &mut World, p: Pos) {
        w.mark_engrave(Area::new(p, p), true);
        // Cutting needs ground stone, so the tile counts as already smoothed.
        w.smooth.remove(&p);
        w.smoothed.insert(p);
    }

    fn crafter(w: &mut World, x: i32, y: i32) -> CitizenId {
        let id = testkit::citizen(w, x, y);
        w.citizens.get_mut(id).unwrap().labors = Labors::ALL;
        id
    }

    fn lived_in() -> World {
        let mut w = testkit::hall();
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let site = (0..a.size * a.size)
            .map(|i| (i % a.size, i / a.size))
            .find(|&(x, y)| a.can_settle(x, y) && WorldMap::new(&a, (x, y)).days_away[0].is_some())
            .expect("a site");
        w.set_world_map(WorldMap::new(&a, site));
        w.set_people(a.people.clone());
        let founded = crate::Happened::ColonyFounded {
            x: 1,
            y: 2,
            people: 7,
        };
        w.people.history.push(3, founded);
        let rose = crate::Happened::ColonyRose {
            rank: crate::Rank::Village,
            realm: 0,
        };
        w.people.history.push(5, rose);
        let again = crate::Happened::ColonyFounded {
            x: 3,
            y: 4,
            people: 9,
        };
        w.people.history.push(6, again);
        w
    }

    fn hash(w: &World) -> u64 {
        let mut h = super::super::Fnv::new();
        w.hash_engravings(&mut h);
        h.finish()
    }

    fn ready(w: &mut World, cid: CitizenId) -> u32 {
        w.work_ticks(cid, Labors::CRAFTING, ENGRAVE_TICKS)
    }

    #[test]
    fn cuts_are_pinned_by_place_tick_and_skill() {
        let mut w = lived_in();
        let mut out = String::new();
        for (x, y, t, l) in [
            (3, 16, 7, 0),
            (4, 16, 7, 0),
            (3, 17, 99, 3),
            (40, 2, 1234, 5),
            (1, 1, 5, 9),
        ] {
            w.tick = t;
            w.cut(at(x, y), l);
            let e = w.engraving(at(x, y)).unwrap();
            out += &format!("{:?} {}\n", e.quality, e.subject);
        }
        assert_eq!(
            out,
            "Fine Year 150: Stink Midden the Roc fell on Elmheim and killed 2 people, amon\nPlain Year 0: Berngunde Weisshof of Elmheim was crowned ruler of the Realm of \nFine Year 18: The Realm of Hazelfold finished a road from Elmheim to Hochford\nFine Year 74: Anshilde Thornwright of Elmheim became ruler of the Realm of Ha\nGood Year 0: Berngunde Weisshof of Elmheim was crowned ruler of the Realm of \n"
        );
    }

    #[test]
    fn an_unlettered_world_cuts_the_founding_line() {
        let mut w = testkit::hall();
        w.cut(at(3, 16), 0);
        assert_eq!(
            w.engraving(at(3, 16)).unwrap().subject,
            "The colony was founded here"
        );
    }

    #[test]
    fn stone_walls_and_floors_are_ordered_and_not_twice() {
        let mut w = testkit::hall();
        w.mark_engrave(Area::new(at(3, 15), at(4, 16)), true);
        assert_eq!(w.engrave_marks().len(), 4);
        w.engrave_marks().iter().for_each(|p| assert!(p.y >= 15));
        w.cut(at(3, 15), 0);
        w.mark_engrave(Area::new(at(3, 15), at(3, 15)), false);
        assert_eq!(w.engrave_marks().len(), 3);
        w.mark_engrave(Area::new(at(3, 15), at(3, 15)), true);
        assert_eq!(w.engrave_marks().len(), 3, "already engraved");
        w.mark_engrave(Area::new(at(3, 15), at(4, 16)), false);
        assert!(w.engrave_marks().is_empty());
    }

    #[test]
    fn dirt_and_open_air_are_not_engraved() {
        let mut w = testkit::hall();
        w.map
            .set(at(5, 5), crate::Tile::new(material::SOIL, Shape::Floor));
        w.mark_engrave(Area::new(at(5, 5), at(5, 5)), true);
        assert!(w.engrave_marks().is_empty());
        w.map
            .set(at(5, 6), crate::Tile::new(material::SOIL, Shape::Wall));
        w.mark_engrave(Area::new(at(5, 6), at(5, 6)), true);
        assert!(w.engrave_marks().is_empty());
    }

    #[test]
    fn a_citizen_stands_on_a_floor_or_beside_a_wall() {
        let w = testkit::hall();
        let stand = |p| w.engrave_stands(p).next();
        assert_eq!(stand(at(10, 5)), Some(at(10, 5)));
        assert_eq!(stand(at(10, 16)), Some(at(10, 15)));
        assert_eq!(stand(at(10, -1)), Some(at(10, 0)));
        assert_eq!(stand(at(40, 5)), Some(at(39, 5)));
        assert_eq!(stand(at(-1, 5)), Some(at(0, 5)));
        assert_eq!(stand(at(40, 16)), Some(at(39, 15)), "a corner");
        assert_eq!(stand(at(41, 17)), None);
    }

    #[test]
    fn only_four_engravers_go_out_in_a_pass() {
        let mut w = testkit::hall();
        for x in 0..6 {
            crafter(&mut w, x, 3);
            order(&mut w, at(10 + x, 8));
        }
        w.assign_engraves();
        let sent = w
            .citizens
            .iter()
            .filter(|(_, c)| c.engrave.is_some())
            .count();
        assert_eq!(sent, ENGRAVE_TRIPS_PER_PASS);
        w.assign_engraves();
        let sent = w
            .citizens
            .iter()
            .filter(|(_, c)| c.engrave.is_some())
            .count();
        assert_eq!(sent, 6);
    }

    #[test]
    fn nobody_cuts_a_tile_someone_is_cutting() {
        let mut w = testkit::hall();
        crafter(&mut w, 0, 3);
        crafter(&mut w, 1, 3);
        order(&mut w, at(10, 8));
        w.assign_engraves();
        w.assign_engraves();
        assert_eq!(
            w.citizens
                .iter()
                .filter(|(_, c)| c.engrave.is_some())
                .count(),
            1
        );
    }

    #[test]
    fn engravers_need_the_crafting_labor_and_a_way_to_the_stand() {
        let mut w = testkit::hall();
        let idle = testkit::citizen(&mut w, 0, 3);
        w.citizens.get_mut(idle).unwrap().labors = Labors::NONE;
        order(&mut w, at(10, 8));
        w.assign_engraves();
        assert!(w.citizens.get(idle).unwrap().engrave.is_none());
        order(&mut w, at(40, 16));
        w.engrave.insert(at(40, 16));
        w.citizens.get_mut(idle).unwrap().labors = Labors::ALL;
        w.assign_engraves();
        let job = w.citizens.get(idle).unwrap().engrave.unwrap();
        assert_eq!(
            job,
            Engrave {
                at: at(10, 8),
                stand: at(10, 8),
                progress: 0
            }
        );
        assert!(!w.citizens.get(idle).unwrap().path.is_empty());
    }

    #[test]
    fn the_nearest_crafter_takes_the_tile() {
        let mut w = testkit::hall();
        let far = crafter(&mut w, 30, 3);
        let near = crafter(&mut w, 12, 3);
        order(&mut w, at(10, 8));
        w.assign_engraves();
        assert!(w.citizens.get(near).unwrap().engrave.is_some());
        assert!(w.citizens.get(far).unwrap().engrave.is_none());
    }

    #[test]
    fn cutting_takes_the_ticks_then_leaves_the_record() {
        let mut w = lived_in();
        let c = crafter(&mut w, 10, 15);
        // No level may arrive mid-cut and shorten the job measured below.
        let skills = &mut w.citizens.get_mut(c).unwrap().skills;
        skills.teach(Labors::CRAFTING, 10, 10);
        order(&mut w, at(10, 16));
        w.assign_engraves();
        let job = w.citizens.get(c).unwrap().engrave.unwrap();
        assert_eq!(job.stand, at(10, 15));
        let needed = ready(&mut w, c);
        assert!(needed > 1);
        for n in 1..needed {
            w.work_engrave(c);
            let now = w.citizens.get(c).unwrap().engrave.expect("still cutting");
            assert_eq!(now.progress, n);
            assert!(w.engraving(at(10, 16)).is_none());
        }
        w.work_engrave(c);
        assert!(w.citizens.get(c).unwrap().engrave.is_none());
        assert!(w.engrave_marks().is_empty());
        assert!(w.engraving(at(10, 16)).is_some());
        assert_eq!(
            w.citizens.get(c).unwrap().skills.level(Labors::CRAFTING),
            10
        );
    }

    #[test]
    fn an_engraver_off_the_stand_or_without_an_order_gives_up() {
        let mut w = testkit::hall();
        let c = crafter(&mut w, 10, 15);
        order(&mut w, at(10, 16));
        w.assign_engraves();
        w.citizens.get_mut(c).unwrap().pos = at(11, 15);
        w.work_engrave(c);
        assert!(w.citizens.get(c).unwrap().engrave.is_none());
        w.citizens.get_mut(c).unwrap().pos = at(10, 15);
        w.assign_engraves();
        assert!(w.citizens.get(c).unwrap().engrave.is_some());
        w.engrave.clear();
        w.work_engrave(c);
        assert!(w.citizens.get(c).unwrap().engrave.is_none());
        assert!(w.citizens.get(c).unwrap().path.is_empty());
    }

    #[test]
    fn taking_back_an_order_stops_only_its_engraver() {
        let mut w = testkit::hall();
        let a = crafter(&mut w, 10, 15);
        let b = crafter(&mut w, 20, 15);
        order(&mut w, at(10, 16));
        order(&mut w, at(20, 16));
        w.assign_engraves();
        assert!(w.citizens.get(a).unwrap().engrave.is_some());
        assert!(w.citizens.get(b).unwrap().engrave.is_some());
        w.mark_engrave(Area::new(at(10, 16), at(10, 16)), false);
        assert!(w.citizens.get(a).unwrap().engrave.is_none());
        assert!(w.citizens.get(b).unwrap().engrave.is_some());
        assert_eq!(w.engrave_marks().len(), 1);
    }

    #[test]
    fn engraver_and_order_must_agree() {
        let mut w = testkit::hall();
        let c = crafter(&mut w, 10, 15);
        assert_eq!(w.engrave_consistent(), Ok(()));
        order(&mut w, at(10, 16));
        w.assign_engraves();
        assert_eq!(w.engrave_consistent(), Ok(()));
        w.engrave.clear();
        assert_eq!(w.engrave_consistent(), Err(at(10, 16)));
        w.drop_engrave(c);
        assert_eq!(w.engrave_consistent(), Ok(()));
    }

    #[test]
    fn the_hash_sees_orders_records_and_progress() {
        let mut w = lived_in();
        let empty = hash(&w);
        order(&mut w, at(10, 16));
        let ordered = hash(&w);
        assert_ne!(ordered, empty);
        w.engrave.clear();
        w.cut(at(10, 16), 0);
        let cut = hash(&w);
        assert_ne!(cut, empty);
        assert_ne!(cut, ordered);
        w.engravings.get_mut(&at(10, 16)).unwrap().subject.push('x');
        assert_ne!(hash(&w), cut);
        let c = crafter(&mut w, 10, 15);
        w.engrave.insert(at(10, 16));
        w.citizens.get_mut(c).unwrap().engrave = Some(Engrave {
            at: at(10, 16),
            stand: at(10, 15),
            progress: 3,
        });
        let a = hash(&w);
        w.citizens.get_mut(c).unwrap().engrave = Some(Engrave {
            at: at(10, 16),
            stand: at(10, 15),
            progress: 4,
        });
        assert_ne!(hash(&w), a);
    }
}
