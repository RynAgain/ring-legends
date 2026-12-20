//! Friends, rivals and grief.
//!
//! Citizens who spend time near each other grow a bond. Whether a pair
//! drifts toward friendship or rivalry is rolled once from the pair itself,
//! shifted by how sociable and how hot-tempered they are, so the same two
//! people always lean the same way. Idle citizens close by sometimes chat,
//! which strengthens a bond. Family comes from the register and is not
//! kept here. A death grieves friends and family wherever they are.

use super::mood::ThoughtKind;
use super::{CitizenId, World};
use crate::{Facet, LifeStage, PersonId, Pos, Rng};

const BOND_SALT: u64 = 0x7a3b_91c5_e2d4_0f68;
/// Ticks between looks at who stands near whom.
pub(super) const BOND_PERIOD: u64 = 50;
/// How close two citizens count as together.
const MEET_RANGE: i32 = 4;
/// Most bonds a citizen keeps.
pub const MAX_BONDS: usize = 6;
/// From here up a bond is a friendship.
pub const FRIEND_AT: i16 = 10;
/// From here down a bond is a rivalry.
pub const RIVAL_AT: i16 = -10;
const SCORE_MAX: i16 = 40;
/// A chat strengthens a bond by this much.
const CHAT_STEP: i16 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Bond {
    pub other: PersonId,
    pub score: i16,
}

/// Whom a citizen has grown close to or fallen out with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Bonds {
    pub list: Vec<Bond>,
}

impl Bonds {
    pub fn score(&self, other: PersonId) -> i16 {
        self.list
            .iter()
            .find(|b| b.other == other)
            .map_or(0, |b| b.score)
    }

    /// Moves a bond, adding it if there is room or it can push out the
    /// weakest, and dropping it back at zero.
    pub(super) fn shift(&mut self, other: PersonId, by: i16) {
        if let Some(i) = self.list.iter().position(|b| b.other == other) {
            let score = (self.list[i].score + by).clamp(-SCORE_MAX, SCORE_MAX);
            if score == 0 {
                self.list.remove(i);
            } else {
                self.list[i].score = score;
            }
            return;
        }
        if self.list.len() >= MAX_BONDS {
            let (weakest, least) = self
                .list
                .iter()
                .enumerate()
                .map(|(i, b)| (i, b.score.abs()))
                .min_by_key(|&(_, s)| s)
                .expect("full");
            if least > 1 {
                return;
            }
            self.list.remove(weakest);
        }
        self.list.push(Bond { other, score: by });
    }

    pub fn forget(&mut self, other: PersonId) {
        self.list.retain(|b| b.other != other);
    }

    pub fn friends(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.list
            .iter()
            .filter(|b| b.score >= FRIEND_AT)
            .map(|b| b.other)
    }

    pub fn rivals(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.list
            .iter()
            .filter(|b| b.score <= RIVAL_AT)
            .map(|b| b.other)
    }
}

/// Which way a pair leans, rolled from the pair alone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lean {
    Friendly,
    Cold,
    Neutral,
}

struct Near {
    cid: CitizenId,
    person: PersonId,
    pos: Pos,
    idle: bool,
    sociability: i32,
    temper: i32,
}

impl World {
    /// Looks at who is together, grows their bonds and lets idle pairs chat.
    pub(super) fn update_bonds(&mut self) {
        let folk = self.bonding_folk();
        let now = self.tick;
        for (i, a) in folk.iter().enumerate() {
            for b in &folk[i + 1..] {
                let close = a.pos.z == b.pos.z
                    && (a.pos.x - b.pos.x).abs().max((a.pos.y - b.pos.y).abs()) <= MEET_RANGE;
                if close {
                    self.meet(a, b, now);
                }
            }
        }
    }

