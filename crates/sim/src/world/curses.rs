//! Curses and corruption on a person (see 05). A person carries one
//! corruption number, 0 to 100, which rises with dark casting and with
//! some curses and falls only to Wardings. Past a mark it sours mood and
//! slows work, and past a higher one it wastes the body a point a week.
//! A person may also bear a curse: werebeast, vampire or necromancer, drawn
//! from the person and the world seed alone, and shown on their card the
//! day they join. A thrall, a grave raised by the Rot, is the undead curse
//! with no way out but rotting away. Neighbouring factions think less of a
//! colony with many casters or any dark use (see [`World::pressure`]).

use super::{CitizenId, World};
use crate::arcane::{ROT, SchoolId};
use crate::{DAY_TICKS, Death, Happened, PersonId, Pos, Rng};

/// Ticks between curse passes: once a day, off the day-turn tick.
pub const CURSE_PERIOD: u64 = DAY_TICKS;
/// Where in the period the pass falls.
pub(super) const CURSE_BEAT: u64 = 19;
const CURSE_SALT: u64 = 0x6a09_e667_f3bc_c908;
/// One person in this many bears a curse when they join.
pub const CURSED_ONE_IN: u64 = 40;
/// Corruption from which mood sours and work slows.
pub const CORRUPTED_AT: u8 = 30;
/// Corruption from which the body wastes.
pub const WASTING_AT: u8 = 70;
/// The most corruption a person holds; a thrall crumbles at it.
pub const MAX_CORRUPTION: u8 = 100;
/// Percent of the usual work time at [`CORRUPTED_AT`] or more.
const CORRUPTED_PERCENT: u32 = 110;
/// Damage of such a bruise.
const WASTING_DAMAGE: u8 = 1;
/// Tiles around a Wardings caster that feel the cure.
pub const WARD_REACH: i32 = 4;
/// Corruption each Wardings cast takes from each person in reach.
pub const WARD_EASE: u8 = 3;
/// Wardings casts in reach that lift a curse.
pub const LIFT_CASTS: u8 = 5;
/// Casters beyond this many make neighbours uneasy.
pub const MANY_CASTERS: u16 = 3;
/// Standing lost each week to neighbours for many casters.
pub const CASTERS_SHIFT: i8 = -1;
/// Standing lost each week to neighbours for any dark use.
pub const DARK_SHIFT: i8 = -2;
/// Days of road within which a faction counts as a neighbour.
pub const NEIGHBOUR_DAYS: u32 = 8;
const WEEK_DAYS: u64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CurseKind {
    Werebeast,
    Vampire,
    Necromancer,
    /// A thrall, or one come back from the grave.
    Undead,
}

impl CurseKind {
    pub fn name(self) -> &'static str {
        match self {
            CurseKind::Werebeast => "werebeast",
            CurseKind::Vampire => "vampire",
            CurseKind::Necromancer => "necromancer",
            CurseKind::Undead => "undead",
        }
    }

    /// What the curse does, in plain words, for the card.
    pub fn effect(self) -> &'static str {
        match self {
            CurseKind::Werebeast => "wild blood drags mood down 4",
            CurseKind::Vampire => "works 20% slower, corruption grows every 4 days",
            CurseKind::Necromancer => "dark use, corruption grows every 2 days",
            CurseKind::Undead => "does not eat or sleep, works 30% slower, rots 1 a day",
        }
    }

    /// Mood the curse drags down by.
    pub fn mood(self) -> i32 {
        match self {
            CurseKind::Werebeast => 4,
            CurseKind::Vampire => 2,
            CurseKind::Necromancer => 1,
            CurseKind::Undead => 0,
        }
    }

    /// Percent of the usual work time the curse makes work take.
    fn work_percent(self) -> u32 {
        match self {
            CurseKind::Vampire => 120,
            CurseKind::Undead => 130,
            _ => 100,
        }
    }

    /// Days between a point of corruption, 0 for never.
    pub fn grows_every(self) -> u16 {
        match self {
            CurseKind::Werebeast => 0,
            CurseKind::Vampire => 4,
            CurseKind::Necromancer => 2,
            CurseKind::Undead => 1,
        }
    }

    /// Whether neighbours count the bearer as dark use.
    pub fn dark(self) -> bool {
        matches!(self, CurseKind::Necromancer | CurseKind::Undead)
    }

    /// Whether Wardings can lift it; the undead only rot away.
    pub fn lifts(self) -> bool {
        self != CurseKind::Undead
    }
}

/// A curse on a citizen, with how long it has lasted and how far Wardings
/// have lifted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Curse {
    pub kind: CurseKind,
    /// Days under it.
    pub days: u16,
    /// Wardings casts so far, [`LIFT_CASTS`] lifts it.
    pub cure: u8,
    /// The dead person a thrall was raised from.
    pub raised_from: Option<PersonId>,
}

