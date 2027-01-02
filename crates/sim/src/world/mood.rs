//! Thoughts, mood and stress.
//!
//! A thought is a short memory with a weight and a lifetime. Mood is the
//! sum of a citizen's thoughts, shifted by their temper. Stress builds
//! while mood is low and eases while it is high, slower to build in the
//! strong-willed. A strained citizen works slower, a frayed one sometimes
//! sulks and refuses work for a while, and at the top they have a tantrum
//! and smash the nearest piece of furniture.

use super::bonds::BOND_PERIOD;
use super::{CitizenId, Furniture, World, Worth, ZoneKind};
use crate::{Attribute, DAY_TICKS, Event, Facet, Folk, LifeStage, Pos, Rng, TraitEffect};

use super::needs::{Need, Stage};

const MOOD_SALT: u64 = 0x2d99_787a_6c3f_41b5;
/// Ticks between looks at each citizen's state.
const MOOD_PERIOD: u64 = 25;
/// Most thoughts a citizen keeps; the oldest go first.
pub(super) const MAX_THOUGHTS: usize = 12;
/// How far from a death a citizen sees it.
pub(super) const WITNESS_RANGE: i32 = 12;
/// How far a tantrum reaches for something to break.
const SMASH_RANGE: i32 = 6;
const SULK_TICKS: u16 = 150;
/// Chance a citizen who starts sulking steals as well.
const THEFT_CHANCE: f32 = 0.2;
/// Stress a look at a prisoner takes away: ten looks a day.
const CELL_CALM: u16 = 25;
const REFORM_SALT: u64 = 0xbb67_ae85_84ca_a73b;

/// Mood a good, a fine and an extravagant meal lift, for a basic one 0.
pub const GOOD_MEAL_MOOD: i32 = 1;
pub const FINE_MEAL_MOOD: i32 = 2;
pub const EXTRAVAGANT_MEAL_MOOD: i32 = 4;

/// The lift of a meal of `tier` (1 basic to 4 extravagant).
fn meal_mood(tier: u8) -> i32 {
    match tier {
        2 => GOOD_MEAL_MOOD,
        3 => FINE_MEAL_MOOD,
        4 => EXTRAVAGANT_MEAL_MOOD,
        _ => 0,
    }
}

/// Room value from which sleeping in one's own room feels fine.
pub const FINE_ROOM: u32 = 12;
/// Mood being in a fine place and in a grand one lift, for a day.
pub const FINE_PLACE_MOOD: i32 = 1;
pub const GRAND_PLACE_MOOD: i32 = 2;
/// Days from one such gladness to the next at the soonest.
pub const GLAD_EVERY_DAYS: u64 = 3;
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
    /// Ate a meal better than basic; the number is its tier, 2 to 4.
    AteMeal(u8),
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
    /// Made a named masterwork in a strange mood.
    Inspired,
    /// An inspiration passed for want of the material it asked.
    InspirationLost,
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
    /// Proud of wearing the First Star.
    RingPride,
    /// Wary of anyone who comes near while wearing the First Star.
    RingDistrust,
    /// Sure that everyone wants the First Star, after years of wearing it.
    RingParanoia,
    /// Misses the First Star; the number is how much, 1 to 5.
    RingLonging(i8),
    /// Dragged down by a curse.
    Cursed(super::CurseKind),
    /// Sickened by corruption.
    Corrupted,
    /// Body wasting from corruption.
    Wasting,
    /// Warmed by a spell.
    Warmed,
    /// Felt safe under a warding.
    Warded,
    /// Cheered by the magic they wear; the number is the lift.
    Cheered(i8),
    /// The dead friend lies in a coffin.
    FriendCoffined,
    /// The dead kin lies in a coffin.
    KinCoffined,
    /// Was in a fine place, or stood by something finely made.
    FinePlace,
    /// Was in a grand place or a finer one.
    GrandPlace,
    /// Glad of the jewellery they wear; the number is the lift.
    Adorned(i8),
    /// Woke beside a chest with things of their own in it.
    OwnThings,
    /// Took a small thing for their own.
    NewThing,
    /// Something of their own was stolen, or its chest burnt or smashed.
    LostThing,
    /// Read somebody's memoir or letter, and how much it moved them: more
    /// for who knew the writer.
    Moved(i8),
    /// Saw a stranger's body lying about.
    StrangersDead,
    /// Stood at the grave of somebody they mourn.
    VisitedGrave,
    /// Out in the frost without winter clothes; the number is how cold.
    Freezing(i8),
    /// Goes about in winter clothes on a hot day.
    TooWarm,
}

impl ThoughtKind {
    /// How much it lifts or drags mood while it lasts.
    pub fn weight(self) -> i32 {
        match self {
            ThoughtKind::AteFavorite => 3,
            ThoughtKind::AteStanding => -1,
            ThoughtKind::AteMeal(tier) => meal_mood(tier),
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
            ThoughtKind::FriendCoffined => -3,
            ThoughtKind::KinCoffined => -5,
            ThoughtKind::OwnThings => 1,
            ThoughtKind::NewThing => 2,
            ThoughtKind::LostThing => -3,
            ThoughtKind::Moved(n) => i32::from(n),
            ThoughtKind::FinePlace => FINE_PLACE_MOOD,
            ThoughtKind::GrandPlace => GRAND_PLACE_MOOD,
            ThoughtKind::NoOffice => -2,
            ThoughtKind::SoakedInRain
            | ThoughtKind::Cold
            | ThoughtKind::StrangersDead
            | ThoughtKind::TooWarm => -1,
            ThoughtKind::Freezing(n) => -i32::from(n),
            ThoughtKind::Prayed => 3,
            ThoughtKind::Cursed(k) => -k.mood(),
            ThoughtKind::Corrupted => -2,
            ThoughtKind::Wasting => -4,
            ThoughtKind::Warmed => 2,
            ThoughtKind::Warded => 3,
            ThoughtKind::Cheered(n) | ThoughtKind::Adorned(n) => i32::from(n),
            ThoughtKind::Forsaken => -2,
            ThoughtKind::DemandMet => 5,
            ThoughtKind::DemandFailed => -8,
            ThoughtKind::Inspired => 10,
            ThoughtKind::InspirationLost => -6,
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
            ThoughtKind::RingPride | ThoughtKind::VisitedGrave => 2,
            ThoughtKind::RingDistrust => -3,
            ThoughtKind::RingParanoia => -4,
            ThoughtKind::RingLonging(n) => -i32::from(n),
        }
    }

