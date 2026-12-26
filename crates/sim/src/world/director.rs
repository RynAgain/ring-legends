//! The storyteller (see 14). Raids, sieges, sneaks and megabeasts still
//! pick who comes; the director decides whether they may come now. It
//! holds a threat budget that fills each day with the colony's wealth
//! and with calm, and drains when an event is let through. After
//! colonists are cut down it holds every threat back for a while.

use super::World;
use crate::{DAY_TICKS, SettlementId, YEAR_TICKS};
use std::collections::VecDeque;

/// Decisions the pacing log keeps.
pub const LOG_CAP: usize = 50;
/// Most the budget can hold.
const BUDGET_CAP: u32 = 150;
/// What a new colony starts with.
const BUDGET_START: u32 = 30;
/// Daily fill before wealth and calm.
const FILL_BASE: u32 = 2;
/// Calm days that raise the fill, and the most they add.
const CALM_MAX: u32 = 10;
/// Wealth that one step of the log scale is worth.
const FILL_WEALTH: u64 = 100;

/// How fast the budget fills, and how long threats pause after a loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Difficulty {
    Gentle,
    Standard,
    Harsh,
}

impl Difficulty {
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Gentle => "Gentle",
            Difficulty::Standard => "Standard",
            Difficulty::Harsh => "Harsh",
        }
    }

    pub fn next(self) -> Difficulty {
        match self {
            Difficulty::Gentle => Difficulty::Standard,
            Difficulty::Standard => Difficulty::Harsh,
            Difficulty::Harsh => Difficulty::Gentle,
        }
    }

    /// Percent of the usual daily fill.
    fn fill_percent(self) -> u32 {
        match self {
            Difficulty::Gentle => 50,
            Difficulty::Standard => 100,
            Difficulty::Harsh => 150,
        }
    }

    /// Days threats pause after colonists are cut down.
    pub fn recovery_days(self) -> u64 {
        match self {
            Difficulty::Gentle => 10,
            Difficulty::Standard => 5,
            Difficulty::Harsh => 2,
        }
    }
}

/// How far a siege's diggers may tunnel to reach a colony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SiegeDig {
    /// Sieges never dig; they try ladders, then starve the colony.
    Off,
    /// Diggers tunnel on their own level only.
    Level,
    /// Diggers also dig down and up, slowly. Metal is never dug.
    Full,
}

impl SiegeDig {
    pub const ALL: [SiegeDig; 3] = [SiegeDig::Off, SiegeDig::Level, SiegeDig::Full];

    pub fn name(self) -> &'static str {
        match self {
            SiegeDig::Off => "Off",
            SiegeDig::Level => "Level",
            SiegeDig::Full => "Full",
        }
    }

    /// Whether diggers may tunnel at all.
    pub fn digs(self) -> bool {
        self != SiegeDig::Off
    }

    /// Whether diggers may also change level.
    pub fn digs_levels(self) -> bool {
        self == SiegeDig::Full
    }
}

impl Difficulty {
    /// The siege digging a storyteller gives unless the player picks one.
    pub fn siege_dig(self) -> SiegeDig {
        match self {
            Difficulty::Gentle => SiegeDig::Off,
            Difficulty::Standard => SiegeDig::Level,
            Difficulty::Harsh => SiegeDig::Full,
        }
    }
}

/// What an event the director may let through is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spend {
    Raid(usize),
    Siege(usize),
    Sneak(usize),
    Beast(u8),
}

impl Spend {
    fn cost(self) -> u32 {
        let cost = match self {
            Spend::Raid(size) => 10 + 5 * size as u32,
            Spend::Siege(size) => 30 + 3 * size as u32,
            Spend::Sneak(size) => 5 + 3 * size as u32,
            Spend::Beast(menace) => 10 + 6 * u32::from(menace),
        };
        cost.min(BUDGET_CAP)
    }