/// What the neighbours make of the colony's casters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pressure {
    pub casters: u16,
    pub dark: u16,
}

impl Pressure {
    /// Standing neighbours lose each week.
    pub fn shift(self) -> i8 {
        let many = if self.casters > MANY_CASTERS {
            CASTERS_SHIFT
        } else {
            0
        };
        let dark = if self.dark > 0 { DARK_SHIFT } else { 0 };
        many + dark
    }
}

/// The curse a person bears on joining, drawn from the person and the
/// world seed alone: the same every time it is asked.
pub fn curse_of(world_seed: u64, person: PersonId) -> Option<CurseKind> {
    let mut rng = Rng::mixed(world_seed ^ u64::from(person).rotate_left(29) ^ CURSE_SALT);
    let roll = rng.next_u64();
    if !roll.is_multiple_of(CURSED_ONE_IN) {
        return None;
    }
    Some(match (roll >> 16) % 8 {
        0..=2 => CurseKind::Werebeast,
        3 | 4 => CurseKind::Vampire,
        5 | 6 => CurseKind::Necromancer,
        _ => CurseKind::Undead,
    })
}

fn near(a: Pos, b: Pos, radius: i32) -> bool {
    a.z == b.z && (a.x - b.x).abs().max((a.y - b.y).abs()) <= radius
}

impl World {
    /// Corruption of a citizen, 0 to 100.
    pub fn corruption_of(&self, cid: CitizenId) -> u8 {
        self.citizens.get(cid).map_or(0, |c| c.corruption)
    }

