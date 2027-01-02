//! The bodies of strangers: raiders, guests, traders and whoever else dies
//! here without living here. They lie in the same list as the colony's own
//! (see [`super::tombs`]) but go to a burial pit, which holds
//! [`PIT_HOLDS`] to a tile, and only when no dead of the colony's own can
//! be fetched first. With no pit nobody is asked for anything: a body is
//! down to its bones after [`BODY_DAYS`], the bones are gone after
//! [`BONE_DAYS`] more, and of more than [`BODIES_KEPT`] the oldest go first.
//! Nobody grieves for them, though a body in sight saddens a little.

use std::collections::BTreeMap;

use super::haul::Waiting;
use super::tombs::{LastTrip, Remains};
use super::{CitizenId, World, ZoneKind};
use crate::{DAY_TICKS, PersonId, Pos};

/// Bodies one tile of a burial pit holds.
pub const PIT_HOLDS: usize = 8;
/// Days until a body left lying is down to its bones.
pub const BODY_DAYS: u64 = 10;
/// Days until bones left lying are gone.
pub const BONE_DAYS: u64 = 20;
/// Strangers' bodies, and apart from them their bones, that lie about.
pub const BODIES_KEPT: usize = 24;
/// Haulers out with strangers at one time.
const TRIPS_AT_ONCE: usize = 3;
/// How near a body has to lie to sadden.
const SEEN_FROM: i32 = 6;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) struct Strangers {
    /// Those in [`World::remains`] who never lived here, and the tick they
    /// were down to their bones.
    pub(super) lying: BTreeMap<PersonId, Option<u64>>,
    pub(super) pits: BTreeMap<Pos, Vec<PersonId>>,
}

impl Strangers {
    pub(super) fn is_empty(&self) -> bool {
        self.lying.is_empty() && self.pits.is_empty()
    }
}

impl World {
    /// Each burial pit tile with bodies in it, and whose.
    pub fn pits(&self) -> &BTreeMap<Pos, Vec<PersonId>> {
        &self.strangers.pits
    }

    /// Whether the person lies out and never lived here.
    pub fn is_stranger(&self, who: PersonId) -> bool {
        self.strangers.lying.contains_key(&who)
    }

    /// Whether only bones are left of a stranger who lies out.
    pub fn only_bones(&self, who: PersonId) -> bool {
        matches!(self.strangers.lying.get(&who), Some(Some(_)))
    }

    pub(super) fn in_pit(&self, p: Pos) -> bool {
        self.zone_at(p)
            .is_some_and(|(_, z)| z.kind == ZoneKind::BurialPit)
    }

    fn held_in(&self, p: Pos) -> usize {
        self.strangers.pits.get(&p).map_or(0, Vec::len)
    }

    /// Lays out the body of somebody who died here and never lived here.
    pub(super) fn lay_out_stranger(&mut self, person: PersonId, at: Pos) {
        if self.lay_body(person, at, false) {
            self.strangers.lying.insert(person, None);
        }
    }

    /// The body or the bones of a stranger at `at`.
    #[doc(hidden)]
    pub fn put_stranger_for_tests(&mut self, person: PersonId, at: Pos, bones: bool) {
        self.people.die(person, crate::DeathCause::Raiding);
        self.lay_out_stranger(person, at);
        if bones {
            self.strangers.lying.insert(person, Some(self.tick));
        }
    }

    /// Lays a stranger in the pit at `at`.
    #[doc(hidden)]
    pub fn bury_stranger_for_tests(&mut self, person: PersonId, at: Pos) {
        self.put_stranger_for_tests(person, at, false);
        self.lay_in_pit(person, at);
    }

    /// Bodies go to bones and bones to nothing, by age and by number.
    pub(super) fn age_strangers(&mut self) {
        if self.strangers.lying.is_empty() {
            return;
        }
        let left = |w: &World, bones: bool| {
            let mut of: Vec<(u64, u64, PersonId)> = (w.strangers.lying.iter())
                .filter(|(_, since)| since.is_some() == bones)
                .filter_map(|(&who, since)| {
                    let r = w.remains.get(&who).filter(|r| r.trip.is_none())?;
                    Some((since.unwrap_or(r.died), r.died, who))
                })
                .collect();
            of.sort_unstable();
            let days = if bones { BONE_DAYS } else { BODY_DAYS };
            let over = of.len().saturating_sub(BODIES_KEPT);
            let old = move |&(i, &(since, ..)): &(usize, &(u64, u64, PersonId))| {
                i < over || since + days * DAY_TICKS <= w.tick
            };
            let out: Vec<PersonId> = of.iter().enumerate().filter(old).map(|o| o.1.2).collect();
            out
        };
        for who in left(self, false) {
            self.strangers.lying.insert(who, Some(self.tick));
            self.goods_version += 1;
        }
        for who in left(self, true) {
            self.take_remains(who);
            self.goods_version += 1;
        }
    }

