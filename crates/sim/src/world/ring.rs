//! The First Star as a thing in the colony. It is made of metal and cannot be
//! broken, burned, looted or traded: raiders and thieves pass it by (it
//! counts as in use) and nothing in the game removes it. A citizen can put
//! it on; while worn it lifts their best skill that is not yet at the top
//! and holds that labor on. Every day it is worn is counted, for the ring's
//! slow toll on the wearer. It reaches a colony only through play (see
//! `ring_world.rs`); [`World::place_first_star`] is the one way it is laid down.
//!
//! Wearing it takes a toll that grows with the days worn: pride, then a
//! refusal to let go, then paranoia, then a life bound to the ring. Off
//! the finger the toll eases slowly and only in part, and the longing
//! stays. A citizen who longs for the ring, or covets it, tries to take it
//! back when it lies free, and from the wearer's hand when it does not.

use super::justice::CrimeKind;
use super::mood::{STRESS_MAX, ThoughtKind};
use super::{CitizenId, Item, ItemId, ItemKind, Quality, World};
use crate::{DAYS_PER_YEAR, Facet, Happened, LifeStage, Rng, material};

/// Ticks between looks at who wants the ring.
pub(super) const RING_PERIOD: u64 = 100;
const WANT_SALT: u64 = 0x9e37_79b9_7f4a_7c15;
const WEEK_DAYS: u32 = 7;
const MONTH_DAYS: u32 = 28;
const YEAR_DAYS: u32 = DAYS_PER_YEAR as u32;
const DECADE_DAYS: u32 = 10 * YEAR_DAYS;
/// The deepest the toll goes.
const TOLL_MAX: u16 = 1_000;
/// How far from a lying ring a citizen who wants it will come for it.
const TAKE_RANGE: i32 = 12;
/// How close a thief must stand to the wearer.
const SNATCH_RANGE: i32 = 2;
/// How near someone must come to put a wearer on edge.
const CROWD_RANGE: i32 = 4;
/// Greed from which a citizen covets the ring unworn.
const COVET_GREED: i32 = 16;
/// Chance in a hundred, per look, that a citizen who longs for it moves.
const LONGING_PERCENT: u64 = 25;
const COVET_PERCENT: u64 = 4;
/// Chance in a hundred that a snatch succeeds, by how tight the grip is.
const SNATCH_FREE_PERCENT: u64 = 50;
const SNATCH_GRIPPED_PERCENT: u64 = 20;
const SNATCH_BOUND_PERCENT: u64 = 8;
/// Stress a wrenching leaves behind, past weeks and past months.
const WRENCH_STRESS: u16 = 300;

/// How long a citizen has worn the ring, in the words of doc 05.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WornStage {
    Days,
    Weeks,
    Months,
    Years,
    Decades,
}

impl WornStage {
    pub fn words(self) -> &'static str {
        match self {
            WornStage::Days => "days",
            WornStage::Weeks => "weeks",
            WornStage::Months => "months",
            WornStage::Years => "years",
            WornStage::Decades => "decades",
        }
    }

    /// What the ring does to a wearer this deep in.
    pub fn effect(self) -> &'static str {
        match self {
            WornStage::Days => "no hold yet",
            WornStage::Weeks => "proud and possessive",
            WornStage::Months => "refuses to take it off, distrusts all near",
            WornStage::Years => "paranoid, shuns friends, breaks if it is wrenched off",
            WornStage::Decades => "is the ring's now, and it keeps them alive",
        }
    }

    /// Toll added per day worn at this depth.
    fn daily_toll(self) -> u16 {
        match self {
            WornStage::Days => 0,
            WornStage::Weeks => 1,
            WornStage::Months => 3,
            WornStage::Years => 5,
            WornStage::Decades => 0,
        }
    }
}

/// What the ring has done to one citizen, kept on them for good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RingMark {
    /// Days they have worn it, over every time. Never goes down.
    pub days: u32,
    /// The decline now, 0 to 1000. Builds while worn, eases after.
    pub toll: u16,
    /// The deepest the toll has been. Part of it never heals.
    pub peak: u16,
}

impl RingMark {
    pub fn stage(self) -> WornStage {
        match self.days {
            d if d >= DECADE_DAYS => WornStage::Decades,
            d if d >= YEAR_DAYS => WornStage::Years,
            d if d >= MONTH_DAYS => WornStage::Months,
            d if d >= WEEK_DAYS => WornStage::Weeks,
            _ => WornStage::Days,
        }
    }

