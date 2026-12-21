//! Gods and prayer. Each person worships one god of their people. A temple
//! zone or an offering place is somewhere to pray, whichever god it is
//! for. Now and then an idle believer walks to the nearest one, prays a
//! while and feels the better for it. One who has not prayed for long
//! feels forsaken, if there is a place they could have gone to.

use std::collections::BTreeSet;

use super::mood::ThoughtKind;
use super::{CitizenId, Furniture, World, ZoneKind};
use crate::{DAY_TICKS, LifeStage, Pos};

/// Ticks between one prayer and the wish to pray again.
pub const PRAY_EVERY: u64 = 2 * DAY_TICKS;
/// Ticks spent praying at the place.
pub const PRAY_TICKS: u16 = 60;
/// Ticks without a prayer before a believer feels forsaken.
pub const FORSAKEN_AFTER: u64 = 5 * DAY_TICKS;

/// What a citizen believes, and when they last prayed.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Faith {
    /// Index into the register's pantheon.
    pub deity: Option<u16>,
    /// The tick of the last prayer, or of arrival.
    pub prayed: u64,
}

/// A trip to a place of prayer, and the time left there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Pray {
    pub at: Pos,
    pub left: u16,
}

impl World {
    /// Whether anything stands where people may pray.
    pub fn has_place_of_prayer(&self) -> bool {
        self.prayer_spots().next().is_some()
    }

