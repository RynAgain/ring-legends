//! Taverns. A tavern zone is somewhere to pass an evening. Now and then
//! an idle adult walks to the nearest one and stays a while. There they
//! eat and drink what stock lies on the tavern's tiles. When another
//! reveler is there, one of them performs a dance, a poem or, if the
//! instrument of their people is in stock, music. Everyone present is
//! the happier for it, the more so for a good performer: a performer's
//! worth is their crafting skill and their presence.

use std::collections::BTreeSet;

use super::mood::ThoughtKind;
use super::needs::{EDIBLE, Need};
use super::{CitizenId, ItemKind, World, ZoneKind};
use crate::atlas::hash;
use crate::{DAY_TICKS, Event, Labors, LifeStage, MaterialId, Pos, Rng, material};

/// Ticks between one revel and the wish for another.
pub const REVEL_EVERY: u64 = 3 * DAY_TICKS / 2;
/// Ticks spent at the tavern.
pub const REVEL_TICKS: u16 = 80;
/// Practice a performer gains from one performance.
const PERFORM_PRACTICE: u32 = 20;
/// A performer's worth from this on makes news.
pub const NOTABLE_SCORE: u8 = 4;
/// Mixed into the tick to pick who is sent and what is performed.
const REVEL_SALT: u64 = 0x5be0_cd19_137e_2179;

/// A trip to a tavern, and the time left there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Revel {
    pub at: Pos,
    pub left: u16,
}

/// The last performance a citizen gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Show {
    /// Index into the register's art forms.
    pub form: u16,
    pub tick: u64,
    pub audience: u8,
    pub score: u8,
}

/// When a citizen last revelled and what they last performed.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Revelry {
    /// The tick of the last revel, or of arrival.
    pub last: u64,
    /// The tick they last heard a performance.
    pub heard: u64,
    pub show: Option<Show>,
}

