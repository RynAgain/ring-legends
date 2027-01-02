//! Mourning at graves. Partner, parents, children, brothers and sisters
//! and friends of the dead come to the grave in their free time: soon after
//! the burial, at the same time where they can, and then less and less
//! often. Close kin come again each year on the day of the death.
//!
//! Each grave has one next gathering, open for some days. Only an open one
//! is looked at, so graves between gatherings and a colony without graves
//! cost nothing.

use std::collections::{BTreeMap, BTreeSet};

use super::{CitizenId, ThoughtKind, World};
use crate::path::for_each_step;
use crate::{DAY_TICKS, PersonId, Pos, Tie, YEAR_TICKS};

/// Days from the burial to each gathering but the yearly ones.
const GATHER_DAYS: [u64; 5] = [0, 3, 8, 20, 50];
/// Friends come to this many of them, close kin to all.
const FRIENDS_COME: u8 = 4;
/// How long the first gathering is open, and any other.
const FIRST_OPEN: u64 = 3 * DAY_TICKS;
const LATER_OPEN: u64 = DAY_TICKS;
/// Ticks a mourner stands at the grave.
const STAND_TICKS: u16 = 80;
/// The longest one waits there for others still on their way.
const WAIT_TICKS: u16 = 120;
/// Mourners sent in one pass; each is a search.
const SENT_PER_PASS: usize = 3;
/// How many of the next steps are looked over for danger.
const LOOK_AHEAD: usize = 8;
/// Graves of older saves are first visited within this many days.
const OLD_GRAVES_DAYS: u64 = 20;

/// What is remembered of somebody in a grave.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Grave {
    /// `None` while whoever lay there waits for a new grave.
    at: Option<Pos>,
    /// The tick of the death, which saves before 110 did not keep.
    died: Option<u64>,
    buried: u64,
    /// Gatherings of [`GATHER_DAYS`] that are over.
    held: u8,
    /// The tick the next gathering opens, or the open one did.
    next: u64,
    /// The next one is for close kin alone.
    kin_only: bool,
    mourners: Vec<Mourner>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Mourner {
    who: CitizenId,
    kin: bool,
    /// The tick their last visit ended.
    came: Option<u64>,
}

/// Somebody at a grave or on the way there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Visit {
    dead: PersonId,
    /// Where they will stand.
    at: Pos,
    stood: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Mourning {
    graves: BTreeMap<PersonId, Grave>,
    visits: BTreeMap<CitizenId, Visit>,
    /// The earliest next gathering.
    #[serde(skip)]
    soonest: u64,
}

impl Mourning {
    pub(super) fn is_empty(&self) -> bool {
        self.graves.is_empty()
    }

    pub(super) fn fingerprint(&self) -> u64 {
        super::fingerprint(&(&self.graves, &self.visits))
    }

    fn look_again(&mut self) {
        let all = self.graves.values().filter(|g| g.at.is_some());
        self.soonest = all.map(|g| g.next).min().unwrap_or(u64::MAX);
    }

    /// The grave is gone; whoever lay there keeps their mourners.
    pub(super) fn open(&mut self, dead: PersonId) {
        if let Some(g) = self.graves.get_mut(&dead) {
            g.at = None;
        }
    }

    pub(super) fn forget(&mut self, dead: PersonId) {
        self.graves.remove(&dead);
    }
}

impl Grave {
    fn is_open(&self, now: u64) -> bool {
        self.at.is_some() && self.next <= now
    }

    /// Whether `m` has yet to come to the open gathering.
    fn awaits(&self, m: &Mourner) -> bool {
        (m.kin || !self.kin_only) && m.came.is_none_or(|t| t <= self.next)
    }

    /// Ends the gathering and sets the day of the next.
    fn close(&mut self, now: u64) {
        let on = |held: u8| GATHER_DAYS.get(usize::from(held));
        let day = |days: &u64| self.buried + days * DAY_TICKS;
        while on(self.held).is_some_and(|d| day(d) <= now) {
            self.held += 1;
        }
        let died = self.died.unwrap_or(self.buried);
        let died = died - died % DAY_TICKS;
        let yearly = died + ((now - died) / YEAR_TICKS + 1) * YEAR_TICKS;
        let soon = on(self.held).map_or(u64::MAX, day);
        self.next = soon.min(yearly);
        self.kin_only = yearly <= soon || self.held >= FRIENDS_COME;
        if !self.mourners.iter().any(|m| m.kin || !self.kin_only) {
            self.next = u64::MAX;
        }
    }
}

