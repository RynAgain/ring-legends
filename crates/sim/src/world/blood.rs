//! Blood on the ground, and what runs out of beasts that have none. Who
//! bleeds leaves it where they walk, a blow splashes it, and where
//! somebody dies it pools. It dries and goes in days, sooner in rain.
//! Nothing here draws from the dice or changes how anything else goes.

use std::collections::BTreeMap;

use super::beastform::Stuff;
use super::{AnimalId, World, on_beat};
use crate::{DAY_TICKS, Death, Pos, Shape, Wound};

/// Tiles of blood kept; the oldest go for new ones.
pub const BLOOD_CAP: usize = 1_500;
/// How many go at once when there are too many.
const CAP_CUT: usize = BLOOD_CAP / 15;

/// From this much on a tile it is more than drops.
pub const SPLASH_AT: u8 = 3;
/// From this much on a tile it is a pool.
pub const POOL_AT: u8 = 8;
/// The most a tile holds.
pub const MOST_BLOOD: u8 = 12;

/// Ticks between two looks at who bleeds: hardly a step is shorter.
const TRAIL_PERIOD: u64 = 2;
/// Looks between two drops of a light cut, and between two times blood
/// gathers under who stays.
const DROP_LOOKS: u64 = 6;
const GATHER_LOOKS: u64 = 15;
/// Ticks between two steps of drying.
const DRY_PERIOD: u64 = 50;
/// How many times sooner rain washes it off, and a storm or snowfall.
const RAIN_WASH: u16 = 4;
const STORM_WASH: u16 = 8;
/// Ticks between two times what is seen of it may change.
const SHOW_PERIOD: u64 = 10;
/// Ticks a beast's cut bleeds.
const BEAST_BLEEDS: u16 = DAY_TICKS as u16;

/// What lies there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum BloodKind {
    Blood,
    Embers,
    Dust,
    Metal,
    Glass,
    Ice,
}

impl BloodKind {
    /// What runs out of a beast made of this, if anything stays.
    fn of(stuff: Stuff) -> Option<BloodKind> {
        Some(match stuff {
            Stuff::Flesh | Stuff::Scale | Stuff::Feather | Stuff::Bone | Stuff::Blood => {
                BloodKind::Blood
            }
            Stuff::Salt => BloodKind::Dust,
            Stuff::Iron | Stuff::Gold => BloodKind::Metal,
            Stuff::Obsidian => BloodKind::Glass,
            Stuff::Ice => BloodKind::Ice,
            Stuff::Fire => BloodKind::Embers,
            Stuff::Mist | Stuff::Smoke | Stuff::Shadow => return None,
        })
    }
}

/// The blood on one tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct BloodMark {
    pub kind: BloodKind,
    pub amount: u8,
    /// Ticks it has lain, more in rain.
    pub age: u16,
}

impl BloodMark {
    /// The ticks it lies: drops a day, a splash three, a pool five.
    pub fn life(amount: u8) -> u16 {
        let days = match amount {
            0..SPLASH_AT => 1,
            SPLASH_AT..POOL_AT => 3,
            _ => 5,
        };
        days * DAY_TICKS as u16
    }

    fn look(&self) -> BloodLook {
        let size = match self.amount {
            0..=1 => 0,
            2..SPLASH_AT => 1,
            SPLASH_AT..POOL_AT => 2,
            _ => 3,
        };
        let dry = (u32::from(self.age) * 4 / u32::from(BloodMark::life(self.amount))) as u8;
        BloodLook {
            kind: self.kind,
            size,
            dry: dry.min(3),
        }
    }
}

/// What is seen of the blood on a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BloodLook {
    pub kind: BloodKind,
    /// A drop, drops, a splash, a pool.
    pub size: u8,
    /// From 0, wet, to 3, about to go.
    pub dry: u8,
}

/// A beast whose body does not clot by itself.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub(super) enum Beast {
    Monster(u32),
    Giant(AnimalId),
}

/// How fast a beast bleeds, and for how many ticks yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Cut {
    bleeds: u8,
    left: u16,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Blood {
    marks: BTreeMap<Pos, BloodMark>,
    cuts: BTreeMap<Beast, Cut>,
    #[serde(skip)]
    shown: BTreeMap<Pos, BloodLook>,
    #[serde(skip)]
    version: u64,
    /// Something changed since it was last shown.
    #[serde(skip)]
    stale: bool,
    /// Nothing leaves any, to compare a fight with one where it does.
    #[serde(skip)]
    off: bool,
}

