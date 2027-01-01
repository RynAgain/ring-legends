//! Crimes, investigation and punishment. A very unhappy citizen may steal
//! from the stockpile (never from a vault), and a tantrum with nothing to smash may hit a
//! neighbour. The deed is written down with the people who saw it. With a
//! sheriff the culprit is named after a short investigation, faster with
//! witnesses; without one the crime stays unsolved. Nothing is done to a
//! named culprit until the player passes judgement, or the automatic judge
//! does by its ladder of jail days. A served term keeps the prisoner mostly
//! honest for a while after.

use super::mood::WITNESS_RANGE;
use super::{CitizenId, ItemKind, Post, World, ZoneKind};
use crate::atlas::hash;
use crate::mind::Facet;
use crate::{DAY_TICKS, Death, Event, Happened, PersonId, Pos};
use std::collections::BTreeMap;

/// Ticks between investigation passes.
const JUSTICE_PERIOD: u64 = 25;
/// Investigation ticks it takes to name a culprit. Each witness adds one
/// more pass's worth to every pass.
const INVESTIGATE_TICKS: u64 = DAY_TICKS;
/// How far a thief reaches for stock.
const BOOK_THEFT_SALT: u64 = 0x6a09_e667_f3bc_c908;
const THEFT_RANGE: i32 = 10;
/// How far a tantrum reaches for someone to hit.
pub(super) const HIT_RANGE: i32 = 3;
const HIT_DAMAGE: u8 = 2;
/// Most crimes kept; settled ones go first.
const MAX_CRIMES: usize = 40;

/// Days of jail the player may pick from.
pub const JAIL_CHOICES: [u8; 3] = [2, 5, 10];
/// The automatic judge's days for a first, second, third and later
/// offence, until the player changes them.
const LADDER: [u8; 4] = [2, 5, 10, 20];
const MAX_JAIL_DAYS: u8 = 30;
/// Days of good behaviour an even-tempered citizen owes a day served.
const REFORM_DAYS: u64 = 3;
/// How much of their usual stealing and striking is left in that spell.
pub(super) const REFORM_SLIP: f32 = 0.2;

/// Whom a record is about: a person keeps theirs through a journey.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
enum Who {
    Person(PersonId),
    Citizen(CitizenId),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Record {
    /// Offences jailed or pardoned.
    offences: u16,
    /// Ticks of good behaviour owed on release.
    spell: u64,
    reformed_until: u64,
}

/// The automatic judge and what is known of each offender.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Judge {
    pub(super) on: bool,
    days: [u8; 4],
    records: BTreeMap<Who, Record>,
}

impl Default for Judge {
    fn default() -> Self {
        Judge {
            on: true,
            days: LADDER,
            records: BTreeMap::new(),
        }
    }
}

/// Longer for a longer term, shorter for a hot temper.
fn spell_ticks(days: u8, temper: i32) -> u64 {
    let scale = (100 - 5 * (temper - 10)).clamp(50, 150) as u64;
    u64::from(days) * DAY_TICKS * REFORM_DAYS * scale / 100
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CrimeKind {
    Theft,
    Assault,
}

impl CrimeKind {
    pub fn name(self) -> &'static str {
        match self {
            CrimeKind::Theft => "Theft",
            CrimeKind::Assault => "Assault",
        }
    }
}

/// What the player decides for a named culprit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Verdict {
    /// Held in a cell for this many days.
    Jail(u8),
    /// Sent away for good.
    Exile,
    /// Let off, and the matter is closed.
    Pardon,
}

/// How a crime ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Fate {
    Jailed(u8),
    Exiled,
    Pardoned,
    /// The culprit died or left before judgement.
    Gone,
}

impl Fate {
    fn code(self) -> u64 {
        match self {
            Fate::Jailed(d) => 10 + u64::from(d),
            Fate::Exiled => 1,
            Fate::Pardoned => 2,
            Fate::Gone => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crime {
    pub id: u32,
    pub kind: CrimeKind,
    pub tick: u64,
    pub at: Pos,
    pub culprit: CitizenId,
    pub culprit_name: String,
    pub victim: Option<String>,
    /// Who was in sight of it, by name.
    pub witnesses: Vec<String>,
    /// Investigation ticks so far.
    pub progress: u64,
    pub solved: bool,
    /// None while the player has not judged.
    pub fate: Option<Fate>,
}

impl Crime {
    /// Whether the player may judge it now.
    pub fn awaiting(&self) -> bool {
        self.solved && self.fate.is_none()
    }
}

/// A prisoner's cell and when they walk free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Jail {
    pub cell: Pos,
    pub until: u64,
    pub crime: u32,
}

impl World {
    pub fn crimes(&self) -> &[Crime] {
        &self.crimes
    }

    pub fn auto_judge(&self) -> bool {
        self.judge.on
    }

    /// The automatic judge's days for a first, second, third and later
    /// offence.
    pub fn jail_days(&self) -> [u8; 4] {
        self.judge.days
    }

    /// Offences of theirs that have been judged.
    pub fn offences(&self, cid: CitizenId) -> u16 {
        self.record(cid).offences
    }

    /// Fresh out of a served term, and mostly keeping straight.
    pub fn reformed(&self, cid: CitizenId) -> bool {
        self.tick < self.record(cid).reformed_until
    }

    fn who(&self, cid: CitizenId) -> Who {
        self.citizens
            .get(cid)
            .and_then(|c| c.person)
            .map_or(Who::Citizen(cid), Who::Person)
    }

    fn record(&self, cid: CitizenId) -> Record {
        let record = self.judge.records.get(&self.who(cid));
        record.copied().unwrap_or_default()
    }

    #[cfg(test)]
    pub(super) fn reform_for_tests(&mut self, cid: CitizenId) {
        let who = self.who(cid);
        self.judge.records.entry(who).or_default().reformed_until = u64::MAX;
    }

    pub(crate) fn set_auto_judge(&mut self, on: bool) {
        self.judge.on = on;
    }

    pub(super) fn set_jail_days(&mut self, rung: u8, days: u8) {
        if let Some(d) = self.judge.days.get_mut(usize::from(rung)) {
            *d = days.clamp(1, MAX_JAIL_DAYS);
        }
    }

    /// Walkable tiles of Jail zones a prisoner can be sent to from `from`
    /// and nobody holds yet.
    pub fn free_cells(&self, from: Pos) -> Vec<Pos> {
        let held: Vec<Pos> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| c.jail.map(|j| j.cell))
            .chain(self.prisoners.iter().map(|c| c.cell))
            .collect();
        self.zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Jail)
            .flat_map(|(_, z)| z.area.positions())
            .filter(|&p| self.map.walkable(p) && !held.contains(&p) && self.connected(from, p))
            .collect()
    }