impl World {
    /// The tiles of every tavern a citizen can stand on.
    pub fn tavern_spots(&self) -> BTreeSet<Pos> {
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Tavern)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p))
            .collect()
    }

    pub(super) fn drop_revel(&mut self, cid: CitizenId) {
        self.citizens.get_mut(cid).expect("live").revel = None;
    }

    /// Sends some idle adults who are due to the nearest tavern.
    pub(super) fn assign_revels(&mut self) {
        let spots = self.tavern_spots();
        if spots.is_empty() {
            return;
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            let due = self.tick.saturating_sub(c.revelry.last) >= REVEL_EVERY && c.idle();
            if !due || self.stage_of(cid) < LifeStage::Adult {
                continue;
            }
            let roll = hash(self.tick ^ REVEL_SALT, 40, i64::from(cid.index()), 0);
            if !roll.is_multiple_of(3) {
                continue;
            }
            let start = c.pos;
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let found = self.search.best(&self.map, start, &mut path, 0, |p| {
                spots.contains(&p).then_some((0, ()))
            });
            let c = self.citizens.get_mut(cid).expect("live");
            c.path = path;
            if let Some((at, _)) = found {
                c.revel = Some(Revel {
                    at,
                    left: REVEL_TICKS,
                });
            } else {
                // Nothing reachable: ask again after a while.
                c.revelry.last = self.tick.saturating_sub(REVEL_EVERY - DAY_TICKS / 4);
            }
        }
    }

    /// One tick at the tavern for a citizen at the end of their path.
    pub(super) fn work_revel(&mut self, cid: CitizenId) {
        let now = self.tick;
        let c = self.citizens.get_mut(cid).expect("live");
        let mut revel = c.revel.expect("called for revel");
        if c.pos != revel.at {
            c.revel = None;
            return;
        }
        revel.left -= 1;
        if revel.left == REVEL_TICKS / 2 {
            self.guests_perform();
            self.perform(cid);
        }
        let c = self.citizens.get_mut(cid).expect("live");
        if revel.left == 0 {
            c.revel = None;
            c.revelry.last = now;
            c.feelings.think(ThoughtKind::Revelled, now);
            self.serve(cid);
        } else {
            c.revel = Some(revel);
        }
    }

    /// Eats and drinks from stock on the tavern's tiles, if the citizen
    /// is hungry or thirsty enough to want to.
    fn serve(&mut self, cid: CitizenId) {
        for need in [Need::Thirst, Need::Hunger] {
            let c = self.citizens.get(cid).expect("live");
            if c.needs.get(need) < need.def().seek / 2 {
                continue;
            }
            let Some((taken, from_barrel)) = self.take_fare(need) else {
                continue;
            };
            let left = if from_barrel {
                0
            } else {
                need.left_after(taken)
            };
            self.citizens
                .get_mut(cid)
                .expect("live")
                .needs
                .set(need, left);
            self.relish(cid, taken);
            self.events.push(Event::NeedMet { citizen: cid, need });
        }
    }

    /// One portion of food or drink from the tavern's tiles, and whether
    /// it came from a barrel.
    pub(super) fn take_fare(&mut self, need: Need) -> Option<(MaterialId, bool)> {
        let spots = self.tavern_spots();
        let relief = if need == Need::Hunger {
            EDIBLE
        } else {
            need.relief()
        };
        let pile = spots
            .iter()
            .copied()
            .filter(|p| {
                self.piles
                    .get(p)
                    .is_some_and(|s| relief.contains(&s.material) && s.amount > s.reserved)
            })
            .min_by_key(|p| super::needs::diet_rank(self.piles[p].material));
        let taken = if let Some(p) = pile {
            let pile = self.piles.get_mut(&p).expect("found");
            pile.amount -= 1;
            let taken = pile.material;
            self.prune(p);
            (taken, false)
        } else if need == Need::Thirst
            && let Some(barrel) = spots.iter().find_map(|&p| self.full_barrel_at(p))
        {
            self.items.get_mut(barrel).expect("live").brew -= 1;
            (material::BREW, true)
        } else {
            return None;
        };
        self.goods_version += 1;
        Some(taken)
    }

    /// Whether an instrument of `kind` lies free in the colony.
    pub(super) fn instrument_in_stock(&self, kind: ItemKind) -> bool {
        let used = self.items_in_use();
        self.items
            .iter()
            .any(|(id, i)| i.kind == kind && i.carrier.is_none() && !used.contains(&id))
    }

    /// The citizen performs for the others at the tavern, if there are
    /// any and nobody has just done so.
    fn perform(&mut self, cid: CitizenId) {
        let now = self.tick;
        let spots = self.tavern_spots();
        let audience: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|&(id, c)| id != cid && c.revel.is_some() && spots.contains(&c.pos))
            .map(|(id, _)| id)
            .collect();
        let heard_lately = |w: &World, id: CitizenId| {
            let h = w.citizens.get(id).expect("live").revelry.heard;
            h != 0 && now.saturating_sub(h) < u64::from(REVEL_TICKS)
        };
        if audience.is_empty() || audience.iter().any(|&id| heard_lately(self, id)) {
            return;
        }
        let c = self.citizens.get(cid).expect("live");
        let folk = c
            .person
            .map_or(crate::Folk::Men, |p| self.people.get(p).folk);
        let forms: Vec<usize> = self
            .people
            .arts_of(folk)
            .into_iter()
            .filter(|&i| match self.people.arts[i].instrument {
                Some(kind) => self.instrument_in_stock(kind),
                None => true,
            })
            .collect();
        if forms.is_empty() {
            return;
        }
        let mut rng = Rng::mixed(hash(now ^ REVEL_SALT, 41, i64::from(cid.index()), 0));
        let form = forms[rng.next_u64() as usize % forms.len()];
        let c = self.citizens.get(cid).expect("live");
        let score = performer_score(
            c.skills.level(Labors::CRAFTING),
            c.mind.attribute(crate::Attribute::Presence),
        );
        let thought = match score {
            0..=1 => ThoughtKind::HeardShow,
            2..=3 => ThoughtKind::HeardFineShow,
            _ => ThoughtKind::HeardGreatShow,
        };
        for &id in &audience {
            let a = self.citizens.get_mut(id).expect("live");
            a.revelry.heard = now;
            a.feelings.think(thought, now);
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.revelry.heard = now;
        c.feelings.think(thought, now);
        for _ in 0..PERFORM_PRACTICE {
            c.skills.practice(Labors::CRAFTING);
        }
        let audience = audience.len().min(usize::from(u8::MAX)) as u8;
        c.revelry.show = Some(Show {
            form: form as u16,
            tick: now,
            audience,
            score,
        });
        self.events.push(Event::Performed {
            citizen: cid,
            form: form as u16,
            audience,
            score,
        });
    }
}