/// What somebody who bleeds this fast leaves on a tile they cross: a drop
/// for one light cut, drops for a bad one, a smear for a grave one or for
/// several. The speed is the severities of all that bleeds.
fn trail(bleeds: u8) -> u8 {
    match bleeds {
        0 => 0,
        1..=2 => 1,
        3 => 2,
        _ => 4,
    }
}

impl World {
    /// The blood on the ground, by tile.
    pub fn blood(&self) -> &BTreeMap<Pos, BloodMark> {
        &self.blood.marks
    }

    /// The blood as it is seen. It follows [`World::blood`] a few ticks
    /// behind, so that a fight does not have the map drawn for each drop.
    pub fn blood_seen(&self) -> &BTreeMap<Pos, BloodLook> {
        &self.blood.shown
    }

    /// Changes whenever [`World::blood_seen`] does.
    pub fn blood_version(&self) -> u64 {
        self.blood.version
    }

    /// Sets how much lies on a tile, for pictures and tests.
    #[doc(hidden)]
    pub fn lay_blood(&mut self, p: Pos, mark: BloodMark) {
        self.blood.marks.insert(p, mark);
        self.show_blood();
    }

    /// Nobody gives `id` work; their leg is cut, and they set out.
    #[doc(hidden)]
    pub fn bleeding_walk_for_tests(&mut self, id: crate::CitizenId, points: u8, path: Vec<Pos>) {
        let c = self.citizens.get_mut(id).expect("lives");
        c.labors = crate::Labors::NONE;
        c.body.hurt_part(crate::BodyPart::Leg, Wound::Cut, points);
        if !path.is_empty() {
            c.path = path;
        }
    }

    /// The ground is clean, and nothing leaves blood from now on.
    #[doc(hidden)]
    pub fn stop_blood_for_tests(&mut self) {
        self.scrub.clear();
        self.set_blood(Blood {
            off: true,
            ..Blood::default()
        });
    }

    /// Adds to what lies on the tile.
    pub(super) fn add_blood(&mut self, p: Pos, kind: BloodKind, amount: u8) {
        self.put_blood(p, kind, amount, true);
    }

    fn put_blood(&mut self, p: Pos, kind: BloodKind, amount: u8, gather: bool) {
        if amount == 0 || self.blood.off || self.fluid.depth.contains_key(&p) {
            return;
        }
        let old = self.blood.marks.get(&p).copied();
        let amount = match old {
            Some(m) if gather && m.kind == kind => m.amount.saturating_add(amount),
            // A drop on a dried pool leaves the pool as it is.
            Some(m) if m.amount > amount => return,
            _ => amount,
        };
        let mark = BloodMark {
            kind,
            amount: amount.min(MOST_BLOOD),
            age: 0,
        };
        if old == Some(mark) {
            return;
        }
        self.blood.marks.insert(p, mark);
        self.blood.stale = true;
        if old.is_none() && self.blood.marks.len() > BLOOD_CAP {
            self.cut_oldest_blood();
        }
    }

    fn cut_oldest_blood(&mut self) {
        let mut all: Vec<_> = self
            .blood
            .marks
            .iter()
            .map(|(&p, m)| (u16::MAX - m.age, m.amount, p))
            .collect();
        all.select_nth_unstable(CAP_CUT - 1);
        for &(_, _, p) in &all[..CAP_CUT] {
            self.wipe_blood(p);
        }
    }

    /// A blow lands on flesh.
    pub(super) fn splash(&mut self, p: Pos, wound: Wound, points: u8) {
        self.splash_of(p, BloodKind::Blood, wound, points);
    }

    fn splash_of(&mut self, p: Pos, kind: BloodKind, wound: Wound, points: u8) {
        let amount = match wound {
            Wound::Cut => points.min(4) + u8::from(points >= 2),
            Wound::Break => u8::from(points >= 2) + u8::from(points >= 4),
            Wound::Burn => 0,
        };
        self.add_blood(p, kind, amount);
    }