    /// Sends haulers for strangers, few at a time.
    pub(super) fn assign_pit_trips(&mut self, waiting: &mut Waiting) {
        let on_way = (self.strangers.lying.keys())
            .filter(|who| self.remains[who].trip.is_some())
            .count();
        let mut lying: Vec<(bool, PersonId, Pos)> = (self.strangers.lying.iter())
            .map(|(&who, bones)| (who, bones.is_some(), &self.remains[&who]))
            .filter(|(.., r)| r.trip.is_none())
            .map(|(who, bones, r)| (bones, who, r.pos))
            .collect();
        if lying.is_empty() || on_way >= TRIPS_AT_ONCE {
            return;
        }
        let mut room = self.pit_room();
        if room.is_empty() {
            return;
        }
        // Turned a little each pass, so one nobody may fetch holds up no other.
        let first = (self.tick / super::ASSIGN_PERIOD) as usize % lying.len();
        lying.rotate_left(first);
        lying.sort_by_key(|&(bones, ..)| bones);
        let mut tries = TRIPS_AT_ONCE - on_way;
        for (_, who, from) in lying {
            if tries == 0 || room.is_empty() {
                return;
            }
            let Some(region) = self.reach.region(&self.map, from) else {
                continue;
            };
            if !waiting.any_in(region)
                || self.deadly(from)
                || !(room.keys()).any(|&p| self.reach.region(&self.map, p) == Some(region))
            {
                continue;
            }
            tries -= 1;
            let mut path = std::mem::take(&mut self.scratch_path);
            let found = self.search.best(&self.map, from, &mut path, 0, |p| {
                room.contains_key(&p).then_some((0, ()))
            });
            self.scratch_path = path;
            let Some((to, _)) = found.filter(|&(to, _)| !self.deadly(to)) else {
                continue;
            };
            if self.send_bearer(who, from, to, waiting) {
                let left = room.get_mut(&to).expect("found there");
                *left -= 1;
                if *left == 0 {
                    room.remove(&to);
                }
            }
        }
    }

    /// The pit tiles with room, counting the bodies on their way.
    fn pit_room(&self) -> BTreeMap<Pos, usize> {
        let mut coming: BTreeMap<Pos, usize> = BTreeMap::new();
        for who in self.strangers.lying.keys() {
            if let Some(LastTrip { to, .. }) = self.remains[who].trip {
                *coming.entry(to).or_default() += 1;
            }
        }
        (self.zones.iter())
            .filter(|(_, z)| z.kind == ZoneKind::BurialPit)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|p| self.map.walkable(*p) && !self.tombs.contains_key(p))
            .filter_map(|p| {
                let taken = self.held_in(p) + coming.get(&p).copied().unwrap_or(0);
                Some((p, PIT_HOLDS.checked_sub(taken).filter(|&n| n > 0)?))
            })
            .collect()
    }

    /// Whether a body on its way to `p` can still be laid there.
    pub(super) fn takes_body(&self, who: PersonId, p: Pos) -> bool {
        self.map.walkable(p)
            && !self.tombs.contains_key(&p)
            && if self.is_stranger(who) {
                self.in_pit(p) && self.held_in(p) < PIT_HOLDS
            } else {
                self.in_tomb(p) && self.held_in(p) == 0
            }
    }

    pub(super) fn lay_in_pit(&mut self, who: PersonId, at: Pos) {
        if self.take_remains(who).is_some() {
            self.strangers.pits.entry(at).or_default().push(who);
            self.goods_version += 1;
            self.rooms_version += 1;
        }
    }

    /// Everyone in the pit tile lies out again at `to`, as bones.
    pub(super) fn open_pit(&mut self, p: Pos, to: Pos) {
        for who in self.strangers.pits.remove(&p).unwrap_or_default() {
            self.remains.insert(who, Remains::at(to, self.tick));
            self.strangers.lying.insert(who, Some(self.tick));
            self.goods_version += 1;
            self.rooms_version += 1;
        }
    }

    /// Whether the citizen sees a stranger's body.
    pub(super) fn by_strange_dead(&self, cid: CitizenId) -> bool {
        if self.strangers.lying.is_empty() || self.asleep(cid) {
            return false;
        }
        let Some(c) = self.citizens.get(cid) else {
            return false;
        };
        (self.strangers.lying.iter()).any(|(who, bones)| {
            bones.is_none() && self.clear_line(c.pos, self.remains[who].pos, SEEN_FROM)
        })
    }

    pub(super) fn strangers_consistent(&self) -> Result<(), Pos> {
        let s = &self.strangers;
        let mut ends = BTreeMap::new();
        for who in s.lying.keys() {
            let Some(r) = self.remains.get(who) else {
                return Err(Pos::new(0, 0, 0));
            };
            if let Some(t) = r.trip {
                *ends.entry(t.to).or_insert(0) += 1;
            }
        }
        for (&p, held) in &s.pits {
            let coming = ends.get(&p).copied().unwrap_or(0);
            if held.is_empty()
                || held.len() + coming > PIT_HOLDS
                || self.tombs.contains_key(&p)
                || held.iter().any(|who| self.remains.contains_key(who))
            {
                return Err(p);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "pits_tests.rs"]
mod tests;
