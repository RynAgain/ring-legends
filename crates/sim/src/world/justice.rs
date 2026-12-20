//! Crimes, investigation and punishment. A very unhappy citizen may steal
//! from the stockpile (never from a vault), and a tantrum with nothing to smash may hit a
//! neighbour. The deed is written down with the people who saw it. With a
//! sheriff the culprit is named after a short investigation, faster with
//! witnesses; without one the crime stays unsolved. Nothing is done to a
//! named culprit until the player passes judgement.

use super::mood::WITNESS_RANGE;
use super::{CitizenId, ItemKind, Post, World, ZoneKind};
use crate::atlas::hash;
use crate::{DAY_TICKS, Death, Event, Happened, Pos};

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
        let target = self
            .piles
            .iter()
            .filter(|(p, pile)| {
                self.stockpile.contains(p)
                    && !self.in_vault(**p)
                    && p.z == at.z
                    && pile.amount > pile.reserved
                    && (p.x - at.x).abs().max((p.y - at.y).abs()) <= THEFT_RANGE
            })
            .min_by_key(|(p, _)| ((p.x - at.x).abs() + (p.y - at.y).abs(), **p))
            .map(|(&p, _)| p);
        let Some(p) = target else {
            return;
        };
        self.piles.get_mut(&p).expect("just found").amount -= 1;
        self.goods_version += 1;
        self.prune(p);
        self.commit_crime(CrimeKind::Theft, cid, None);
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
        let victim = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                id != cid
                    && !c.body.needs_care()
                    && c.pos.z == at.z
                    && (c.pos.x - at.x).abs().max((c.pos.y - at.y).abs()) <= HIT_RANGE
            })
            .min_by_key(|(id, c)| ((c.pos.x - at.x).abs() + (c.pos.y - at.y).abs(), id.index()))
            .map(|(id, _)| id);
        let Some(victim) = victim else {
            return false;
        };
        self.commit_crime(CrimeKind::Assault, cid, Some(victim));
        self.bruise_citizen(victim, HIT_DAMAGE, Death::Bled);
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
            self.citizens.get_mut(cid).expect("live").jail = None;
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
                let days = days.clamp(1, 30);
                let Some(&cell) = self.free_cells(at).first() else {
                    return;
                };
                self.abandon(culprit);
                let until = self.tick + u64::from(days) * DAY_TICKS;
                self.citizens.get_mut(culprit).expect("live").jail =
                    Some(Jail { cell, until, crime });
                Fate::Jailed(days)
            }
            Verdict::Exile => {
                self.exile(culprit);
                Fate::Exiled
            }
        };
        self.crimes[i].fate = Some(fate);
        self.events.push(Event::Sentenced { crime, verdict });
    }

    fn exile(&mut self, cid: CitizenId) {
        self.abandon(cid);
        self.disown(cid);
        self.forget_crafter(cid);
        self.drop_ring(cid);
        let citizen = self.citizens.remove(cid).expect("live");
        if let Some(person) = citizen.person {
            self.exiled.push(person);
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
            h.write(u64::from(c.id) << 8 | c.kind as u64);
            h.write(c.tick);
            h.pos(c.at);
            h.write(u64::from(c.culprit.index()));
            h.write(c.witnesses.len() as u64);
            h.write(c.progress);
            h.write(u64::from(c.solved));
            h.write(c.fate.map_or(0, Fate::code));
        }
        h.write(u64::from(self.next_crime));
        for &p in &self.exiled {
            h.write(u64::from(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Command, Map, Rng};

    const Z: i32 = 10;

    fn town(n: usize) -> World {
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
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
}