    /// They have worn it long enough to miss it.
    pub fn longs(self) -> bool {
        self.stage() >= WornStage::Weeks
    }

    /// Decades worn add half to the life that is left.
    pub fn keeps_alive(self) -> bool {
        self.stage() == WornStage::Decades
    }

    /// Stress added each mood look.
    pub(super) fn stress(self) -> u16 {
        self.toll / 250
    }

    /// The toll never eases below this: the deeper the fall, the more stays.
    fn scar(self) -> u16 {
        (u32::from(self.peak) * u32::from(self.peak) / (2 * u32::from(TOLL_MAX))) as u16
    }

    fn wear_day(&mut self) {
        self.days += 1;
        self.toll = (self.toll + self.stage().daily_toll()).min(TOLL_MAX);
        self.peak = self.peak.max(self.toll);
    }

    fn rest_day(&mut self, cheered: bool) {
        let eased = if cheered { 2 } else { 1 };
        self.toll = self
            .toll
            .saturating_sub(eased)
            .max(self.scar().min(self.toll));
    }
}

/// Why a citizen who does not wear the ring wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingWish {
    Longs,
    Covets,
}

/// Chance in a hundred that raiders who slay the wearer take the ring.
const RING_TAKEN_PERCENT: u64 = 50;
const RING_TAKEN_SALT: u64 = 0x5bd1_e995_2f6b_a3c7;

/// The ring's state in one colony.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FirstStar {
    /// The ring's item, once it is in the colony.
    pub item: Option<ItemId>,
    /// Who wears it.
    pub wearer: Option<CitizenId>,
    /// Days it has been worn, over every wearer.
    pub worn_days: u32,
}

impl World {
    pub fn first_star(&self) -> &FirstStar {
        &self.first_star
    }

    /// The ring lies free, for anyone to put on.
    pub fn ring_free(&self) -> bool {
        let FirstStar { item, wearer, .. } = self.first_star;
        wearer.is_none()
            && item
                .and_then(|i| self.items.get(i))
                .is_some_and(|i| i.carrier.is_none())
    }