    fn prayer_spots(&self) -> impl Iterator<Item = Pos> + '_ {
        let offerings = self
            .furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::OfferingPlace)
            .map(|(&p, _)| p);
        let temples = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Temple)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p));
        offerings.chain(temples)
    }

    pub(super) fn drop_pray(&mut self, cid: CitizenId) {
        self.citizens.get_mut(cid).expect("live").pray = None;
    }

    /// The faith of a new arrival: a god of their people.
    pub(super) fn faith_of(&self, person: Option<crate::PersonId>) -> Faith {
        Faith {
            deity: person.and_then(|p| self.people.deity_of(p)),
            prayed: self.tick,
        }
    }

    /// Sends idle believers who are due to the nearest place of prayer.
    pub(super) fn assign_prayers(&mut self) {
        let spots: BTreeSet<Pos> = self.prayer_spots().collect();
        if spots.is_empty() {
            return;
        }
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            let due = c.faith.deity.is_some()
                && self.tick.saturating_sub(c.faith.prayed) >= PRAY_EVERY
                && c.idle()
                && c.feelings.sulk == 0;
            if !due || self.stage_of(cid) < LifeStage::Adult {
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
                c.pray = Some(Pray {
                    at,
                    left: PRAY_TICKS,
                });
            } else {
                // Nothing reachable: ask again after a while.
                c.faith.prayed = self.tick.saturating_sub(PRAY_EVERY - DAY_TICKS / 4);
            }
        }
    }

    /// One tick of prayer for a citizen at the end of their path.
    pub(super) fn work_pray(&mut self, cid: CitizenId) {
        let now = self.tick;
        let c = self.citizens.get_mut(cid).expect("live");
        let mut pray = c.pray.expect("called for prayer");
        if c.pos != pray.at {
            c.pray = None;
            return;
        }
        pray.left -= 1;
        if pray.left == 0 {
            c.pray = None;
            c.faith.prayed = now;
            c.feelings.think(ThoughtKind::Prayed, now);
        } else {
            c.pray = Some(pray);
        }
    }

    /// The thought of a believer who has gone too long without praying.
    /// With no place of prayer anywhere it never comes: it would be a
    /// permanent mood loss nothing the colony does but a build could end.
    pub(super) fn forsaken_thought(&self, cid: CitizenId, now: u64) -> Option<ThoughtKind> {
        let c = self.citizens.get(cid)?;
        (c.faith.deity.is_some()
            && now.saturating_sub(c.faith.prayed) >= FORSAKEN_AFTER
            && self.has_place_of_prayer())
        .then_some(ThoughtKind::Forsaken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ATLAS_SIZES, Area, Atlas, Command, Home, Map, Rng, material};

    const Z: i32 = 10;

    fn believers(n: usize, temple: bool) -> World {
        let a = Atlas::generate(3, ATLAS_SIZES[0]);
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        w.set_people(a.people.clone());
        for (i, &p) in a.people.adults_at(Home::Town(1)).iter().take(n).enumerate() {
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
        if temple {
            let at = Pos::new(10, 10, Z);
            w.submit(Command::SetZone {
                area: Area::new(at, at),
                zone: Some(ZoneKind::Temple),
            });
        }
        w.step();
        w
    }

    #[test]
    fn a_colonist_from_a_town_has_a_god_and_a_test_colonist_none() {
        let w = believers(2, false);
        assert!(w.citizens.iter().all(|(_, c)| c.faith.deity.is_some()));
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(3, 3, Z),
        });
        w.step();
        assert!(w.citizens.iter().all(|(_, c)| c.faith.deity.is_none()));
    }

    #[test]
    fn an_idle_adult_walks_to_the_temple_prays_and_is_comforted() {
        let mut w = believers(1, true);
        assert!(w.has_place_of_prayer());
        let cid = w.citizens.iter().next().unwrap().0;
        let start = w.citizens.get(cid).unwrap().faith.prayed;
        let mut prayed = false;
        let mut left = PRAY_TICKS + 1;
        for _ in 0..PRAY_EVERY * 3 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
            let c = w.citizens.get(cid).unwrap();
            if let Some(p) = c.pray {
                assert!(p.left <= left);
                left = p.left;
            }
            if c.faith.prayed > start {
                prayed = true;
                break;
            }
        }
        assert!(prayed, "never prayed");
        assert!(w.citizens.get(cid).unwrap().pray.is_none());
    }

    #[test]
    fn without_a_place_nobody_is_sent_and_nobody_is_forsaken() {
        let mut w = believers(1, false);
        assert!(!w.has_place_of_prayer());
        let cid = w.citizens.iter().next().unwrap().0;
        for _ in 0..PRAY_EVERY * 2 {
            w.step();
            assert!(w.citizens.get(cid).unwrap().pray.is_none());
        }
        let start = w.citizens.get(cid).unwrap().faith.prayed;
        assert_eq!(w.forsaken_thought(cid, start + FORSAKEN_AFTER * 4), None);
    }

    #[test]
    fn with_a_place_the_forsaken_feel_it_after_five_days() {
        let w = believers(1, true);
        assert!(w.has_place_of_prayer());
        let cid = w.citizens.iter().next().unwrap().0;
        let start = w.citizens.get(cid).unwrap().faith.prayed;
        assert_eq!(w.forsaken_thought(cid, start + FORSAKEN_AFTER - 1), None);
        assert_eq!(
            w.forsaken_thought(cid, start + FORSAKEN_AFTER),
            Some(ThoughtKind::Forsaken)
        );
        assert_eq!(FORSAKEN_AFTER, 5 * DAY_TICKS);
    }

    #[test]
    fn a_place_removed_mid_walk_is_safe() {
        let mut w = believers(2, true);
        for _ in 0..PRAY_EVERY * 4 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
            if w.citizens.iter().any(|(_, c)| c.pray.is_some()) {
                break;
            }
        }
        assert!(w.citizens.iter().any(|(_, c)| c.pray.is_some()));
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(10, 10, Z), Pos::new(10, 10, Z)),
            zone: None,
        });
        for _ in 0..400 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
        }
        assert!(w.citizens.iter().all(|(_, c)| c.pray.is_none()));
    }

    #[test]
    fn faith_and_prayer_are_in_the_hash_and_the_save() {
        let mut w = believers(1, true);
        for _ in 0..PRAY_EVERY + 20 {
            w.step();
        }
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        let cid = w.citizens.iter().next().unwrap().0;
        assert_eq!(
            loaded.citizens.get(cid).unwrap().faith,
            w.citizens.get(cid).unwrap().faith
        );
    }
}