    /// Awake citizens with a place in the register.
    fn bonding_folk(&self) -> Vec<Near> {
        let mut folk = Vec::new();
        for (cid, c) in self.citizens.iter() {
            let Some(person) = c.person else { continue };
            if self.stage_of(cid) == LifeStage::Baby || self.asleep(cid) {
                continue;
            }
            folk.push(Near {
                cid,
                person,
                pos: c.pos,
                idle: c.idle(),
                sociability: c.mind.facet(Facet::Sociability),
                temper: c.mind.facet(Facet::Temper),
            });
        }
        folk
    }

    fn meet(&mut self, a: &Near, b: &Near, now: u64) {
        let lean = lean_of(a, b);
        let mut by = match lean {
            Lean::Friendly => 1,
            Lean::Cold => -1,
            Lean::Neutral => 0,
        };
        let pair = u64::from(a.person.min(b.person)) << 32 | u64::from(a.person.max(b.person));
        let mut rng = Rng::mixed(now ^ BOND_SALT ^ pair.rotate_left(11));
        let chat = a.idle && b.idle && rng.chance(0.3);
        if chat {
            by += match lean {
                Lean::Friendly => CHAT_STEP,
                Lean::Cold => -CHAT_STEP,
                Lean::Neutral => 1,
            };
        }
        if by != 0 {
            self.bond_shift(a.cid, b.person, by);
            self.bond_shift(b.cid, a.person, by);
        }
        self.bond_thoughts(a.cid, b.person, chat);
        self.bond_thoughts(b.cid, a.person, chat);
    }

    fn bond_shift(&mut self, cid: CitizenId, other: PersonId, by: i16) {
        if let Some(c) = self.citizens.get_mut(cid) {
            c.bonds.shift(other, by);
        }
    }

    /// A chat with a friend cheers, and a rival close by grates.
    fn bond_thoughts(&mut self, cid: CitizenId, other: PersonId, chat: bool) {
        let now = self.tick;
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        let score = c.bonds.score(other);
        if score <= RIVAL_AT {
            c.feelings.think(ThoughtKind::RivalNearby, now);
        } else if score >= FRIEND_AT && chat {
            c.feelings.think(ThoughtKind::TalkedWithFriend, now);
        }
    }

    /// The thought a citizen has when `dead` dies, if they were close.
    pub(super) fn grief_for(&self, cid: CitizenId, dead: PersonId) -> Option<ThoughtKind> {
        let c = self.citizens.get(cid)?;
        let me = c.person?;
        if self.people.direct_kin(me, dead) {
            Some(ThoughtKind::KinDied)
        } else if c.bonds.score(dead) >= FRIEND_AT {
            Some(ThoughtKind::FriendDied)
        } else {
            None
        }
    }

    /// Everyone's bonds with the dead are over.
    pub(super) fn forget_dead(&mut self, dead: PersonId) {
        for index in 0..self.citizens.slot_count() {
            if let Some(cid) = self.citizens.id_at(index)
                && let Some(c) = self.citizens.get_mut(cid)
            {
                c.bonds.forget(dead);
            }
        }
    }

    /// Single people of `pool` that `person`'s citizen counts as friends.
    pub(super) fn friends_in(&self, person: PersonId, pool: &[PersonId]) -> Vec<PersonId> {
        let Some((_, c)) = self.citizens.iter().find(|(_, c)| c.person == Some(person)) else {
            return Vec::new();
        };
        c.bonds.friends().filter(|f| pool.contains(f)).collect()
    }
}

/// Sociable pairs lean friendly and hot-tempered ones cold.
fn lean_of(a: &Near, b: &Near) -> Lean {
    let sociable = (a.sociability + b.sociability) / 2 - 10;
    let temper = a.temper.max(b.temper) - 10;
    let friendly = (30 + 4 * sociable - 2 * temper).clamp(5, 80);
    let cold = (8 + 3 * temper - 2 * sociable).clamp(2, 40);
    let pair = u64::from(a.person.min(b.person)) << 32 | u64::from(a.person.max(b.person));
    let roll = Rng::mixed(pair ^ BOND_SALT).range_i32(0, 100);
    if roll < friendly {
        Lean::Friendly
    } else if roll < friendly + cold {
        Lean::Cold
    } else {
        Lean::Neutral
    }
}