/// How good a performance is, 0 to 5, from crafting skill (0 to 20) and
/// presence (about 1 to 20).
fn performer_score(crafting: u8, presence: i32) -> u8 {
    ((i32::from(crafting) + presence.max(0)) / 8).clamp(0, 5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::populous_town;
    use crate::{ATLAS_SIZES, Area, Atlas, Command, Home, Map, material};

    const Z: i32 = 10;

    fn folk(n: usize, tavern: bool) -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_people(a.people.clone());
        for (i, &p) in a
            .people
            .adults_at(Home::Town(populous_town(&a, n)))
            .iter()
            .take(n)
            .enumerate()
        {
            w.submit(Command::SpawnPerson {
                at: Pos::new(3 + i as i32, 3, Z),
                person: p,
            });
        }
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(5, 8, Z),
                material: m,
                amount: 3000,
            });
        }
        if tavern {
            w.submit(Command::SetZone {
                area: Area::new(Pos::new(9, 9, Z), Pos::new(11, 10, Z)),
                zone: Some(ZoneKind::Tavern),
            });
        }
        w.step();
        w
    }

    fn performed(w: &mut World, ticks: u64) -> Vec<(u16, u8)> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
            for e in w.events() {
                if let Event::Performed { form, audience, .. } = *e {
                    out.push((form, audience));
                }
            }
        }
        out
    }

    #[test]
    fn nobody_revels_without_a_tavern() {
        let mut w = folk(3, false);
        assert!(w.tavern_spots().is_empty());
        for _ in 0..REVEL_EVERY * 3 {
            w.step();
            assert!(w.citizens.iter().all(|(_, c)| c.revel.is_none()));
        }
    }

    #[test]
    fn a_lone_reveler_never_performs() {
        let mut w = folk(1, true);
        assert!(performed(&mut w, REVEL_EVERY * 4).is_empty());
        let (_, c) = w.citizens.iter().next().unwrap();
        assert!(c.revelry.last > 0, "they did go");
    }

    #[test]
    fn revelers_together_perform_and_dance_or_poem_need_no_instrument() {
        let mut w = folk(4, true);
        let shows = performed(&mut w, REVEL_EVERY * 8);
        assert!(!shows.is_empty(), "no performance in eight revel periods");
        for (form, audience) in shows {
            assert!(audience >= 1);
            assert!(w.people.arts[usize::from(form)].instrument.is_none());
        }
        assert!(
            w.citizens
                .iter()
                .any(|(_, c)| c.revelry.show.is_some() && c.revelry.heard > 0)
        );
    }

    #[test]
    fn a_reveler_goes_back_to_normal_after_the_revel() {
        let mut w = folk(2, true);
        for _ in 0..REVEL_EVERY * 4 {
            w.step();
        }
        assert!(
            w.citizens
                .iter()
                .any(|(_, c)| c.revelry.last > 0 && c.revel.is_none())
        );
    }

    #[test]
    fn performer_scores_are_in_range_and_rise_with_skill() {
        assert_eq!(performer_score(0, 0), 0);
        assert!(performer_score(20, 20) <= 5);
        assert!(performer_score(10, 10) > performer_score(0, 10));
        assert_eq!(NOTABLE_SCORE, 4);
    }

    #[test]
    fn revelry_is_in_the_hash_and_the_save() {
        let mut w = folk(3, true);
        let before = w.state_hash();
        performed(&mut w, REVEL_EVERY * 3);
        assert_ne!(w.state_hash(), before);
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        let (id, c) = w.citizens.iter().next().unwrap();
        assert_eq!(loaded.citizens.get(id).unwrap().revelry, c.revelry);
    }

    #[test]
    fn tavern_spots_are_walkable_tiles_of_tavern_zones_only() {
        let w = folk(1, true);
        let spots = w.tavern_spots();
        assert_eq!(spots.len(), 6);
        assert!(spots.iter().all(|&p| w.map.walkable(p)));
    }

    #[test]
    fn the_tavern_serves_its_best_meal_first() {
        let mut w = folk(1, true);
        w.piles.clear();
        for (x, m) in [
            (9, material::MEAL),
            (10, material::EXTRAVAGANT_MEAL),
            (11, material::FINE_MEAL),
        ] {
            w.drop_goods(Pos::new(x, 9, Z), m, 2);
        }
        let order: Vec<_> = (0..6)
            .map(|_| w.take_fare(Need::Hunger).expect("fare").0)
            .collect();
        assert_eq!(
            order,
            [
                material::EXTRAVAGANT_MEAL,
                material::EXTRAVAGANT_MEAL,
                material::FINE_MEAL,
                material::FINE_MEAL,
                material::MEAL,
                material::MEAL
            ]
        );
    }
}
