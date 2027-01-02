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
use crate::{Facet, LifeStage, PersonId, Pos, Rng, Tie};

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
        let chat = a.idle && b.idle && chat_roll(now, a.person, b.person);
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

    /// A chat with a friend cheers, and a rival met face to face grates; a
    /// rival glimpsed across a busy yard does not.
    fn bond_thoughts(&mut self, cid: CitizenId, other: PersonId, chat: bool) {
        let now = self.tick;
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        let score = c.bonds.score(other);
        if score <= RIVAL_AT && chat {
            c.feelings.think(ThoughtKind::RivalNearby, now);
        } else if score >= FRIEND_AT && chat {
            c.feelings.think(ThoughtKind::TalkedWithFriend, now);
        }
    }

    /// The thought a citizen has when `dead` dies, if they were close.
    pub(super) fn grief_for(&self, cid: CitizenId, dead: PersonId) -> Option<ThoughtKind> {
        let c = self.citizens.get(cid)?;
        let me = c.person?;
        let partner = self.lost_tie(me, dead) == Some(Tie::Partner);
        if partner || self.people.direct_kin(me, dead) {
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

/// One number for a pair, the same whichever way round.
fn pair_key(a: PersonId, b: PersonId) -> u64 {
    (u64::from(a.min(b)) << 32) + u64::from(a.max(b))
}

/// Whether a pair that has the time chats at `now`.
fn chat_roll(now: u64, a: PersonId, b: PersonId) -> bool {
    let mut rng = Rng::mixed(now ^ BOND_SALT ^ pair_key(a, b).rotate_left(11));
    rng.chance(0.3)
}

/// Out of 100, the odds a pair leans friendly and the odds it leans cold.
fn lean_odds(a: &Near, b: &Near) -> (i32, i32) {
    let sociable = (a.sociability + b.sociability) / 2 - 10;
    let temper = a.temper.max(b.temper) - 10;
    let friendly = (30 + 4 * sociable - 2 * temper).clamp(5, 80);
    let cold = (8 + 3 * temper - 2 * sociable).clamp(2, 40);
    (friendly, cold)
}

/// Where a roll of 0 to 99 lands among the odds.
fn lean_at(roll: i32, friendly: i32, cold: i32) -> Lean {
    if roll < friendly {
        Lean::Friendly
    } else if roll < friendly + cold {
        Lean::Cold
    } else {
        Lean::Neutral
    }
}

/// The pair's own roll, 0 to 99.
fn lean_roll(a: PersonId, b: PersonId) -> i32 {
    Rng::mixed(pair_key(a, b) ^ BOND_SALT).range_i32(0, 100)
}

/// Sociable pairs lean friendly and hot-tempered ones cold.
fn lean_of(a: &Near, b: &Near) -> Lean {
    let (friendly, cold) = lean_odds(a, b);
    lean_at(lean_roll(a.person, b.person), friendly, cold)
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{Mind, Need};

    #[test]
    fn friends_and_rivals_start_at_their_marks() {
        let b = |other, score| Bond { other, score };
        let bonds = Bonds {
            list: vec![
                b(1, FRIEND_AT),
                b(2, FRIEND_AT - 1),
                b(3, RIVAL_AT),
                b(4, RIVAL_AT + 1),
            ],
        };
        assert_eq!(bonds.friends().collect::<Vec<_>>(), [1]);
        assert_eq!(bonds.rivals().collect::<Vec<_>>(), [3]);
        assert_eq!(bonds.score(2), FRIEND_AT - 1);
        assert_eq!(bonds.score(9), 0);
    }

    fn near(person: PersonId, sociability: i32, temper: i32) -> Near {
        let mut w = testkit::hall();
        Near {
            cid: testkit::citizen(&mut w, 0, 0),
            person,
            pos: Pos::new(0, 0, Z),
            idle: true,
            sociability,
            temper,
        }
    }

    #[test]
    fn odds_follow_sociability_and_the_hotter_temper() {
        let odds = |sa, sb, ta, tb| lean_odds(&near(0, sa, ta), &near(1, sb, tb));
        assert_eq!(odds(10, 10, 10, 10), (30, 8));
        assert_eq!(odds(11, 10, 10, 10), (30, 8));
        assert_eq!(odds(12, 10, 10, 10), (34, 6));
        assert_eq!(odds(13, 10, 10, 10), (34, 6));
        assert_eq!(odds(14, 16, 10, 10), (50, 2));
        assert_eq!(odds(20, 20, 10, 10), (70, 2));
        assert_eq!(odds(1, 1, 10, 10), (5, 26));
        assert_eq!(odds(10, 10, 15, 3), (20, 23));
        assert_eq!(odds(10, 10, 3, 15), (20, 23));
        assert_eq!(odds(10, 10, 20, 1), (10, 38));
        assert_eq!(odds(10, 10, 1, 1), (48, 2));
        assert_eq!(odds(20, 20, 1, 1), (80, 2));
        assert_eq!(odds(1, 1, 20, 20), (5, 40));
        assert_eq!(odds(20, 20, 20, 20), (50, 18));
        assert_eq!(odds(14, 14, 14, 14), (38, 12));
        assert_eq!(odds(18, 6, 6, 12), (34, 10));
    }

    #[test]
    fn rolls_land_on_the_right_lean() {
        assert!(lean_at(0, 5, 2) == Lean::Friendly);
        assert!(lean_at(4, 5, 2) == Lean::Friendly);
        assert!(lean_at(5, 5, 2) == Lean::Cold);
        assert!(lean_at(6, 5, 2) == Lean::Cold);
        assert!(lean_at(7, 5, 2) == Lean::Neutral);
        assert!(lean_at(99, 5, 2) == Lean::Neutral);
    }

    #[test]
    fn a_pair_has_one_key_whichever_way_round() {
        assert_eq!(pair_key(3, 9), pair_key(9, 3));
        assert_eq!(pair_key(3, 9), (3 << 32) + 9);
        assert_ne!(pair_key(3, 9), pair_key(3, 10));
        assert_ne!(pair_key(3, 9), pair_key(4, 9));
    }

    const GOLDEN_ROLLS: [i32; 7] = [88, 88, 89, 55, 78, 34, 5];
    const GOLDEN_CHATS: [bool; 40] = [
        false, false, true, false, false, false, false, true, false, true, false, false, false,
        false, false, false, true, true, true, false, true, true, false, false, true, true, false,
        false, false, false, false, true, true, false, false, true, false, false, false, false,
    ];

    #[test]
    fn pair_rolls_are_fixed() {
        let rolls: Vec<i32> = [
            (0, 1),
            (1, 0),
            (2, 5),
            (3, 100),
            (40, 41),
            (7, 8),
            (9, 70000),
        ]
        .iter()
        .map(|&(a, b)| lean_roll(a, b))
        .collect();
        assert_eq!(rolls, GOLDEN_ROLLS);
        let chats: Vec<bool> = (0..40)
            .map(|i| chat_roll(i * 7919, (i % 5) as PersonId, (i % 3 + 5) as PersonId))
            .collect();
        assert_eq!(chats, GOLDEN_CHATS);
    }

    fn plain_folk(w: &mut World, at: &[(i32, i32, i32, PersonId)]) -> Vec<CitizenId> {
        w.people = crate::Register::lineage(7, 6);
        at.iter()
            .map(|&(x, y, z, p)| {
                let id = w.add_citizen(Pos::new(x, y, z), Some(p));
                w.citizens.get_mut(id).unwrap().mind = Mind::plain();
                id
            })
            .collect()
    }

    fn lean_between(want: Lean) -> (PersonId, PersonId) {
        for a in 0..60 {
            for b in a + 1..60 {
                if lean_of(&near(a, 10, 10), &near(b, 10, 10)) == want {
                    return (a, b);
                }
            }
        }
        panic!("no such pair");
    }

    fn tick_where(chat: bool, a: PersonId, b: PersonId) -> u64 {
        (0..500).find(|&t| chat_roll(t, a, b) == chat).unwrap()
    }

    fn score(w: &World, id: CitizenId, other: PersonId) -> i16 {
        w.citizens.get(id).unwrap().bonds.score(other)
    }

    #[test]
    fn a_friendly_pair_in_range_grows_a_bond() {
        let (p, q) = lean_between(Lean::Friendly);
        for (dx, dy, near) in [
            (4, 0, true),
            (5, 0, false),
            (0, 4, true),
            (0, 5, false),
            (-4, 0, true),
            (0, -5, false),
        ] {
            let mut w = testkit::hall();
            let ids = plain_folk(&mut w, &[(10, 8, Z, p), (10 + dx, 8 + dy, Z, q)]);
            w.tick = tick_where(false, p, q);
            w.update_bonds();
            let got = (score(&w, ids[0], q), score(&w, ids[1], p));
            assert_eq!(got, if near { (1, 1) } else { (0, 0) }, "{dx} {dy}");
        }
    }

    #[test]
    fn a_pair_bonds_once_and_never_with_itself() {
        let (p, q) = lean_between(Lean::Friendly);
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
        w.tick = tick_where(false, p, q);
        w.update_bonds();
        for id in ids {
            assert_eq!(w.citizens.get(id).unwrap().bonds.list.len(), 1);
        }
    }

    #[test]
    fn levels_apart_do_not_bond() {
        let (p, q) = lean_between(Lean::Friendly);
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (10, 8, Z + 1, q)]);
        w.update_bonds();
        assert_eq!(score(&w, ids[0], q), 0);
    }

    #[test]
    fn cold_pairs_drift_apart_and_neutral_ones_stay_clear() {
        let (p, q) = lean_between(Lean::Cold);
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
        w.tick = tick_where(false, p, q);
        w.update_bonds();
        assert_eq!(score(&w, ids[0], q), -1);
        let (p, q) = lean_between(Lean::Neutral);
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
        w.tick = tick_where(false, p, q);
        w.update_bonds();
        assert!(w.citizens.get(ids[0]).unwrap().bonds.list.is_empty());
        assert!(w.citizens.get(ids[1]).unwrap().bonds.list.is_empty());
    }

    #[test]
    fn idle_pairs_chat_and_busy_ones_do_not() {
        for (lean, plain, chatty) in [
            (Lean::Friendly, 1, 1 + CHAT_STEP),
            (Lean::Cold, -1, -1 - CHAT_STEP),
            (Lean::Neutral, 0, 1),
        ] {
            let (p, q) = lean_between(lean);
            let tick = tick_where(true, p, q);
            for (a_busy, b_busy) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut w = testkit::hall();
                let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
                w.citizens.get_mut(ids[0]).unwrap().feelings.sulk = a_busy as u16;
                w.citizens.get_mut(ids[1]).unwrap().feelings.sulk = b_busy as u16;
                w.tick = tick;
                w.update_bonds();
                let want = if a_busy || b_busy { plain } else { chatty };
                assert_eq!(score(&w, ids[0], q), want);
                assert_eq!(score(&w, ids[1], p), want);
            }
        }
    }

    #[test]
    fn babies_sleepers_and_the_unregistered_do_not_bond() {
        let (p, q) = lean_between(Lean::Friendly);
        let tick = tick_where(false, p, q);
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
        let loner = testkit::citizen(&mut w, 12, 8);
        w.tick = tick;
        w.citizens.get_mut(ids[1]).unwrap().errand = Some(crate::world::Errand {
            need: Need::Sleep,
            at: Pos::new(11, 8, Z),
        });
        w.update_bonds();
        assert_eq!(score(&w, ids[0], q), 0);
        assert!(w.citizens.get(loner).unwrap().bonds.list.is_empty());

        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, p), (11, 8, Z, q)]);
        w.tick = tick;
        w.people.year = w.people.get(q).born;
        assert_eq!(w.stage_of(ids[1]), LifeStage::Baby);
        w.update_bonds();
        assert_eq!(score(&w, ids[0], q), 0);
    }

    #[test]
    fn rivals_grate_and_friends_cheer_only_while_chatting() {
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, 0)]);
        let id = ids[0];
        let thoughts = |w: &World| {
            let t: Vec<_> = w
                .citizens
                .get(id)
                .unwrap()
                .feelings
                .thoughts
                .iter()
                .map(|t| t.kind)
                .collect();
            t
        };
        let set = |w: &mut World, score: i16| {
            let c = w.citizens.get_mut(id).unwrap();
            c.bonds = Bonds::default();
            c.bonds.shift(5, score);
            c.feelings = Default::default();
        };
        for (score, chat, want) in [
            (RIVAL_AT, false, vec![]),
            (RIVAL_AT, true, vec![ThoughtKind::RivalNearby]),
            (RIVAL_AT + 1, true, vec![]),
            (FRIEND_AT, true, vec![ThoughtKind::TalkedWithFriend]),
            (FRIEND_AT, false, vec![]),
            (FRIEND_AT - 1, true, vec![]),
        ] {
            set(&mut w, score);
            w.bond_thoughts(id, 5, chat);
            assert_eq!(thoughts(&w), want, "{score} {chat}");
        }
    }

    #[test]
    fn grief_goes_to_kin_then_friends() {
        let mut w = testkit::hall();
        let reg = crate::Register::lineage(7, 6);
        let everyone = 0..reg.len() as PersonId;
        let kin_of = |me: PersonId| everyone.clone().find(|&p| p != me && reg.direct_kin(me, p));
        let me = everyone.clone().find(|&p| kin_of(p).is_some()).unwrap();
        let kin = kin_of(me).unwrap();
        let other = everyone
            .clone()
            .find(|&p| p != me && !reg.direct_kin(me, p))
            .unwrap();
        let ids = plain_folk(&mut w, &[(10, 8, Z, me)]);
        let id = ids[0];
        assert_eq!(w.grief_for(id, kin), Some(ThoughtKind::KinDied));
        assert_eq!(w.grief_for(id, other), None);
        let c = w.citizens.get_mut(id).unwrap();
        c.bonds.shift(other, FRIEND_AT - 1);
        assert_eq!(w.grief_for(id, other), None);
        let c = w.citizens.get_mut(id).unwrap();
        c.bonds.shift(other, 1);
        assert_eq!(w.grief_for(id, other), Some(ThoughtKind::FriendDied));
        let loner = testkit::citizen(&mut w, 12, 8);
        assert_eq!(w.grief_for(loner, kin), None);
    }

    #[test]
    fn the_dead_are_forgotten_by_everyone() {
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, 0), (11, 8, Z, 1), (12, 8, Z, 2)]);
        for id in &ids {
            let c = w.citizens.get_mut(*id).unwrap();
            c.bonds.shift(7, 5);
            c.bonds.shift(8, 5);
        }
        w.forget_dead(7);
        for id in ids {
            let bonds = &w.citizens.get(id).unwrap().bonds;
            assert_eq!((bonds.score(7), bonds.score(8)), (0, 5));
        }
    }

    #[test]
    fn friends_in_the_pool_are_named_for_the_right_person() {
        let mut w = testkit::hall();
        let ids = plain_folk(&mut w, &[(10, 8, Z, 0), (11, 8, Z, 1)]);
        let me = w.citizens.get_mut(ids[0]).unwrap();
        me.bonds.shift(20, FRIEND_AT);
        me.bonds.shift(21, FRIEND_AT - 1);
        me.bonds.shift(22, FRIEND_AT);
        assert_eq!(w.friends_in(0, &[20, 21]), [20]);
        assert!(w.friends_in(1, &[20, 21]).is_empty());
        assert!(w.friends_in(9, &[20, 21]).is_empty());
    }

    fn full_of(scores: [i16; MAX_BONDS]) -> Bonds {
        Bonds {
            list: scores
                .iter()
                .enumerate()
                .map(|(i, &score)| Bond {
                    other: i as PersonId + 1,
                    score,
                })
                .collect(),
        }
    }

    #[test]
    fn a_full_list_only_gives_way_to_a_bond_at_a_scratch() {
        for (weakest, takes) in [(1, true), (-1, true), (2, false), (-3, false)] {
            let mut b = full_of([9, 12, weakest, 20, -15, 30]);
            b.shift(99, 5);
            assert_eq!(b.score(99), if takes { 5 } else { 0 }, "{weakest}");
            assert_eq!(b.list.len(), MAX_BONDS);
            assert_eq!(b.score(3), if takes { 0 } else { weakest });
        }
    }

    #[test]
    fn scores_stop_at_forty_either_way() {
        let mut b = Bonds::default();
        b.shift(1, 30);
        b.shift(1, 30);
        assert_eq!(b.score(1), 40);
        b.shift(2, -30);
        b.shift(2, -30);
        assert_eq!(b.score(2), -40);
    }
}
