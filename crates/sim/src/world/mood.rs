//! Thoughts, mood and stress.
//!
//! A thought is a short memory with a weight and a lifetime. Mood is the
//! sum of a citizen's thoughts, shifted by their temper. Stress builds
//! while mood is low and eases while it is high, slower to build in the
//! strong-willed. A strained citizen works slower, a frayed one sometimes
//! sulks and refuses work for a while, and at the top they have a tantrum
//! and smash the nearest piece of furniture.

use super::bonds::BOND_PERIOD;
use super::{CitizenId, Furniture, World};
use crate::{Attribute, DAY_TICKS, Event, Facet, Folk, LifeStage, Pos, Rng};

use super::needs::{Need, Stage};

const MOOD_SALT: u64 = 0x2d99_787a_6c3f_41b5;
/// Ticks between looks at each citizen's state.
const MOOD_PERIOD: u64 = 25;
/// Most thoughts a citizen keeps; the oldest go first.
const MAX_THOUGHTS: usize = 12;
/// How far from a death a citizen sees it.
pub(super) const WITNESS_RANGE: i32 = 12;
/// How far a tantrum reaches for something to break.
const SMASH_RANGE: i32 = 6;
const SULK_TICKS: u16 = 150;
/// Chance a citizen who starts sulking steals as well.
const THEFT_CHANCE: f32 = 0.2;

/// Room value from which sleeping in one's own room feels fine.
pub const FINE_ROOM: u32 = 12;
pub const STRESS_MAX: u16 = 1_000;
/// From here on work goes slower.
pub const STRAINED_AT: u16 = 400;
/// From here on a citizen may sulk.
pub const FRAYED_AT: u16 = 700;
/// Where stress stands after a tantrum.
const AFTER_TANTRUM: u16 = 350;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ThoughtKind {
    AteFavorite,
    /// Ate with seats in the colony but none free.
    AteStanding,
    SleptInOwnRoom,
    SleptInDormitory,
    SleptOnGround,
    /// Slept in an own room worth a good deal (smoothed, engraved, furnished).
    SleptInFineRoom,
    /// Goes about in clothes worn to nothing.
    Ragged,
    Hungry,
    Starving,
    Thirsty,
    Parched,
    Tired,
    Exhausted,
    Hurt,
    SawDeath,
    LostControl,
    TalkedWithFriend,
    RivalNearby,
    FriendDied,
    KinDied,
    SoakedInRain,
    Cold,
    Prayed,
    Forsaken,
    DemandMet,
    DemandFailed,
    Revelled,
    /// Read in a library; the number is how good the library is.
    Read(i8),
    /// Wants a book and the colony has none to read.
    NothingToRead,
    /// A book they had read is lost.
    LostBook,
    HeardShow,
    HeardFineShow,
    HeardGreatShow,
    /// A visiting performer's show.
    HeardVisitors,
    /// Held in a cell.
    Jailed,
    /// The guild got its hall.
    GuildhallBuilt,
    /// The guild asked for a hall and the colony let it lapse.
    GuildSlighted,
    /// The dead friend has a grave.
    FriendBuried,
    /// The dead kin has a grave.
    KinBuried,
    /// Holds a post that wants an office and has none.
    NoOffice,
    /// How the mix of folk in the colony sits with them, -3 to 3.
    FolkRegard(i8),
}