    pub(super) fn cell_is_jail(&self, p: Pos) -> bool {
        self.zone_at(p)
            .is_some_and(|(_, z)| z.kind == ZoneKind::Jail)
    }

    pub(super) fn name_of(&self, cid: CitizenId) -> String {
        let Some(c) = self.citizens.get(cid) else {
            return "Someone".to_string();
        };
        c.person.map_or_else(
            || format!("Citizen {}", c.arrived + 1),
            |p| self.people.get(p).name(),
        )
    }

    /// Writes a crime down and tells the colony that something happened,
    /// not who did it.
    pub(super) fn commit_crime(
        &mut self,
        kind: CrimeKind,
        culprit: CitizenId,
        victim: Option<CitizenId>,
    ) {
        let Some(at) = self.citizens.get(culprit).map(|c| c.pos) else {
            return;
        };
        let near: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                id != culprit
                    && c.pos.z == at.z
                    && (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs()) <= WITNESS_RANGE
            })
            .map(|(id, _)| id)
            .collect();
        let witnesses = near.into_iter().map(|id| self.name_of(id)).collect();
        let crime = Crime {
            id: self.next_crime,
            kind,
            tick: self.tick,
            at,
            culprit,
            culprit_name: self.name_of(culprit),
            victim: victim.map(|v| self.name_of(v)),
            witnesses,
            progress: 0,
            solved: false,
            fate: None,
        };
        self.next_crime += 1;
        self.events.push(Event::CrimeCommitted {
            crime: crime.id,
            kind,
            at,
        });
        self.crimes.push(crime);
        if self.crimes.len() > MAX_CRIMES
            && let Some(old) = self.crimes.iter().position(|c| c.fate.is_some())
        {
            self.crimes.remove(old);
        }
    }

    /// A frayed citizen takes a unit of stock from the nearest stockpile
    /// tile in reach.
    pub(super) fn steal(&mut self, cid: CitizenId) {
        let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
            return;
        };
        if self.steal_book(cid, at) {
            return;
        }
        let target = self.theft_target(at);
        let Some(p) = target else {
            return;
        };
        self.piles.get_mut(&p).expect("just found").amount -= 1;
        self.goods_version += 1;
        self.prune(p);
        self.commit_crime(CrimeKind::Theft, cid, None);
    }

    /// The stored goods a thief standing at `at` would take.
    pub(super) fn theft_target(&self, at: Pos) -> Option<Pos> {
        self.piles
            .iter()
            .filter(|(p, pile)| {
                self.stockpile.contains(p)
                    && !self.in_vault(**p)
                    && p.z == at.z
                    && pile.amount > pile.reserved
                    && (p.x - at.x).abs().max((p.y - at.y).abs()) <= THEFT_RANGE
            })
            .min_by_key(|(p, _)| ((p.x - at.x).abs() + (p.y - at.y).abs(), **p))
            .map(|(&p, _)| p)
    }

    /// One theft in four takes a loose book in reach, if any lies outside a
    /// vault.
    fn steal_book(&mut self, cid: CitizenId, at: Pos) -> bool {
        let roll = hash(self.tick ^ BOOK_THEFT_SALT, 53, i64::from(cid.index()), 0);
        if !roll.is_multiple_of(4) {
            return false;
        }
        let used = self.items_in_use();
        let target = self
            .items
            .iter()
            .filter(|(id, i)| {
                i.kind == ItemKind::Book
                    && i.carrier.is_none()
                    && !used.contains(id)
                    && !self.in_vault(i.at)
                    && i.at.z == at.z
                    && (i.at.x - at.x).abs().max((i.at.y - at.y).abs()) <= THEFT_RANGE
            })
            .filter_map(|(_, i)| Some((i.book?, i.at)))
            .min_by_key(|&(b, p)| ((p.x - at.x).abs() + (p.y - at.y).abs(), b))
            .map(|(b, _)| b);
        let Some(book) = target else {
            return false;
        };
        self.lose_book(book, crate::LossReason::Theft);
        self.commit_crime(CrimeKind::Theft, cid, None);
        true
    }

    /// Whom `cid`, standing at `at`, would strike.
    pub(super) fn victim_near(&self, cid: CitizenId, at: Pos) -> Option<CitizenId> {
        self.citizens
            .iter()
            .filter(|&(id, c)| {
                id != cid
                    && !c.body.needs_care()
                    && c.pos.z == at.z
                    && (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs()) <= HIT_RANGE
            })
            .min_by_key(|(id, c)| ((c.pos.x - at.x).abs() + (c.pos.y - at.y).abs(), id.index()))
            .map(|(id, _)| id)
    }

    /// A tantrum with nothing to smash hits the nearest person who is not
    /// already hurt. Each death makes everyone near it stressed, so blows
    /// that bled people out, again and again, spread tantrums until the
    /// colony was gone.
    pub(super) fn strike_nearest(&mut self, cid: CitizenId) -> bool {
        if self.is_keeper(cid) {
            return false;
        }
        let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
            return false;
        };
        let victim = self.victim_near(cid, at);
        let Some(victim) = victim else {
            return false;
        };
        self.commit_crime(CrimeKind::Assault, cid, Some(victim));
        self.bruise_citizen(victim, HIT_DAMAGE, Death::Beaten);
        true
    }

    /// Investigates, and frees prisoners whose days are served.
    pub(super) fn update_justice(&mut self) {
        if self.tick % JUSTICE_PERIOD != 17 {
            return;
        }
        self.release_prisoners();
        self.release_caged();
        let sheriff = self.holder(Post::Sheriff);
        for i in 0..self.crimes.len() {
            let crime = &mut self.crimes[i];
            if crime.fate.is_none() && self.citizens.get(crime.culprit).is_none() {
                crime.fate = Some(Fate::Gone);
                continue;
            }
            if crime.solved || sheriff.is_none() || sheriff == Some(crime.culprit) {
                continue;
            }
            let passes = 1 + crime.witnesses.len() as u64;
            crime.progress += JUSTICE_PERIOD * passes;
            if crime.progress >= INVESTIGATE_TICKS {
                crime.solved = true;
                let (id, culprit, kind) = (crime.id, crime.culprit, crime.kind);
                self.events.push(Event::CrimeSolved { crime: id, culprit });
                self.note_solved(kind, culprit);
            }
        }
        if self.judge.on && sheriff.is_some() {
            self.judge_by_ladder();
        }
    }

    /// Jails each waiting culprit who is at large, oldest crime first; one
    /// with no cell to go to waits.
    fn judge_by_ladder(&mut self) {
        let waiting: Vec<(u32, CitizenId)> = self
            .crimes
            .iter()
            .filter(|c| c.awaiting())
            .map(|c| (c.id, c.culprit))
            .collect();
        for (crime, culprit) in waiting {
            if self.citizens.get(culprit).is_none_or(|c| c.jail.is_some()) {
                continue;
            }
            let rung = usize::from(self.offences(culprit)).min(self.judge.days.len() - 1);
            self.sentence(crime, Verdict::Jail(self.judge.days[rung]));
        }
    }

    fn note_solved(&mut self, kind: CrimeKind, culprit: CitizenId) {
        let person = self.citizens.get(culprit).and_then(|c| c.person);
        if let (CrimeKind::Assault, Some(person)) = (kind, person) {
            self.chronicle(Happened::ColonyAssault { person });
        }
    }

    fn release_prisoners(&mut self) {
        let now = self.tick;
        let freed: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.jail
                    .is_some_and(|j| now >= j.until || !self.cell_is_jail(j.cell))
            })
            .map(|(id, _)| id)
            .collect();
        for cid in freed {
            let c = self.citizens.get_mut(cid).expect("live");
            if c.jail.take().is_some_and(|j| now >= j.until) {
                let who = self.who(cid);
                if let Some(r) = self.judge.records.get_mut(&who) {
                    r.reformed_until = now + r.spell;
                }
            }
            self.events.push(Event::Released { citizen: cid });
        }
    }

    /// Carries out the player's judgement on a named culprit.
    pub(super) fn sentence(&mut self, crime: u32, verdict: Verdict) {
        let Some(i) = self.crimes.iter().position(|c| c.id == crime) else {
            return;
        };
        if !self.crimes[i].awaiting() {
            return;
        }
        let culprit = self.crimes[i].culprit;
        let Some(at) = self.citizens.get(culprit).map(|c| c.pos) else {
            return;
        };
        let fate = match verdict {
            Verdict::Pardon => Fate::Pardoned,
            Verdict::Jail(days) => {
                let days = days.clamp(1, MAX_JAIL_DAYS);
                let Some(&cell) = self.free_cells(at).first() else {
                    return;
                };
                if self.played() == Some(culprit) {
                    self.live_on();
                }
                self.abandon(culprit);
                self.unpack(culprit);
                let until = self.tick + u64::from(days) * DAY_TICKS;
                let c = self.citizens.get_mut(culprit).expect("live");
                c.jail = Some(Jail { cell, until, crime });
                let spell = spell_ticks(days, c.mind.facet(Facet::Temper));
                let who = self.who(culprit);
                self.judge.records.entry(who).or_default().spell = spell;
                Fate::Jailed(days)
            }
            Verdict::Exile => {
                self.exile(culprit);
                Fate::Exiled
            }
        };
        self.crimes[i].fate = Some(fate);
        if fate != Fate::Exiled {
            let who = self.who(culprit);
            let r = self.judge.records.entry(who).or_default();
            r.offences = r.offences.saturating_add(1);
        }
        self.events.push(Event::Sentenced { crime, verdict });
    }

    pub(super) fn exile(&mut self, cid: CitizenId) {
        self.abandon(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        self.unpack(cid);
        let citizen = self.citizens.remove(cid).expect("live");
        if let Some(person) = citizen.person {
            self.exiled.push(person);
            self.belongings.remove(&person);
            self.chronicle(Happened::ColonyExile { person });
        }
        self.reach_version += 1;
        self.note_death();
    }

    /// A prisoner walks back to their cell when they are out of it.
    pub(super) fn work_jail(&mut self, cid: CitizenId) {
        let c = self.citizens.get(cid).expect("live");
        let cell = c.jail.expect("called for prisoners").cell;
        if c.pos == cell {
            return;
        }
        let start = c.pos;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self
            .search
            .best(&self.map, start, &mut path, 0, |p| {
                (p == cell).then_some((0, ()))
            })
            .is_some();
        let c = self.citizens.get_mut(cid).expect("live");
        if found {
            c.path = path;
        } else {
            c.jail = None;
            self.events.push(Event::Released { citizen: cid });
        }
    }

    pub(super) fn hash_justice(&self, h: &mut super::Fnv) {
        for c in &self.crimes {
            h.write(super::pack(&[(u64::from(c.id), 8), (c.kind as u64, 0)]));
            h.write(c.tick);
            h.pos(c.at);
            h.write(u64::from(c.culprit.index()));
            h.write(c.witnesses.len() as u64);
            h.write(c.progress);
            h.write(u64::from(c.solved));
            h.write(c.fate.map_or(0, Fate::code));
        }
        h.write(u64::from(self.next_crime));
        h.write(u64::from(self.judge.on));
        h.write(u64::from(u32::from_le_bytes(self.judge.days)));
        for (who, r) in &self.judge.records {
            h.write(match *who {
                Who::Person(p) => u64::from(p) << 1,
                Who::Citizen(c) => u64::from(c.index()) << 1 | 1,
            });
            h.write(u64::from(r.offences));
            h.write(r.spell);
            h.write(r.reformed_until);
        }
        for &p in &self.exiled {
            h.write(u64::from(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::body::{BodyPart, Wound};
    use crate::{Area, Command, Map, Rng};

    const Z: i32 = 10;

    fn town(n: usize) -> World {
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        w.submit(Command::SetAutoJudge { on: false });
        for i in 0..n {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(3 + 2 * i as i32, 3, Z),
            });
        }
        w.step();
        w
    }

    fn ids(w: &World) -> Vec<CitizenId> {
        w.citizens.iter().map(|(id, _)| id).collect()
    }

    fn sheriff(w: &mut World, who: CitizenId) {
        w.submit(Command::Appoint {
            post: Post::Sheriff,
            citizen: who,
        });
        w.step();
    }

    fn cell(w: &mut World, at: Pos) {
        w.submit(Command::SetZone {
            area: Area::new(at, at),
            zone: Some(ZoneKind::Jail),
        });
        w.step();
    }

    fn solve(w: &mut World) {
        for _ in 0..DAY_TICKS * 3 {
            w.step();
            if w.crimes.iter().all(|c| c.solved) {
                return;
            }
        }
    }

    #[test]
    fn theft_takes_one_unit_and_needs_a_pile_in_reach() {
        let mut w = town(2);
        let t = ids(&w)[0];
        w.steal(t);
        assert!(w.crimes.is_empty(), "no stockpile, no theft");
        let at = Pos::new(4, 4, Z);
        w.submit(Command::AddGoods {
            at,
            material: crate::material::WOOD,
            amount: 5,
        });
        w.submit(Command::SetStockpile {
            area: Area::new(at, at),
            on: true,
        });
        w.step();
        w.steal(t);
        assert_eq!(w.crimes.len(), 1);
        assert_eq!(w.crimes[0].kind, CrimeKind::Theft);
        assert_eq!(w.piles[&at].amount, 4);
        assert!(!w.crimes[0].witnesses.contains(&w.crimes[0].culprit_name));
    }

    #[test]
    fn assault_hits_the_nearest_within_three_and_not_beyond() {
        let mut w = town(1);
        let t = ids(&w)[0];
        assert!(!w.strike_nearest(t));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(14, 14, Z),
        });
        w.step();
        assert!(!w.strike_nearest(t));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(5, 3, Z),
        });
        w.step();
        assert!(w.strike_nearest(t));
        assert_eq!(w.crimes[0].kind, CrimeKind::Assault);
        assert!(w.crimes[0].victim.is_some());
    }

    #[test]
    fn a_beating_that_kills_is_logged_as_beaten_and_starts_no_recovery() {
        let mut w = town(2);
        let c = ids(&w);
        for part in [
            BodyPart::Head,
            BodyPart::Torso,
            BodyPart::Arm,
            BodyPart::Leg,
        ] {
            for wound in [Wound::Cut, Wound::Break, Wound::Burn] {
                w.citizens
                    .get_mut(c[1])
                    .unwrap()
                    .body
                    .hurt_part(part, wound, 1);
            }
        }
        assert!(!w.citizens.get(c[1]).unwrap().body.needs_care());
        w.events.clear();
        assert!(w.strike_nearest(c[0]));
        assert!(w.citizens.get(c[1]).is_none());
        let causes: Vec<_> = w
            .events()
            .iter()
            .filter_map(|e| match e {
                Event::CitizenDied { cause, .. } => Some(*cause),
                _ => None,
            })
            .collect();
        assert_eq!(causes, [Death::Beaten]);
        assert_eq!(w.recovery_days_left(), 0);
    }

    #[test]
    fn witnesses_are_within_twelve_on_the_same_level_and_never_the_culprit() {
        let mut w = town(3);
        let c = ids(&w);
        w.commit_crime(CrimeKind::Theft, c[0], None);
        let crime = &w.crimes[0];
        assert!(crime.witnesses.len() <= 2);
        assert!(!crime.witnesses.contains(&crime.culprit_name));
        let far = Pos::new(3 + 13, 3, Z);
        w.submit(Command::SpawnCitizen { at: far });
        w.step();
        let before = w.crimes[0].witnesses.len();
        w.commit_crime(CrimeKind::Theft, c[0], None);
        assert_eq!(w.crimes[1].witnesses.len(), before);
    }

    #[test]
    fn nobody_is_named_without_a_sheriff_and_a_culprit_sheriff_never_solves() {
        let mut w = town(3);
        let c = ids(&w);
        w.commit_crime(CrimeKind::Theft, c[0], None);
        for _ in 0..DAY_TICKS * 2 {
            w.step();
        }
        assert!(!w.crimes[0].solved);
        sheriff(&mut w, c[0]);
        for _ in 0..DAY_TICKS * 2 {
            w.step();
        }
        assert!(!w.crimes[0].solved, "the culprit cannot investigate");
        sheriff(&mut w, c[1]);
        solve(&mut w);
        assert!(w.crimes[0].solved && w.crimes[0].awaiting());
    }

    #[test]
    fn witnesses_make_the_sheriff_faster() {
        let mut alone = town(2);
        let c = ids(&alone);
        sheriff(&mut alone, c[1]);
        alone.commit_crime(CrimeKind::Theft, c[0], None);
        alone.crimes[0].witnesses.clear();
        let mut seen = town(2);
        let d = ids(&seen);
        sheriff(&mut seen, d[1]);
        seen.commit_crime(CrimeKind::Theft, d[0], None);
        seen.crimes[0].witnesses = vec!["A".into(), "B".into(), "C".into()];
        let time = |w: &mut World| {
            let start = w.tick;
            while !w.crimes[0].solved && w.tick < start + DAY_TICKS * 3 {
                w.step();
            }
            w.tick - start
        };
        let slow = time(&mut alone);
        let fast = time(&mut seen);
        assert!(fast < slow, "{fast} vs {slow}");
        assert!(slow >= DAY_TICKS / 2);
    }

    #[test]
    fn a_later_sheriff_solves_old_crimes() {
        let mut w = town(3);
        let c = ids(&w);
        w.commit_crime(CrimeKind::Assault, c[0], Some(c[2]));
        for _ in 0..DAY_TICKS {
            w.step();
        }
        assert!(!w.crimes[0].solved);
        sheriff(&mut w, c[1]);
        solve(&mut w);
        assert!(w.crimes[0].solved);
    }

    #[test]
    fn a_sentence_is_ignored_unless_the_crime_is_solved_and_open() {
        let mut w = town(3);
        let c = ids(&w);
        w.commit_crime(CrimeKind::Theft, c[0], None);
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Pardon,
        });
        w.submit(Command::Sentence {
            crime: 99,
            verdict: Verdict::Pardon,
        });
        w.step();
        assert!(w.crimes[0].fate.is_none());
        sheriff(&mut w, c[1]);
        solve(&mut w);
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Pardon,
        });
        w.step();
        assert_eq!(w.crimes[0].fate, Some(Fate::Pardoned));
        assert!(w.citizens.get(c[0]).is_some());
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Exile,
        });
        w.step();
        assert_eq!(w.crimes[0].fate, Some(Fate::Pardoned));
        assert!(w.citizens.get(c[0]).is_some());
    }

    #[test]
    fn jail_needs_a_cell_then_holds_and_releases() {
        let mut w = town(3);
        let c = ids(&w);
        sheriff(&mut w, c[1]);
        w.commit_crime(CrimeKind::Theft, c[0], None);
        solve(&mut w);
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Jail(2),
        });
        w.step();
        assert!(w.crimes[0].fate.is_none(), "no cell, no jailing");
        cell(&mut w, Pos::new(10, 10, Z));
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Jail(2),
        });
        w.step();
        assert_eq!(w.crimes[0].fate, Some(Fate::Jailed(2)));
        let j = w.citizens.get(c[0]).unwrap().jail.expect("jailed");
        assert_eq!(j.cell, Pos::new(10, 10, Z));
        assert!(w.free_cells(w.citizens.get(c[0]).unwrap().pos).is_empty());
        let mut freed = false;
        for _ in 0..DAY_TICKS * 3 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
            if w.events.iter().any(|e| matches!(e, Event::Released { .. })) {
                freed = true;
                break;
            }
        }
        assert!(freed);
        assert!(w.citizens.get(c[0]).unwrap().jail.is_none());
        assert!(w.tick >= j.until);
    }

    #[test]
    fn clearing_the_cell_frees_the_prisoner() {
        let mut w = town(3);
        let c = ids(&w);
        sheriff(&mut w, c[1]);
        cell(&mut w, Pos::new(10, 10, Z));
        w.commit_crime(CrimeKind::Theft, c[0], None);
        solve(&mut w);
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Jail(10),
        });
        w.step();
        assert!(w.citizens.get(c[0]).unwrap().jail.is_some());
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(10, 10, Z), Pos::new(10, 10, Z)),
            zone: None,
        });
        for _ in 0..JUSTICE_PERIOD * 2 {
            w.step();
        }
        assert!(w.citizens.get(c[0]).unwrap().jail.is_none());
    }

    #[test]
    fn exile_removes_the_citizen_for_good() {
        let mut w = town(3);
        let c = ids(&w);
        sheriff(&mut w, c[1]);
        w.commit_crime(CrimeKind::Assault, c[0], Some(c[2]));
        solve(&mut w);
        let h = w.state_hash();
        w.submit(Command::Sentence {
            crime: 0,
            verdict: Verdict::Exile,
        });
        w.step();
        assert!(w.citizens.get(c[0]).is_none());
        assert_eq!(w.crimes[0].fate, Some(Fate::Exiled));
        assert_ne!(w.state_hash(), h);
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn a_culprit_who_dies_gets_fate_gone() {
        let mut w = town(3);
        let c = ids(&w);
        w.commit_crime(CrimeKind::Theft, c[0], None);
        w.exile(c[0]);
        for _ in 0..JUSTICE_PERIOD * 2 {
            w.step();
        }
        assert_eq!(w.crimes[0].fate, Some(Fate::Gone));
    }

    #[test]
    fn crimes_are_in_the_hash_and_the_save() {
        let mut w = town(3);
        let c = ids(&w);
        let h = w.state_hash();
        sheriff(&mut w, c[1]);
        w.commit_crime(CrimeKind::Assault, c[0], Some(c[2]));
        w.step();
        assert_ne!(w.state_hash(), h);
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.crimes, w.crimes);
        assert_eq!(loaded.state_hash(), w.state_hash());
    }

    mod pinned {
        use super::*;
        use crate::world::testkit::{self, Z as HZ, hall};

        fn at(w: &mut World, x: i32, y: i32) -> CitizenId {
            testkit::citizen(w, x, y)
        }

        fn stock(w: &mut World, x: i32, y: i32) -> Pos {
            let p = Pos::new(x, y, HZ);
            w.submit(Command::AddGoods {
                at: p,
                material: crate::material::WOOD,
                amount: 5,
            });
            w.submit(Command::SetStockpile {
                area: Area::new(p, p),
                on: true,
            });
            w.step();
            p
        }

        #[test]
        fn names_and_fate_codes_are_pinned() {
            assert_eq!(CrimeKind::Theft.name(), "Theft");
            assert_eq!(CrimeKind::Assault.name(), "Assault");
            assert_eq!(Fate::Jailed(5).code(), 15);
            assert_eq!(Fate::Exiled.code(), 1);
            assert_eq!(Fate::Pardoned.code(), 2);
            assert_eq!(Fate::Gone.code(), 3);
        }

        #[test]
        fn crimes_lists_what_was_written_down() {
            let mut w = hall();
            let a = at(&mut w, 10, 10);
            assert!(w.crimes().is_empty());
            w.commit_crime(CrimeKind::Theft, a, None);
            assert_eq!(w.crimes().len(), 1);
            assert_eq!(w.crimes()[0].culprit, a);
        }

        #[test]
        fn witnesses_stand_within_range_on_the_same_level() {
            let mut w = hall();
            let a = at(&mut w, 14, 5);
            for (x, y) in [(14 + 12, 5), (14, 5 + 10), (14 - 12, 5), (14 + 12, 5 + 10)] {
                at(&mut w, x, y);
            }
            for (x, y) in [(14 + 13, 5), (14 - 13, 5), (14 + 13, 5 + 11)] {
                at(&mut w, x, y);
            }
            w.add_citizen(Pos::new(14, 5, HZ + 1), None);
            w.commit_crime(CrimeKind::Theft, a, None);
            assert_eq!(w.crimes[0].witnesses.len(), 4);
            assert_eq!(WITNESS_RANGE, 12);
        }

        #[test]
        fn crime_ids_count_up_and_old_settled_ones_go_first() {
            let mut w = hall();
            let a = at(&mut w, 10, 10);
            for _ in 0..MAX_CRIMES - 1 {
                w.commit_crime(CrimeKind::Theft, a, None);
            }
            w.crimes[1].fate = Some(Fate::Pardoned);
            w.commit_crime(CrimeKind::Theft, a, None);
            assert_eq!(w.crimes.len(), MAX_CRIMES);
            assert!(w.crimes.iter().enumerate().all(|(i, c)| c.id == i as u32));
            w.commit_crime(CrimeKind::Theft, a, None);
            assert_eq!(w.crimes.len(), MAX_CRIMES);
            assert_eq!(w.crimes[0].id, 0);
            assert_eq!(w.crimes[1].id, 2);
            assert_eq!(w.crimes[MAX_CRIMES - 1].id, MAX_CRIMES as u32);
        }

        fn thief_takes_from(piles: &[(i32, i32)]) -> Option<(i32, i32)> {
            let mut w = hall();
            let t = at(&mut w, 10, 11);
            let ps: Vec<Pos> = piles
                .iter()
                .map(|&(dx, dy)| stock(&mut w, 10 + dx, 11 + dy))
                .collect();
            let version = w.goods_version;
            w.steal(t);
            let taken = ps
                .iter()
                .position(|p| w.piles.get(p).is_none_or(|q| q.amount == 4));
            if taken.is_some() {
                assert_eq!(w.goods_version, version + 1);
                assert_eq!(w.crimes.len(), 1);
            } else {
                assert!(w.crimes.is_empty());
            }
            taken.map(|i| piles[i])
        }

        #[test]
        fn thieves_take_from_the_nearest_pile_in_reach() {
            assert_eq!(thief_takes_from(&[(3, 0), (0, -7)]), Some((3, 0)));
            assert_eq!(thief_takes_from(&[(5, 0), (-7, 0)]), Some((5, 0)));
            assert_eq!(thief_takes_from(&[(0, 4), (0, -9)]), Some((0, 4)));
            assert_eq!(thief_takes_from(&[(10, 0)]), Some((10, 0)));
            assert_eq!(thief_takes_from(&[(0, -10)]), Some((0, -10)));
            assert_eq!(thief_takes_from(&[(11, 0)]), None);
            assert_eq!(thief_takes_from(&[(0, -11)]), None);
        }

        #[test]
        fn thieves_skip_piles_outside_the_stockpile_or_reserved_or_upstairs() {
            let mut w = hall();
            let t = at(&mut w, 10, 10);
            let loose = Pos::new(11, 10, HZ);
            w.submit(Command::AddGoods {
                at: loose,
                material: crate::material::WOOD,
                amount: 5,
            });
            w.step();
            w.steal(t);
            assert!(w.crimes.is_empty());
            let held = stock(&mut w, 12, 10);
            let reserved = w.piles[&held].amount;
            w.piles.get_mut(&held).expect("pile").reserved = reserved;
            w.steal(t);
            assert!(w.crimes.is_empty());
            let up = Pos::new(10, 11, HZ + 1);
            w.map.set(
                up,
                crate::Tile::new(crate::material::STONE, crate::Shape::Floor),
            );
            w.submit(Command::AddGoods {
                at: up,
                material: crate::material::WOOD,
                amount: 5,
            });
            w.submit(Command::SetStockpile {
                area: Area::new(up, up),
                on: true,
            });
            w.step();
            w.steal(t);
            assert!(w.crimes.is_empty());
        }

        fn victim_of(others: &[(i32, i32)]) -> Option<usize> {
            let mut w = hall();
            let t = at(&mut w, 10, 10);
            let ids: Vec<CitizenId> = others.iter().map(|&(x, y)| at(&mut w, x, y)).collect();
            if !w.strike_nearest(t) {
                assert!(w.crimes.is_empty());
                return None;
            }
            let name = w.crimes[0].victim.clone();
            ids.iter().position(|&id| name == Some(w.name_of(id)))
        }

        #[test]
        fn blows_land_on_the_nearest_within_three() {
            assert_eq!(victim_of(&[(12, 10), (7, 10)]), Some(0));
            assert_eq!(victim_of(&[(10, 12), (10, 7)]), Some(0));
            assert_eq!(victim_of(&[(13, 10), (11, 11)]), Some(1));
            assert_eq!(victim_of(&[(13, 10)]), Some(0));
            assert_eq!(victim_of(&[(10, 13)]), Some(0));
            assert_eq!(victim_of(&[(14, 10)]), None);
            assert_eq!(victim_of(&[(10, 14)]), None);
            let mut w = hall();
            let t = at(&mut w, 10, 10);
            w.add_citizen(Pos::new(10, 10, HZ + 1), None);
            assert!(!w.strike_nearest(t));
        }

        #[test]
        fn investigation_adds_a_pass_for_each_witness() {
            let mut w = hall();
            let (a, b) = (at(&mut w, 10, 10), at(&mut w, 11, 10));
            w.commit_crime(CrimeKind::Theft, a, None);
            w.crimes[0].witnesses = vec!["A".into(), "B".into()];
            w.commit_crime(CrimeKind::Theft, a, None);
            w.crimes[1].witnesses.clear();
            w.posts[Post::Sheriff.code()] = Some(b);
            w.tick = 17;
            w.update_justice();
            assert_eq!(w.crimes[0].progress, JUSTICE_PERIOD * 3);
            assert_eq!(w.crimes[1].progress, JUSTICE_PERIOD);
        }

        #[test]
        fn a_solved_assault_is_chronicled_but_theft_is_not() {
            let mut w = hall();
            let folk = testkit::folk(&mut w, 2);
            let (a, b) = (folk[0].0, folk[1].0);
            w.posts[Post::Sheriff.code()] = Some(b);
            w.commit_crime(CrimeKind::Theft, a, None);
            w.crimes[0].progress = INVESTIGATE_TICKS;
            let before = w.people.history.len();
            w.tick = 17;
            w.update_justice();
            assert!(w.crimes[0].solved);
            assert_eq!(w.people.history.len(), before);
            w.commit_crime(CrimeKind::Assault, a, Some(b));
            w.crimes[1].progress = INVESTIGATE_TICKS;
            w.update_justice();
            assert_eq!(w.people.history.len(), before + 1);
        }

        #[test]
        fn jail_and_exile_do_their_bookkeeping() {
            let mut w = hall();
            let folk = testkit::folk(&mut w, 2);
            let (a, b) = (folk[0].0, folk[1].0);
            let cell = Pos::new(30, 10, HZ);
            w.submit(Command::SetZone {
                area: Area::new(cell, cell),
                zone: Some(ZoneKind::Jail),
            });
            w.step();
            w.posts[Post::Sheriff.code()] = Some(b);
            w.commit_crime(CrimeKind::Theft, a, None);
            w.crimes[0].solved = true;
            w.sentence(0, Verdict::Jail(2));
            let j = w.citizens.get(a).expect("live").jail.expect("jailed");
            assert_eq!(j.until, w.tick + 2 * DAY_TICKS);
            let reach = w.reach_version;
            let history = w.people.history.len();
            w.commit_crime(CrimeKind::Theft, b, None);
            w.crimes[1].solved = true;
            w.sentence(1, Verdict::Exile);
            assert_eq!(w.reach_version, reach + 1);
            assert_eq!(w.people.history.len(), history + 1);
            assert_eq!(w.exiled.len(), 1);
        }

        #[test]
        fn prisoners_walk_back_to_the_cell_or_are_let_go() {
            let mut w = hall();
            let a = at(&mut w, 10, 10);
            let cell = Pos::new(20, 10, HZ);
            let jail = Jail {
                cell,
                until: 99999,
                crime: 0,
            };
            w.citizens.get_mut(a).expect("live").jail = Some(jail);
            w.work_jail(a);
            let path = &w.citizens.get(a).expect("live").path;
            assert!(path.contains(&cell));
            assert!(w.citizens.get(a).expect("live").jail.is_some());
            w.citizens.get_mut(a).expect("live").pos = cell;
            w.citizens.get_mut(a).expect("live").path.clear();
            w.work_jail(a);
            assert!(w.citizens.get(a).expect("live").path.is_empty());
            assert!(w.citizens.get(a).expect("live").jail.is_some());
            let walled = Pos::new(45, 10, HZ);
            let c = w.citizens.get_mut(a).expect("live");
            c.pos = Pos::new(10, 10, HZ);
            c.jail = Some(Jail {
                cell: walled,
                ..jail
            });
            w.work_jail(a);
            assert!(w.citizens.get(a).expect("live").jail.is_none());
            assert!(w.events.iter().any(|e| matches!(e, Event::Released { .. })));
        }

        /// A hall with a sheriff, one thief and the judge on.
        fn court() -> (World, CitizenId) {
            let mut w = hall();
            let thief = at(&mut w, 10, 10);
            let sheriff = at(&mut w, 12, 10);
            w.posts[Post::Sheriff.code()] = Some(sheriff);
            assert!(w.auto_judge(), "on in a new world");
            (w, thief)
        }

        fn jail_cell(w: &mut World, on: bool) {
            let cell = Pos::new(30, 10, HZ);
            w.submit(Command::SetZone {
                area: Area::new(cell, cell),
                zone: on.then_some(ZoneKind::Jail),
            });
            w.apply_pending();
        }

        fn solved_theft(w: &mut World, thief: CitizenId) -> usize {
            w.commit_crime(CrimeKind::Theft, thief, None);
            let i = w.crimes.len() - 1;
            w.crimes[i].solved = true;
            i
        }

        fn pass(w: &mut World) {
            w.tick += JUSTICE_PERIOD - w.tick % JUSTICE_PERIOD + 17;
            w.update_justice();
        }

        fn serve_out(w: &mut World, who: CitizenId) {
            w.tick = w.citizens.get(who).unwrap().jail.expect("jailed").until;
            pass(w);
            assert!(w.citizens.get(who).unwrap().jail.is_none());
        }

        #[test]
        fn the_judge_waits_for_a_cell_and_climbs_the_ladder() {
            let (mut w, thief) = court();
            solved_theft(&mut w, thief);
            pass(&mut w);
            assert!(w.crimes[0].awaiting(), "no cell yet");
            jail_cell(&mut w, true);
            for (n, days) in [2, 5, 10, 20, 20].into_iter().enumerate() {
                if n > 0 {
                    solved_theft(&mut w, thief);
                }
                pass(&mut w);
                assert_eq!(w.crimes[n].fate, Some(Fate::Jailed(days)), "offence {n}");
                assert_eq!(w.offences(thief), n as u16 + 1);
                serve_out(&mut w, thief);
            }
        }

        #[test]
        fn a_prisoner_is_not_judged_again_until_out() {
            let (mut w, thief) = court();
            jail_cell(&mut w, true);
            solved_theft(&mut w, thief);
            solved_theft(&mut w, thief);
            pass(&mut w);
            pass(&mut w);
            assert_eq!(w.crimes[0].fate, Some(Fate::Jailed(2)));
            assert!(w.crimes[1].awaiting());
            // Released and taken straight back for the next one.
            w.tick = w.citizens.get(thief).unwrap().jail.expect("jailed").until;
            pass(&mut w);
            assert_eq!(w.crimes[1].fate, Some(Fate::Jailed(5)));
        }

        #[test]
        fn nothing_is_sentenced_by_itself_with_the_switch_off_or_no_sheriff() {
            let (mut w, thief) = court();
            jail_cell(&mut w, true);
            solved_theft(&mut w, thief);
            w.submit(Command::SetAutoJudge { on: false });
            w.apply_pending();
            pass(&mut w);
            assert!(w.crimes[0].awaiting());
            w.submit(Command::SetAutoJudge { on: true });
            w.apply_pending();
            w.posts[Post::Sheriff.code()] = None;
            pass(&mut w);
            assert!(w.crimes[0].awaiting());
        }

        #[test]
        fn the_players_jail_days_are_used_and_kept_in_range() {
            let (mut w, thief) = court();
            jail_cell(&mut w, true);
            let h = w.state_hash();
            for (rung, days) in [(0, 7), (1, 0), (2, 99), (4, 3)] {
                w.submit(Command::SetJailDays { rung, days });
            }
            w.apply_pending();
            assert_eq!(w.jail_days(), [7, 1, 30, 20]);
            assert_ne!(w.state_hash(), h);
            solved_theft(&mut w, thief);
            pass(&mut w);
            assert_eq!(w.crimes[0].fate, Some(Fate::Jailed(7)));
        }

        #[test]
        fn a_pardon_counts_as_an_offence() {
            let (mut w, thief) = court();
            let i = solved_theft(&mut w, thief);
            w.sentence(i as u32, Verdict::Pardon);
            assert_eq!(w.offences(thief), 1);
            assert!(!w.reformed(thief));
        }

        #[test]
        fn a_served_term_leaves_them_reformed_for_a_spell() {
            let (mut w, thief) = court();
            jail_cell(&mut w, true);
            solved_theft(&mut w, thief);
            pass(&mut w);
            assert!(!w.reformed(thief), "not while still inside");
            serve_out(&mut w, thief);
            let spell = spell_ticks(2, w.citizens.get(thief).unwrap().mind.facet(Facet::Temper));
            let out = w.tick;
            assert!(w.reformed(thief));
            w.tick = out + spell - 1;
            assert!(w.reformed(thief));
            w.tick = out + spell;
            assert!(!w.reformed(thief));
        }

        #[test]
        fn getting_out_by_losing_the_cell_reforms_nobody() {
            let (mut w, thief) = court();
            jail_cell(&mut w, true);
            solved_theft(&mut w, thief);
            pass(&mut w);
            jail_cell(&mut w, false);
            pass(&mut w);
            assert!(w.citizens.get(thief).unwrap().jail.is_none());
            assert!(!w.reformed(thief));
        }

        #[test]
        fn the_spell_grows_with_the_term_and_shrinks_with_a_hot_temper() {
            assert_eq!(spell_ticks(2, 10), 6 * DAY_TICKS);
            assert_eq!(spell_ticks(20, 10), 60 * DAY_TICKS);
            assert!(spell_ticks(5, 16) < spell_ticks(5, 10));
            assert!(spell_ticks(5, 4) > spell_ticks(5, 10));
            assert_eq!(spell_ticks(2, 40), 3 * DAY_TICKS);
        }

        #[test]
        fn a_person_keeps_their_record_through_a_journey() {
            let mut w = hall();
            let (a, person) = testkit::folk(&mut w, 1)[0];
            w.commit_crime(CrimeKind::Theft, a, None);
            w.crimes[0].solved = true;
            w.sentence(0, Verdict::Pardon);
            w.citizens.remove(a);
            let back = w.add_citizen(Pos::new(2, 2, HZ), Some(person));
            assert_eq!(w.offences(back), 1);
        }

        #[test]
        fn the_judge_and_records_survive_a_save_and_older_saves_load_with_it_off() {
            let (mut w, thief) = court();
            w.set_jail_days(3, 25);
            let i = solved_theft(&mut w, thief);
            w.sentence(i as u32, Verdict::Pardon);
            let loaded = World::load_bytes(&w.save_bytes()).expect("loads");
            assert_eq!(loaded.judge, w.judge);
            assert_eq!(loaded.state_hash(), w.state_hash());
            let old = World::load_bytes(&hall().save_bytes_as(85)).expect("an old save loads");
            assert!(!old.auto_judge());
            assert_eq!(old.jail_days(), LADDER);
        }

        #[test]
        fn the_crime_hash_tells_ids_and_kinds_apart() {
            let hash = |id: u32, kind: CrimeKind| {
                let mut w = hall();
                let a = at(&mut w, 10, 10);
                w.commit_crime(kind, a, None);
                w.crimes[0].id = id;
                let mut h = crate::world::Fnv::new();
                w.hash_justice(&mut h);
                h.finish()
            };
            assert_ne!(hash(1, CrimeKind::Theft), hash(0, CrimeKind::Assault));
            assert_ne!(hash(0, CrimeKind::Theft), hash(0, CrimeKind::Assault));
            assert_ne!(hash(0, CrimeKind::Theft), hash(1, CrimeKind::Theft));
            let mut h = crate::world::Fnv::new();
            hall().hash_justice(&mut h);
            assert_ne!(h.finish(), crate::world::Fnv::new().finish());
        }
    }
}

