//! The people assigned to a siege engine. An assigned person mans it raiders
//! or not and leaves only for their needs. With Guards on, the machine's
//! group takes its posts in shifts.

use std::collections::{BTreeMap, BTreeSet};

use super::engines::{BALLISTA_AMMO, Crew, CrewRole, Engine, EngineKind, crew_post};
use super::needs::{Need, Stage};
use super::{CitizenId, World};
use crate::{LifeStage, Pos};

/// Ticks a guard stands before a rested one is called to take over.
pub const SHIFT_TICKS: u64 = crate::people::DAY_TICKS / 2;
/// Ticks before someone who found no way to the post tries again.
const RETRY_TICKS: u64 = 250;

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Posting {
    /// The shooter or operator, a ballista's loader, and with Guards on
    /// the others of the group.
    pub seats: Vec<Option<CitizenId>>,
    pub guards: bool,
    /// The names are kept but nobody is held to the machine.
    pub released: bool,
    /// Raiders were near at the last look.
    alarmed: bool,
    /// When whoever is on each post took it.
    since: [u64; 2],
    /// Who found no way to the post, and when they may try again.
    blocked: BTreeMap<CitizenId, u64>,
}

impl Posting {
    pub fn people(&self) -> impl Iterator<Item = CitizenId> + '_ {
        self.seats.iter().flatten().copied()
    }

    pub fn has(&self, cid: CitizenId) -> bool {
        self.people().any(|c| c == cid)
    }

    /// Whether post `p` is kept for the group, and so not for hunters.
    fn keeps(&self, p: usize) -> bool {
        !self.released
            && if self.guards {
                self.people().count() > p
            } else {
                self.seats.get(p).copied().flatten().is_some()
            }
    }
}

/// The posts a machine has: a ballista's shooter and loader, a catapult's
/// operator.
pub fn engine_posts(kind: EngineKind) -> usize {
    match kind {
        EngineKind::Ballista => 2,
        EngineKind::Catapult => 1,
    }
}

/// A change to who mans a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ManEdit {
    /// Puts someone in a seat, or empties it.
    Seat {
        seat: u8,
        who: Option<CitizenId>,
    },
    /// Releases the group, or calls it back.
    Release(bool),
    Guards(bool),
}

impl World {
    pub fn posting(&self, at: Pos) -> Option<&Posting> {
        self.posted.get(&at)
    }

    /// The machine `cid` is assigned to, released or not.
    pub fn posted_at(&self, cid: CitizenId) -> Option<Pos> {
        self.posted
            .iter()
            .find(|(_, p)| p.has(cid))
            .map(|(&at, _)| at)
    }