    /// Lays the ring on `at`. A hook for tests and dev tools: the ring
    /// reaches a real colony through play. Does nothing when the colony
    /// has it already.
    pub fn place_first_star(&mut self, at: crate::Pos) -> Option<ItemId> {
        if self.first_star.item.is_some() || !self.map.walkable(at) {
            return None;
        }
        let item = self.items.insert(Item {
            kind: ItemKind::Ring,
            material: material::IRON_BAR,
            quality: Quality::Masterwork,
            brew: 0,
            maker: None,
            book: None,
            magic: None,
            artifact: None,
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.first_star.item = Some(item);
        Some(item)
    }

    /// The citizen takes the ring from where it lies and puts it on. Their
    /// best skill short of the top is lifted and its labor held on.
    pub(super) fn put_on_ring(&mut self, cid: CitizenId) {
        let Some(item) = self.first_star.item else {
            return;
        };
        if !self.ring_free() || !self.citizens.contains(cid) {
            return;
        }
        self.lift_item(item);
        self.first_star.wearer = Some(cid);
        let c = self.citizens.get_mut(cid).expect("checked");
        let labor = c.skills.best_unmaxed();
        c.skills.set_ring_labor(labor);
        let (person, labors) = (c.person, c.labors);
        self.set_labors(cid, labors);
        if let Some(person) = person {
            self.chronicle(Happened::RingWorn { person });
            if self.is_keeper(cid) {
                self.people.note_keeper(person);
            }
        }
    }

    /// The wearer's own choice to set it down. After weeks they will not.
    pub(super) fn give_up_ring(&mut self, cid: CitizenId) {
        if self.ring_grips(cid) {
            return;
        }
        self.take_off_ring(cid);
    }

    /// The ring is wrenched off a wearer who will not let go. Weeks of
    /// wear shake them; years of it break them.
    pub(super) fn force_off_ring(&mut self, cid: CitizenId) {
        if self.first_star.wearer != Some(cid) {
            return;
        }
        let stage = self.citizens.get(cid).map(|c| c.ring_mark.stage());
        self.take_off_ring(cid);
        let Some(c) = self.citizens.get_mut(cid) else {
            return;
        };
        // Stress never rises in a cell.
        match stage.filter(|_| c.jail.is_none()) {
            Some(s) if s >= WornStage::Years => c.feelings.stress = STRESS_MAX,
            Some(s) if s >= WornStage::Months => {
                c.feelings.stress = (c.feelings.stress + WRENCH_STRESS).min(STRESS_MAX);
            }
            _ => {}
        }
    }

    /// The wearer holds on to it: weeks worn and the ring has a hold.
    pub fn ring_grips(&self, cid: CitizenId) -> bool {
        self.first_star.wearer == Some(cid)
            && self.citizens.get(cid).is_some_and(|c| {
                c.skills.ring_labor().is_some() && c.ring_mark.stage() >= WornStage::Months
            })
    }

    /// The wearer takes it off and it lies where they stand.
    pub(super) fn take_off_ring(&mut self, cid: CitizenId) {
        let Some(item) = self.first_star.item else {
            return;
        };
        if self.first_star.wearer != Some(cid) {
            return;
        }
        self.first_star.wearer = None;
        let c = self.citizens.get_mut(cid).expect("wearer is live");
        c.skills.set_ring_labor(None);
        let (person, at) = (c.person, c.pos);
        self.place_item(item, at);
        if let Some(person) = person {
            self.chronicle(Happened::RingRemoved { person });
        }
    }

    /// A citizen about to leave the map or die drops the ring first.
    pub(super) fn drop_ring(&mut self, cid: CitizenId) {
        self.take_off_ring(cid);
        self.drop_charms(cid);
        self.drop_jewels(cid);
    }

    /// The raiders who slew the wearer may take the ring off the body:
    /// it was dropped where they fell, and leaves the colony with them.
    pub(super) fn raiders_take_ring(
        &mut self,
        person: Option<crate::PersonId>,
        by: super::RaiderId,
    ) {
        let mut rng = crate::Rng::mixed(self.tick ^ RING_TAKEN_SALT);
        if rng.next_u64() % 100 >= RING_TAKEN_PERCENT
            || self.raiders.get(by).is_none_or(|r| r.loot.is_some())
        {
            return;
        }
        self.ring_into_loot(by);
        if let Some(person) = person {
            self.chronicle(Happened::RingTaken { person });
        }
    }

    /// Whether the ring holds `labor` for `cid`.
    pub(super) fn ring_holds(&self, cid: CitizenId, labor: crate::Labors) -> bool {
        self.citizens
            .get(cid)
            .is_some_and(|c| c.skills.ring_labor() == Some(labor))
    }

    /// `labors` with the labor the ring holds put back on.
    pub(super) fn with_ring_labor(&self, cid: CitizenId, labors: crate::Labors) -> crate::Labors {
        match self.citizens.get(cid).and_then(|c| c.skills.ring_labor()) {
            Some(held) => labors.with(held),
            None => labors,
        }
    }

    /// One more day worn. The wearer sinks a little; everyone else the
    /// ring once held eases, slowly, and faster when they are cheerful.
    pub(super) fn count_ring_day(&mut self) {
        let wearer = self.first_star.wearer;
        if wearer.is_some() {
            self.first_star.worn_days += 1;
        }
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(id).expect("live");
            if wearer == Some(id) {
                let master = c.person.is_some_and(|p| self.people.is_master_wizard(p));
                if c.skills.ring_labor().is_some() && !master {
                    c.ring_mark.wear_day();
                }
            } else if c.ring_mark.toll > 0 {
                let cheered = c.feelings.mood_score(c.mind.facet(Facet::Temper)) >= 1;
                c.ring_mark.rest_day(cheered);
            }
        }
    }

    /// Why `cid` wants the ring, if they do and do not wear it.
    pub fn ring_wish(&self, cid: CitizenId) -> Option<RingWish> {
        let c = self.citizens.get(cid)?;
        if self.first_star.item.is_none() || self.first_star.wearer == Some(cid) {
            return None;
        }
        if c.ring_mark.longs() {
            Some(RingWish::Longs)
        } else if c.mind.facet(Facet::Greed) >= COVET_GREED && c.skills.best_unmaxed().is_some() {
            Some(RingWish::Covets)
        } else {
            None
        }
    }

    /// Feelings the ring gives `cid` this look: pride, wariness and
    /// paranoia in the wearer, longing in one who wore it.
    pub(super) fn ring_feelings(&mut self, cid: CitizenId, now: u64) {
        let Some(c) = self.citizens.get(cid) else {
            return;
        };
        let (mark, at) = (c.ring_mark, c.pos);
        if self.ring_grips_or_wears(cid) {
            let crowded = self
                .citizens
                .iter()
                .any(|(id, o)| id != cid && o.pos.z == at.z && near(o.pos, at, CROWD_RANGE));
            let c = self.citizens.get_mut(cid).expect("checked");
            let f = &mut c.feelings;
            match mark.stage() {
                WornStage::Days => {}
                WornStage::Weeks => f.think(ThoughtKind::RingPride, now),
                stage => {
                    if crowded {
                        f.think(ThoughtKind::RingDistrust, now);
                    }
                    if stage >= WornStage::Years {
                        f.think(ThoughtKind::RingParanoia, now);
                        f.thoughts
                            .retain(|t| t.kind != ThoughtKind::TalkedWithFriend);
                    }
                }
            }
        } else if mark.longs() && self.first_star.item.is_some() {
            let level = (1 + mark.peak / 250).min(5) as i8;
            let c = self.citizens.get_mut(cid).expect("checked");
            c.feelings
                .thoughts
                .retain(|t| !matches!(t.kind, ThoughtKind::RingLonging(_)));
            c.feelings.think(ThoughtKind::RingLonging(level), now);
        }
    }

    fn ring_grips_or_wears(&self, cid: CitizenId) -> bool {
        self.first_star.wearer == Some(cid)
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.skills.ring_labor().is_some())
    }