impl ThoughtKind {
    /// How much it lifts or drags mood while it lasts.
    pub fn weight(self) -> i32 {
        match self {
            ThoughtKind::AteFavorite => 3,
            ThoughtKind::AteStanding => -1,
            ThoughtKind::SleptInOwnRoom => 3,
            ThoughtKind::SleptInFineRoom => 5,
            ThoughtKind::Ragged => -2,
            ThoughtKind::SleptInDormitory => 1,
            ThoughtKind::SleptOnGround => -3,
            ThoughtKind::Hungry | ThoughtKind::Thirsty | ThoughtKind::Tired => -2,
            ThoughtKind::Starving | ThoughtKind::Parched | ThoughtKind::Exhausted => -6,
            ThoughtKind::Hurt => -3,
            ThoughtKind::SawDeath => -5,
            ThoughtKind::LostControl => -2,
            ThoughtKind::TalkedWithFriend => 2,
            ThoughtKind::RivalNearby => -2,
            ThoughtKind::FriendDied => -8,
            ThoughtKind::KinDied => -12,
            ThoughtKind::FriendBuried => -4,
            ThoughtKind::KinBuried => -6,
            ThoughtKind::NoOffice => -2,
            ThoughtKind::SoakedInRain | ThoughtKind::Cold => -1,
            ThoughtKind::Prayed => 3,
            ThoughtKind::Forsaken => -2,
            ThoughtKind::DemandMet => 5,
            ThoughtKind::DemandFailed => -8,
            ThoughtKind::Revelled => 2,
            ThoughtKind::Read(n) => i32::from(n),
            ThoughtKind::NothingToRead => -1,
            ThoughtKind::LostBook => -2,
            ThoughtKind::HeardShow => 2,
            ThoughtKind::HeardFineShow => 4,
            ThoughtKind::HeardGreatShow => 7,
            ThoughtKind::HeardVisitors => 10,
            ThoughtKind::Jailed => -4,
            ThoughtKind::GuildhallBuilt => super::guilds::HALL_MET_MOOD,
            ThoughtKind::GuildSlighted => super::guilds::HALL_FAILED_MOOD,
            ThoughtKind::FolkRegard(n) => i32::from(n),
        }
    }

    /// Ticks the thought lasts once it is had.
    fn lifetime(self) -> u64 {
        match self {
            ThoughtKind::AteFavorite
            | ThoughtKind::SleptInOwnRoom
            | ThoughtKind::SleptInFineRoom => 2 * DAY_TICKS,
            ThoughtKind::SleptInDormitory => DAY_TICKS,
            ThoughtKind::SleptOnGround => 2 * DAY_TICKS,
            ThoughtKind::SawDeath => 4 * DAY_TICKS,
            ThoughtKind::LostControl | ThoughtKind::TalkedWithFriend => DAY_TICKS,
            ThoughtKind::Prayed => 2 * DAY_TICKS,
            ThoughtKind::Revelled
            | ThoughtKind::LostBook
            | ThoughtKind::Read(_)
            | ThoughtKind::HeardShow
            | ThoughtKind::HeardFineShow
            | ThoughtKind::HeardGreatShow => DAY_TICKS,
            ThoughtKind::HeardVisitors => 2 * DAY_TICKS,
            ThoughtKind::FriendDied | ThoughtKind::FriendBuried => 6 * DAY_TICKS,
            ThoughtKind::KinDied | ThoughtKind::KinBuried => 10 * DAY_TICKS,
            ThoughtKind::DemandMet => 4 * DAY_TICKS,
            ThoughtKind::DemandFailed => 6 * DAY_TICKS,
            ThoughtKind::GuildhallBuilt => 4 * DAY_TICKS,
            ThoughtKind::GuildSlighted => 6 * DAY_TICKS,
            ThoughtKind::RivalNearby => 2 * BOND_PERIOD,
            _ => 2 * MOOD_PERIOD,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            ThoughtKind::AteFavorite => "enjoyed a favorite meal",
            ThoughtKind::AteStanding => "ate without a table",
            ThoughtKind::SleptInOwnRoom => "slept well in their own room",
            ThoughtKind::SleptInDormitory => "slept in a bed",
            ThoughtKind::SleptInFineRoom => "slept in a fine room",
            ThoughtKind::Ragged => "ashamed of ragged clothes",
            ThoughtKind::SleptOnGround => "slept on the bare ground",
            ThoughtKind::Hungry => "hungry",
            ThoughtKind::Starving => "starving",
            ThoughtKind::Thirsty => "thirsty",
            ThoughtKind::Parched => "dying of thirst",
            ThoughtKind::Tired => "tired",
            ThoughtKind::Exhausted => "worn out",
            ThoughtKind::Hurt => "in pain",
            ThoughtKind::SawDeath => "saw someone die",
            ThoughtKind::LostControl => "ashamed of losing control",
            ThoughtKind::TalkedWithFriend => "enjoyed talking with a friend",
            ThoughtKind::RivalNearby => "annoyed by a rival close by",
            ThoughtKind::FriendDied => "mourning a friend",
            ThoughtKind::KinDied => "mourning family",
            ThoughtKind::FriendBuried => "mourning a friend, at peace with the grave",
            ThoughtKind::KinBuried => "mourning family, at peace with the grave",
            ThoughtKind::NoOffice => "has no office for the post",
            ThoughtKind::SoakedInRain => "soaked by the rain",
            ThoughtKind::Cold => "cold in the snow",
            ThoughtKind::Prayed => "felt close to their god",
            ThoughtKind::Forsaken => "forsaken by their god",
            ThoughtKind::DemandMet => "pleased the colony met a demand",
            ThoughtKind::DemandFailed => "insulted that a demand went unmet",
            ThoughtKind::Revelled => "had a night at the tavern",
            ThoughtKind::Read(_) => "enjoyed reading in the library",
            ThoughtKind::NothingToRead => "has nothing to read",
            ThoughtKind::LostBook => "grieving a lost book",
            ThoughtKind::HeardShow => "enjoyed a performance",
            ThoughtKind::HeardFineShow => "moved by a fine performance",
            ThoughtKind::HeardGreatShow => "thrilled by a great performance",
            ThoughtKind::HeardVisitors => "enchanted by visiting performers",
            ThoughtKind::Jailed => "locked in a cell",
            ThoughtKind::GuildhallBuilt => "proud of the new guildhall",
            ThoughtKind::GuildSlighted => "sore that the guild got no hall",
            ThoughtKind::FolkRegard(n) if n > 0 => "glad of the folk around them",
            ThoughtKind::FolkRegard(_) => "uneasy among other folk",
        }
    }
}