    /// Whether `cid` is undead: no hunger, thirst or sleep.
    pub fn is_undead(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.curse)
            .is_some_and(|k| k.kind == CurseKind::Undead)
    }

    /// Gives a new citizen the curse their person bears, if any. Founders
    /// are never cursed; only those who arrive later.
    pub(super) fn bear_curse(&mut self, cid: CitizenId) {
        let Some(person) = self.citizens.get(cid).and_then(|c| c.person) else {
            return;
        };
        if self.tick == 0 {
            return;
        }
        let Some(kind) = curse_of(self.people.seed, person) else {
            return;
        };
        self.citizens.get_mut(cid).expect("live").curse = Some(Curse {
            kind,
            days: 0,
            cure: 0,
            raised_from: None,
        });
        self.chronicle(Happened::ColonyCursed {
            person,
            curse: kind,
        });
    }

    /// Adds `by` corruption to a citizen.
    pub(super) fn taint_citizen(&mut self, cid: CitizenId, by: u8) {
        if self.kept_from_the_rot(cid) {
            return;
        }
        let by = by.saturating_sub(self.charm_power(cid, crate::TraitEffect::ResistRot));
        if let Some(c) = self.citizens.get_mut(cid) {
            c.corruption = c.corruption.saturating_add(by).min(MAX_CORRUPTION);
        }
    }

    /// Whether the blessing of the First Star keeps `cid` from the rot, the
    /// sickness of a colony. A curse that never lifts is no sickness.
    pub(super) fn kept_from_the_rot(&self, cid: CitizenId) -> bool {
        self.people.keeps_from_sickness(self.folk_of(cid))
            && self
                .citizens
                .get(cid)
                .is_some_and(|c| c.curse.is_none_or(|k| k.kind.lifts()))
    }

    /// The corruption a cast of `school` adds to the caster, for the UI.
    pub fn cast_corruption(&self, school: SchoolId, taint: u8, strain_after: u8) -> u8 {
        let own = u8::from(school == ROT || strain_after > super::TAINT_STRAIN);
        own + taint
    }

    /// Percent of the usual work time a curse and corruption make work take.
    pub(super) fn curse_percent(&self, cid: CitizenId) -> u32 {
        let Some(c) = self.citizens.get(cid) else {
            return 100;
        };
        let mut pct = c.curse.map_or(100, |k| k.kind.work_percent());
        if c.corruption >= CORRUPTED_AT {
            pct = pct * CORRUPTED_PERCENT / 100;
        }
        let ward = u32::from(self.charm_power(cid, crate::TraitEffect::Warding).min(4));
        100 + pct.saturating_sub(100) * (4 - ward) / 4
    }

    /// The nearest grave within `radius` of `at`.
    pub fn grave_near(&self, at: Pos, radius: i32) -> Option<(Pos, PersonId)> {
        self.tombs
            .iter()
            .filter(|(p, _)| near(at, **p, radius))
            .min_by_key(|(p, _)| ((p.x - at.x).abs() + (p.y - at.y).abs(), **p))
            .map(|(&p, &who)| (p, who))
    }

    /// Raises the grave nearest the caster as a thrall; the caster and the
    /// land take `taint`.
    pub(super) fn raise_thrall(&mut self, cid: CitizenId, radius: i32, taint: u8) {
        let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
            return;
        };
        let Some((spot, dead)) = self.grave_near(at, radius) else {
            return;
        };
        self.tombs.remove(&spot);
        self.mourning.forget(dead);
        let thrall = self.add_citizen(spot, None);
        self.citizens.get_mut(thrall).expect("live").curse = Some(Curse {
            kind: CurseKind::Undead,
            days: 0,
            cure: 0,
            raised_from: Some(dead),
        });
        self.taint_citizen(cid, taint);
        self.charge.corruption = (self.charge.corruption + taint).min(100);
        self.chronicle(Happened::ColonyThrall { person: dead });
    }

    /// A Wardings cast by `cid` eases corruption on everyone in reach and
    /// moves their curses a step toward lifting.
    pub(super) fn ward_cure(&mut self, cid: CitizenId) {
        let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
            return;
        };
        let mut lifted = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get_mut(id).expect("live");
            if !near(at, c.pos, WARD_REACH) {
                continue;
            }
            c.corruption = c.corruption.saturating_sub(WARD_EASE);
            if let Some(curse) = c.curse.as_mut()
                && curse.kind.lifts()
            {
                curse.cure += 1;
                if curse.cure >= LIFT_CASTS {
                    lifted.push((c.person, curse.kind));
                    c.curse = None;
                }
            }
        }
        for (person, curse) in lifted {
            if let Some(person) = person {
                self.chronicle(Happened::ColonyCurseLifted { person, curse });
            }
        }
    }

    /// What the neighbours see of the colony's magic.
    pub fn pressure(&self) -> Pressure {
        let mut p = Pressure::default();
        for (_, c) in self.citizens.iter() {
            if c.spells.bits() != 0 {
                p.casters += 1;
            }
            let rot = c.spells.list().iter().any(|s| s.school() == ROT);
            if rot || c.curse.is_some_and(|k| k.kind.dark()) {
                p.dark += 1;
            }
        }
        p
    }

    /// Standing the colony loses each week with `faction`: nothing unless
    /// it has a town within [`NEIGHBOUR_DAYS`].
    pub fn pressure_on(&self, faction: crate::FactionId) -> i8 {
        let map = &self.world_map;
        let f = &map.factions[usize::from(faction)];
        let near = f
            .towns
            .iter()
            .any(|&t| map.days_away[usize::from(t)].is_some_and(|d| d <= NEIGHBOUR_DAYS));
        if f.is_warren() || !near {
            return 0;
        }
        self.pressure().shift()
    }

    /// The daily pass: curses age, corruption grows and wastes, thralls
    /// rot away, and each week neighbours weigh the colony's magic.
    pub(super) fn run_curses(&mut self) {
        let weekday = (self.tick / DAY_TICKS).is_multiple_of(WEEK_DAYS);
        let mut wasting = Vec::new();
        let mut crumbled = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(id) = self.citizens.id_at(index) else {
                continue;
            };
            let kept = self.kept_from_the_rot(id);
            let c = self.citizens.get_mut(id).expect("live");
            if kept {
                c.corruption = 0;
            }
            if let Some(curse) = c.curse.as_mut() {
                curse.days = curse.days.saturating_add(1);
                let every = curse.kind.grows_every();
                if !kept && every > 0 && curse.days % every == 0 {
                    c.corruption = (c.corruption + 1).min(MAX_CORRUPTION);
                }
            }
            let undead = c.curse.is_some_and(|k| k.kind == CurseKind::Undead);
            if c.corruption >= MAX_CORRUPTION && undead {
                crumbled.push(id);
            } else if c.corruption >= WASTING_AT && weekday {
                wasting.push(id);
            }
        }
        for id in crumbled {
            self.kill(id, Death::Rotted);
        }
        for id in wasting {
            self.bruise_citizen(id, WASTING_DAMAGE, Death::Rotted);
        }
        if weekday {
            self.weigh_magic();
        }
    }

    fn weigh_magic(&mut self) {
        for f in 0..self.world_map.factions.len() {
            let shift = self.pressure_on(f as crate::FactionId);
            if shift != 0 {
                self.add_standing(f as crate::FactionId, shift);
            }
        }
    }

    pub(super) fn hash_curses(&self, h: &mut super::Fnv) {
        for (_, c) in self.citizens.iter() {
            h.write(u64::from(c.corruption));
            if let Some(k) = c.curse {
                h.write(k.kind as u64 | u64::from(k.days) << 8 | u64::from(k.cure) << 32);
                h.write(k.raised_from.map_or(0, |p| u64::from(p) + 1));
            }
        }
    }
}