    /// Citizens who want the ring go for it. Where it lies free the first
    /// who is near enough picks it up; where it is worn, one who stands by
    /// the wearer tries to snatch it, which is a theft either way.
    pub(super) fn ring_wants(&mut self) {
        let Some(item) = self.first_star.item else {
            return;
        };
        let Some(at) = self.items.get(item).map(|i| i.at) else {
            return;
        };
        let wearer = self.first_star.wearer;
        let free = self.ring_free();
        if !free && wearer.is_none() {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ WANT_SALT);
        let from = wearer
            .and_then(|w| self.citizens.get(w))
            .map_or(at, |w| w.pos);
        let range = if free { TAKE_RANGE } else { SNATCH_RANGE };
        let wanters: Vec<(CitizenId, RingWish)> = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                c.pos.z == from.z
                    && near(c.pos, from, range)
                    && c.jail.is_none()
                    && self.stage_of(id) != LifeStage::Baby
            })
            .filter_map(|(id, _)| self.ring_wish(id).map(|w| (id, w)))
            .collect();
        for (id, wish) in wanters {
            let percent = match wish {
                RingWish::Longs => LONGING_PERCENT,
                RingWish::Covets => COVET_PERCENT,
            };
            // Snatching is theft, which the freshly released mostly avoid.
            let percent = if wearer.is_some() && self.reformed(id) {
                (percent as f32 * super::justice::REFORM_SLIP) as _
            } else {
                percent
            };
            if rng.next_u64() % 100 >= percent {
                continue;
            }
            match wearer {
                None => self.put_on_ring(id),
                Some(w) => self.snatch_ring(id, w, &mut rng),
            }
            return;
        }
    }

    /// `thief` goes for the ring on `wearer`'s hand. A tight grip is hard
    /// to break, and a wearer who is robbed of it is shaken.
    fn snatch_ring(&mut self, thief: CitizenId, wearer: CitizenId, rng: &mut Rng) {
        self.commit_crime(CrimeKind::Theft, thief, Some(wearer));
        if rng.next_u64() % 100 >= self.snatch_percent(wearer) {
            return;
        }
        self.force_off_ring(wearer);
        self.put_on_ring(thief);
    }

    /// Chance in a hundred that a snatch at the wearer's hand succeeds, by
    /// how tight the grip is.
    pub(super) fn snatch_percent(&self, wearer: CitizenId) -> u64 {
        let stage = self
            .citizens
            .get(wearer)
            .map_or(WornStage::Days, |c| c.ring_mark.stage());
        match stage {
            WornStage::Days | WornStage::Weeks => SNATCH_FREE_PERCENT,
            WornStage::Months | WornStage::Years => SNATCH_GRIPPED_PERCENT,
            WornStage::Decades => SNATCH_BOUND_PERCENT,
        }
    }

    pub(super) fn hash_first_star(&self, h: &mut super::Fnv) {
        let one = &self.first_star;
        h.write(one.item.map_or(u64::MAX, |i| {
            u64::from(i.index()) << 32 | u64::from(i.generation())
        }));
        h.write(one.wearer.map_or(u64::MAX, |c| {
            u64::from(c.index()) << 32 | u64::from(c.generation())
        }));
        h.write(u64::from(one.worn_days));
        for &m in &self.people.order.masters {
            h.write(u64::from(m));
        }
        h.write(self.people.order.keepers.len() as u64);
    }
}

fn near(a: crate::Pos, b: crate::Pos, range: i32) -> bool {
    (a.x - b.x).abs().max((a.y - b.y).abs()) <= range
}