/// The grief thought for a death, the lighter one if there is a grave.
fn grief_with_grave(grief: ThoughtKind, buried: bool) -> ThoughtKind {
    match (grief, buried) {
        (ThoughtKind::KinDied, true) => ThoughtKind::KinBuried,
        (ThoughtKind::FriendDied, true) => ThoughtKind::FriendBuried,
        _ => grief,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Thought {
    pub kind: ThoughtKind,
    /// The tick it fades.
    pub until: u64,
}

/// How a citizen is doing, for the card and the hover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Happy,
    Content,
    Unhappy,
    Miserable,
    CloseToBreaking,
}

impl Mood {
    pub fn words(self) -> &'static str {
        match self {
            Mood::Happy => "happy",
            Mood::Content => "content",
            Mood::Unhappy => "unhappy",
            Mood::Miserable => "miserable",
            Mood::CloseToBreaking => "close to breaking",
        }
    }
}

/// What a citizen thinks and feels, kept on the citizen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Feelings {
    pub thoughts: Vec<Thought>,
    pub stress: u16,
    /// Ticks left of refusing work.
    pub sulk: u16,
}

impl Feelings {
    /// Has the thought, or gives it a new lifetime from `now`.
    pub(super) fn think(&mut self, kind: ThoughtKind, now: u64) {
        let until = now + kind.lifetime();
        if let Some(t) = self.thoughts.iter_mut().find(|t| t.kind == kind) {
            t.until = until;
            return;
        }
        if self.thoughts.len() >= MAX_THOUGHTS {
            self.thoughts.remove(0);
        }
        self.thoughts.push(Thought { kind, until });
    }

    fn forget(&mut self, kind: ThoughtKind) {
        self.thoughts.retain(|t| t.kind != kind);
    }

    /// Swaps the folk-regard thought for the current one, if any.
    fn set_folk_regard(&mut self, regard: i8, now: u64) {
        self.thoughts
            .retain(|t| !matches!(t.kind, ThoughtKind::FolkRegard(_)));
        if regard != 0 {
            self.think(ThoughtKind::FolkRegard(regard), now);
        }
    }