    /// Somebody dies at `p` of `cause`.
    pub(super) fn death_blood(&mut self, p: Pos, cause: Death) {
        let amount = match cause {
            Death::Slain | Death::Bled | Death::Mauled | Death::Trapped => POOL_AT,
            Death::Crushed => MOST_BLOOD,
            Death::Beaten => SPLASH_AT,
            Death::Need(_) | Death::OldAge | Death::Fire | Death::Rotted | Death::Strained => 0,
        };
        self.add_blood(p, BloodKind::Blood, amount);
    }

    /// An animal is killed at `p`: a splash for a small one, a pool for a
    /// big one.
    pub(super) fn carcass_blood(&mut self, p: Pos, units: u16) {
        let amount = (units as u8).saturating_add(2).min(MOST_BLOOD);
        self.add_blood(p, BloodKind::Blood, amount);
    }

    /// A monster is hit, and bleeds on from a cut.
    pub(super) fn monster_bleeds(&mut self, id: u32, wound: Wound, points: u8) {
        let Some(m) = self.monsters.list.iter().find(|m| m.id == id) else {
            return;
        };
        let (at, kind) = (m.pos, BloodKind::of(self.monster_stuff(m)));
        if let Some(kind) = kind {
            self.splash_of(at, kind, wound, points);
            self.beast_cut(Beast::Monster(id), wound, points);
        }
    }

    /// The same for every monster on a tile.
    pub(super) fn monsters_bleed_at(&mut self, p: Pos, wound: Wound, points: u8) {
        for i in 0..self.monsters.list.len() {
            let m = &self.monsters.list[i];
            if m.pos == p {
                self.monster_bleeds(m.id, wound, points);
            }
        }
    }

    /// What a monster made of this leaves where it falls.
    pub(super) fn monster_pool(&mut self, p: Pos, stuff: Stuff) {
        if let Some(kind) = BloodKind::of(stuff) {
            self.add_blood(p, kind, MOST_BLOOD);
        }
    }

    /// A giant animal takes `wounds` and lives.
    pub(super) fn giant_bleeds(&mut self, id: AnimalId, wounds: u8) {
        let at = self.animals.get(id).expect("live").pos;
        let points = wounds.saturating_mul(2);
        self.splash(at, Wound::Cut, points);
        self.beast_cut(Beast::Giant(id), Wound::Cut, points);
    }

    fn beast_cut(&mut self, beast: Beast, wound: Wound, points: u8) {
        if wound != Wound::Cut || self.blood.off {
            return;
        }
        let cut = self
            .blood
            .cuts
            .entry(beast)
            .or_insert(Cut { bleeds: 0, left: 0 });
        cut.bleeds = cut.bleeds.saturating_add(points);
        cut.left = BEAST_BLEEDS;
    }

    /// Whoever bleeds leaves it, what lies dries, and what is seen of it
    /// catches up.
    pub(super) fn run_blood(&mut self) {
        if on_beat(self.tick, TRAIL_PERIOD, 1) && !self.blood.off {
            self.leave_trails();
        }
        if on_beat(self.tick, DRY_PERIOD, 17) {
            self.dry_blood();
        }
        if on_beat(self.tick, SHOW_PERIOD, 9) && self.blood.stale {
            self.show_blood();
        }
    }

    fn leave_trails(&mut self) {
        let mut wet: Vec<(Pos, BloodKind, u8, u64)> = Vec::new();
        for (id, c) in self.citizens.iter() {
            let bleeds = c.body.bleeds();
            if bleeds > 0 {
                wet.push((c.pos, BloodKind::Blood, bleeds, u64::from(id.index())));
            }
        }
        for (id, r) in self.raiders.iter() {
            let bleeds = r.body.bleeds();
            if bleeds > 0 {
                wet.push((r.pos, BloodKind::Blood, bleeds, u64::from(id.index())));
            }
        }
        if !self.blood.cuts.is_empty() {
            self.beasts_bleed(&mut wet);
        }
        for (p, kind, bleeds, who) in wet {
            self.bleed_on(p, kind, bleeds, who);
        }
    }