#[cfg(test)]
mod measure {
    use super::*;
    use crate::world::mood::ThoughtKind;
    use crate::world::testkit::{self, Z, hall};
    use crate::{Area, Command, DAY_TICKS};

    const DAYS: u64 = 60;
    const WINDOW: u64 = 10 * DAY_TICKS;

    #[derive(Default)]
    struct Tally {
        crimes: usize,
        locked_up: usize,
        releases: usize,
        after: usize,
        solved: usize,
    }

    /// Eight people in a hall, made as grim as each other, each fed and
    /// whole. `serve` jails by the ladder; otherwise every case is
    /// pardoned and the same term is only counted off.
    fn run(seed: u64, serve: bool, t: &mut Tally) {
        let mut w = hall();
        w.set_migration(false);
        let ids: Vec<CitizenId> = testkit::folk(&mut w, 9).iter().map(|f| f.0).collect();
        w.tick = seed * 100_003;
        w.submit(Command::SetAutoJudge { on: false });
        let store = Area::new(Pos::new(0, 4, Z), Pos::new(9, 6, Z));
        for at in store.positions() {
            w.submit(Command::AddGoods {
                at,
                material: crate::material::WOOD,
                amount: 50,
            });
        }
        w.submit(Command::SetStockpile {
            area: store,
            on: true,
        });
        w.submit(Command::SetZone {
            area: Area::new(Pos::new(30, 8, Z), Pos::new(37, 8, Z)),
            zone: Some(ZoneKind::Jail),
        });
        w.submit(Command::Appoint {
            post: Post::Sheriff,
            citizen: ids[8],
        });
        w.step();
        let start = w.tick;
        let mut seen = 0;
        let mut times = vec![0usize; ids.len()];
        let mut releases: Vec<(CitizenId, u64)> = Vec::new();
        let mut done: Vec<(CitizenId, u64)> = Vec::new();
        while w.tick < start + DAYS * DAY_TICKS {
            if w.tick.is_multiple_of(25) {
                let now = w.tick;
                for (i, &id) in ids.iter().enumerate() {
                    let Some(c) = w.citizens.get_mut(id) else {
                        continue;
                    };
                    c.needs = Default::default();
                    c.body = Default::default();
                    if i < 8 {
                        c.feelings.think(ThoughtKind::SawDeath, now);
                    }
                }
            }
            let open: Vec<(u32, CitizenId)> = w
                .crimes
                .iter()
                .filter(|c| c.awaiting())
                .map(|c| (c.id, c.culprit))
                .collect();
            for (crime, culprit) in open {
                let i = ids.iter().position(|&id| id == culprit).expect("ours");
                if w.citizens.get(culprit).is_none_or(|c| c.jail.is_some()) {
                    continue;
                }
                if releases.iter().any(|r| r.0 == culprit && r.1 > w.tick) {
                    continue;
                }
                let days = LADDER[times[i].min(3)];
                let verdict = if serve {
                    Verdict::Jail(days)
                } else {
                    Verdict::Pardon
                };
                w.submit(Command::Sentence { crime, verdict });
                w.apply_pending();
                times[i] += 1;
                t.solved += 1;
                releases.push((culprit, w.tick + u64::from(days) * DAY_TICKS));
            }
            w.step();
            for c in w.crimes.iter().filter(|c| c.id >= seen) {
                done.push((c.culprit, w.tick));
                if w.citizens.get(c.culprit).is_some_and(|c| c.jail.is_some()) {
                    t.locked_up += 1;
                }
            }
            seen = w.next_crime;
        }
        t.crimes += done.len();
        // Only terms whose whole window fits in the run.
        for &(who, out) in releases.iter().filter(|r| r.1 + WINDOW <= w.tick) {
            t.releases += 1;
            t.after += done
                .iter()
                .filter(|d| d.0 == who && d.1 > out && d.1 <= out + WINDOW)
                .count();
        }
    }

    #[test]
    #[ignore]
    fn jail_curbs_crime() {
        for (name, serve) in [("served", true), ("pardoned", false)] {
            let mut t = Tally::default();
            for seed in 1..=8 {
                run(seed, serve, &mut t);
            }
            println!(
                "{name}: crimes {} judged {} from a cell {} | releases {} crimes in the 10 days after {} ({:.2} a release)",
                t.crimes,
                t.solved,
                t.locked_up,
                t.releases,
                t.after,
                t.after as f64 / t.releases.max(1) as f64
            );
        }
    }
}
