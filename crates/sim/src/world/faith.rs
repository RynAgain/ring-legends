//! Gods and prayer. Each person worships one god of their people. A temple
//! zone or an offering place is somewhere to pray, whichever god it is
//! for. Now and then an idle believer walks to the nearest one, prays a
//! while and feels the better for it. One who has not prayed for long
//! feels forsaken.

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
    pub(super) fn forsaken_thought(&self, cid: CitizenId, now: u64) -> Option<ThoughtKind> {
        let c = self.citizens.get(cid)?;
        (c.faith.deity.is_some() && now.saturating_sub(c.faith.prayed) >= FORSAKEN_AFTER)
            .then_some(ThoughtKind::Forsaken)
    }
}