    /// The sum of thoughts. A quick temper makes the bad ones weigh more
    /// and a slow one less, 3% a point.
    pub fn mood_score(&self, temper: i32) -> i32 {
        let bad_scale = 100 + 3 * (temper - 10);
        self.thoughts
            .iter()
            .map(|t| {
                let w = t.kind.weight();
                if w < 0 { w * bad_scale / 100 } else { w }
            })
            .sum()
    }

    /// The thoughts that weigh most either way, biggest first.
    pub fn top_thoughts(&self, n: usize) -> Vec<ThoughtKind> {
        let mut all: Vec<&Thought> = self.thoughts.iter().collect();
        all.sort_by_key(|t| std::cmp::Reverse(t.kind.weight().abs()));
        all.into_iter().take(n).map(|t| t.kind).collect()
    }

    pub fn strained(&self) -> bool {
        self.stress >= STRAINED_AT
    }

    pub fn frayed(&self) -> bool {
        self.stress >= FRAYED_AT
    }
}

impl crate::Citizen {
    pub fn mood(&self) -> Mood {
        let score = self.feelings.mood_score(self.mind.facet(Facet::Temper));
        if self.feelings.frayed() {
            Mood::CloseToBreaking
        } else if score >= 4 {
            Mood::Happy
        } else if score >= 0 {
            Mood::Content
        } else if score >= -5 {
            Mood::Unhappy
        } else {
            Mood::Miserable
        }
    }

    /// Words for the three heaviest thoughts.
    pub fn thought_words(&self) -> Vec<&'static str> {
        self.feelings
            .top_thoughts(3)
            .into_iter()
            .map(ThoughtKind::words)
            .collect()
    }
}

impl World {
    /// Reads what happened this step into thoughts, and every so often
    /// looks at each citizen's state, their stress and their temper.
    pub(super) fn update_mood(&mut self) {
        self.think_from_events();
        if self.tick % BOND_PERIOD == 29 {
            self.update_bonds();
        }
        let now = self.tick;
        // Each citizen is looked at once a period, on a tick of their own,
        // so the work does not land on one tick.
        let first = (11 + MOOD_PERIOD - now % MOOD_PERIOD) % MOOD_PERIOD;
        for index in (first as usize..self.citizens.slot_count()).step_by(MOOD_PERIOD as usize) {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            if self.stage_of(cid) == LifeStage::Baby {
                continue;
            }
            self.feel_state(cid, now);
            self.strain(cid, now);
        }
    }

    fn think_from_events(&mut self) {
        let now = self.tick;
        let mut thoughts: Vec<(CitizenId, ThoughtKind)> = Vec::new();
        for e in &self.events {
            match *e {
                Event::Relished { citizen, .. } => {
                    thoughts.push((citizen, ThoughtKind::AteFavorite))
                }
                Event::NeedMet {
                    citizen,
                    need: Need::Sleep,
                } => {
                    if let Some(c) = self.citizens.get(citizen) {
                        thoughts.push((citizen, self.sleep_thought(citizen, c.pos)));
                    }
                }
                Event::CitizenDied { citizen, at, .. } => {
                    let dead = self.mourned.iter().find(|p| p.0 == citizen).map(|p| p.1);
                    for (id, c) in self.citizens.iter() {
                        if id == citizen {
                            continue;
                        }
                        let near = c.pos.z == at.z
                            && (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs()) <= WITNESS_RANGE;
                        if let Some(grief) = dead.and_then(|d| self.grief_for(id, d)) {
                            let buried = dead.is_some_and(|d| self.has_grave(d));
                            thoughts.push((id, grief_with_grave(grief, buried)));
                        } else if near {
                            thoughts.push((id, ThoughtKind::SawDeath));
                        }
                    }
                }
                _ => {}
            }
        }
        for (_, dead) in std::mem::take(&mut self.mourned) {
            self.forget_dead(dead);
        }
        for (cid, kind) in thoughts {
            if let Some(c) = self.citizens.get_mut(cid) {
                c.feelings.think(kind, now);
                if kind == ThoughtKind::SleptOnGround {
                    c.feelings.forget(ThoughtKind::SleptInOwnRoom);
                    c.feelings.forget(ThoughtKind::SleptInFineRoom);
                }
            }
        }
    }