    fn name(self) -> &'static str {
        match self {
            Spend::Raid(_) => "raid",
            Spend::Siege(_) => "siege",
            Spend::Sneak(_) => "sneak",
            Spend::Beast(_) => "megabeast",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Director {
    budget: u32,
    difficulty: Difficulty,
    /// The player's pick for siege digging; none follows the difficulty.
    #[serde(default)]
    siege_dig: Option<SiegeDig>,
    /// No raids, sneaks or arrivals while on.
    paused: bool,
    /// Days in a row with no fight on the map.
    calm_days: u32,
    /// Tick before which no threat may be let through.
    recovery_until: u64,
    log: VecDeque<String>,
}

impl Default for Director {
    fn default() -> Director {
        Director {
            budget: BUDGET_START,
            difficulty: Difficulty::Standard,
            siege_dig: None,
            paused: false,
            calm_days: 0,
            recovery_until: 0,
            log: VecDeque::new(),
        }
    }
}

impl Director {
    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        h.write(u64::from(self.budget));
        h.write(self.difficulty as u64);
        h.write(self.siege_dig.map_or(0, |m| 1 + m as u64));
        h.write(u64::from(self.paused));
        h.write(u64::from(self.calm_days));
        h.write(self.recovery_until);
        for line in &self.log {
            h.write(line.len() as u64);
            for b in line.bytes() {
                h.write(u64::from(b));
            }
        }
    }

    fn note(&mut self, line: String) {
        if self.log.len() >= LOG_CAP {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }
}

impl World {
    /// The colony's first year, from settling: no threat but wildlife
    /// reaches it. Each threat source holds its event until the year is
    /// out, so the world's history is the same.
    pub fn in_grace_year(&self) -> bool {
        self.tick < YEAR_TICKS
    }

    pub fn threat_budget(&self) -> u32 {
        self.director.budget
    }

    pub fn difficulty(&self) -> Difficulty {
        self.director.difficulty
    }

    pub fn threats_paused(&self) -> bool {
        self.director.paused
    }

    /// Days of recovery left before threats may come again.
    pub fn recovery_days_left(&self) -> u64 {
        self.director
            .recovery_until
            .saturating_sub(self.tick)
            .div_ceil(DAY_TICKS)
    }

    /// The last decisions, newest first.
    pub fn director_log(&self) -> impl Iterator<Item = &str> {
        self.director.log.iter().rev().map(String::as_str)
    }

    /// How far sieges may dig: the player's pick, else the difficulty's.
    pub fn siege_dig(&self) -> SiegeDig {
        self.director
            .siege_dig
            .unwrap_or_else(|| self.director.difficulty.siege_dig())
    }

    /// Whether the player picked siege digging, or it follows difficulty.
    pub fn siege_dig_picked(&self) -> bool {
        self.director.siege_dig.is_some()
    }

    /// Picks siege digging; none goes back to the difficulty's.
    pub fn set_siege_dig(&mut self, mode: Option<SiegeDig>) {
        self.director.siege_dig = mode;
    }

    pub fn set_difficulty(&mut self, difficulty: Difficulty) {
        self.director.difficulty = difficulty;
    }

    pub(super) fn set_threats_paused(&mut self, on: bool) {
        self.director.paused = on;
    }

    /// Sets the storyteller's budget, so a fixed-seed test can hold
    /// further threats back (0) or let them through (the cap).
    pub fn set_threat_budget_for_tests(&mut self, n: u32) {
        self.director.budget = n;
    }

    /// Daily: the budget fills with wealth (on a log scale) and calm.
    /// It stays put in the grace year, so the threats held through it do
    /// not all land on the first day after.
    pub(super) fn director_day(&mut self) {
        let fighting = !self.bands.is_empty() || !self.monsters.list.is_empty();
        let grace = self.in_grace_year();
        let d = &mut self.director;
        d.calm_days = if fighting {
            0
        } else {
            (d.calm_days + 1).min(CALM_MAX)
        };
        if grace {
            return;
        }
        let wealth = self.wealth_log.last().copied().unwrap_or(0);
        let scale = (1 + wealth / FILL_WEALTH).ilog2();
        let fill = (FILL_BASE + 2 * scale + d.calm_days / 2) * d.difficulty.fill_percent() / 100;
        d.budget = (d.budget + fill).min(BUDGET_CAP);
    }

    /// Colonists were cut down: threats pause for the recovery window.
    pub(super) fn director_loss(&mut self) {
        let days = self.director.difficulty.recovery_days();
        let until = self.tick + days * DAY_TICKS;
        let d = &mut self.director;
        d.recovery_until = d.recovery_until.max(until);
        d.calm_days = 0;
    }

    /// Whether an event may fire now. A refusal is written to the log.
    pub(super) fn director_allows(&mut self, what: Spend, from: Option<SettlementId>) -> bool {
        let why = if self.director.paused {
            "threats are paused".to_owned()
        } else if self.tick < self.director.recovery_until {
            "the colony is recovering".to_owned()
        } else if self.director.budget < what.cost() {
            format!("budget {} is under {}", self.director.budget, what.cost())
        } else {
            return true;
        };
        let line = format!(
            "Day {}: {}{} held back ({why})",
            self.tick / DAY_TICKS,
            what.name(),
            self.words_from(from)
        );
        self.director.note(line);
        false
    }

    /// Takes the cost of an event that went ahead.
    pub(super) fn director_spend(&mut self, what: Spend, from: Option<SettlementId>) {
        let before = self.director.budget;
        let after = before.saturating_sub(what.cost());
        self.director.budget = after;
        let line = format!(
            "Day {}: {}{} allowed (budget {before} -> {after})",
            self.tick / DAY_TICKS,
            what.name(),
            self.words_from(from)
        );
        self.director.note(line);
    }

    fn words_from(&self, from: Option<SettlementId>) -> String {
        from.map_or(String::new(), |s| {
            format!(" from {}", self.world_map.settlements[usize::from(s)].name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Death, Map, Pos, Rng};

    fn colony() -> World {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(3, 3, 10),
        });
        w.apply_pending();
        w
    }

    #[test]
    fn the_first_year_is_the_grace_year_and_no_more() {
        let mut w = colony();
        for (tick, grace) in [(0, true), (YEAR_TICKS - 1, true), (YEAR_TICKS, false)] {
            w.tick = tick;
            assert_eq!(w.in_grace_year(), grace, "tick {tick}");
        }
        w.tick = YEAR_TICKS + 1;
        assert!(!w.in_grace_year());
    }

    #[test]
    fn a_new_colony_starts_with_the_starting_budget_and_standard_difficulty() {
        let w = colony();
        assert_eq!(w.threat_budget(), BUDGET_START);
        assert_eq!(w.difficulty(), Difficulty::Standard);
        assert!(!w.threats_paused());
    }

    #[test]
    fn the_cost_of_each_event_is_as_written_and_capped() {
        assert_eq!(Spend::Raid(4).cost(), 30);
        assert_eq!(Spend::Siege(20).cost(), 90);
        assert_eq!(Spend::Sneak(3).cost(), 14);
        assert_eq!(Spend::Beast(3).cost(), 28);
        assert_eq!(Spend::Siege(1000).cost(), BUDGET_CAP);
    }

    #[test]
    fn an_event_goes_ahead_only_with_the_budget_and_pays_for_it() {
        let mut w = colony();
        w.set_threat_budget_for_tests(29);
        assert!(!w.director_allows(Spend::Raid(4), None), "29 is under 30");
        assert_eq!(w.threat_budget(), 29, "a refusal costs nothing");
        w.set_threat_budget_for_tests(30);
        assert!(w.director_allows(Spend::Raid(4), None));
        w.director_spend(Spend::Raid(4), None);
        assert_eq!(w.threat_budget(), 0);
        let log: Vec<&str> = w.director_log().collect();
        assert!(log[0].contains("allowed"), "{log:?}");
        assert!(log[1].contains("held back") && log[1].contains("budget 29"));
    }

    #[test]
    fn pause_and_recovery_hold_threats_back_whatever_the_budget() {
        let mut w = colony();
        w.set_threat_budget_for_tests(BUDGET_CAP);
        w.set_threats_paused(true);
        assert!(!w.director_allows(Spend::Sneak(2), None));
        assert!(w.director_log().next().unwrap().contains("paused"));
        w.set_threats_paused(false);
        assert!(w.director_allows(Spend::Sneak(2), None));
        w.director_loss();
        assert_eq!(w.recovery_days_left(), 5);
        assert!(!w.director_allows(Spend::Sneak(2), None));
        assert!(w.director_log().next().unwrap().contains("recovering"));
        for (d, days) in [
            (Difficulty::Gentle, 10),
            (Difficulty::Standard, 5),
            (Difficulty::Harsh, 2),
        ] {
            assert_eq!(d.recovery_days(), days);
        }
    }

    #[test]
    fn only_a_slaying_starts_the_recovery_window() {
        let mut w = colony();
        w.submit(Command::SpawnCitizen {
            at: Pos::new(5, 5, 10),
        });
        w.apply_pending();
        let ids: Vec<_> = w.citizens().iter().map(|(id, _)| id).collect();
        w.kill(ids[0], Death::OldAge);
        assert_eq!(w.recovery_days_left(), 0);
        w.kill(ids[1], Death::Slain);
        assert_eq!(w.recovery_days_left(), 5);
    }

    #[test]
    fn the_budget_fills_daily_by_difficulty_and_caps() {
        let mut fills = Vec::new();
        for d in [Difficulty::Gentle, Difficulty::Standard, Difficulty::Harsh] {
            let mut w = colony();
            w.tick = YEAR_TICKS;
            w.set_difficulty(d);
            w.set_threat_budget_for_tests(0);
            w.director_day();
            fills.push(w.threat_budget());
        }
        assert!(fills[0] < fills[1] && fills[1] < fills[2], "{fills:?}");
        let mut w = colony();
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(BUDGET_CAP - 1);
        w.director_day();
        assert_eq!(w.threat_budget(), BUDGET_CAP);
    }

    #[test]
    fn the_budget_stays_put_through_the_grace_year_and_fills_after() {
        let mut w = colony();
        for _ in 0..YEAR_TICKS / DAY_TICKS - 1 {
            w.tick += DAY_TICKS;
            w.director_day();
        }
        assert!(w.in_grace_year());
        assert_eq!(w.threat_budget(), BUDGET_START);
        w.tick += DAY_TICKS;
        assert!(!w.in_grace_year());
        w.director_day();
        let calm = (FILL_BASE + CALM_MAX / 2) * Difficulty::Standard.fill_percent() / 100;
        assert!(
            w.threat_budget() >= BUDGET_START + calm,
            "the calm of the grace year counts: {}",
            w.threat_budget()
        );
    }

    #[test]
    fn calm_days_raise_the_fill() {
        let mut w = colony();
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(0);
        w.director_day();
        let first = w.threat_budget();
        w.set_threat_budget_for_tests(0);
        for _ in 0..10 {
            w.director_day();
            w.set_threat_budget_for_tests(0);
        }
        w.director_day();
        assert!(
            w.threat_budget() > first,
            "{} vs {first}",
            w.threat_budget()
        );
    }

    #[test]
    fn the_log_keeps_fifty_lines_newest_first() {
        let mut w = colony();
        w.set_threat_budget_for_tests(0);
        for _ in 0..LOG_CAP + 10 {
            w.director_allows(Spend::Raid(2), None);
        }
        assert_eq!(w.director_log().count(), LOG_CAP);
        w.set_threat_budget_for_tests(BUDGET_CAP);
        w.director_spend(Spend::Raid(2), None);
        assert!(w.director_log().next().unwrap().contains("allowed"));
    }

    #[test]
    fn difficulty_cycles_and_the_commands_reach_the_world() {
        let mut d = Difficulty::Gentle;
        for want in [Difficulty::Standard, Difficulty::Harsh, Difficulty::Gentle] {
            d = d.next();
            assert_eq!(d, want);
        }
        let mut w = colony();
        w.submit(Command::SetDifficulty {
            difficulty: Difficulty::Harsh,
        });
        w.submit(Command::PauseThreats { on: true });
        w.apply_pending();
        assert_eq!(w.difficulty(), Difficulty::Harsh);
        assert!(w.threats_paused());
    }

    #[test]
    fn the_director_is_part_of_the_state_hash() {
        let a = colony();
        let mut b = colony();
        assert_eq!(a.state_hash(), b.state_hash());
        b.set_threat_budget_for_tests(1);
        assert_ne!(a.state_hash(), b.state_hash());
        let mut c = colony();
        c.set_threats_paused(true);
        assert_ne!(a.state_hash(), c.state_hash());
        let loaded = World::load_bytes(&b.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), b.state_hash());
        assert_eq!(loaded.threat_budget(), 1);
    }
}
