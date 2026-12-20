//! The storyteller (see 14). Raids, sieges, sneaks and megabeasts still
//! pick who comes; the director decides whether they may come now. It
//! holds a threat budget that fills each day with the colony's wealth
//! and with calm, and drains when an event is let through. After
//! colonists are cut down it holds every threat back for a while.

use super::World;
use crate::{DAY_TICKS, SettlementId};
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
    pub(super) fn director_day(&mut self) {
        let fighting = !self.bands.is_empty() || !self.monsters.list.is_empty();
        let d = &mut self.director;
        d.calm_days = if fighting {
            0
        } else {
            (d.calm_days + 1).min(CALM_MAX)
        };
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