    /// Whether `cid` may be assigned to a machine.
    pub fn can_man(&self, cid: CitizenId) -> bool {
        self.stage_of(cid) >= LifeStage::Adult
            && self.allowed_labors(cid) != crate::Labors::default()
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.jail.is_none() && c.body.hands_free())
    }

    /// The machine `cid` is assigned to and not released from.
    pub(super) fn held_to(&self, cid: CitizenId) -> Option<Pos> {
        self.posted
            .iter()
            .find(|(_, p)| !p.released && p.has(cid))
            .map(|(&at, _)| at)
    }

    /// Whether the post is someone's to fill right now, so squad orders
    /// and the shelter alert leave them be.
    pub(super) fn due_on_post(&self, cid: CitizenId) -> bool {
        let Some(at) = self.held_to(cid) else {
            return false;
        };
        let group = &self.posted[&at];
        !group.guards
            || self
                .citizens
                .get(cid)
                .is_some_and(|c| c.crew.is_some_and(|k| k.engine == at))
    }

    pub(super) fn assigned_here(&self, cid: CitizenId, at: Pos) -> bool {
        self.held_to(cid) == Some(at)
    }

    pub(super) fn post_kept(&self, at: Pos, post: usize) -> bool {
        self.posted.get(&at).is_some_and(|p| p.keeps(post))
    }

    /// The stage a need must reach to take `cid` off their post.
    pub(super) fn leaves_post_at(&self, cid: CitizenId) -> Stage {
        let on_post = self.held_to(cid).filter(|&at| {
            self.citizens
                .get(cid)
                .is_some_and(|c| c.crew.is_some_and(|k| k.engine == at))
        });
        let Some(at) = on_post else {
            return Stage::Urgent;
        };
        if self.foes_near(at) || self.waits_for_relief(at, cid) {
            Stage::Critical
        } else {
            Stage::Urgent
        }
    }

    /// Whether a guard stays put until someone stands in for them. With
    /// nobody to spare only one of the group goes at a time.
    fn waits_for_relief(&self, at: Pos, cid: CitizenId) -> bool {
        let group = &self.posted[&at];
        if !group.guards {
            return false;
        }
        let posts = self.engines.get(&at).map_or(2, |e| engine_posts(e.kind));
        let able = group
            .people()
            .filter(|&c| self.can_man(c) && !self.is_blocked(group, c))
            .count();
        able > posts
            || group
                .people()
                .filter(|&o| o != cid)
                .filter_map(|o| self.citizens.get(o))
                .any(|c| c.errand.is_some())
    }

    fn is_blocked(&self, group: &Posting, cid: CitizenId) -> bool {
        group.blocked.get(&cid).is_some_and(|&t| self.tick < t)
    }

    pub(super) fn man_edit(&mut self, at: Pos, edit: ManEdit) {
        let Some(kind) = self.engines.get(&at).map(|e| e.kind) else {
            return;
        };
        let posts = engine_posts(kind);
        match edit {
            ManEdit::Seat { seat, who } => {
                let seat = usize::from(seat);
                let guards = self.posted.get(&at).is_some_and(|p| p.guards);
                if (!guards && seat >= posts) || who.is_some_and(|c| !self.can_man(c)) {
                    return;
                }
                if let Some(cid) = who {
                    self.unseat(cid);
                }
                let group = self.posted.entry(at).or_default();
                if group.seats.len() <= seat {
                    group.seats.resize(seat + 1, None);
                }
                group.seats[seat] = who;
            }
            ManEdit::Release(on) => {
                let Some(group) = self.posted.get_mut(&at) else {
                    return;
                };
                group.released = on;
                group.alarmed = false;
                if on {
                    let group: Vec<CitizenId> = group.people().collect();
                    for cid in group {
                        self.leave_machine(cid, at);
                    }
                }
            }
            ManEdit::Guards(on) => {
                let group = self.posted.entry(at).or_default();
                group.guards = on;
                if !on {
                    let extra: Vec<CitizenId> = group
                        .seats
                        .split_off(posts.min(group.seats.len()))
                        .into_iter()
                        .flatten()
                        .collect();
                    for cid in extra {
                        self.leave_machine(cid, at);
                    }
                }
            }
        }
        if let Some(group) = self.posted.get_mut(&at) {
            group.blocked.clear();
        }
        self.settle_seats(at, kind);
        self.tidy_postings();
    }

    fn leave_machine(&mut self, cid: CitizenId, at: Pos) {
        if self
            .citizens
            .get(cid)
            .is_some_and(|c| c.crew.is_some_and(|k| k.engine == at))
        {
            self.drop_crew(cid);
        }
    }

    /// Takes `cid` out of every seat in the fort.
    fn unseat(&mut self, cid: CitizenId) {
        let held: Vec<Pos> = self
            .posted
            .iter_mut()
            .filter(|(_, p)| p.has(cid))
            .map(|(&at, p)| {
                for seat in &mut p.seats {
                    if *seat == Some(cid) {
                        *seat = None;
                    }
                }
                at
            })
            .collect();
        for at in held {
            self.leave_machine(cid, at);
        }
    }

    /// Stands down crew who no longer belong on the post they hold.
    fn settle_seats(&mut self, at: Pos, kind: EngineKind) {
        let Some(group) = self.posted.get(&at) else {
            return;
        };
        if group.released {
            return;
        }
        let wrong: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter_map(|(cid, c)| Some((cid, c.crew.filter(|k| k.engine == at)?)))
            .filter(|&(cid, job)| {
                let post = post_of_job(job);
                if !group.has(cid) {
                    post < engine_posts(kind) && group.keeps(post)
                } else {
                    !group.guards && group.seats.get(post).copied().flatten() != Some(cid)
                }
            })
            .map(|(cid, _)| cid)
            .collect();
        for cid in wrong {
            self.drop_crew(cid);
        }
    }

    fn tidy_postings(&mut self) {
        for (at, group) in &mut self.posted {
            let posts = self.engines.get(at).map_or(2, |e| engine_posts(e.kind));
            while group.seats.len() > posts && group.seats.last() == Some(&None) {
                group.seats.pop();
            }
        }
        self.posted
            .retain(|_, p| p.guards || p.people().next().is_some());
    }

    /// Empties the seats of anyone who has died or left.
    pub(super) fn clear_lost_crews(&mut self) {
        let mut lost = false;
        for group in self.posted.values_mut() {
            for seat in &mut group.seats {
                if seat.is_some_and(|c| self.citizens.get(c).is_none()) {
                    *seat = None;
                    lost = true;
                }
            }
            group.blocked.retain(|&c, _| self.citizens.get(c).is_some());
        }
        if lost {
            self.tidy_postings();
        }
    }

    /// Sends assigned people to their posts, and calls reliefs.
    pub(super) fn man_engines(&mut self) {
        let posted: Vec<Pos> = self.posted.keys().copied().collect();
        for at in posted {
            let Some(e) = self.engines.get(&at).copied() else {
                continue;
            };
            let group = &self.posted[&at];
            if group.released {
                continue;
            }
            let guards = group.guards;
            self.settle_seats(at, e.kind);
            if guards {
                self.man_shifts(at, e);
                continue;
            }
            for post in 0..engine_posts(e.kind) {
                let Some(cid) = self.posted[&at].seats.get(post).copied().flatten() else {
                    continue;
                };
                let near = self.foes_near(at);
                if self.ready_for_post(cid, at, near, near) {
                    self.call_to_post(at, e, post, cid, false);
                }
            }
        }
    }

    fn man_shifts(&mut self, at: Pos, e: Engine) {
        let posts = engine_posts(e.kind).min(self.posted[&at].people().count());
        let near = self.foes_near(at);
        for post in 0..posts {
            if self.engine_hand(at, post == 1).is_none() && self.relief_for(at, post).is_none() {
                // Someone awake if there is one; raiders wake a sleeper.
                let found = self
                    .best_rested(at, near, false)
                    .or_else(|| near.then(|| self.best_rested(at, near, true)).flatten());
                if let Some(cid) = found {
                    self.call_to_post(at, e, post, cid, false);
                }
            }
        }
        if near {
            if !self.posted[&at].alarmed {
                self.best_take_over(at, e, posts);
            }
        } else {
            for post in 0..posts {
                let Some(on) = self.engine_hand(at, post == 1) else {
                    continue;
                };
                let tired = self
                    .citizens
                    .get(on)
                    .is_some_and(|c| c.needs.pressing().next().is_some());
                let over = self.tick >= self.posted[&at].since[post] + SHIFT_TICKS;
                if !(tired || over) || self.relief_for(at, post).is_some() {
                    continue;
                }
                // A shift or a mild need waits for someone fresh, a bad
                // one takes whoever can come.
                let pressed = self.citizens.get(on).is_some_and(|c| {
                    Need::ALL
                        .into_iter()
                        .any(|n| c.needs.stage(n) >= Stage::Urgent)
                });
                let rested = self.best_rested(at, false, false).filter(|&cid| {
                    pressed
                        || self
                            .citizens
                            .get(cid)
                            .is_some_and(|c| c.needs.pressing().next().is_none())
                });
                if let Some(cid) = rested {
                    self.call_to_post(at, e, post, cid, true);
                }
            }
        }
        if let Some(group) = self.posted.get_mut(&at) {
            group.alarmed = near;
        }
    }

    /// Raiders have just appeared: the best rested of the group relieve
    /// anyone on a post who is not among them.
    fn best_take_over(&mut self, at: Pos, e: Engine, posts: usize) {
        let group = &self.posted[&at];
        let mut ranked: Vec<(u32, CitizenId)> = group
            .people()
            .filter(|&c| {
                self.citizens
                    .get(c)
                    .is_some_and(|p| p.crew.is_some_and(|k| k.engine == at))
                    || self.ready_for_post(c, at, true, false)
            })
            .map(|c| (self.weariness(c), c))
            .collect();
        ranked.sort_unstable();
        ranked.truncate(posts);
        let on: Vec<Option<CitizenId>> = (0..posts).map(|p| self.engine_hand(at, p == 1)).collect();
        let mut coming = ranked
            .iter()
            .map(|&(_, c)| c)
            .filter(|&c| !on.contains(&Some(c)));
        for (post, holder) in on.iter().enumerate() {
            if holder.is_some_and(|h| !ranked.iter().any(|&(_, c)| c == h))
                && let Some(cid) = coming.next()
                && self.ready_for_post(cid, at, true, false)
            {
                self.call_to_post(at, e, post, cid, true);
            }
        }
    }

    /// How close the worst of `cid`'s needs is to urgent.
    fn weariness(&self, cid: CitizenId) -> u32 {
        self.citizens.get(cid).map_or(u32::MAX, |c| {
            Need::ALL
                .into_iter()
                .map(|n| u32::from(c.needs.get(n)) * 1_000 / u32::from(n.def().urgent))
                .max()
                .unwrap_or(0)
        })
    }

    /// The best rested of the group who can come now and is not already
    /// at the machine.
    fn best_rested(&self, at: Pos, near: bool, wake: bool) -> Option<CitizenId> {
        self.posted[&at]
            .people()
            .filter(|&c| self.ready_for_post(c, at, near, wake))
            .min_by_key(|&c| (self.weariness(c), c))
    }

    /// Whether `cid` can be sent to the post: free of needs and ailments
    /// that come first. Raiders near put up with more; `wake` rouses a
    /// sleeper.
    fn ready_for_post(&self, cid: CitizenId, at: Pos, near: bool, wake: bool) -> bool {
        let Some(c) = self.citizens.get(cid) else {
            return false;
        };
        let limit = if near { Stage::Critical } else { Stage::Urgent };
        let free = match c.errand {
            None => true,
            Some(errand) => wake && errand.need == Need::Sleep,
        };
        free && self.can_man(cid)
            && c.crew.is_none_or(|k| k.engine != at)
            && c.care.is_none()
            && c.feelings.sulk == 0
            && !c.played
            && (c.perch.is_none() || !self.raider_near(c.pos))
            && Need::ALL.into_iter().all(|n| c.needs.stage(n) < limit)
            && !self.is_blocked(&self.posted[&at], cid)
    }

    fn relief_for(&self, at: Pos, post: usize) -> Option<CitizenId> {
        self.citizens
            .iter()
            .find(|(_, c)| {
                c.crew.is_some_and(|k| {
                    k.engine == at && k.role == CrewRole::Relief && post_of_job(k) == post
                })
            })
            .map(|(id, _)| id)
    }

    fn block(&mut self, at: Pos, cid: CitizenId) {
        let until = self.tick + RETRY_TICKS;
        if let Some(group) = self.posted.get_mut(&at) {
            group.blocked.insert(cid, until);
        }
    }

    /// The first step of a way from `cid` to a tile of `goal`: the path
    /// and the tile reached.
    fn way(&mut self, cid: CitizenId, goal: &BTreeSet<Pos>) -> Option<(Vec<Pos>, Pos)> {
        let start = self.citizens.get(cid)?.pos;
        let mut path = Vec::new();
        let found = self.search.best(&self.map, start, &mut path, 0, |p| {
            goal.contains(&p).then_some((0, ()))
        });
        found.map(|(to, _)| (path, to))
    }

    /// Calls `cid` off whatever they do and sets them walking to the post,
    /// by way of ammunition if it wants some.
    fn call_to_post(&mut self, at: Pos, e: Engine, post: usize, cid: CitizenId, relief: bool) {
        let stand = crew_post(at, &e, post == 1);
        let Some(to_post) = self.way(cid, &BTreeSet::from([stand])) else {
            self.block(at, cid);
            return;
        };
        self.abandon(cid);
        let loader = e.kind == EngineKind::Ballista && post == 1;
        let wants = !relief
            && if loader {
                e.ammo < BALLISTA_AMMO
            } else {
                e.kind == EngineKind::Catapult && !e.loaded
            };
        let spots = if wants {
            self.ammo_spots(e.kind)
        } else {
            BTreeSet::new()
        };
        let ammo = if spots.is_empty() {
            None
        } else {
            self.way(cid, &spots)
        };
        let role = if relief {
            CrewRole::Relief
        } else if loader {
            if ammo.is_some() {
                CrewRole::Fetching
            } else {
                CrewRole::Waiting
            }
        } else if e.kind == EngineKind::Catapult && !e.loaded && ammo.is_none() {
            CrewRole::Standing
        } else {
            CrewRole::Operator
        };
        let carrying = ammo.is_none() && role != CrewRole::Waiting;
        if ammo.is_some() {
            let from = ammo.as_ref().map_or(stand, |a| a.1);
            self.claim_ammo(e.kind, from);
        }
        let (path, from) = ammo.unwrap_or(to_post);
        let tick = self.tick;
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.crew = Some(Crew {
            role,
            engine: at,
            from,
            carrying,
            item: None,
            idle: if relief { post as u16 } else { 0 },
        });
        if !relief && let Some(group) = self.posted.get_mut(&at) {
            group.since[post] = tick;
        }
    }

    /// One tick of a relief: walks to the post, and there takes it over.
    pub(super) fn work_relief(&mut self, cid: CitizenId, job: Crew, e: Engine) {
        let post = post_of_job(job);
        let pos = self.citizens.get(cid).expect("live").pos;
        if pos != crew_post(job.engine, &e, post == 1) {
            self.walk_to_engine(cid, job);
            return;
        }
        if let Some(out) = self.engine_hand(job.engine, post == 1) {
            let c = self.citizens.get(out).expect("live");
            let k = c.crew.expect("a hand has a crew");
            // A half made bolt is finished and a stone on its way in is
            // brought home first.
            let busy = k.role == CrewRole::Making
                || (e.kind == EngineKind::Catapult
                    && k.role == CrewRole::Operator
                    && k.carrying
                    && c.pos != pos);
            if busy {
                return;
            }
            self.drop_crew(out);
        }
        let role = if e.kind == EngineKind::Ballista && post == 1 {
            CrewRole::Waiting
        } else if e.kind == EngineKind::Catapult && !e.loaded {
            CrewRole::Standing
        } else {
            CrewRole::Operator
        };
        let tick = self.tick;
        self.citizens.get_mut(cid).expect("live").crew = Some(Crew {
            role,
            carrying: role != CrewRole::Waiting,
            idle: 0,
            ..job
        });
        if let Some(group) = self.posted.get_mut(&job.engine) {
            group.since[post] = tick;
        }
    }

    /// One tick of an operator at a catapult with no stone to throw.
    pub(super) fn work_standing(&mut self, cid: CitizenId, job: Crew, e: Engine) {
        let pos = self.citizens.get(cid).expect("live").pos;
        if pos != job.engine {
            self.walk_to_engine(cid, job);
            return;
        }
        let next = if e.loaded {
            Crew {
                role: CrewRole::Operator,
                ..job
            }
        } else if self.tick.is_multiple_of(super::ASSIGN_PERIOD * 5) {
            let spots = self.ammo_spots(e.kind);
            let Some((path, from)) = (!spots.is_empty()).then(|| self.way(cid, &spots)).flatten()
            else {
                return;
            };
            self.claim_ammo(e.kind, from);
            self.citizens.get_mut(cid).expect("live").path = path;
            Crew {
                role: CrewRole::Operator,
                from,
                carrying: false,
                ..job
            }
        } else {
            return;
        };
        self.citizens.get_mut(cid).expect("live").crew = Some(next);
    }

    /// The way to the post is gone: an assigned person gives up for a
    /// while.
    pub(super) fn lost_way(&mut self, cid: CitizenId, at: Pos) {
        self.drop_crew(cid);
        self.block(at, cid);
    }

    /// Who is missing from a machine with a group, and why, a line a post.
    pub fn crew_notes(&self, at: Pos) -> Vec<String> {
        let (Some(group), Some(&e)) = (self.posted.get(&at), self.engines.get(&at)) else {
            return Vec::new();
        };
        if group.released {
            return vec!["Released".to_string()];
        }
        let mut lines = Vec::new();
        for post in 0..engine_posts(e.kind) {
            let loader = post == 1;
            let title = match (e.kind, loader) {
                (EngineKind::Catapult, _) => "operator",
                (_, false) => "shooter",
                (_, true) => "loader",
            };
            let hand = self.engine_hand(at, loader);
            // A loader or operator away for ammunition is at work.
            let working = hand.and_then(|c| self.citizens.get(c)).is_some_and(|c| {
                c.crew.is_some_and(|k| {
                    k.role != CrewRole::Operator || !k.carrying || c.pos == crew_post(at, &e, false)
                })
            });
            if working {
                continue;
            }
            let why = if let Some(cid) = hand {
                format!("{} is on the way", self.given_name(cid))
            } else if !group.keeps(post) {
                "post is empty".to_string()
            } else {
                let away: Vec<String> = group
                    .people()
                    .enumerate()
                    .filter(|&(i, c)| {
                        if group.guards {
                            self.citizens
                                .get(c)
                                .is_some_and(|p| p.crew.is_none_or(|k| k.engine != at))
                        } else {
                            i < 2 && group.seats.get(post) == Some(&Some(c))
                        }
                    })
                    .map(|(_, c)| format!("{} {}", self.given_name(c), self.absence(group, c)))
                    .collect();
                if away.is_empty() {
                    "nobody is free".to_string()
                } else {
                    away.join(", ")
                }
            };
            lines.push(format!("No {title}: {why}"));
        }
        if e.kind == EngineKind::Ballista
            && e.ammo == 0
            && self.engine_hand(at, true).is_some_and(|c| {
                self.citizens
                    .get(c)
                    .is_some_and(|p| p.crew.is_some_and(|k| k.role == CrewRole::Waiting))
            })
            && self.ammo_spots(e.kind).is_empty()
        {
            lines.push("No wood".to_string());
        }
        lines
    }

    fn given_name(&self, cid: CitizenId) -> String {
        self.fighter_name(super::blows::Who::Citizen(cid))
    }

    /// Why someone assigned is not on the machine.
    fn absence(&self, group: &Posting, cid: CitizenId) -> &'static str {
        let Some(c) = self.citizens.get(cid) else {
            return "is gone";
        };
        if c.jail.is_some() {
            "is in jail"
        } else if !c.body.hands_free() {
            "cannot use their arms"
        } else if self.is_blocked(group, cid) {
            "cannot reach the post"
        } else if c.care.is_some() {
            "is being treated"
        } else if let Some(errand) = c.errand {
            match errand.need {
                Need::Sleep => "is asleep",
                Need::Hunger => "is eating",
                Need::Thirst => "is drinking",
            }
        } else if c.feelings.sulk > 0 {
            "is too upset to work"
        } else if c.needs.stage(Need::Thirst) >= Stage::Urgent {
            "is thirsty"
        } else if c.needs.stage(Need::Hunger) >= Stage::Urgent {
            "is hungry"
        } else if c.needs.stage(Need::Sleep) >= Stage::Urgent {
            "is tired"
        } else {
            "is on the way"
        }
    }

    pub(super) fn hash_postings(&self, h: &mut super::Fnv) {
        for (&at, group) in &self.posted {
            h.pos(at);
            h.write(
                u64::from(group.guards)
                    | u64::from(group.released) << 1
                    | u64::from(group.alarmed) << 2
                    | (group.seats.len() as u64) << 8,
            );
            for seat in &group.seats {
                h.write(seat.map_or(u64::MAX, |c| {
                    u64::from(c.index()) | u64::from(c.generation()) << 32
                }));
            }
            for &t in &group.since {
                h.write(t);
            }
            for (&c, &t) in &group.blocked {
                h.write(u64::from(c.index()));
                h.write(t);
            }
        }
    }
}

