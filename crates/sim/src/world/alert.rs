//! The alert: a burrow named as the shelter, where civilians stay while it
//! is raised, and a level for those who could fight. Civilians drop work
//! outside the shelter and walk to it; work inside it carries on. With
//! auto on, a raid seen coming raises it and it lifts a day after the
//! band has left. Until squads exist, `Ready` holds able adults in place
//! without fleeing and `Fight` has them stand and fight even outnumbered.

use std::collections::{BTreeMap, BTreeSet};

use super::{Burrow, BurrowId, Citizen, CitizenId, World};
use crate::{DAY_TICKS, Happened, LifeStage, Pos};

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum AlertLevel {
    /// Today's reflex: fight when evenly matched, else run.
    #[default]
    Off,
    /// Able adults stay put and do not flee.
    Ready,
    /// Able adults fight raiders in sight, however many.
    Fight,
}

impl AlertLevel {
    pub const ALL: [AlertLevel; 3] = [AlertLevel::Off, AlertLevel::Ready, AlertLevel::Fight];

    pub fn name(self) -> &'static str {
        match self {
            AlertLevel::Off => "Off",
            AlertLevel::Ready => "Ready",
            AlertLevel::Fight => "Fight",
        }
    }

    pub fn next(self) -> AlertLevel {
        match self {
            AlertLevel::Off => AlertLevel::Ready,
            AlertLevel::Ready => AlertLevel::Fight,
            AlertLevel::Fight => AlertLevel::Off,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Alert {
    /// The burrow civilians shelter in. Kept after release, as the one
    /// the next alert (or auto) uses.
    pub shelter: Option<BurrowId>,
    pub raised: bool,
    pub level: AlertLevel,
    /// Raise the alert when a raid is seen.
    pub auto: bool,
    /// Raised by auto, so auto also lifts it.
    pub by_auto: bool,
    /// When auto lifts it, once the raid is over.
    pub lift_at: Option<u64>,
    /// Civilians held to the shelter, kept up to date every assignment
    /// pass.
    pub held: BTreeSet<CitizenId>,
}

impl Alert {
    /// The shelter this citizen is held to, if any.
    pub(super) fn hold_of(&self, citizen: CitizenId) -> Option<BurrowId> {
        self.shelter.filter(|_| self.held.contains(&citizen))
    }

    /// Whether `c` may work at `at`: held to the shelter if the alert
    /// holds them, else to their own burrow.
    pub(super) fn may_work(
        &self,
        id: CitizenId,
        c: &Citizen,
        burrows: &BTreeMap<BurrowId, Burrow>,
        at: Pos,
    ) -> bool {
        match self.hold_of(id) {
            Some(b) => burrows.get(&b).is_some_and(|b| b.tiles.contains(&at)),
            None => c.may_work_at(burrows, at),
        }
    }
}

impl World {
    pub fn alert(&self) -> &Alert {
        &self.alert
    }

    /// Whether `citizen` may work at `at`; see [`Alert::may_work`].
    pub(super) fn may_work(&self, citizen: CitizenId, at: Pos) -> bool {
        self.citizens
            .get(citizen)
            .is_some_and(|c| self.alert.may_work(citizen, c, &self.burrows, at))
    }

    /// Whether the alert holds this citizen to the shelter.
    pub(super) fn sheltered(&self, citizen: CitizenId) -> bool {
        self.alert.hold_of(citizen).is_some()
    }

    pub(super) fn raise_alert(&mut self, shelter: BurrowId, by_auto: bool) {
        if !self.burrows.contains_key(&shelter) {
            return;
        }
        let changed = !self.alert.raised || self.alert.shelter != Some(shelter);
        self.alert.shelter = Some(shelter);
        self.alert.raised = true;
        self.alert.by_auto = by_auto;
        self.alert.lift_at = None;
        if changed && self.raid_on_map() {
            self.chronicle(Happened::AlertRaised);
        }
        self.hold_civilians();
    }

    pub(super) fn release_alert(&mut self) {
        if !self.alert.raised {
            return;
        }
        self.alert.raised = false;
        self.alert.by_auto = false;
        self.alert.lift_at = None;
        self.alert.held.clear();
        if self.raid_on_map() {
            self.chronicle(Happened::AlertReleased);
        }
    }

    pub(super) fn set_alert_level(&mut self, level: AlertLevel) {
        self.alert.level = level;
        self.hold_civilians();
    }

    pub(super) fn set_alert_auto(&mut self, on: bool) {
        self.alert.auto = on;
    }

    /// Picks the shelter without raising the alert.
    pub(super) fn set_shelter(&mut self, shelter: Option<BurrowId>) {
        if shelter.is_some_and(|b| !self.burrows.contains_key(&b)) {
            return;
        }
        self.alert.shelter = shelter;
        if self.alert.raised {
            match shelter {
                Some(b) => self.raise_alert(b, self.alert.by_auto),
                None => self.release_alert(),
            }
        }
    }

    /// Raiders are on the map, not only coming.
    fn raid_on_map(&self) -> bool {
        self.raid || !self.bands.is_empty() || !self.raiders.is_empty()
    }

    /// Whether the alert counts this citizen a civilian: everyone while
    /// the level is Off, else those who cannot fight.
    fn is_civilian(&self, citizen: CitizenId) -> bool {
        self.alert.level == AlertLevel::Off || !self.can_fight(citizen)
    }

    /// Each assignment pass: auto raising and lifting, then who is held,
    /// and sending those held outside the shelter to it.
    pub(super) fn update_alert(&mut self) {
        self.auto_alert();
        if !self.alert.raised {
            return;
        }
        let Some(shelter) = self.alert.shelter.filter(|b| self.burrows.contains_key(b)) else {
            self.release_alert();
            return;
        };
        self.hold_civilians();
        let outside: Vec<CitizenId> = self
            .alert
            .held
            .iter()
            .copied()
            .filter(|&id| {
                self.citizens
                    .get(id)
                    .is_some_and(|c| !self.burrows[&shelter].tiles.contains(&c.pos))
            })
            .collect();
        for id in outside {
            self.send_to_shelter(id, shelter);
        }
    }

    fn auto_alert(&mut self) {
        if !self.alert.auto {
            return;
        }
        if self.threat_seen() {
            self.alert.lift_at = None;
            if !self.alert.raised
                && let Some(b) = self.shelter_for_auto()
            {
                self.raise_alert(b, true);
            }
        } else if self.alert.raised && self.alert.by_auto {
            let at = *self.alert.lift_at.get_or_insert(self.tick + DAY_TICKS);
            if self.tick >= at {
                self.release_alert();
            }
        }
    }

    /// Something is coming or here that auto answers: a raid, or a
    /// great monster on the map.
    fn threat_seen(&self) -> bool {
        self.under_raid() || self.monsters.great_here()
    }

    /// The shelter picked, else the first burrow that has tiles.
    fn shelter_for_auto(&self) -> Option<BurrowId> {
        self.alert
            .shelter
            .filter(|b| self.burrows.contains_key(b))
            .or_else(|| {
                self.burrows
                    .iter()
                    .find(|(_, b)| !b.tiles.is_empty())
                    .map(|(&id, _)| id)
            })
    }

    fn hold_civilians(&mut self) {
        if !self.alert.raised {
            return;
        }
        let held: BTreeSet<CitizenId> = self
            .citizens
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| self.is_civilian(id))
            .collect();
        self.alert.held = held;
    }

    /// Drops the work of a held citizen outside the shelter and walks
    /// them in. Those on an errand, up a tree or jailed are left be.
    fn send_to_shelter(&mut self, cid: CitizenId, shelter: BurrowId) {
        let c = self.citizens.get(cid).expect("live");
        if c.errand.is_some()
            || c.perch.is_some()
            || c.jail.is_some()
            || (c.idle() && !c.path.is_empty())
            || self.stage_of(cid) == LifeStage::Baby
        {
            return;
        }
        let at = c.pos;
        let mut path = std::mem::take(&mut self.scratch_path);
        let found = {
            let tiles = &self.burrows[&shelter].tiles;
            self.search
                .best(&self.map, at, &mut path, 0, |p| {
                    tiles.contains(&p).then_some((0, ()))
                })
                .is_some()
        };
        if found {
            self.abandon(cid);
            self.citizens
                .get_mut(cid)
                .expect("live")
                .path
                .clone_from(&path);
        }
        path.clear();
        self.scratch_path = path;
    }
}