    /// Ticks the thought lasts once it is had.
    fn lifetime(self) -> u64 {
        match self {
            ThoughtKind::AteFavorite
            | ThoughtKind::AteMeal(_)
            | ThoughtKind::SleptInOwnRoom
            | ThoughtKind::SleptInFineRoom => 2 * DAY_TICKS,
            ThoughtKind::SleptInDormitory => DAY_TICKS,
            ThoughtKind::Freezing(_) => DAY_TICKS / 2,
            ThoughtKind::FinePlace | ThoughtKind::GrandPlace => DAY_TICKS,
            ThoughtKind::SleptOnGround => 2 * DAY_TICKS,
            ThoughtKind::SawDeath => 4 * DAY_TICKS,
            ThoughtKind::LostControl
            | ThoughtKind::TalkedWithFriend
            | ThoughtKind::StrangersDead => DAY_TICKS,
            ThoughtKind::VisitedGrave => 3 * DAY_TICKS,
            ThoughtKind::Prayed | ThoughtKind::Warmed | ThoughtKind::Warded => 2 * DAY_TICKS,
            ThoughtKind::Revelled
            | ThoughtKind::LostBook
            | ThoughtKind::Read(_)
            | ThoughtKind::HeardShow
            | ThoughtKind::HeardFineShow
            | ThoughtKind::HeardGreatShow => DAY_TICKS,
            ThoughtKind::HeardVisitors => 2 * DAY_TICKS,
            ThoughtKind::FriendDied | ThoughtKind::FriendBuried | ThoughtKind::FriendCoffined => {
                6 * DAY_TICKS
            }
            ThoughtKind::KinDied | ThoughtKind::KinBuried | ThoughtKind::KinCoffined => {
                10 * DAY_TICKS
            }
            ThoughtKind::OwnThings | ThoughtKind::NewThing => 2 * DAY_TICKS,
            ThoughtKind::LostThing | ThoughtKind::Moved(_) => 4 * DAY_TICKS,
            ThoughtKind::DemandMet => 4 * DAY_TICKS,
            ThoughtKind::DemandFailed => 6 * DAY_TICKS,
            ThoughtKind::Inspired => 8 * DAY_TICKS,
            ThoughtKind::InspirationLost => 4 * DAY_TICKS,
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
            ThoughtKind::AteMeal(2) => "ate a good meal",
            ThoughtKind::AteMeal(3) => "ate a fine meal",
            ThoughtKind::AteMeal(_) => "ate an extravagant meal",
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
            ThoughtKind::FriendCoffined => "mourning a friend, at peace with the coffin",
            ThoughtKind::KinCoffined => "mourning family, at peace with the coffin",
            ThoughtKind::FinePlace => "glad of a fine place",
            ThoughtKind::GrandPlace => "glad of a grand place",
            ThoughtKind::OwnThings => "glad of their own things",
            ThoughtKind::NewThing => "pleased with something new of their own",
            ThoughtKind::LostThing => "upset about their own things",
            ThoughtKind::VisitedGrave => "comforted by mourning at a grave",
            ThoughtKind::StrangersDead => "saddened by the dead lying about",
            ThoughtKind::Freezing(_) => "freezing without winter clothes",
            ThoughtKind::TooWarm => "too warm in winter clothes",
            ThoughtKind::Moved(_) => "moved by what somebody wrote of their life",
            ThoughtKind::NoOffice => "has no office for the post",
            ThoughtKind::SoakedInRain => "soaked by the rain",
            ThoughtKind::Cold => "cold in the snow",
            ThoughtKind::Prayed => "felt close to their god",
            ThoughtKind::Cursed(_) => "dragged down by a curse",
            ThoughtKind::Corrupted => "sickened by corruption",
            ThoughtKind::Wasting => "wasting from corruption",
            ThoughtKind::Warmed => "warmed by a spell",
            ThoughtKind::Warded => "felt safe under a warding",
            ThoughtKind::Cheered(_) => "cheered by what they wear",
            ThoughtKind::Adorned(_) => "glad of the jewellery they wear",
            ThoughtKind::Forsaken => "forsaken by their god",
            ThoughtKind::DemandMet => "pleased the colony met a demand",
            ThoughtKind::DemandFailed => "insulted that a demand went unmet",
            ThoughtKind::Inspired => "proud of a masterwork made in a fever of inspiration",
            ThoughtKind::InspirationLost => "bitter that an inspiration found no material",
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
            ThoughtKind::RingPride => "proud to wear the First Star",
            ThoughtKind::RingDistrust => "distrusts anyone near the First Star",
            ThoughtKind::RingParanoia => "sure everyone wants the First Star",
            ThoughtKind::RingLonging(_) => "longing for the First Star",
        }
    }
}

/// How many times as long the heavy grief lasts while the body lies
/// without a grave.
const UNBURIED_GRIEF: u64 = 2;

/// The heavy grief for kin or a friend.
fn heavy_grief(kin: bool) -> ThoughtKind {
    if kin {
        ThoughtKind::KinDied
    } else {
        ThoughtKind::FriendDied
    }
}