/// The post a crew member holds or is coming to take.
fn post_of_job(job: Crew) -> usize {
    match job.role {
        CrewRole::Relief => usize::from(job.idle),
        CrewRole::Operator | CrewRole::Standing => 0,
        CrewRole::Fetching | CrewRole::Making | CrewRole::Waiting => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use crate::world::fight::tests::{M, Z, scene};
    use crate::world::haul::Pile;
    use crate::{Command, Furniture, Labors};

    fn at(dx: i32, dy: i32) -> Pos {
        Pos::new(M + dx, M + dy, Z)
    }

    const ENGINE: (i32, i32) = (-2, 0);

    fn engine() -> Pos {
        at(ENGINE.0, ENGINE.1)
    }

    /// `folk` adults with no hunters among them, no raiders, and a machine.
    fn fort(folk: usize, piece: Furniture) -> (World, Vec<CitizenId>) {
        let mut w = scene(folk, 1);
        let raider = w.raiders.id_at(0).unwrap();
        w.raiders.remove(raider);
        w.bands.clear();
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        for &id in &ids {
            w.citizens.get_mut(id).unwrap().labors = Labors::default();
        }
        w.furniture.insert(engine(), piece);
        w.add_engine(engine(), piece);
        (w, ids)
    }

    fn raid(w: &mut World) {
        let person = w.citizens.iter().next().unwrap().1.person.unwrap_or(0);
        w.raiders.insert(crate::world::raid::Raider {
            pos: at(12, 12),
            person,
            band: 77,
            body: crate::Body::default(),
            gear: Vec::new(),
            ammo: 0,
            path: Vec::new(),
            move_cooldown: 0,
            loot: None,
            leaving: false,
        });
    }

    fn man(w: &mut World, edit: ManEdit) {
        w.man_edit(engine(), edit);
    }

    fn seat(w: &mut World, seat: u8, who: CitizenId) {
        man(
            w,
            ManEdit::Seat {
                seat,
                who: Some(who),
            },
        );
    }

    /// Ticks the crew code alone, so needs and raiders hold still.
    fn work(w: &mut World, ticks: usize) {
        for _ in 0..ticks {
            w.tick += 1;
            if w.tick.is_multiple_of(super::super::ASSIGN_PERIOD) {
                w.assign_crews();
            }
            let crew: Vec<CitizenId> = w
                .citizens
                .iter()
                .filter(|(_, c)| c.crew.is_some() && c.errand.is_none())
                .map(|(id, _)| id)
                .collect();
            for cid in crew {
                // A relief may have just stood them down.
                if w.citizens.get(cid).unwrap().crew.is_none() {
                    continue;
                }
                if !w.citizens.get_mut(cid).unwrap().path.is_empty() {
                    let c = w.citizens.get_mut(cid).unwrap();
                    c.pos = c.path.pop().unwrap();
                } else {
                    w.work_crew(cid);
                }
            }
        }
    }

    fn crewed(w: &World, cid: CitizenId) -> bool {
        w.citizens
            .get(cid)
            .unwrap()
            .crew
            .is_some_and(|k| k.engine == engine())
    }

    fn on_post(w: &World, loader: bool) -> Option<CitizenId> {
        let e = w.engines[&engine()];
        w.engine_hand(engine(), loader)
            .filter(|&c| w.citizens.get(c).unwrap().pos == crew_post(engine(), &e, loader))
    }

    fn stock_wood(w: &mut World, amount: u16) {
        let spot = at(-4, 2);
        w.stockpile.insert(spot);
        w.piles.insert(
            spot,
            Pile {
                material: material::WOOD,
                amount,
                reserved: 0,
                incoming: 0,
                age: 0,
            },
        );
    }

    fn pressed(w: &mut World, cid: CitizenId, need: Need, value: u16) {
        w.citizens.get_mut(cid).unwrap().needs.set(need, value);
    }

    fn held(w: &World) -> Vec<Option<CitizenId>> {
        w.posting(engine()).map_or(Vec::new(), |p| p.seats.clone())
    }

    fn both(w: &mut World, ids: &[CitizenId]) {
        seat(w, 0, ids[0]);
        seat(w, 1, ids[1]);
    }

    #[test]
    fn two_assigned_stand_both_posts_with_no_raider_and_stay() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        stock_wood(&mut w, 40);
        assert_eq!(w.crew_notes(engine()), Vec::<String>::new());
        both(&mut w, &ids);
        let shooter = w.given_name(ids[0]);
        work(&mut w, 1_000);
        assert_eq!(on_post(&w, false), Some(ids[0]), "{shooter}");
        assert_eq!(on_post(&w, true), Some(ids[1]));
        assert_eq!(w.engines[&engine()].ammo, BALLISTA_AMMO, "loaded up");
        assert!(crewed(&w, ids[0]) && crewed(&w, ids[1]), "no stand down");
        assert_eq!(w.crew_notes(engine()), Vec::<String>::new());
        w.engines.get_mut(&engine()).unwrap().hold_fire = true;
        work(&mut w, 100);
        assert!(crewed(&w, ids[0]) && crewed(&w, ids[1]), "hold fire");
    }

    #[test]
    fn a_catapult_operator_stays_with_or_without_stone() {
        let (mut w, ids) = fort(1, Furniture::Catapult);
        seat(&mut w, 0, ids[0]);
        work(&mut w, 600);
        assert!(crewed(&w, ids[0]));
        assert_eq!(w.citizens.get(ids[0]).unwrap().pos, engine());
        let spot = at(-4, 2);
        stock_wood(&mut w, 3);
        w.piles.get_mut(&spot).unwrap().material = material::STONE;
        work(&mut w, 400);
        assert!(w.engines[&engine()].loaded, "fetched one and loaded it");
        assert_eq!(on_post(&w, false), Some(ids[0]));
    }

    #[test]
    fn one_person_holds_one_post_in_the_whole_fort() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        let far = at(6, 0);
        w.furniture.insert(far, Furniture::Catapult);
        w.add_engine(far, Furniture::Catapult);
        both(&mut w, &ids);
        work(&mut w, 100);
        seat(&mut w, 1, ids[0]);
        assert_eq!(held(&w), [None, Some(ids[0])], "moved, not copied");
        assert!(!crewed(&w, ids[1]), "replaced");
        w.man_edit(
            far,
            ManEdit::Seat {
                seat: 0,
                who: Some(ids[0]),
            },
        );
        assert!(w.posting(engine()).is_none(), "nothing left to keep");
        assert_eq!(w.posted_at(ids[0]), Some(far));
        assert!(!crewed(&w, ids[0]));
        seat(&mut w, 0, ids[1]);
        assert_eq!(held(&w), [Some(ids[1])]);
        let name = w.crew_notes(engine());
        assert_eq!(name.len(), 2);
        assert_eq!(name[1], "No loader: post is empty");
    }

    #[test]
    fn only_those_who_can_work_can_be_assigned() {
        let (mut w, ids) = fort(1, Furniture::Ballista);
        assert!(w.can_man(ids[0]));
        w.citizens.get_mut(ids[0]).unwrap().jail = Some(crate::Jail {
            cell: at(0, 3),
            until: 999,
            crime: 0,
        });
        assert!(!w.can_man(ids[0]));
        seat(&mut w, 0, ids[0]);
        assert!(w.posting(engine()).is_none());
        w.citizens.get_mut(ids[0]).unwrap().jail = None;
        seat(&mut w, 2, ids[0]);
        assert!(
            w.posting(engine()).is_none(),
            "no third post without Guards"
        );
    }

    #[test]
    fn release_keeps_the_names_and_call_back_brings_them() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        man(&mut w, ManEdit::Release(true));
        assert!(!crewed(&w, ids[0]) && !crewed(&w, ids[1]));
        work(&mut w, 100);
        assert!(!crewed(&w, ids[0]) && !crewed(&w, ids[1]), "not sent back");
        assert_eq!(held(&w), [Some(ids[0]), Some(ids[1])]);
        assert_eq!(w.crew_notes(engine()), ["Released"]);
        man(&mut w, ManEdit::Release(false));
        work(&mut w, 100);
        assert_eq!(on_post(&w, false), Some(ids[0]));
        assert_eq!(on_post(&w, true), Some(ids[1]));
    }

    #[test]
    fn death_or_leaving_empties_the_post() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        stock_wood(&mut w, 40);
        both(&mut w, &ids);
        work(&mut w, 100);
        w.kill(ids[0], crate::Death::Need(Need::Thirst));
        w.clear_lost_posts();
        assert_eq!(held(&w), [None, Some(ids[1])]);
        assert_eq!(w.crew_notes(engine()), ["No shooter: post is empty"]);
        w.citizens.remove(ids[1]);
        w.clear_lost_crews();
        assert!(w.posting(engine()).is_none());
    }

    #[test]
    fn a_machine_taken_apart_frees_its_people() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        w.drop_engine(engine());
        assert!(w.posting(engine()).is_none());
        assert_eq!(w.posted_at(ids[0]), None);
        assert!(!crewed(&w, ids[0]) && !crewed(&w, ids[1]));
    }

    #[test]
    fn needs_take_them_off_and_they_come_back_by_themselves() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        w.add_goods(at(4, 4), material::DRINK, 9);
        both(&mut w, &ids);
        work(&mut w, 100);
        let urgent = Need::Thirst.def().urgent;
        pressed(&mut w, ids[0], Need::Thirst, urgent);
        for _ in 0..400 {
            w.step();
        }
        let c = w.citizens.get(ids[0]).unwrap();
        assert!(c.needs.get(Need::Thirst) < urgent, "drank");
        assert_eq!(on_post(&w, false), Some(ids[0]), "and came back");
    }

    #[test]
    fn a_raid_lets_only_a_need_that_threatens_life_take_them() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        assert_eq!(w.leaves_post_at(ids[0]), Stage::Urgent);
        raid(&mut w);
        assert_eq!(w.leaves_post_at(ids[0]), Stage::Critical);
        w.add_goods(at(4, 4), material::DRINK, 9);
        pressed(&mut w, ids[0], Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert!(w.citizens.get(ids[0]).unwrap().errand.is_none(), "stays");
        pressed(&mut w, ids[0], Need::Thirst, Need::Thirst.def().critical);
        w.assign_errands();
        assert!(w.citizens.get(ids[0]).unwrap().errand.is_some(), "goes");
    }

    #[test]
    fn a_squad_order_and_the_shelter_leave_an_assigned_post_alone() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        w.submit(Command::AddSquad);
        w.step();
        let squad = 0;
        w.submit(Command::JoinSquad {
            squad,
            citizen: ids[0],
        });
        w.submit(Command::OrderAt {
            squad,
            at: at(6, 6),
        });
        for _ in 0..100 {
            w.step();
        }
        assert_eq!(on_post(&w, false), Some(ids[0]));
        assert!(w.citizens.get(ids[0]).unwrap().arms.duty.is_none());
        assert!(w.due_on_post(ids[0]));
        w.drop_crew(ids[0]);
        assert!(w.due_on_post(ids[0]), "off for a moment");
        man(&mut w, ManEdit::Release(true));
        assert!(!w.due_on_post(ids[0]));
    }

    #[test]
    fn an_unreachable_post_is_tried_again_only_later() {
        let (mut w, ids) = fort(1, Furniture::Catapult);
        let walls: Vec<Pos> = [
            (-3, -1),
            (-3, 0),
            (-3, 1),
            (-2, -1),
            (-2, 1),
            (-1, -1),
            (-1, 0),
            (-1, 1),
        ]
        .into_iter()
        .map(|(x, y)| at(x, y))
        .collect();
        for &p in &walls {
            w.map
                .set(p, crate::Tile::new(material::STONE, crate::Shape::Wall));
        }
        seat(&mut w, 0, ids[0]);
        w.man_engines();
        let group = w.posting(engine()).unwrap();
        let until = group.blocked[&ids[0]];
        assert_eq!(until, w.tick + RETRY_TICKS);
        assert!(!crewed(&w, ids[0]));
        let name = w.given_name(ids[0]);
        assert_eq!(
            w.crew_notes(engine()),
            [format!("No operator: {name} cannot reach the post")]
        );
        w.tick += RETRY_TICKS - 1;
        w.man_engines();
        assert_eq!(w.posting(engine()).unwrap().blocked[&ids[0]], until);
        w.tick += 1;
        assert!(w.ready_for_post(ids[0], engine(), false, false));
    }

    fn guards(folk: usize, piece: Furniture) -> (World, Vec<CitizenId>) {
        let (mut w, ids) = fort(folk, piece);
        man(&mut w, ManEdit::Guards(true));
        for (i, &cid) in ids.iter().enumerate() {
            seat(&mut w, i as u8, cid);
        }
        (w, ids)
    }

    fn duty(w: &World) -> [Option<CitizenId>; 2] {
        [on_post(w, false), on_post(w, true)]
    }

    #[test]
    fn guards_change_shift_only_once_the_relief_stands_there() {
        let (mut w, ids) = guards(4, Furniture::Ballista);
        work(&mut w, 60);
        let first = duty(&w);
        assert!(first.iter().all(Option::is_some));
        let mut held_by = first;
        for _ in 0..SHIFT_TICKS * 3 {
            work(&mut w, 1);
            let now = duty(&w);
            assert!(now.iter().all(Option::is_some), "never left empty");
            held_by = now;
        }
        assert_ne!(held_by, first, "they changed over");
        let rest = ids.iter().filter(|&&c| !crewed(&w, c)).count();
        assert!(rest >= 1, "somebody is off");
    }

    #[test]
    fn a_tired_guard_waits_for_the_relief() {
        let (mut w, ids) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().urgent);
        w.man_engines();
        assert!(crewed(&w, on), "still there");
        let relief = w.relief_for(engine(), 0).expect("one is coming");
        assert!(ids.contains(&relief) && relief != on);
        work(&mut w, 60);
        assert_eq!(on_post(&w, false), Some(relief));
        assert!(!crewed(&w, on));
    }

    #[test]
    fn a_relief_that_dies_on_the_way_is_replaced_and_the_guard_stays() {
        let (mut w, _) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().urgent);
        w.man_engines();
        let relief = w.relief_for(engine(), 0).unwrap();
        w.kill(relief, crate::Death::Need(Need::Thirst));
        w.clear_lost_crews();
        assert!(crewed(&w, on));
        w.man_engines();
        let next = w.relief_for(engine(), 0).expect("another");
        assert_ne!(next, relief);
    }

    #[test]
    fn two_guards_go_one_at_a_time() {
        let (mut w, ids) = guards(2, Furniture::Ballista);
        work(&mut w, 100);
        assert!(duty(&w).iter().all(Option::is_some));
        w.add_goods(at(4, 4), material::DRINK, 9);
        let urgent = Need::Thirst.def().urgent;
        pressed(&mut w, ids[0], Need::Thirst, urgent);
        pressed(&mut w, ids[1], Need::Thirst, urgent);
        w.assign_errands();
        let out: Vec<bool> = ids
            .iter()
            .map(|&c| w.citizens.get(c).unwrap().errand.is_some())
            .collect();
        assert_eq!(out.iter().filter(|&&b| b).count(), 1, "{out:?}");
    }

    #[test]
    fn raiders_wake_the_guards_and_the_crew_does_not_shift() {
        let (mut w, ids) = guards(2, Furniture::Ballista);
        for &c in &ids {
            let pos = w.citizens.get(c).unwrap().pos;
            w.citizens.get_mut(c).unwrap().errand = Some(crate::world::needs::Errand {
                need: Need::Sleep,
                at: pos,
            });
        }
        w.man_engines();
        assert!(ids.iter().all(|&c| !crewed(&w, c)), "asleep in peace");
        raid(&mut w);
        w.man_engines();
        assert!(ids.iter().all(|&c| crewed(&w, c)), "woken");
        work(&mut w, 100);
        let on = duty(&w);
        work(&mut w, SHIFT_TICKS as usize * 2);
        assert_eq!(duty(&w), on, "no shifts in a raid");
    }

    #[test]
    fn turning_guards_off_keeps_the_first_two() {
        let (mut w, ids) = guards(4, Furniture::Ballista);
        work(&mut w, 100);
        man(&mut w, ManEdit::Guards(false));
        assert_eq!(held(&w), [Some(ids[0]), Some(ids[1])]);
        assert!(!crewed(&w, ids[2]) && !crewed(&w, ids[3]));
    }

    #[test]
    fn a_save_keeps_the_group_on_and_off_duty_and_an_old_one_has_none() {
        let (mut w, _) = guards(3, Furniture::Ballista);
        work(&mut w, 100);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.posting(engine()), w.posting(engine()));
        assert_eq!(back.state_hash(), w.state_hash());
        man(&mut w, ManEdit::Release(true));
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.posting(engine()), w.posting(engine()));

        // A save from before has no machine assignments at its end.
        let (mut old, _) = fort(1, Furniture::Ballista);
        old.set_auto_judge(false);
        old.belongings.clear();
        // Older saves have no list of rings and no winter clothes.
        old.people.rings.clear();
        let all: Vec<_> = old.citizens.iter().map(|(id, _)| id).collect();
        for id in all {
            old.citizens.get_mut(id).unwrap().sets = Default::default();
        }
        for version in [77, 78] {
            let back = World::load_bytes(&old.save_bytes_as(version)).expect("an old save loads");
            assert!(back.posting(engine()).is_none());
            assert_eq!(back.state_hash(), old.state_hash());
        }
    }

    #[test]
    fn a_shelter_alert_holds_the_rest_and_not_the_post() {
        let (mut w, ids) = fort(3, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        w.apply(Command::AddBurrow);
        let burrow = *w.burrows.keys().next().unwrap();
        w.raise_alert(burrow, false);
        w.burrows.get_mut(&burrow).unwrap().tiles.insert(at(5, 5));
        w.update_alert();
        assert!(!w.alert.held.contains(&ids[0]));
        assert!(!w.alert.held.contains(&ids[1]));
        assert!(w.alert.held.contains(&ids[2]));
    }

    #[test]
    fn a_blocked_relief_gives_up_and_the_guard_stays() {
        let (mut w, _) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().urgent);
        w.man_engines();
        let relief = w.relief_for(engine(), 0).unwrap();
        for x in -1..=1 {
            for y in -1..=1 {
                if (x, y) != (0, 0) {
                    let p = at(ENGINE.0 + x, ENGINE.1 + y);
                    let wall = crate::Tile::new(material::STONE, crate::Shape::Wall);
                    w.map.set(p, wall);
                }
            }
        }
        let c = w.citizens.get_mut(relief).unwrap();
        c.pos = at(5, 5);
        c.path.clear();
        w.work_crew(relief);
        assert!(!crewed(&w, relief), "gave up");
        assert!(crewed(&w, on), "the guard stays");
        assert!(w.posting(engine()).unwrap().blocked.contains_key(&relief));
    }

    #[test]
    fn a_prisoner_keeps_the_name_and_is_not_sent() {
        let (mut w, ids) = fort(1, Furniture::Catapult);
        seat(&mut w, 0, ids[0]);
        w.citizens.get_mut(ids[0]).unwrap().jail = Some(crate::Jail {
            cell: at(0, 3),
            until: 999,
            crime: 0,
        });
        w.man_engines();
        assert!(!crewed(&w, ids[0]));
        assert_eq!(held(&w), [Some(ids[0])]);
        let name = w.given_name(ids[0]);
        assert_eq!(
            w.crew_notes(engine()),
            [format!("No operator: {name} is in jail")]
        );
    }

    #[test]
    fn a_patient_or_a_sulker_keeps_the_name_and_is_not_sent() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        w.citizens.get_mut(ids[0]).unwrap().care = Some(crate::Care::Patient { bed: at(0, 3) });
        w.citizens.get_mut(ids[1]).unwrap().feelings.sulk = 100;
        w.man_engines();
        assert!(!crewed(&w, ids[0]) && !crewed(&w, ids[1]));
        assert_eq!(held(&w), [Some(ids[0]), Some(ids[1])]);
    }

    #[test]
    fn one_guard_leaves_the_second_post_empty() {
        let (w, _) = guards(1, Furniture::Ballista);
        assert!(w.post_kept(engine(), 0) && !w.post_kept(engine(), 1));
    }

    #[test]
    fn a_partner_off_on_a_need_does_not_hold_the_other_without_guards() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        w.add_goods(at(4, 4), material::DRINK, 9);
        pressed(&mut w, ids[0], Need::Thirst, Need::Thirst.def().critical);
        w.assign_errands();
        assert!(w.citizens.get(ids[0]).unwrap().errand.is_some());
        assert_eq!(w.leaves_post_at(ids[1]), Stage::Urgent);
    }

    #[test]
    fn a_mild_need_waits_for_someone_fresh_and_a_bad_one_does_not() {
        let (mut w, ids) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        for &cid in &ids {
            pressed(&mut w, cid, Need::Sleep, Need::Sleep.def().seek);
        }
        w.man_engines();
        assert!(w.relief_for(engine(), 0).is_none(), "nobody fresher");
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().urgent);
        w.man_engines();
        assert!(w.relief_for(engine(), 0).is_some());
    }

    #[test]
    fn a_relief_waits_while_a_bolt_is_half_made() {
        let (mut w, _) = guards(3, Furniture::Ballista);
        work(&mut w, 60);
        let on = on_post(&w, true).unwrap();
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().urgent);
        w.man_engines();
        let relief = w.relief_for(engine(), 1).unwrap();
        let e = w.engines[&engine()];
        let role = |w: &mut World, role| {
            w.citizens.get_mut(on).unwrap().crew.as_mut().unwrap().role = role;
        };
        role(&mut w, CrewRole::Making);
        w.citizens.get_mut(relief).unwrap().pos = crew_post(engine(), &e, true);
        let job = w.citizens.get(relief).unwrap().crew.unwrap();
        w.work_relief(relief, job, e);
        assert!(crewed(&w, on), "finishes it first");
        role(&mut w, CrewRole::Waiting);
        w.work_relief(relief, job, e);
        assert!(!crewed(&w, on));
    }

    #[test]
    fn as_raiders_appear_the_better_rested_take_over() {
        let (mut w, _) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        pressed(&mut w, on, Need::Sleep, Need::Sleep.def().seek - 1);
        raid(&mut w);
        w.man_engines();
        assert!(w.relief_for(engine(), 0).is_some_and(|c| c != on));
    }

    #[test]
    fn guards_turned_off_each_go_to_their_own_post() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        man(&mut w, ManEdit::Guards(true));
        seat(&mut w, 1, ids[1]);
        work(&mut w, 60);
        seat(&mut w, 0, ids[0]);
        work(&mut w, 60);
        assert_eq!(duty(&w), [Some(ids[1]), Some(ids[0])]);
        man(&mut w, ManEdit::Guards(false));
        work(&mut w, 60);
        assert_eq!(duty(&w), [Some(ids[0]), Some(ids[1])]);
    }

    #[test]
    fn a_raider_close_by_does_not_drive_the_crew_off() {
        let (mut w, ids) = fort(2, Furniture::Ballista);
        both(&mut w, &ids);
        work(&mut w, 100);
        raid(&mut w);
        let raider = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(raider).unwrap().pos = at(3, 0);
        w.step();
        assert!(crewed(&w, ids[0]) && crewed(&w, ids[1]));
    }

    #[test]
    fn a_guard_with_one_to_spare_drinks_only_after_the_relief_is_there() {
        let (mut w, _) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        w.add_goods(at(4, 4), material::DRINK, 9);
        pressed(&mut w, on, Need::Thirst, Need::Thirst.def().urgent);
        w.assign_errands();
        assert!(w.citizens.get(on).unwrap().errand.is_none(), "waits");
        work(&mut w, 60);
        let next = on_post(&w, false).expect("the relief");
        assert_ne!(next, on);
        assert!(!crewed(&w, on), "free to go now");
        w.assign_errands();
        assert!(w.citizens.get(on).unwrap().errand.is_some());
    }

    #[test]
    fn dying_of_thirst_beats_waiting_for_a_relief() {
        let (mut w, _) = guards(3, Furniture::Catapult);
        work(&mut w, 60);
        let on = on_post(&w, false).unwrap();
        w.add_goods(at(4, 4), material::DRINK, 9);
        pressed(&mut w, on, Need::Thirst, Need::Thirst.def().critical);
        w.assign_errands();
        assert!(w.citizens.get(on).unwrap().errand.is_some());
    }
}