    /// How a citizen who woke at `at` slept.
    fn sleep_thought(&self, cid: CitizenId, at: Pos) -> ThoughtKind {
        if !self.in_bed(at) {
            return ThoughtKind::SleptOnGround;
        }
        match self.zone_at(at) {
            Some((_, z)) if z.houses(cid) && self.room_value(z) >= FINE_ROOM => {
                ThoughtKind::SleptInFineRoom
            }
            Some((_, z)) if z.houses(cid) => ThoughtKind::SleptInOwnRoom,
            _ => ThoughtKind::SleptInDormitory,
        }
    }

    /// Hunger, thirst, tiredness and hurt, as thoughts that fade soon
    /// after the state ends.
    fn feel_state(&mut self, cid: CitizenId, now: u64) {
        let outside = self
            .citizens
            .get(cid)
            .and_then(|c| self.weather_thought(c.pos));
        let forsaken = self.forsaken_thought(cid, now);
        let officeless = self
            .post_of(cid)
            .is_some_and(|p| p.needs_office() && self.office_of(cid).is_none())
            .then_some(ThoughtKind::NoOffice);
        let regard = self.folk_regard_of(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.set_folk_regard(regard, now);
        for kind in outside.into_iter().chain(forsaken).chain(officeless) {
            c.feelings.think(kind, now);
        }
        let pairs = [
            (Need::Hunger, ThoughtKind::Hungry, ThoughtKind::Starving),
            (Need::Thirst, ThoughtKind::Thirsty, ThoughtKind::Parched),
            (Need::Sleep, ThoughtKind::Tired, ThoughtKind::Exhausted),
        ];
        for (need, bad, worse) in pairs {
            match c.needs.stage(need) {
                Stage::Critical => c.feelings.think(worse, now),
                Stage::Urgent => c.feelings.think(bad, now),
                _ => {}
            }
        }
        if c.body.hurt() || c.body.needs_care() {
            c.feelings.think(ThoughtKind::Hurt, now);
        }
        if c.jail.is_some() {
            c.feelings.think(ThoughtKind::Jailed, now);
        }
        if c.clothes == 0 {
            c.feelings.think(ThoughtKind::Ragged, now);
        }
        c.feelings.thoughts.retain(|t| t.until > now);
    }

    /// Builds or eases stress, and acts on how high it is.
    fn strain(&mut self, cid: CitizenId, now: u64) {
        let c = self.citizens.get_mut(cid).expect("live");
        let score = c.feelings.mood_score(c.mind.facet(Facet::Temper));
        let will = c.mind.attribute(Attribute::Will);
        let f = &mut c.feelings;
        f.sulk = f.sulk.saturating_sub(MOOD_PERIOD as u16);
        if score <= -4 {
            let hard = ((-score - 3) * 6).max(1) as u32;
            let scaled = (hard * (100 - 3 * (will - 10)).clamp(40, 160) as u32 / 100).max(1);
            f.stress = (f.stress + scaled as u16).min(STRESS_MAX);
        } else if score >= 1 {
            f.stress = f.stress.saturating_sub(8);
        } else {
            f.stress = f.stress.saturating_sub(2);
        }
        let mut rng = Rng::mixed(now ^ MOOD_SALT ^ u64::from(cid.index()).rotate_left(23));
        if f.stress >= STRESS_MAX {
            f.stress = AFTER_TANTRUM;
            f.sulk = 0;
            self.tantrum(cid, now);
        } else if f.frayed() && f.sulk == 0 && rng.chance(0.25) {
            f.sulk = SULK_TICKS;
            self.abandon(cid);
            if rng.chance(THEFT_CHANCE) {
                self.steal(cid);
            }
        }
    }

    /// The citizen smashes the nearest piece of furniture in reach.
    fn tantrum(&mut self, cid: CitizenId, now: u64) {
        self.abandon(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.think(ThoughtKind::LostControl, now);
        let at = c.pos;
        let target = self
            .furniture
            .iter()
            .filter(|(p, f)| {
                p.z == at.z
                    && (p.x - at.x).abs().max((p.y - at.y).abs()) <= SMASH_RANGE
                    && !matches!(
                        f,
                        Furniture::Workshop(_) | Furniture::Annex | Furniture::Well
                    )
            })
            .min_by_key(|(p, _)| ((p.x - at.x).abs() + (p.y - at.y).abs(), **p))
            .map(|(&p, &f)| (p, f));
        if let Some((p, _)) = target {
            self.drop_furniture(p);
        } else {
            self.strike_nearest(cid);
        }
        self.events.push(Event::Tantrum {
            citizen: cid,
            at,
            broke: target.map(|(_, f)| f),
        });
    }

    /// Percent of the usual time work takes: strain slows it.
    pub(super) fn strain_slowdown(&self, cid: CitizenId) -> u32 {
        let stress = self.citizens.get(cid).map_or(0, |c| c.feelings.stress);
        if stress >= FRAYED_AT {
            140
        } else if stress >= STRAINED_AT {
            120
        } else {
            100
        }
    }
}

/// How a folk feels living beside another, -3 to 3. Wildblood count as one
/// kin.
fn regard(me: Folk, other: Folk) -> i32 {
    use Folk::*;
    let wild = |f: Folk| matches!(f, StagWildblood | HareWildblood | BoarWildblood);
    if me == other || (wild(me) && wild(other)) {
        return if me == Men { 1 } else { 2 };
    }
    let (a, b) = if wild(me) {
        (Folk::StagWildblood, other)
    } else {
        (me, other)
    };
    match (a, if wild(b) { Folk::StagWildblood } else { b }) {
        (Elf, StagWildblood) | (StagWildblood, Elf) => 1,
        (Men, Orc) | (Orc, Men) | (Dwarf, Elf) | (Elf, Dwarf) | (Dwarf, Orc) | (Orc, Dwarf) => -1,
        (Men, Goblin) | (Goblin, Men) | (Goblin, StagWildblood) | (StagWildblood, Goblin) => -2,
        (Dwarf, Goblin)
        | (Goblin, Dwarf)
        | (Elf, Orc)
        | (Orc, Elf)
        | (Elf, Goblin)
        | (Goblin, Elf) => -3,
        _ => 0,
    }
}

impl World {
    pub(super) fn folk_of(&self, cid: CitizenId) -> Folk {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .map_or(Folk::Men, |p| self.people.get(p).folk)
    }

    /// The folk of the colony's citizens and how many of each, most first.
    pub fn folk_mix(&self) -> Vec<(Folk, usize)> {
        let mut mix: Vec<(Folk, usize)> = Vec::new();
        for (id, _) in self.citizens.iter() {
            let folk = self.folk_of(id);
            match mix.iter_mut().find(|m| m.0 == folk) {
                Some(m) => m.1 += 1,
                None => mix.push((folk, 1)),
            }
        }
        mix.sort_by_key(|&(f, n)| (std::cmp::Reverse(n), f as u8));
        mix
    }

    /// How the folk among the other citizens sit with this one, by share.
    /// A bad regard is dropped for someone nearby who shares their god.
    fn folk_regard_of(&self, cid: CitizenId) -> i8 {
        let me = self.citizens.get(cid).expect("live");
        let mine = self.folk_of(cid);
        let (mut total, mut others) = (0, 0);
        for (id, c) in self.citizens.iter() {
            if id == cid {
                continue;
            }
            others += 1;
            let r = regard(mine, self.folk_of(id));
            let near = c.pos.z == me.pos.z
                && (c.pos.x - me.pos.x).abs().max((c.pos.y - me.pos.y).abs()) <= WITNESS_RANGE;
            let same_god = me.faith.deity.is_some() && me.faith.deity == c.faith.deity;
            if r < 0 && near && same_god {
                continue;
            }
            total += r;
        }
        if others == 0 {
            return 0;
        }
        (total as f32 / others as f32).round().clamp(-3.0, 3.0) as i8
    }
}
