//! The world beyond the colony keeps its history in play (see 07): once a
//! year the deeds of worldgen run again on the colony's copy of the world,
//! one step a tick so no tick pays for the whole year.

use super::World;
use crate::history::Happened;
use crate::rule::Succeeded;
use crate::worldgen::deeds::{self, Realms};
use crate::{Event, Rng};

/// News of known towns told at most this often in one tick.
const NEWS_PER_STEP: usize = 2;

/// The year's deeds still waiting to run.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Deeds {
    /// The next step to run.
    step: u8,
    /// The year's random stream, shared by its steps.
    rng: Rng,
}

/// Where the background world stands.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Background {
    waiting: Option<Deeds>,
    /// Rulers who took a seat since the last step that looks at them.
    seated: Vec<Succeeded>,
}

impl Background {
    /// Words for the state hash: the queue and the year's seatings.
    pub(super) fn words(&self) -> Vec<u64> {
        let mut out = Vec::new();
        if let Some(d) = &self.waiting {
            out.push(u64::from(d.step) + 1);
            out.push(d.rng.state());
        }
        for s in &self.seated {
            out.extend([u64::from(s.faction), u64::from(s.old), u64::from(s.new)]);
        }
        out
    }
}

impl World {
    /// At the turn of the year, lines up the year's deeds.
    pub(super) fn start_deeds(&mut self) {
        let map = &self.world_map;
        if map.settlements.is_empty() || map.factions.is_empty() {
            return;
        }
        let rng = deeds::year_rng(map.history_seed, self.people.year);
        self.background.waiting = Some(Deeds { step: 0, rng });
    }

    /// Notes rulers seated by the daily succession for the year's grudges.
    pub(super) fn note_seated(&mut self, done: &[Succeeded]) {
        if !self.world_map.settlements.is_empty() {
            self.background.seated.extend_from_slice(done);
        }
    }

    /// Runs the next waiting step of the year's deeds, if any.
    pub(super) fn run_background(&mut self) {
        let Some(mut run) = self.background.waiting.take() else {
            return;
        };
        let before = self.people.history.len();
        let held: Vec<crate::SettlementId> =
            self.world_map.tributaries.iter().map(|t| t.town).collect();
        let mut realms = Realms {
            settlements: &mut self.world_map.settlements,
            factions: &mut self.world_map.factions,
            relations: &self.world_map.relations,
            people: &mut self.people,
            history_seed: self.world_map.history_seed,
            held: &held,
        };
        let seated = &mut self.background.seated;
        deeds::run_step(&mut realms, run.step, &mut run.rng, seated);
        if run.step == 6 {
            seated.clear();
        }
        run.step += 1;
        if run.step < deeds::STEPS {
            self.background.waiting = Some(run);
        }
        self.tell_known_towns(before);
    }

    /// Lets the colony hear what the step wrote about towns it knows.
    fn tell_known_towns(&mut self, from: usize) {
        let known = |p: crate::SettlementId| {
            self.world_map
                .days_away
                .get(usize::from(p))
                .is_some_and(Option::is_some)
        };
        let told: Vec<u32> = self.people.history.entries()[from..]
            .iter()
            .enumerate()
            .filter(|(_, e)| places(&e.what).into_iter().any(known))
            .map(|(i, _)| (from + i) as u32)
            .take(NEWS_PER_STEP)
            .collect();
        for entry in told {
            self.events.push(Event::WorldNews { entry });
        }
    }
}

/// The towns an entry is about, when it is about places.
fn places(what: &Happened) -> Vec<crate::SettlementId> {
    match *what {
        Happened::Battle {
            attacker, defender, ..
        } => vec![attacker, defender],
        Happened::Ruined { place, .. } | Happened::Reclaimed { place, .. } => vec![place],
        Happened::ArtifactStolen { from, .. } => vec![from],
        Happened::ArtifactMade { at, .. } => vec![at],
        _ => Vec::new(),
    }
}