    /// The beasts that bleed, and their cuts a little nearer to closing.
    fn beasts_bleed(&mut self, wet: &mut Vec<(Pos, BloodKind, u8, u64)>) {
        let mut cuts = std::mem::take(&mut self.blood.cuts);
        cuts.retain(|&beast, cut| {
            let (at, kind, who) = match beast {
                Beast::Monster(id) => {
                    let Some(m) = self.monsters.list.iter().find(|m| m.id == id) else {
                        return false;
                    };
                    let kind = BloodKind::of(self.monster_stuff(m)).unwrap_or(BloodKind::Blood);
                    (m.pos, kind, u64::from(id))
                }
                Beast::Giant(id) => {
                    let Some(a) = self.animals.get(id) else {
                        return false;
                    };
                    (a.pos, BloodKind::Blood, u64::from(id.index()))
                }
            };
            wet.push((at, kind, cut.bleeds, who));
            cut.left = cut.left.saturating_sub(TRAIL_PERIOD as u16);
            cut.left > 0
        });
        self.blood.cuts = cuts;
    }

    /// What somebody at `p` who bleeds this fast leaves there at this
    /// look: on a tile they cross what [`trail`] says, and more and more
    /// under who stays.
    fn bleed_on(&mut self, p: Pos, kind: BloodKind, bleeds: u8, who: u64) {
        let look = self.tick / TRAIL_PERIOD + who;
        let amount = trail(bleeds);
        if look.is_multiple_of(GATHER_LOOKS) {
            self.put_blood(p, kind, amount, true);
        } else if amount > 1 || look.is_multiple_of(DROP_LOOKS) {
            self.put_blood(p, kind, amount, false);
        }
    }

    /// A step of drying. Rain on open ground washes it off sooner, running
    /// water at once, and it goes with the floor it lies on.
    fn dry_blood(&mut self) {
        if self.blood.marks.is_empty() {
            return;
        }
        let wash = match self.weather() {
            super::Weather::Clear => 1,
            super::Weather::Rain => RAIN_WASH,
            super::Weather::Storm | super::Weather::Snow => STORM_WASH,
        };
        let mut marks = std::mem::take(&mut self.blood.marks);
        let mut gone = Vec::new();
        let mut stale = false;
        for (&p, m) in &mut marks {
            let before = m.look();
            let times = if wash > 1 && self.open_sky(p) {
                wash
            } else {
                1
            };
            m.age = m.age.saturating_add(DRY_PERIOD as u16 * times);
            if m.age >= BloodMark::life(m.amount)
                || self.fluid.depth.contains_key(&p)
                || self.map.get(p).is_none_or(|t| t.shape() == Shape::Open)
            {
                gone.push(p);
            }
            stale |= m.look() != before;
        }
        self.blood.marks = marks;
        self.blood.stale |= stale;
        for p in gone {
            self.wipe_blood(p);
        }
    }

    /// Cleans the tile and takes back any order for it.
    pub(super) fn wipe_blood(&mut self, p: Pos) {
        self.blood.marks.remove(&p);
        self.blood.stale = true;
        self.forget_scrub(p);
    }

    fn show_blood(&mut self) {
        self.blood.stale = false;
        let marks = &self.blood.marks;
        let same = self.blood.shown.len() == marks.len()
            && self
                .blood
                .shown
                .iter()
                .zip(marks)
                .all(|((p, l), (q, m))| p == q && *l == m.look());
        if !same {
            self.blood.shown = marks.iter().map(|(&p, m)| (p, m.look())).collect();
            self.blood.version += 1;
        }
    }

    pub(crate) fn set_blood(&mut self, blood: Blood) {
        self.blood = blood;
        self.show_blood();
    }

    /// The marks of crushed folk in a save from before blood: pools as old
    /// as they were.
    pub(crate) fn blood_from_old_gore(&mut self) {
        for (p, at) in std::mem::take(&mut self.gore) {
            let age = self.tick.saturating_sub(at);
            if age < u64::from(BloodMark::life(MOST_BLOOD)) {
                let mark = BloodMark {
                    kind: BloodKind::Blood,
                    amount: MOST_BLOOD,
                    age: age as u16,
                };
                self.blood.marks.insert(p, mark);
            } else {
                self.forget_scrub(p);
            }
        }
        self.show_blood();
    }

    pub(super) fn hash_blood(&self, h: &mut super::Fnv) {
        for (&p, m) in &self.blood.marks {
            h.pos(p);
            h.write(super::fingerprint(m));
        }
        for cut in &self.blood.cuts {
            h.write(super::fingerprint(&cut));
        }
    }

    #[doc(hidden)]
    pub fn blood_bytes_for_tests(&self) -> Vec<u8> {
        postcard::to_allocvec(&self.blood).expect("blood always serializes")
    }
}

#[cfg(test)]
mod tests;