impl World {
    /// The tick somebody in a grave died, where the colony remembers it.
    pub fn died_at(&self, dead: PersonId) -> Option<u64> {
        self.mourning.graves.get(&dead)?.died
    }

    /// The citizens who mourn somebody in a grave, and what each was to
    /// them.
    pub fn mourners_of(&self, dead: PersonId) -> impl Iterator<Item = (CitizenId, Tie)> + '_ {
        let all = self.mourning.graves.get(&dead).into_iter();
        all.flat_map(|g| &g.mourners).filter_map(move |m| {
            let who = self.citizens.get(m.who)?.person;
            let kin = who.filter(|_| m.kin).and_then(|p| self.tie(dead, p));
            let tie = kin.or_else(|| self.lost_tie(who?, dead));
            Some((m.who, tie.unwrap_or(Tie::Friend)))
        })
    }

    /// Whose grave the citizen visits, or is on the way to.
    pub fn mourning_for(&self, cid: CitizenId) -> Option<PersonId> {
        self.citizens.get(cid)?.mourns
    }

    /// The grave the citizen stands at in mourning.
    pub fn mourning_at(&self, cid: CitizenId) -> Option<Pos> {
        let c = self.citizens.get(cid)?;
        let v = self.mourning.visits.get(&cid)?;
        (c.pos == v.at).then(|| self.mourning.graves.get(&v.dead)?.at)?
    }

    pub(super) fn remember_grave(&mut self, dead: PersonId, at: Pos, r: &super::Remains) {
        let now = self.tick;
        if let Some(g) = self.mourning.graves.get_mut(&dead) {
            g.at = Some(at);
        } else {
            let mourners: Vec<Mourner> = r
                .mourners
                .iter()
                .map(|&(who, kin)| Mourner {
                    who,
                    kin,
                    came: None,
                })
                .collect();
            let g = Grave {
                at: Some(at),
                died: Some(r.died),
                buried: now,
                held: 0,
                next: if mourners.is_empty() { u64::MAX } else { now },
                kin_only: false,
                mourners,
            };
            self.mourning.graves.insert(dead, g);
        }
        self.mourning.look_again();
    }

    /// For saves from before 110: their graves are mourned by close kin,
    /// and by the partner and friends where the save still knows them.
    pub(crate) fn mourn_old_graves(&mut self) {
        let now = self.tick;
        for (&at, &dead) in &self.tombs {
            let mourns = |(who, c): (CitizenId, &super::Citizen)| {
                let p = c.person.filter(|&p| p != dead)?;
                let lost = self.lost_tie(p, dead);
                let kin = lost == Some(Tie::Partner) || self.people.direct_kin(p, dead);
                (kin || lost.is_some()).then_some(Mourner {
                    who,
                    kin,
                    came: None,
                })
            };
            let mourners: Vec<Mourner> = self.citizens.iter().filter_map(mourns).collect();
            // Some day of the year, so that not all fall on one.
            let days = crate::atlas::hash(0, 274, i64::from(dead), 0);
            let back = days % (YEAR_TICKS / DAY_TICKS) * DAY_TICKS;
            let next = if mourners.is_empty() {
                u64::MAX
            } else {
                now + (1 + days % OLD_GRAVES_DAYS) * DAY_TICKS
            };
            let g = Grave {
                at: Some(at),
                died: None,
                buried: now.saturating_sub(back),
                held: GATHER_DAYS.len() as u8,
                next,
                kin_only: false,
                mourners,
            };
            self.mourning.graves.insert(dead, g);
        }
    }

    pub(crate) fn set_mourning(&mut self, mourning: Mourning) {
        self.mourning = mourning;
    }

    pub(crate) fn mourning(&self) -> &Mourning {
        &self.mourning
    }

    /// After a load: when to look next, and each mourner told again whom
    /// they mourn.
    pub(super) fn rebuild_mourning(&mut self) {
        self.mourning.look_again();
        let citizens = &mut self.citizens;
        self.mourning.visits.retain(|&cid, v| {
            let c = citizens.get_mut(cid);
            c.is_some_and(|c| c.mourns.replace(v.dead).is_none())
        });
    }

    pub(super) fn drop_mourning(&mut self, cid: CitizenId) {
        if self
            .citizens
            .get_mut(cid)
            .expect("live")
            .mourns
            .take()
            .is_some()
        {
            self.mourning.visits.remove(&cid);
        }
    }

    /// Sends those with nothing to do to the graves with an open gathering
    /// and calls back whoever would walk or stand in danger.
    pub(super) fn assign_mourning(&mut self) {
        let now = self.tick;
        if self.mourning.visits.is_empty() && now < self.mourning.soonest {
            return;
        }
        let calm = self.strolls_allowed();
        self.end_unsafe_visits(calm);
        if now < self.mourning.soonest {
            return;
        }
        let citizens = &self.citizens;
        for g in self.mourning.graves.values_mut() {
            if !g.is_open(now) {
                continue;
            }
            g.mourners.retain(|m| citizens.get(m.who).is_some());
            let open = if g.held == 0 { FIRST_OPEN } else { LATER_OPEN };
            if now >= g.next + open || !g.mourners.iter().any(|m| g.awaits(m)) {
                g.close(now);
            }
        }
        self.mourning.look_again();
        if calm && now >= self.mourning.soonest {
            self.send_mourners();
        }
    }

    fn end_unsafe_visits(&mut self, calm: bool) {
        let over: Vec<CitizenId> = self
            .mourning
            .visits
            .iter()
            .filter(|&(&cid, v)| {
                let c = self.citizens.get(cid).expect("mourners live");
                let ahead = c.path.iter().rev().take(LOOK_AHEAD);
                let grave = self.mourning.graves.get(&v.dead).and_then(|g| g.at);
                !calm
                    || c.needs_care()
                    || self.due_on_post(cid)
                    || grave.is_none_or(|p| self.deadly(p))
                    || !self.may_work(cid, v.at)
                    || ahead.chain([&c.pos]).any(|&p| self.deadly(p))
            })
            .map(|(&cid, _)| cid)
            .collect();
        for cid in over {
            self.drop_mourning(cid);
            self.citizens.get_mut(cid).expect("live").path.clear();
        }
    }

    /// Whether `cid` has the time for a visit.
    fn may_mourn(&self, cid: CitizenId) -> bool {
        self.may_stroll(cid)
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.needs.pressing().next().is_none())
    }

    fn send_mourners(&mut self) {
        let now = self.tick;
        let mut going: Vec<(CitizenId, PersonId, Pos)> = Vec::new();
        for (&dead, g) in &self.mourning.graves {
            let Some(at) = g.at.filter(|_| g.is_open(now)) else {
                continue;
            };
            for m in &g.mourners {
                if g.awaits(m) && self.may_mourn(m.who) && !going.iter().any(|t| t.0 == m.who) {
                    going.push((m.who, dead, at));
                }
            }
        }
        if going.is_empty() {
            return;
        }
        // Each pass starts further along, so those who find no way do not
        // hold up the rest.
        let first = (now / super::ASSIGN_PERIOD) as usize * SENT_PER_PASS % going.len();
        going.rotate_left(first);
        let mut taken: BTreeSet<Pos> = self.mourning.visits.values().map(|v| v.at).collect();
        for (cid, dead, grave) in going.into_iter().take(SENT_PER_PASS) {
            if let Some((at, path)) = self.way_to_grave(cid, grave, &taken) {
                taken.insert(at);
                let visit = Visit { dead, at, stood: 0 };
                self.mourning.visits.insert(cid, visit);
                self.drop_stroll(cid);
                let c = self.citizens.get_mut(cid).expect("live");
                c.mourns = Some(dead);
                c.path = path;
            }
        }
    }

    /// The best free tile to stand on by `grave`, and the way there if it
    /// is safe.
    fn way_to_grave(
        &mut self,
        cid: CitizenId,
        grave: Pos,
        taken: &BTreeSet<Pos>,
    ) -> Option<(Pos, Vec<Pos>)> {
        let start = self.citizens.get(cid)?.pos;
        if self.deadly(grave) {
            return None;
        }
        let mut near = BTreeSet::from([grave]);
        for _ in 0..2 {
            for p in near.clone() {
                for_each_step(&self.map, p, |n| {
                    if n.z == grave.z {
                        near.insert(n);
                    }
                });
            }
        }
        let none = BTreeSet::new();
        let at = near
            .into_iter()
            .filter(|p| *p != grave && !taken.contains(p) && self.connected(start, *p))
            .filter(|p| !self.furniture.contains_key(p) && !self.mechs.contains_key(p))
            .filter(|&p| self.may_work(cid, p))
            .min_by_key(|p| {
                let (dx, dy) = (p.x - grave.x, p.y - grave.y);
                let on_grave = self.tombs.contains_key(p);
                // In a narrow passage there is no better place.
                let in_the_way = !self.may_rest(cid, *p, &none);
                (
                    in_the_way,
                    on_grave,
                    dx * dx + dy * dy,
                    std::cmp::Reverse(dy),
                    p.x,
                )
            })?;
        let mut path = Vec::new();
        if at != start {
            self.search.best(&self.map, start, &mut path, 0, |p| {
                (p == at).then_some((0, ()))
            })?;
        }
        (!path.iter().any(|&p| self.deadly(p))).then_some((at, path))
    }

    /// One tick of a visit for a mourner at the end of their path.
    pub(super) fn work_mourning(&mut self, cid: CitizenId) {
        let now = self.tick;
        let at = self.citizens.get(cid).expect("live").pos;
        let Some(v) = self.mourning.visits.get_mut(&cid).filter(|v| v.at == at) else {
            self.drop_mourning(cid);
            return;
        };
        v.stood += 1;
        let Visit { dead, stood, .. } = *v;
        if stood < STAND_TICKS {
            return;
        }
        let mut others = self.mourning.visits.values();
        if stood < STAND_TICKS + WAIT_TICKS && others.any(|o| o.dead == dead && o.stood == 0) {
            return;
        }
        self.drop_mourning(cid);
        let grave = self.mourning.graves.get_mut(&dead);
        let Some(m) = grave.and_then(|g| g.mourners.iter_mut().find(|m| m.who == cid)) else {
            return;
        };
        m.came = Some(now);
        let kin = m.kin;
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.ease_by_visit(kin, now);
        c.feelings.think(ThoughtKind::VisitedGrave, now);
    }

    /// What a save holds of the graves.
    #[doc(hidden)]
    pub fn mourning_bytes_for_tests(&self) -> Vec<u8> {
        postcard::to_allocvec(&self.mourning).expect("graves")
    }

    /// Nobody comes to the graves there are, to compare a fort with one
    /// where they do.
    #[doc(hidden)]
    pub fn stop_mourning_for_tests(&mut self) {
        for g in self.mourning.graves.values_mut() {
            g.mourners.clear();
            g.next = u64::MAX;
        }
        self.mourning.look_again();
    }

    /// Every mourner knows whose grave they visit, and the grave is known.
    pub(super) fn mourning_consistent(&self) -> Result<(), Pos> {
        for (&cid, v) in &self.mourning.visits {
            let known = self.citizens.get(cid).and_then(|c| c.mourns);
            if known != Some(v.dead) {
                return Err(v.at);
            }
        }
        for (_, c) in self.citizens.iter().filter(|(_, c)| c.mourns.is_some()) {
            if !self
                .mourning
                .visits
                .values()
                .any(|v| Some(v.dead) == c.mourns)
            {
                return Err(c.pos);
            }
        }
        match self.mourning.graves.iter().find_map(|(who, g)| {
            let at = g.at?;
            (self.tombs.get(&at) != Some(who)).then_some(at)
        }) {
            Some(at) => Err(at),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "mourning_tests.rs"]
mod tests;