/// The grief once the dead have a grave.
fn light_grief(kin: bool, coffin: bool) -> ThoughtKind {
    match (kin, coffin) {
        (true, true) => ThoughtKind::KinCoffined,
        (true, false) => ThoughtKind::KinBuried,
        (false, true) => ThoughtKind::FriendCoffined,
        (false, false) => ThoughtKind::FriendBuried,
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
        self.think_until(kind, now + kind.lifetime());
    }

    fn think_until(&mut self, kind: ThoughtKind, until: u64) {
        if let Some(t) = self.thoughts.iter_mut().find(|t| t.kind == kind) {
            t.until = t.until.max(until);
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

    /// What is left of the lighter grief passes in half the time.
    pub(super) fn ease_by_visit(&mut self, kin: bool, now: u64) {
        let light = [true, false].map(|coffin| light_grief(kin, coffin));
        for t in &mut self.thoughts {
            if light.contains(&t.kind) {
                t.until = now + t.until.saturating_sub(now) / 2;
            }
        }
    }

    /// Swaps the meal thought for the one a meal of `tier` gives: a citizen
    /// holds one at a time.
    pub(super) fn set_meal(&mut self, tier: u8, now: u64) {
        self.thoughts
            .retain(|t| !matches!(t.kind, ThoughtKind::AteMeal(_)));
        self.think(ThoughtKind::AteMeal(tier), now);
    }

    /// Swaps the charm thought for the lift worn magic gives now, if any.
    fn set_cheer(&mut self, lift: u8, now: u64) {
        self.thoughts
            .retain(|t| !matches!(t.kind, ThoughtKind::Cheered(_)));
        if lift > 0 {
            self.think(ThoughtKind::Cheered(lift.min(i8::MAX as u8) as i8), now);
        }
    }

    /// Swaps the jewellery thought for the lift what they wear gives now.
    fn set_adorned(&mut self, lift: i8, now: u64) {
        self.thoughts
            .retain(|t| !matches!(t.kind, ThoughtKind::Adorned(_)));
        if lift > 0 {
            self.think(ThoughtKind::Adorned(lift), now);
        }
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
                w.min(0) * bad_scale / 100 + w.max(0)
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
    /// Warm clothes keep out the snow's cold.
    fn shrugs_off(&self, thought: ThoughtKind) -> bool {
        thought == ThoughtKind::Cold
            && (self.sets.winter_on || self.clad == crate::material::LEATHER)
    }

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
            self.feel_place(cid, now);
            self.ring_feelings(cid, now);
            self.strain(cid, now);
        }
    }

    fn think_from_events(&mut self) {
        let now = self.tick;
        let mut thoughts: Vec<(CitizenId, ThoughtKind)> = Vec::new();
        let mut mourners: Vec<(crate::PersonId, CitizenId, bool)> = Vec::new();
        let mut woke_at_home = Vec::new();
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
                        if self.zone_at(c.pos).is_some_and(|(_, z)| z.houses(citizen)) {
                            woke_at_home.push(citizen);
                        }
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
                        if let Some(d) = dead
                            && let Some(grief) = self.grief_for(id, d)
                        {
                            if self.remains.contains_key(&d) {
                                mourners.push((d, id, grief == ThoughtKind::KinDied));
                            } else {
                                thoughts.push((id, grief));
                            }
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
        for (dead, cid, kin) in mourners {
            let heavy = heavy_grief(kin);
            let r = self.remains.get_mut(&dead).expect("seen above");
            r.mourners.push((cid, kin));
            let until = r.died + UNBURIED_GRIEF * heavy.lifetime();
            if let Some(c) = self.citizens.get_mut(cid) {
                c.feelings.think_until(heavy, until);
            }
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
        for cid in woke_at_home {
            self.wake_among_things(cid);
        }
    }

    /// The heavy grief for `dead`, who has a grave now, gives way to the
    /// lighter one for what is left of its time. It stays while another
    /// they grieve for in the same way still lies unburied.
    pub(super) fn ease_grief(&mut self, dead: &super::Remains, coffin: bool) {
        let now = self.tick;
        for &(cid, kin) in &dead.mourners {
            let (heavy, light) = (heavy_grief(kin), light_grief(kin, coffin));
            let another = self.remains.values().any(|r| {
                r.mourners.contains(&(cid, kin)) && now < r.died + UNBURIED_GRIEF * heavy.lifetime()
            });
            let Some(c) = self.citizens.get_mut(cid).filter(|_| !another) else {
                continue;
            };
            let grieves = c.feelings.thoughts.iter().any(|t| t.kind == heavy);
            c.feelings.forget(heavy);
            let until = dead.died + light.lifetime();
            if grieves && until > now {
                c.feelings.think_until(light, until);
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
        let cold_ward = self.charm_power(cid, TraitEffect::ResistCold) > 0;
        let cheer = self.charm_power(cid, TraitEffect::Mood);
        let outside = self.citizens.get(cid).and_then(|c| {
            self.weather_thought(c.pos)
                .filter(|&k| !c.shrugs_off(k) && !(cold_ward && k == ThoughtKind::Cold))
        });
        let dressed = self.feel_the_cold(cid, cold_ward);
        let forsaken = self.forsaken_thought(cid, now);
        let officeless = self
            .post_of(cid)
            .is_some_and(|p| p.needs_office() && self.office_of(cid).is_none())
            .then_some(ThoughtKind::NoOffice);
        let regard = self.folk_regard_of(cid);
        let adorned = self.jewel_joy(cid);
        let strange_dead = self.by_strange_dead(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.set_folk_regard(regard, now);
        c.feelings.set_cheer(cheer, now);
        c.feelings.set_adorned(adorned, now);
        let all = [outside, dressed, forsaken, officeless];
        for kind in all.into_iter().flatten() {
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
        if let Some(curse) = c.curse.filter(|k| k.kind.mood() > 0) {
            c.feelings.think(ThoughtKind::Cursed(curse.kind), now);
        }
        if c.corruption >= super::WASTING_AT {
            c.feelings.think(ThoughtKind::Wasting, now);
        } else if c.corruption >= super::CORRUPTED_AT {
            c.feelings.think(ThoughtKind::Corrupted, now);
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
        // So light that it crowds out nothing else.
        if strange_dead && c.feelings.thoughts.len() < MAX_THOUGHTS {
            c.feelings.think(ThoughtKind::StrangersDead, now);
        }
    }

    /// Gladness of a beautiful place, on one day in [`GLAD_EVERY_DAYS`]
    /// of each citizen's own. It never crowds out another thought.
    pub(super) fn feel_place(&mut self, cid: CitizenId, now: u64) {
        if !(now / DAY_TICKS + u64::from(cid.index())).is_multiple_of(GLAD_EVERY_DAYS)
            || self.asleep(cid)
        {
            return;
        }
        let c = self.citizens.get(cid).expect("live");
        let thoughts = &c.feelings.thoughts;
        let glad = |t: &Thought| matches!(t.kind, ThoughtKind::FinePlace | ThoughtKind::GrandPlace);
        if thoughts.len() >= MAX_THOUGHTS || thoughts.iter().any(glad) {
            return;
        }
        let kind = match self.place_worth(c.pos, cid) {
            Worth::Plain => return,
            Worth::Fine => ThoughtKind::FinePlace,
            Worth::Grand | Worth::Splendid => ThoughtKind::GrandPlace,
        };
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.think(kind, now);
    }

    /// How fine the place at `p` is to `cid`: the room there, or else the
    /// statues and engravings close by. One's own bedroom is thought of on
    /// waking, and a cell or a pasture is no sight.
    fn place_worth(&self, p: Pos, cid: CitizenId) -> Worth {
        match self.zone_at(p) {
            Some((_, z)) if matches!(z.kind, ZoneKind::Jail | ZoneKind::Pasture) => Worth::Plain,
            Some((_, z)) if z.houses(cid) => Worth::Plain,
            Some((_, z)) => Worth::of(self.room_value(z)),
            None => Worth::of(self.beauty_near(p)),
        }
    }

    /// Builds or eases stress, and acts on how high it is.
    fn strain(&mut self, cid: CitizenId, now: u64) {
        let relief = 2 * u16::from(self.charm_power(cid, TraitEffect::StrainRelief));
        let reformed = self.reformed(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        let score = c.feelings.mood_score(c.mind.facet(Facet::Temper));
        let will = c.mind.attribute(Attribute::Will);
        let ring_stress = c.ring_mark.stress();
        let f = &mut c.feelings;
        f.sulk = f.sulk.saturating_sub(MOOD_PERIOD as u16);
        // A cell is where tempers cool: no theft or tantrum from inside.
        if c.jail.is_some() {
            f.stress = f.stress.saturating_sub(CELL_CALM + relief);
            f.sulk = 0;
            return;
        }
        if score <= -4 {
            let hard = ((-score - 3) * 6).max(1) as u32;
            let scaled = (hard * (100 - 3 * (will - 10)).clamp(40, 160) as u32 / 100).max(1);
            f.stress = (f.stress + scaled as u16).min(STRESS_MAX);
        } else if score >= 1 {
            f.stress = f.stress.saturating_sub(8);
        } else {
            f.stress = f.stress.saturating_sub(2);
        }
        f.stress = f.stress.saturating_sub(relief);
        f.stress = (f.stress + ring_stress).min(STRESS_MAX);
        // Nobody breaks down at a grave; what is left comes out later.
        if c.mourns.is_some() {
            f.stress = f.stress.min(STRESS_MAX - 1);
            return;
        }
        let mut rng = Rng::mixed(now ^ MOOD_SALT ^ u64::from(cid.index()).rotate_left(23));
        if f.stress >= STRESS_MAX {
            f.stress = AFTER_TANTRUM;
            f.sulk = 0;
            self.tantrum(cid, now);
        } else if f.frayed() && f.sulk == 0 && rng.chance(0.25) {
            f.sulk = SULK_TICKS;
            self.abandon(cid);
            let slip = if reformed {
                super::justice::REFORM_SLIP
            } else {
                1.0
            };
            if rng.chance(THEFT_CHANCE * slip) {
                self.steal(cid);
            }
        }
    }

    /// The citizen smashes the nearest piece of furniture in reach, which
    /// leaves the order to build it again, but never a coffin. Without one,
    /// the nearest box or barrel in a store; the store still wants one there.
    pub(super) fn tantrum(&mut self, cid: CitizenId, now: u64) {
        self.abandon(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        c.feelings.think(ThoughtKind::LostControl, now);
        let at = c.pos;
        let near =
            |p: &Pos| p.z == at.z && (p.x - at.x).abs().max((p.y - at.y).abs()) <= SMASH_RANGE;
        let far = |p: &Pos| ((p.x - at.x).abs() + (p.y - at.y).abs(), *p);
        let target = self
            .furniture
            .iter()
            .filter(|(p, f)| {
                near(p)
                    && !matches!(
                        f,
                        Furniture::Workshop(_)
                            | Furniture::Annex
                            | Furniture::Well
                            | Furniture::Coffin
                    )
            })
            .min_by_key(|(p, _)| far(p))
            .map(|(&p, &f)| (p, f));
        if let Some((p, f)) = target {
            self.chest_wrecked(p);
            self.drop_furniture(p);
            self.add_site(p, super::Piece::Furniture(f));
        } else if let Some(p) = {
            let bins = self.store_bins.keys().copied();
            bins.filter(near).min_by_key(far)
        } {
            self.break_bin(p);
        } else if !self.reformed(cid)
            || Rng::mixed(now ^ REFORM_SALT ^ u64::from(cid.index()).rotate_left(23))
                .chance(super::justice::REFORM_SLIP)
        {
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
        let base = if stress >= FRAYED_AT {
            140
        } else if stress >= STRAINED_AT {
            120
        } else {
            100
        };
        base * self.curse_percent(cid) / 100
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
        (HalfElf, Men | Elf) | (Men | Elf, HalfElf) => 1,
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

#[cfg(test)]
mod tests {
    use super::super::testkit::{self, Z};
    use super::*;
    use crate::{ItemKind, Mind, material};

    const ALL: [ThoughtKind; 21] = [
        ThoughtKind::AteFavorite,
        ThoughtKind::SleptInOwnRoom,
        ThoughtKind::SleptInDormitory,
        ThoughtKind::SleptOnGround,
        ThoughtKind::Hungry,
        ThoughtKind::Starving,
        ThoughtKind::Thirsty,
        ThoughtKind::Parched,
        ThoughtKind::Tired,
        ThoughtKind::Exhausted,
        ThoughtKind::Hurt,
        ThoughtKind::SawDeath,
        ThoughtKind::LostControl,
        ThoughtKind::TalkedWithFriend,
        ThoughtKind::RivalNearby,
        ThoughtKind::FriendDied,
        ThoughtKind::KinDied,
        ThoughtKind::SoakedInRain,
        ThoughtKind::Cold,
        ThoughtKind::Freezing(3),
        ThoughtKind::TooWarm,
    ];

    fn feelings(kinds: &[ThoughtKind]) -> Feelings {
        let mut f = Feelings::default();
        for &k in kinds {
            f.think(k, 0);
        }
        f
    }

    #[test]
    fn every_weight_is_exact() {
        let weights = [
            3, 3, 1, -3, -2, -6, -2, -6, -2, -6, -3, -5, -2, 2, -2, -8, -12, -1, -1, -3, -1,
        ];
        for (k, w) in ALL.into_iter().zip(weights) {
            assert_eq!(k.weight(), w, "{k:?}");
        }
    }

    #[test]
    fn every_lifetime_is_exact() {
        let day = DAY_TICKS;
        let lives = [
            2 * day,
            2 * day,
            day,
            2 * day,
            50,
            50,
            50,
            50,
            50,
            50,
            50,
            4 * day,
            day,
            day,
            2 * BOND_PERIOD,
            6 * day,
            10 * day,
            50,
            50,
            day / 2,
            50,
        ];
        for (k, l) in ALL.into_iter().zip(lives) {
            assert_eq!(k.lifetime(), l, "{k:?}");
        }
    }

    #[test]
    fn every_thought_has_its_words() {
        let words = [
            "enjoyed a favorite meal",
            "slept well in their own room",
            "slept in a bed",
            "slept on the bare ground",
            "hungry",
            "starving",
            "thirsty",
            "dying of thirst",
            "tired",
            "worn out",
            "in pain",
            "saw someone die",
            "ashamed of losing control",
            "enjoyed talking with a friend",
            "annoyed by a rival close by",
            "mourning a friend",
            "mourning family",
            "soaked by the rain",
            "cold in the snow",
            "freezing without winter clothes",
            "too warm in winter clothes",
        ];
        for (k, w) in ALL.into_iter().zip(words) {
            assert_eq!(k.words(), w);
        }
        assert_eq!(Mood::Happy.words(), "happy");
        assert_eq!(Mood::Content.words(), "content");
        assert_eq!(Mood::Unhappy.words(), "unhappy");
        assert_eq!(Mood::Miserable.words(), "miserable");
        assert_eq!(Mood::CloseToBreaking.words(), "close to breaking");
    }

    #[test]
    fn thinking_again_renews_instead_of_repeating() {
        let mut f = Feelings::default();
        f.think(ThoughtKind::Hungry, 7);
        f.think(ThoughtKind::Tired, 8);
        f.think(ThoughtKind::Hungry, 20);
        assert_eq!(f.thoughts.len(), 2);
        assert_eq!(f.thoughts[0].until, 70);
        assert_eq!(f.thoughts[1].until, 58);
    }

    #[test]
    fn the_oldest_thought_goes_when_full() {
        let mut f = Feelings::default();
        for k in &ALL[..13] {
            f.think(*k, 0);
        }
        assert_eq!(f.thoughts.len(), MAX_THOUGHTS);
        assert_eq!(f.thoughts[0].kind, ThoughtKind::SleptInOwnRoom);
        assert_eq!(f.thoughts[11].kind, ALL[12]);
    }

    #[test]
    fn forgetting_drops_only_that_kind() {
        let mut f = feelings(&[ThoughtKind::Hungry, ThoughtKind::Tired, ThoughtKind::Hurt]);
        f.forget(ThoughtKind::Tired);
        let kinds: Vec<_> = f.thoughts.iter().map(|t| t.kind).collect();
        assert_eq!(kinds, [ThoughtKind::Hungry, ThoughtKind::Hurt]);
    }

    #[test]
    fn temper_scales_only_the_bad() {
        let kin = feelings(&[ThoughtKind::KinDied]);
        assert_eq!(kin.mood_score(10), -12);
        assert_eq!(kin.mood_score(20), -15);
        assert_eq!(kin.mood_score(0), -8);
        assert_eq!(kin.mood_score(1), -8);
        let good = feelings(&[ThoughtKind::AteFavorite, ThoughtKind::TalkedWithFriend]);
        assert_eq!(good.mood_score(20), 5);
        assert_eq!(good.mood_score(0), 5);
        let mixed = feelings(&[ThoughtKind::Starving, ThoughtKind::AteFavorite]);
        assert_eq!(mixed.mood_score(20), -4);
        assert_eq!(Feelings::default().mood_score(3), 0);
    }

    #[test]
    fn the_heaviest_thoughts_come_first() {
        let f = feelings(&[
            ThoughtKind::Hungry,
            ThoughtKind::KinDied,
            ThoughtKind::TalkedWithFriend,
            ThoughtKind::SleptOnGround,
        ]);
        assert_eq!(
            f.top_thoughts(2),
            [ThoughtKind::KinDied, ThoughtKind::SleptOnGround]
        );
        assert_eq!(f.top_thoughts(9).len(), 4);
    }

    /// Crimes of one miserable citizen over many looks, each starting
    /// `stress` strained.
    fn crimes_of(stress: u16, reformed: bool) -> usize {
        let mut w = crate::world::testkit::hall();
        let a = crate::world::testkit::citizen(&mut w, 10, 10);
        crate::world::testkit::citizen(&mut w, 11, 10);
        let store = crate::Pos::new(10, 12, crate::world::testkit::Z);
        w.submit(crate::Command::AddGoods {
            at: store,
            material: crate::material::WOOD,
            amount: 5000,
        });
        w.submit(crate::Command::SetStockpile {
            area: crate::Area::new(store, store),
            on: true,
        });
        w.apply_pending();
        if reformed {
            w.reform_for_tests(a);
        }
        for look in 0..2000 {
            let c = w.citizens.get_mut(a).unwrap();
            c.feelings.stress = stress;
            c.feelings.sulk = 0;
            w.strain(a, look * MOOD_PERIOD);
            let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
            for id in ids {
                w.citizens.get_mut(id).unwrap().body = Default::default();
            }
        }
        w.next_crime as usize
    }

    #[test]
    fn the_reformed_steal_and_strike_far_less() {
        for stress in [FRAYED_AT + 10, STRESS_MAX] {
            let (before, after) = (crimes_of(stress, false), crimes_of(stress, true));
            assert!(after > 0, "some still come back");
            assert!(after * 3 < before, "{stress}: {after} of {before}");
        }
    }

    #[test]
    fn stress_only_falls_in_a_cell_and_nothing_is_done_there() {
        let mut w = crate::world::testkit::hall();
        let a = crate::world::testkit::citizen(&mut w, 10, 10);
        crate::world::testkit::citizen(&mut w, 11, 10);
        let c = w.citizens.get_mut(a).unwrap();
        c.jail = Some(crate::Jail {
            cell: c.pos,
            until: 99_999,
            crime: 0,
        });
        c.feelings.stress = STRESS_MAX;
        c.feelings.sulk = 100;
        for look in 0..50u16 {
            let c = w.citizens.get_mut(a).unwrap();
            for kind in [ThoughtKind::Jailed, ThoughtKind::KinDied] {
                c.feelings.think(kind, u64::from(look));
            }
            w.strain(a, u64::from(look) * MOOD_PERIOD);
            let f = &w.citizens.get(a).unwrap().feelings;
            assert_eq!(f.stress, STRESS_MAX.saturating_sub((look + 1) * CELL_CALM));
            assert_eq!(f.sulk, 0);
        }
        assert_eq!(w.next_crime, 0);
    }

    #[test]
    fn strain_and_fray_start_at_their_marks() {
        let at = |stress| Feelings {
            stress,
            ..Feelings::default()
        };
        assert!(!at(STRAINED_AT - 1).strained());
        assert!(at(STRAINED_AT).strained());
        assert!(!at(STRAINED_AT - 1).frayed());
        assert!(!at(FRAYED_AT - 1).frayed());
        assert!(at(FRAYED_AT).frayed());
        assert!(at(FRAYED_AT).strained());
    }

    fn mood_with(kinds: &[ThoughtKind], stress: u16) -> Mood {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        let c = w.citizens.get_mut(id).unwrap();
        c.mind = Mind::plain();
        c.feelings = feelings(kinds);
        c.feelings.stress = stress;
        c.mood()
    }

    #[test]
    fn mood_moves_at_four_zero_and_minus_five() {
        use ThoughtKind::*;
        assert_eq!(mood_with(&[AteFavorite, SleptInDormitory], 0), Mood::Happy);
        assert_eq!(mood_with(&[AteFavorite], 0), Mood::Content);
        assert_eq!(mood_with(&[], 0), Mood::Content);
        assert_eq!(mood_with(&[Cold], 0), Mood::Unhappy);
        assert_eq!(mood_with(&[Hungry, Hurt], 0), Mood::Unhappy);
        assert_eq!(mood_with(&[Starving], 0), Mood::Miserable);
        assert_eq!(mood_with(&[AteFavorite], FRAYED_AT), Mood::CloseToBreaking);
        assert_eq!(mood_with(&[AteFavorite], FRAYED_AT - 1), Mood::Content);
    }

    #[test]
    fn thought_words_name_the_three_heaviest() {
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 0, 0);
        let c = w.citizens.get_mut(id).unwrap();
        c.feelings = feelings(&[
            ThoughtKind::Cold,
            ThoughtKind::KinDied,
            ThoughtKind::Hungry,
            ThoughtKind::Hurt,
        ]);
        let words = w.citizens.get(id).unwrap().thought_words();
        assert_eq!(words, ["mourning family", "in pain", "hungry"]);
    }

    fn thoughts_of(w: &World, id: CitizenId) -> Vec<ThoughtKind> {
        w.citizens
            .get(id)
            .unwrap()
            .feelings
            .thoughts
            .iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn a_favorite_meal_and_a_sleep_become_thoughts() {
        let mut w = testkit::hall();
        let a = testkit::citizen(&mut w, 0, 0);
        let b = testkit::citizen(&mut w, 1, 0);
        w.tick = 40;
        w.events.push(Event::Relished {
            citizen: a,
            material: 0,
        });
        w.events.push(Event::NeedMet {
            citizen: b,
            need: Need::Sleep,
        });
        w.events.push(Event::NeedMet {
            citizen: a,
            need: Need::Hunger,
        });
        w.think_from_events();
        assert_eq!(thoughts_of(&w, a), [ThoughtKind::AteFavorite]);
        assert_eq!(thoughts_of(&w, b), [ThoughtKind::SleptOnGround]);
        let until = w.citizens.get(a).unwrap().feelings.thoughts[0].until;
        assert_eq!(until, 40 + 2 * DAY_TICKS);
    }

    #[test]
    fn sleeping_on_the_ground_clears_the_good_night() {
        let mut w = testkit::hall();
        let a = testkit::citizen(&mut w, 0, 0);
        w.citizens
            .get_mut(a)
            .unwrap()
            .feelings
            .think(ThoughtKind::SleptInOwnRoom, 0);
        w.events.push(Event::NeedMet {
            citizen: a,
            need: Need::Sleep,
        });
        w.think_from_events();
        assert_eq!(thoughts_of(&w, a), [ThoughtKind::SleptOnGround]);
    }

    fn put_bed(w: &mut World, at: Pos, owner: Option<CitizenId>) {
        w.furniture.insert(at, Furniture::Bed);
        let kind = match owner {
            Some(_) => crate::ZoneKind::Bedroom,
            None => crate::ZoneKind::Dormitory,
        };
        w.zones.insert(super::super::rooms::Zone {
            kind,
            area: crate::Area::new(at, at),
            owner,
            locked: false,
            shared: Vec::new(),
            filter: None,
            priority: 0,
            guild: None,
        });
    }

    #[test]
    fn where_one_slept_decides_the_thought() {
        let mut w = testkit::hall();
        let a = testkit::citizen(&mut w, 0, 0);
        let b = testkit::citizen(&mut w, 1, 0);
        let c = testkit::citizen(&mut w, 2, 0);
        let bare = Pos::new(3, 0, Z);
        put_bed(&mut w, Pos::new(0, 0, Z), Some(a));
        put_bed(&mut w, Pos::new(1, 0, Z), Some(a));
        put_bed(&mut w, Pos::new(2, 0, Z), None);
        assert_eq!(
            w.sleep_thought(a, Pos::new(0, 0, Z)),
            ThoughtKind::SleptInOwnRoom
        );
        assert_eq!(
            w.sleep_thought(b, Pos::new(1, 0, Z)),
            ThoughtKind::SleptInDormitory
        );
        assert_eq!(
            w.sleep_thought(c, Pos::new(2, 0, Z)),
            ThoughtKind::SleptInDormitory
        );
        assert_eq!(w.sleep_thought(a, bare), ThoughtKind::SleptOnGround);
    }

    fn death_at(w: &mut World, who: CitizenId, x: i32, y: i32, z: i32) {
        w.events.push(Event::CitizenDied {
            citizen: who,
            at: Pos::new(x, y, z),
            cause: crate::Death::OldAge,
        });
    }

    #[test]
    fn a_death_is_seen_within_twelve_tiles_on_the_same_level() {
        let mut w = testkit::hall();
        let dead = testkit::citizen(&mut w, 20, 4);
        let near_x = testkit::citizen(&mut w, 32, 4);
        let far_x = testkit::citizen(&mut w, 33, 4);
        let near_x_back = testkit::citizen(&mut w, 8, 4);
        let far_x_back = testkit::citizen(&mut w, 7, 4);
        let above = w.add_citizen(Pos::new(21, 4, Z + 1), None);
        death_at(&mut w, dead, 20, 4, Z);
        w.think_from_events();
        let saw = |id| thoughts_of(&w, id) == [ThoughtKind::SawDeath];
        assert!(saw(near_x));
        assert!(!saw(far_x));
        assert!(saw(near_x_back));
        assert!(!saw(far_x_back));
        assert!(!saw(above));
        assert!(thoughts_of(&w, dead).is_empty());
    }

    #[test]
    fn a_death_is_seen_twelve_tiles_up_or_down_the_map() {
        let mut w = testkit::hall();
        let dead = testkit::citizen(&mut w, 20, 2);
        let near = testkit::citizen(&mut w, 20, 14);
        let far = testkit::citizen(&mut w, 21, 15);
        death_at(&mut w, dead, 20, 2, Z);
        w.think_from_events();
        assert_eq!(thoughts_of(&w, near), [ThoughtKind::SawDeath]);
        assert!(thoughts_of(&w, far).is_empty());
    }

    #[test]
    fn a_death_is_seen_twelve_tiles_back_up_the_map() {
        let mut w = testkit::hall();
        let dead = testkit::citizen(&mut w, 20, 14);
        let near = testkit::citizen(&mut w, 20, 2);
        let far = testkit::citizen(&mut w, 20, 1);
        death_at(&mut w, dead, 20, 14, Z);
        w.think_from_events();
        assert_eq!(thoughts_of(&w, near), [ThoughtKind::SawDeath]);
        assert!(thoughts_of(&w, far).is_empty());
    }

    #[test]
    fn kin_and_friends_grieve_by_name() {
        let mut w = testkit::hall();
        let folk = testkit::folk(&mut w, 12);
        let dead_person = folk[0].1;
        let kin = folk
            .iter()
            .skip(1)
            .find(|(_, p)| w.people.direct_kin(*p, dead_person));
        let stranger = folk
            .iter()
            .skip(1)
            .find(|(_, p)| !w.people.direct_kin(*p, dead_person))
            .unwrap();
        let (dead, _) = folk[0];
        w.mourned.push((dead, dead_person));
        let friend = stranger.0;
        w.citizens
            .get_mut(friend)
            .unwrap()
            .bonds
            .shift(dead_person, crate::FRIEND_AT);
        let other = folk
            .iter()
            .skip(1)
            .find(|(c, p)| *c != friend && !w.people.direct_kin(*p, dead_person));
        death_at(&mut w, dead, 0, 0, Z);
        w.think_from_events();
        assert_eq!(thoughts_of(&w, friend), [ThoughtKind::FriendDied]);
        if let Some((c, _)) = kin {
            assert_eq!(thoughts_of(&w, *c), [ThoughtKind::KinDied]);
        }
        if let Some((c, _)) = other {
            assert_eq!(thoughts_of(&w, *c), [ThoughtKind::SawDeath]);
        }
        assert!(w.mourned.is_empty());
    }

    #[test]
    fn a_mourned_entry_of_someone_else_does_not_grieve() {
        let mut w = testkit::hall();
        let folk = testkit::folk(&mut w, 3);
        let (dead, dead_person) = folk[0];
        let (other, other_person) = folk[1];
        let (watcher, _) = folk[2];
        w.mourned.push((other, other_person));
        w.citizens
            .get_mut(watcher)
            .unwrap()
            .bonds
            .shift(other_person, crate::FRIEND_AT);
        let _ = dead_person;
        death_at(&mut w, dead, 0, 0, Z);
        w.think_from_events();
        assert_eq!(thoughts_of(&w, watcher), [ThoughtKind::SawDeath]);
    }

    #[test]
    fn needs_become_thoughts_every_mood_period() {
        let mut w = testkit::hall();
        let a = testkit::citizen(&mut w, 0, 0);
        let c = w.citizens.get_mut(a).unwrap();
        c.mind = Mind::plain();
        let critical = Need::Hunger.def().critical;
        c.needs.set(Need::Hunger, critical);
        for tick in [10, 12, 36 + 1] {
            w.tick = tick;
            w.update_mood();
            assert!(thoughts_of(&w, a).is_empty(), "tick {tick}");
        }
        w.tick = 11;
        w.update_mood();
        assert_eq!(thoughts_of(&w, a), [ThoughtKind::Starving]);
        assert_eq!(w.citizens.get(a).unwrap().feelings.stress, 18);
        w.citizens.get_mut(a).unwrap().feelings = Feelings::default();
        w.tick = 36;
        w.update_mood();
        assert_eq!(thoughts_of(&w, a), [ThoughtKind::Starving]);
    }

    #[test]
    fn babies_are_left_alone() {
        let mut w = testkit::hall();
        let folk = testkit::folk(&mut w, 1);
        let (a, p) = folk[0];
        w.people.year = w.people.get(p).born;
        assert_eq!(w.stage_of(a), LifeStage::Baby);
        let critical = Need::Hunger.def().critical;
        w.citizens
            .get_mut(a)
            .unwrap()
            .needs
            .set(Need::Hunger, critical);
        w.tick = 11;
        w.update_mood();
        assert!(thoughts_of(&w, a).is_empty());
    }

    #[test]
    fn friends_are_looked_at_every_fifty_ticks() {
        let mut w = testkit::hall();
        let folk = testkit::folk(&mut w, 8);
        for tick in [28, 30, 80] {
            w.tick = tick;
            w.update_mood();
        }
        let any = |w: &World| {
            folk.iter()
                .any(|(c, _)| !w.citizens.get(*c).unwrap().bonds.list.is_empty())
        };
        assert!(!any(&w));
        w.tick = 29;
        w.update_mood();
        assert!(any(&w));
    }

    const GOLDEN_SULKS: u64 = 7_186_839_777_708_072;

    fn feeler(w: &mut World, x: i32, y: i32, mind: Mind) -> CitizenId {
        let id = testkit::citizen(w, x, y);
        w.citizens.get_mut(id).unwrap().mind = mind;
        id
    }

    #[test]
    fn urgent_needs_are_the_milder_thought_and_critical_the_worse() {
        let mut w = testkit::hall();
        let id = feeler(&mut w, 0, 0, Mind::plain());
        for (need, bad, worse) in [
            (Need::Hunger, ThoughtKind::Hungry, ThoughtKind::Starving),
            (Need::Thirst, ThoughtKind::Thirsty, ThoughtKind::Parched),
            (Need::Sleep, ThoughtKind::Tired, ThoughtKind::Exhausted),
        ] {
            let c = w.citizens.get_mut(id).unwrap();
            c.feelings = Feelings::default();
            c.needs.set(need, need.def().urgent);
            w.feel_state(id, 100);
            assert_eq!(thoughts_of(&w, id), [bad], "{need:?}");
            let c = w.citizens.get_mut(id).unwrap();
            c.feelings = Feelings::default();
            c.needs.set(need, need.def().critical);
            w.feel_state(id, 100);
            assert_eq!(thoughts_of(&w, id), [worse], "{need:?}");
            w.citizens.get_mut(id).unwrap().needs.set(need, 0);
        }
    }

    #[test]
    fn a_thought_is_gone_the_tick_it_fades() {
        let mut w = testkit::hall();
        let id = feeler(&mut w, 0, 0, Mind::plain());
        w.citizens
            .get_mut(id)
            .unwrap()
            .feelings
            .think(ThoughtKind::Hungry, 100);
        w.feel_state(id, 149);
        assert_eq!(thoughts_of(&w, id), [ThoughtKind::Hungry]);
        w.feel_state(id, 150);
        assert!(thoughts_of(&w, id).is_empty());
    }

    #[test]
    fn pain_is_felt_when_hurt_or_in_need_of_care_alone() {
        use super::super::body::{BodyPart, Wound};
        let mut w = testkit::hall();
        let id = feeler(&mut w, 0, 0, Mind::plain());
        w.feel_state(id, 100);
        assert!(thoughts_of(&w, id).is_empty());
        let body = &mut w.citizens.get_mut(id).unwrap().body;
        for (part, wound) in [
            (BodyPart::Arm, Wound::Break),
            (BodyPart::Arm, Wound::Burn),
            (BodyPart::Leg, Wound::Break),
            (BodyPart::Leg, Wound::Burn),
            (BodyPart::Torso, Wound::Break),
        ] {
            body.hurt_part(part, wound, 1);
        }
        assert!(body.hurt() && !body.needs_care());
        w.feel_state(id, 100);
        assert_eq!(thoughts_of(&w, id), [ThoughtKind::Hurt]);

        let id = feeler(&mut w, 1, 0, Mind::plain());
        let body = &mut w.citizens.get_mut(id).unwrap().body;
        body.hurt_part(BodyPart::Arm, Wound::Break, 2);
        assert!(!body.hurt() && body.needs_care());
        w.feel_state(id, 100);
        let kinds = thoughts_of(&w, id);
        let pain: Vec<_> = kinds
            .into_iter()
            .filter(|k| !matches!(k, ThoughtKind::FolkRegard(_)))
            .collect();
        assert_eq!(pain, [ThoughtKind::Hurt]);
    }

    fn stress_after(mind: Mind, kinds: &[ThoughtKind], start: u16) -> u16 {
        let mut w = testkit::hall();
        let id = feeler(&mut w, 0, 0, mind);
        let c = w.citizens.get_mut(id).unwrap();
        c.feelings = feelings(kinds);
        c.feelings.stress = start;
        w.strain(id, 1000);
        w.citizens.get(id).unwrap().feelings.stress
    }

    #[test]
    fn stress_builds_by_how_bad_and_how_weak_willed() {
        assert_eq!(stress_after(Mind::plain(), &[ThoughtKind::SawDeath], 0), 12);
        assert_eq!(stress_after(Mind::plain(), &[ThoughtKind::KinDied], 0), 54);
        assert_eq!(
            stress_after(Mind::default(), &[ThoughtKind::KinDied], 0),
            39
        );
        assert_eq!(
            stress_after(Mind::plain(), &[ThoughtKind::KinDied], 900),
            954
        );
        assert_eq!(
            stress_after(Mind::plain(), &[ThoughtKind::KinDied], 990),
            350
        );
    }

    #[test]
    fn stress_eases_by_eight_when_content_and_two_otherwise() {
        let good = [ThoughtKind::TalkedWithFriend];
        let fine: [ThoughtKind; 0] = [];
        let low = [ThoughtKind::Hurt];
        assert_eq!(stress_after(Mind::plain(), &good, 100), 92);
        assert_eq!(
            stress_after(Mind::plain(), &[ThoughtKind::SleptInDormitory], 100),
            92
        );
        assert_eq!(stress_after(Mind::plain(), &fine, 100), 98);
        assert_eq!(stress_after(Mind::plain(), &low, 100), 98);
        assert_eq!(stress_after(Mind::plain(), &fine, 1), 0);
    }

    #[test]
    fn a_frayed_citizen_sulks_on_a_fixed_pattern_of_ticks() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 5, 5);
        let id = feeler(&mut w, 0, 0, Mind::plain());
        let mut mask = 0u64;
        for k in 0..64u64 {
            let c = w.citizens.get_mut(id).unwrap();
            c.feelings = Feelings::default();
            c.feelings.stress = 800;
            w.strain(id, 25 * k + 3);
            let f = &w.citizens.get(id).unwrap().feelings;
            assert_eq!(f.stress, 798);
            if f.sulk > 0 {
                assert_eq!(f.sulk, 150);
                mask |= 1 << k;
            }
        }
        assert_eq!(mask, GOLDEN_SULKS);
    }

    #[test]
    fn a_sulking_citizen_does_not_start_another_sulk() {
        let mut w = testkit::hall();
        testkit::citizen(&mut w, 5, 5);
        let id = feeler(&mut w, 0, 0, Mind::plain());
        for k in 0..64u64 {
            let c = w.citizens.get_mut(id).unwrap();
            c.feelings.stress = 800;
            c.feelings.sulk = 100;
            w.strain(id, 25 * k + 3);
            assert_eq!(w.citizens.get(id).unwrap().feelings.sulk, 75);
        }
    }

    #[test]
    fn full_stress_breaks_something_and_drops_to_the_mark() {
        let mut w = testkit::hall();
        let id = feeler(&mut w, 10, 8, Mind::plain());
        w.furniture.insert(Pos::new(12, 8, Z), Furniture::Chair);
        let c = w.citizens.get_mut(id).unwrap();
        c.feelings = feelings(&[ThoughtKind::KinDied]);
        c.feelings.stress = 990;
        c.feelings.sulk = 40;
        w.strain(id, 1000);
        let f = &w.citizens.get(id).unwrap().feelings;
        assert_eq!((f.stress, f.sulk), (350, 0));
        assert!(
            f.thoughts
                .iter()
                .any(|t| t.kind == ThoughtKind::LostControl)
        );
        assert!(w.furniture.is_empty());
        assert!(matches!(
            w.events.last(),
            Some(Event::Tantrum {
                broke: Some(Furniture::Chair),
                ..
            })
        ));
    }

    #[test]
    fn a_tantrum_reaches_six_tiles_on_its_own_level() {
        let at = Pos::new(10, 8, Z);
        for (p, hit) in [
            (Pos::new(16, 8, Z), true),
            (Pos::new(4, 8, Z), true),
            (Pos::new(10, 14, Z), true),
            (Pos::new(10, 2, Z), true),
            (Pos::new(17, 8, Z), false),
            (Pos::new(3, 8, Z), false),
            (Pos::new(10, 15, Z), false),
            (Pos::new(10, 1, Z), false),
            (Pos::new(10, 8, Z + 1), false),
        ] {
            let mut w = testkit::hall();
            let id = feeler(&mut w, at.x, at.y, Mind::plain());
            w.furniture.insert(p, Furniture::Chair);
            w.tantrum(id, 100);
            assert_eq!(w.furniture.is_empty(), hit, "{p:?}");
            let broke = match w.events.last() {
                Some(Event::Tantrum { broke, .. }) => *broke,
                other => panic!("{other:?}"),
            };
            assert_eq!(broke.is_some(), hit, "{p:?}");
        }
    }

    #[test]
    fn a_tantrum_leaves_benches_wells_and_annexes_alone() {
        let mut w = testkit::hall();
        let id = feeler(&mut w, 10, 8, Mind::plain());
        w.furniture.insert(Pos::new(11, 8, Z), Furniture::Well);
        w.furniture.insert(Pos::new(12, 8, Z), Furniture::Annex);
        w.furniture.insert(Pos::new(13, 8, Z), Furniture::Table);
        w.tantrum(id, 100);
        assert!(w.furniture.contains_key(&Pos::new(11, 8, Z)));
        assert!(w.furniture.contains_key(&Pos::new(12, 8, Z)));
        assert!(!w.furniture.contains_key(&Pos::new(13, 8, Z)));
    }

    #[test]
    fn a_smashed_piece_is_ordered_again_and_goes_back_up() {
        let at = Pos::new(13, 8, Z);
        for (piece, kit) in [
            (Furniture::Chair, Some(ItemKind::Chair)),
            (Furniture::Bookcase, None),
        ] {
            let mut w = testkit::hall();
            let id = feeler(&mut w, 10, 8, Mind::plain());
            w.furniture.insert(at, piece);
            if let Some(kind) = kit {
                let item = w.make_item(at, kind, material::WOOD, 0, None);
                w.lift_item(item);
                w.placed.insert(at, item);
            }
            w.add_goods(Pos::new(8, 8, Z), material::WOOD, 20);
            w.tantrum(id, 100);
            assert!(!w.furniture.contains_key(&at), "{piece:?}");
            assert_eq!(w.sites[&at].piece, crate::world::Piece::Furniture(piece));
            for _ in 0..2000 {
                if w.furniture.contains_key(&at) {
                    break;
                }
                w.step();
            }
            assert_eq!(w.furniture.get(&at), Some(&piece));
            assert!(w.sites.is_empty());
            assert_eq!(w.placed.contains_key(&at), kit.is_some());
        }
    }

    #[test]
    fn a_tantrum_smashes_the_nearest_piece() {
        let at = (10, 8);
        let cases = [
            ([(12, 4), (9, 11), (7, 11)], (9, 11)),
            ([(12, 5), (7, 13), (11, 6)], (11, 6)),
            ([(10, 12), (11, 10), (12, 9)], (11, 10)),
        ];
        for (pieces, hit) in cases {
            let mut w = testkit::hall();
            let id = feeler(&mut w, at.0, at.1, Mind::plain());
            for (x, y) in pieces {
                w.furniture.insert(Pos::new(x, y, Z), Furniture::Chair);
            }
            w.tantrum(id, 100);
            assert!(!w.furniture.contains_key(&Pos::new(hit.0, hit.1, Z)));
            assert_eq!(w.furniture.len(), 2);
        }
    }

    #[test]
    fn a_worn_cold_ward_keeps_off_the_cold_of_snow_and_off_it_the_cold_returns() {
        use crate::world::charms::kit;
        let mut w = testkit::hall();
        w.world_map.climate = Some(super::super::weather::Climate {
            temperature: -100,
            rain: 100,
        });
        let (_, _, depth) = w.map.size();
        for z in Z + 1..depth {
            w.map.set(
                Pos::new(1, 0, z),
                crate::Tile::new(crate::material::STONE, crate::Shape::Open),
            );
        }
        w.tick = (0..100_000u64)
            .step_by(crate::DAY_TICKS as usize)
            .find(|&t| {
                w.tick = t;
                w.weather() == super::super::weather::Weather::Snow
            })
            .expect("a snowy day");
        let id = testkit::citizen(&mut w, 1, 0);
        let cold = |w: &mut World| {
            w.citizens.get_mut(id).unwrap().feelings = Feelings::default();
            w.feel_state(id, w.tick);
            let held = w.citizens.get(id).unwrap().feelings.top_thoughts(8);
            held.contains(&ThoughtKind::Cold)
        };
        assert!(cold(&mut w));
        let item = kit::wear(&mut w, id, TraitEffect::ResistCold, 1);
        assert!(!cold(&mut w));
        kit::take_off(&mut w, id, item);
        assert!(cold(&mut w));
    }

    #[test]
    fn a_worn_mood_trait_cheers_by_its_power_and_off_it_the_cheer_goes() {
        use crate::world::charms::kit;
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 3, 3);
        let score = |w: &mut World| {
            w.feel_state(id, w.tick);
            let c = w.citizens.get(id).unwrap();
            c.feelings.mood_score(c.mind.facet(Facet::Temper))
        };
        let base = score(&mut w);
        for power in 1..=4u8 {
            let item = kit::wear(&mut w, id, TraitEffect::Mood, power);
            assert_eq!(score(&mut w), base + i32::from(power));
            kit::take_off(&mut w, id, item);
            assert_eq!(score(&mut w), base, "off again");
        }
    }

    #[test]
    fn a_worn_strain_relief_eases_stress_by_twice_its_power_each_look() {
        use crate::world::charms::kit;
        let mut w = testkit::hall();
        let id = testkit::citizen(&mut w, 3, 3);
        let after = |w: &mut World| {
            w.citizens.get_mut(id).unwrap().feelings = Feelings {
                stress: 40,
                ..Feelings::default()
            };
            w.strain(id, 0);
            w.citizens.get(id).unwrap().feelings.stress
        };
        let plain = after(&mut w);
        assert!(plain > 0);
        let item = kit::wear(&mut w, id, TraitEffect::StrainRelief, 3);
        assert_eq!(after(&mut w), plain - 6);
        kit::take_off(&mut w, id, item);
        assert_eq!(after(&mut w), plain);
    }

    #[test]
    fn warm_clothes_shrug_off_the_cold_of_snow_but_not_other_weather() {
        let mut w = testkit::hall();
        w.world_map.climate = Some(super::super::weather::Climate {
            temperature: -100,
            rain: 100,
        });
        let (_, _, depth) = w.map.size();
        for z in Z + 1..depth {
            w.map.set(
                Pos::new(1, 0, z),
                crate::Tile::new(crate::material::STONE, crate::Shape::Open),
            );
        }
        w.tick = (0..100_000u64)
            .step_by(crate::DAY_TICKS as usize)
            .find(|&t| {
                w.tick = t;
                w.weather() == super::super::weather::Weather::Snow
            })
            .expect("a snowy day");
        let id = testkit::citizen(&mut w, 1, 0);
        for (clad, cold) in [
            (crate::material::CLOTH, true),
            (crate::material::LEATHER, false),
        ] {
            w.citizens.get_mut(id).unwrap().clad = clad;
            w.citizens.get_mut(id).unwrap().feelings = Feelings::default();
            w.feel_state(id, w.tick);
            let held = w.citizens.get(id).unwrap().feelings.top_thoughts(8);
            assert_eq!(held.contains(&ThoughtKind::Cold), cold, "{clad}");
            let freezing = ThoughtKind::Freezing(if cold { 3 } else { 1 });
            assert!(held.contains(&freezing), "{clad}");
        }
        let c = w.citizens.get(id).unwrap();
        assert!(!c.shrugs_off(ThoughtKind::Ragged));
        assert!(c.shrugs_off(ThoughtKind::Cold));
    }

    #[test]
    fn a_citizen_holds_one_meal_thought_and_the_latest_wins() {
        let mut f = feelings(&[ThoughtKind::Hungry]);
        let meals = |f: &Feelings| -> Vec<ThoughtKind> {
            f.thoughts
                .iter()
                .map(|t| t.kind)
                .filter(|k| matches!(k, ThoughtKind::AteMeal(_)))
                .collect()
        };
        f.set_meal(2, 100);
        f.set_meal(3, 200);
        assert_eq!(meals(&f), [ThoughtKind::AteMeal(3)]);
        f.set_meal(2, 300);
        assert_eq!(meals(&f), [ThoughtKind::AteMeal(2)]);
        let t = f
            .thoughts
            .iter()
            .find(|t| t.kind == ThoughtKind::AteMeal(2))
            .unwrap();
        assert_eq!(t.until, 300 + ThoughtKind::AteMeal(2).lifetime());
        assert!(
            f.thoughts.iter().any(|t| t.kind == ThoughtKind::Hungry),
            "other thoughts stay"
        );
        f.set_meal(2, 400);
        assert_eq!(meals(&f).len(), 1, "the same tier refreshes");
    }

    #[test]
    fn a_better_meal_lifts_the_mood_more() {
        let weights: Vec<_> = (1..=4).map(|t| ThoughtKind::AteMeal(t).weight()).collect();
        assert_eq!(weights, [0, 1, 2, 4]);
        assert_eq!(
            (GOOD_MEAL_MOOD, FINE_MEAL_MOOD, EXTRAVAGANT_MEAL_MOOD),
            (1, 2, 4)
        );
        let words: Vec<_> = (2..=4).map(|t| ThoughtKind::AteMeal(t).words()).collect();
        assert_eq!(
            words,
            [
                "ate a good meal",
                "ate a fine meal",
                "ate an extravagant meal"
            ]
        );
        assert_eq!(ThoughtKind::AteMeal(3).lifetime(), 2 * DAY_TICKS);
        let fine = feelings(&[ThoughtKind::AteMeal(3)]);
        assert_eq!(fine.mood_score(10), 2);
    }
}
