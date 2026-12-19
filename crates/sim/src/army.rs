//! One model of an army (see 03): a body of fighters with a goal, a plan
//! and a morale. A raid on the map and a battle in the background wars
//! both use it, so play and history are settled the same way. Every plan
//! has a time limit and a plan to fall back to, ending in a retreat, so
//! no army can hang about forever.

use crate::{DAY_TICKS, Rng, SEASON_TICKS};

/// Most fighters one army fields.
pub const ARMY_MAX: u16 = 40;
/// Longest an army stays on the map: one season.
pub const ARMY_STAY: u64 = SEASON_TICKS;
/// The defenders' edge on home ground.
pub const DEFENDER_EDGE: f32 = 1.15;
/// Full morale; at half or less an army breaks.
pub const MORALE_FULL: u8 = 100;
pub const MORALE_BREAKS: u8 = 50;

/// What an army is after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArmyGoal {
    Loot,
    Capture,
    Artifact,
    Destroy,
    Conquer,
}

/// Where an army is in carrying the goal out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArmyPlan {
    March,
    Siege,
    Assault,
    Retreat,
    Home,
}

impl ArmyGoal {
    pub fn name(self) -> &'static str {
        match self {
            ArmyGoal::Loot => "loot",
            ArmyGoal::Capture => "capture",
            ArmyGoal::Artifact => "take an artifact",
            ArmyGoal::Destroy => "destroy",
            ArmyGoal::Conquer => "conquer",
        }
    }
}

impl ArmyPlan {
    pub fn name(self) -> &'static str {
        match self {
            ArmyPlan::March => "marching",
            ArmyPlan::Siege => "besieging",
            ArmyPlan::Assault => "assaulting",
            ArmyPlan::Retreat => "retreating",
            ArmyPlan::Home => "home",
        }
    }

    /// Ticks the plan may last before the army must change it.
    pub fn limit(self) -> u64 {
        match self {
            ArmyPlan::March => 4 * DAY_TICKS,
            ArmyPlan::Siege => DAY_TICKS,
            ArmyPlan::Assault => 4 * DAY_TICKS,
            ArmyPlan::Retreat => DAY_TICKS,
            ArmyPlan::Home => DAY_TICKS,
        }
    }

    /// The plan an army drops to when this one runs out of time.
    pub fn fallback(self) -> ArmyPlan {
        match self {
            ArmyPlan::March => ArmyPlan::Assault,
            ArmyPlan::Siege => ArmyPlan::Assault,
            ArmyPlan::Assault => ArmyPlan::Retreat,
            ArmyPlan::Retreat | ArmyPlan::Home => ArmyPlan::Home,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Army {
    pub goal: ArmyGoal,
    pub plan: ArmyPlan,
    /// Fighters it set out with, at most [`ARMY_MAX`].
    pub strength: u16,
    /// 0 to [`MORALE_FULL`]; falls as fighters fall.
    pub morale: u8,
    /// Ticks in the current plan.
    pub plan_age: u64,
    /// Ticks since it set out.
    pub age: u64,
}

/// How a battle between two armies came out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clash {
    pub attacker_won: bool,
    /// The winner was more than twice the loser.
    pub decisive: bool,
}

impl Army {
    pub fn new(goal: ArmyGoal, strength: usize) -> Army {
        Army {
            goal,
            plan: ArmyPlan::March,
            strength: strength.min(usize::from(ARMY_MAX)) as u16,
            morale: MORALE_FULL,
            plan_age: 0,
            age: 0,
        }
    }

    /// "loot, assaulting".
    pub fn words(&self) -> String {
        format!("{}, {}", self.goal.name(), self.plan.name())
    }

    pub fn set_plan(&mut self, plan: ArmyPlan) {
        if plan != self.plan {
            self.plan = plan;
            self.plan_age = 0;
        }
    }

    /// Morale from how many of the strength are gone.
    pub fn set_losses(&mut self, lost: u16) {
        let lost = lost.min(self.strength);
        let share = u32::from(lost) * u32::from(MORALE_FULL) / u32::from(self.strength.max(1));
        self.morale = MORALE_FULL.saturating_sub(share as u8);
    }

    pub fn broken(&self) -> bool {
        self.morale <= MORALE_BREAKS
    }

    /// One tick: time passes, a broken army retreats, and a plan that has
    /// run out of time gives way to its fallback. A siege is not made
    /// yet, so it falls straight to an assault.
    pub fn tick(&mut self) {
        self.age += 1;
        self.plan_age += 1;
        let live = !matches!(self.plan, ArmyPlan::Retreat | ArmyPlan::Home);
        if live && (self.broken() || self.age >= ARMY_STAY) {
            self.set_plan(ArmyPlan::Retreat);
        } else if self.plan == ArmyPlan::Siege || self.plan_age >= self.plan.limit() {
            self.set_plan(self.plan.fallback());
        }
    }

    /// Whether the army has sat in one plan a day past its limit.
    pub fn stalled(&self) -> bool {
        self.plan_age > self.plan.limit() + DAY_TICKS || self.age > ARMY_STAY + DAY_TICKS
    }

    /// Strength in the field: numbers weighed by morale.
    pub fn force(&self) -> f32 {
        f32::from(self.strength) * f32::from(self.morale) / f32::from(MORALE_FULL)
    }
}

/// Settles a battle by strength times morale, each side's luck rolled
/// from `rng`, the defenders favoured. The loser's morale breaks and it
/// retreats; the winner's takes a knock.
pub fn clash(attacker: &mut Army, defender: &mut Army, rng: &mut Rng) -> Clash {
    let sa = attacker.force() * (0.6 + 0.8 * rng.next_f32());
    let sd = defender.force() * (0.6 + 0.8 * rng.next_f32()) * DEFENDER_EDGE;
    let attacker_won = sa > sd;
    let (win, lose) = if attacker_won {
        (attacker, defender)
    } else {
        (defender, attacker)
    };
    lose.morale = MORALE_BREAKS;
    lose.set_plan(ArmyPlan::Retreat);
    win.morale = win.morale.saturating_sub(10);
    win.set_plan(ArmyPlan::Home);
    let (hi, lo) = if attacker_won { (sa, sd) } else { (sd, sa) };
    Clash {
        attacker_won,
        decisive: hi > 2.0 * lo,
    }
}
