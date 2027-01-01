//! The alert: a burrow named as the shelter, where civilians stay while it
//! is raised, and a level for those who could fight. Civilians drop work
//! outside the shelter and walk to it; work inside it carries on. With
//! auto on, a raid seen coming raises it and it lifts a day after the
//! band has left. An alert raised by auto also works the gates: the
//! levers linked to hatches are queued for a pull as `gate` decides, and
//! when auto lifts the alert they are pulled again so the hatches open. Until squads exist, `Ready` holds able adults in place
//! without fleeing and `Fight` has them stand and fight even outnumbered.

use std::collections::{BTreeMap, BTreeSet};

use super::arms::ArmsCategory;
use super::mechanism::Mech;
use super::needs::Stage;
use super::squads::MAX_MEMBERS;
use super::{Burrow, BurrowId, Citizen, CitizenId, World};
use crate::{DAY_TICKS, Happened, Labors, LifeStage, Pos, Priority};

/// Ticks after an auto alert is raised that go in [`Alert::gate_at`],
/// which saves keep though nothing reads it now.
pub const GATE_GRACE: u64 = 300;

/// Armed squad members it takes for auto to set Fight against a raid or
/// a giant.
const LESSER_GUARD: usize = 3;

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
    /// When an auto alert shuts its gates at the latest.
    pub gate_at: Option<u64>,
    /// Civilians held to the shelter, kept up to date every assignment
    /// pass.
    pub held: BTreeSet<CitizenId>,
    /// `level` was set by auto, so auto also puts it back.
    #[serde(default)]
    pub level_by_auto: bool,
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
        if !by_auto {
            self.alert.level_by_auto = false;
        }
        self.alert.lift_at = None;
        if changed || !by_auto {
            self.alert.gate_at = by_auto.then_some(self.tick + GATE_GRACE);
        }
        if changed && self.raid_on_map() {
            self.chronicle(Happened::AlertRaised);
        }
        self.hold_civilians();
    }

    pub(super) fn release_alert(&mut self) {
        if !self.alert.raised {
            return;
        }
        if self.alert.by_auto {
            self.work_hatches(false, false);
        }
        self.alert.raised = false;
        self.alert.by_auto = false;
        if std::mem::take(&mut self.alert.level_by_auto) {
            self.alert.level = AlertLevel::Off;
        }
        self.alert.lift_at = None;
        self.alert.gate_at = None;
        self.alert.held.clear();
        if self.raid_on_map() {
            self.chronicle(Happened::AlertReleased);
        }
    }

    pub(super) fn set_alert_level(&mut self, level: AlertLevel) {
        self.alert.level = level;
        self.alert.level_by_auto = false;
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
        self.raid || self.bands.iter().any(|b| !b.hidden())
    }

    /// The tile whose burrow rule a puller of the lever at `lever` is held
    /// to. A lever of an auto alert's gate may lie outside the shelter (the
    /// player's, or one from before the shelter moved), so those held may
    /// still go and pull it: against a great monster, and to open the way
    /// for one pressed for food or drink the shelter lacks.
    pub(super) fn pull_spot(&self, lever: Pos) -> Pos {
        let shelter = self
            .alert
            .shelter
            .filter(|_| self.alert.raised && self.alert.by_auto);
        match shelter.and_then(|id| Some((id, self.burrows.get(&id)?))) {
            Some((id, b)) if self.monsters.great_here() || self.held_in_need(id) => {
                b.tiles.iter().next().copied().unwrap_or(lever)
            }
            _ => lever,
        }
    }

    /// Whether the alert counts this citizen a civilian: everyone while
    /// the level is Off, else those who cannot fight.
    fn is_civilian(&self, citizen: CitizenId) -> bool {
        self.alert.level == AlertLevel::Off || !self.can_fight(citizen)
    }

    /// An able adult with hunting first, who goes out after a giant
    /// rather than shelter from it.
    fn giant_hunter(&self, citizen: CitizenId) -> bool {
        self.can_fight(citizen)
            && self.citizens.get(citizen).is_some_and(|c| {
                c.labors.contains(Labors::HUNTING)
                    && c.priority(Labors::HUNTING) == Priority::HIGHEST
            })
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
        for id in self.held_outside(shelter) {
            self.send_to_shelter(id, shelter);
        }
        if self.alert.by_auto {
            let still = self.held_outside(shelter);
            let shut = self.gate_wanted_shut(shelter, &still);
            // Opening for anyone but one in need is the auto fort's own
            // doing, never a player's lever.
            let own_only = !shut && !self.held_in_need(shelter);
            self.work_hatches(shut, own_only);
        }
    }

    /// After work is handed out: walks in those held outside the shelter
    /// left idle and standing. A job search that found nothing for them
    /// in the shelter drops the way in [`World::update_alert`] gave them.
    pub(super) fn walk_held_in(&mut self) {
        let Some(shelter) = self
            .alert
            .shelter
            .filter(|b| self.alert.raised && self.burrows.contains_key(b))
        else {
            return;
        };
        for id in self.held_outside(shelter) {
            if self
                .citizens
                .get(id)
                .is_some_and(|c| c.idle() && c.path.is_empty())
            {
                self.send_to_shelter(id, shelter);
            }
        }
    }

    /// The need at which a shut way opens for someone.
    pub(super) fn opening_stage(&self) -> Stage {
        if self.monsters.great_here() {
            Stage::Critical
        } else {
            Stage::Urgent
        }
    }

    /// Whether one held, or anyone else still on a level of the shelter, is
    /// pressed for food or drink the shelter does not have: the way out
    /// stays open for them.
    pub(super) fn held_in_need(&self, shelter: BurrowId) -> bool {
        let tiles = &self.burrows[&shelter].tiles;
        let levels: BTreeSet<i32> = tiles.iter().map(|p| p.z).collect();
        let from = self.opening_stage();
        self.citizens.iter().any(|(id, c)| {
            (self.alert.held.contains(&id) || c.jail.is_none() && levels.contains(&c.pos.z))
                && c.needs.pressing().any(|(need, stage)| {
                    stage >= from
                        && !need.relief().is_empty()
                        && !tiles.iter().any(|&p| self.relief_at(need, p))
                })
        })
    }

    fn held_outside(&self, shelter: BurrowId) -> Vec<CitizenId> {
        self.alert
            .held
            .iter()
            .copied()
            .filter(|&id| {
                self.citizens
                    .get(id)
                    .is_some_and(|c| !self.burrows[&shelter].tiles.contains(&c.pos))
            })
            .collect()
    }

    /// Queues a pull of each lever linked to a hatch that is not yet as
    /// wanted, shut or open. A lever already waiting for a pull is left, and
    /// with `own_only` a lever on ground the player gave orders for.
    fn work_hatches(&mut self, shut: bool, own_only: bool) {
        let levers: Vec<Pos> = self
            .mechs
            .iter()
            .filter_map(|(&p, m)| match m {
                Mech::Lever(l) if !l.queued && !(own_only && self.is_manual(p)) => Some((p, l)),
                _ => None,
            })
            .filter(|(_, l)| {
                l.links
                    .iter()
                    .any(|t| matches!(self.mechs.get(t), Some(Mech::Hatch(g)) if g.shut != shut))
            })
            .map(|(p, _)| p)
            .collect();
        for p in levers {
            self.queue_pull(p);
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
        if self.alert.raised && self.alert.by_auto && self.threat_seen() {
            self.answer_with_level();
        }
    }

    /// Fight when the squads can meet what is here, else Off so everyone
    /// shelters: spears and swords do not answer a great monster, which
    /// wants a full squad in armour. A level the player set is left be.
    fn answer_with_level(&mut self) {
        if self.alert.level != AlertLevel::Off && !self.alert.level_by_auto {
            return;
        }
        let strong = if self.monsters.great_here() {
            self.squads
                .iter()
                .any(|s| s.members.len() >= MAX_MEMBERS && self.all_wear(s, true))
        } else {
            self.squads
                .iter()
                .any(|s| s.members.len() >= LESSER_GUARD && self.all_wear(s, false))
        };
        let level = if strong {
            AlertLevel::Fight
        } else {
            AlertLevel::Off
        };
        if level != self.alert.level {
            self.alert.level = level;
            self.hold_civilians();
        }
        self.alert.level_by_auto = level != AlertLevel::Off;
    }

    /// Whether every member of `squad` holds a weapon, and wears armour too
    /// when `armoured`.
    fn all_wear(&self, squad: &super::squads::Squad, armoured: bool) -> bool {
        let has = |c: &Citizen, category| {
            c.arms
                .worn
                .iter()
                .any(|w| w.kind.arms_category() == Some(category))
        };
        squad.members.iter().all(|&m| {
            self.citizens.get(m).is_some_and(|c| {
                has(c, ArmsCategory::Weapons) && (!armoured || has(c, ArmsCategory::Armour))
            })
        })
    }

    /// Something is coming or here that auto answers: a raid, a great
    /// monster on the map, or a wild giant that fights, in sight of a
    /// citizen, so the shelter fills before it is close enough to charge.
    fn threat_seen(&self) -> bool {
        self.under_raid() || self.monsters.great_here() || self.giant_menace().is_some()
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
        let giant = self.giant_menace().is_some();
        let held: BTreeSet<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| !c.played)
            .map(|(id, _)| id)
            .filter(|&id| {
                self.is_civilian(id) && !self.due_on_post(id) && !(giant && self.giant_hunter(id))
            })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::squads::Worn;
    use crate::world::testkit::cellar;
    use crate::{Area, Command, ItemKind, Map, MechKind, Shape, Species, Tile, material};

    const Z: i32 = 5;

    /// A walled room at z 5 with a stair at (6,2) under a hatch linked to
    /// a lever at (1,1), every floor tile in burrow 0, and two citizens.
    fn gated() -> (World, Pos, BurrowId) {
        gated_with(false)
    }

    /// `gated()`, with the corner tile (7, 4) walled off from the rest when `split`.
    fn gated_with(split: bool) -> (World, Pos, BurrowId) {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..5 {
            for x in (0..8).filter(|&x| !split || !matches!((x, y), (6, 4) | (7, 3))) {
                map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        let stair = Pos::new(6, 2, Z);
        map.set(stair, Tile::new(material::STONE, Shape::Stair));
        map.reveal_from([Pos::new(0, 0, Z)]);
        let mut w = World::new(map);
        for x in 0..2 {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(x, 4, Z),
            });
        }
        let lever = Pos::new(1, 1, Z);
        for (p, kind) in [(stair, MechKind::Hatch), (lever, MechKind::Lever)] {
            w.submit(Command::PlaceMechanism {
                area: Area::single(p),
                kind,
            });
        }
        w.submit(Command::LinkSignal {
            source: lever,
            target: stair,
            on: true,
        });
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(0, 0, Z), Pos::new(7, 4, Z)),
            on: true,
        });
        w.apply_pending();
        (w, stair, burrow)
    }

    fn shut(w: &World, p: Pos) -> bool {
        w.mechs.get(&p).and_then(Mech::gate).is_some_and(|g| g.shut)
    }

    fn run_until(w: &mut World, ticks: u64, done: impl Fn(&World) -> bool) {
        for _ in 0..ticks {
            w.step();
            w.check_invariants().unwrap();
            if done(w) {
                return;
            }
        }
    }

    #[test]
    fn an_auto_alert_shuts_the_hatch_and_opens_it_when_it_lifts() {
        let (mut w, stair, burrow) = gated();
        assert!(!shut(&w, stair));
        w.raise_alert(burrow, true);
        run_until(&mut w, 1500, |w| shut(w, stair));
        assert!(shut(&w, stair), "the hatch stayed open through the alert");
        w.release_alert();
        run_until(&mut w, 1500, |w| !shut(w, stair));
        assert!(!shut(&w, stair), "the hatch stayed shut after the alert");
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
    }

    #[test]
    fn a_hand_raised_alert_leaves_the_gates_to_the_player() {
        let (mut w, stair, burrow) = gated();
        w.raise_alert(burrow, false);
        run_until(&mut w, 1500, |_| false);
        assert!(!shut(&w, stair));
    }

    #[test]
    fn the_gate_stays_open_when_the_level_is_fight_and_nobody_is_held() {
        let (mut w, _, _) = guarded(4, 3, false);
        let stair = Pos::new(6, 2, Z);
        w.raise_alert(w.burrows.keys().next().copied().unwrap(), true);
        w.alert.level = AlertLevel::Fight;
        w.alert.level_by_auto = true;
        w.alert.lift_at = Some(u64::MAX);
        for _ in 0..600 {
            w.step();
            assert!(w.alert.raised && w.alert.level == AlertLevel::Fight);
            assert!(w.alert.held.is_empty());
            assert!(!shut(&w, stair), "shut with no one to keep in");
        }
    }

    #[test]
    fn the_gate_does_not_wait_for_the_played_who_stay_out() {
        let (mut w, stair, shelter) = gated();
        let c = w.citizens().iter().next().expect("two").0;
        w.submit(Command::PaintBurrow {
            burrow: shelter,
            area: Area::single(Pos::new(7, 0, Z)),
            on: false,
        });
        w.apply_pending();
        w.citizens.get_mut(c).expect("live").pos = Pos::new(7, 0, Z);
        w.play(Some(c));
        w.raise_alert(shelter, true);
        assert!(!w.sheltered(c));
        assert!(w.held_outside(shelter).is_empty());
        w.play(None);
        w.hold_civilians();
        assert_eq!(w.held_outside(shelter), [c]);
        assert!(!shut(&w, stair));
    }

    #[test]
    fn those_held_outside_and_left_idle_are_walked_into_the_shelter() {
        let (mut w, _, burrow) = gated();
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(4, 0, Z), Pos::new(7, 4, Z)),
            on: false,
        });
        w.apply_pending();
        let out = Pos::new(6, 0, Z);
        w.submit(Command::SpawnCitizen { at: out });
        w.apply_pending();
        w.raise_alert(burrow, false);
        let stray = w
            .citizens
            .iter()
            .find(|(_, c)| c.pos == out)
            .map(|(id, _)| id)
            .expect("spawned");
        assert!(w.sheltered(stray));
        let c = w.citizens.get_mut(stray).unwrap();
        c.path.clear();
        c.errand = None;
        w.walk_held_in();
        let c = w.citizens.get(stray).unwrap();
        assert!(!c.path.is_empty(), "they were left standing outside");
        let inside = w.burrows[&burrow].tiles.clone();
        assert!(inside.contains(c.path.first().expect("a path")));
    }

    #[test]
    fn the_hatch_opens_for_a_held_citizen_dying_of_thirst_the_shelter_cannot_slake() {
        let (mut w, stair, burrow) = gated();
        w.raise_alert(burrow, true);
        run_until(&mut w, 1500, |w| shut(w, stair));
        assert!(shut(&w, stair));
        let c = w.citizens.iter().next().expect("someone").0;
        let urgent = crate::world::needs::Need::Thirst.def().urgent;
        w.citizens
            .get_mut(c)
            .unwrap()
            .needs
            .set(crate::world::needs::Need::Thirst, urgent + 1);
        run_until(&mut w, 1500, |w| !shut(w, stair));
        assert!(!shut(&w, stair), "they were shut in with no drink");
    }

    #[test]
    fn a_held_citizen_in_need_may_pull_a_lever_outside_the_shelter_though_no_beast_is_near() {
        let (mut w, _, burrow) = gated();
        let lever = Pos::new(1, 1, Z);
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::single(lever),
            on: false,
        });
        w.apply_pending();
        w.raise_alert(burrow, true);
        assert_eq!(w.pull_spot(lever), lever, "no one is in need");
        let c = w.citizens.iter().next().expect("someone").0;
        let urgent = crate::world::needs::Need::Thirst.def().urgent;
        w.citizens
            .get_mut(c)
            .unwrap()
            .needs
            .set(crate::world::needs::Need::Thirst, urgent + 1);
        w.set_gate(Pos::new(6, 2, Z), true);
        let spot = w.pull_spot(lever);
        assert!(w.burrows[&burrow].tiles.contains(&spot));
        assert!(w.may_work(c, spot), "the held may not go to pull it");
    }

    #[test]
    fn a_held_citizen_in_need_opens_the_hatch_with_its_lever_outside_the_shelter() {
        let (mut w, stair, burrow) = gated();
        let lever = Pos::new(1, 1, Z);
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::single(lever),
            on: false,
        });
        w.apply_pending();
        w.pull_lever(lever);
        assert!(shut(&w, stair));
        w.raise_alert(burrow, true);
        let c = w.citizens.iter().next().expect("someone").0;
        let need = crate::world::needs::Need::Thirst;
        w.citizens
            .get_mut(c)
            .unwrap()
            .needs
            .set(need, need.def().urgent + 1);
        run_until(&mut w, 1500, |w| !shut(w, stair));
        assert!(!shut(&w, stair), "no one inside opened it");
    }

    /// A hall two chunks long, a hatch stair in the middle of it whose
    /// auto alarm gate has its lever and one citizen beside it, and a
    /// runner `run` tiles west of the stair, outside the shelter.
    fn hall(run: i32) -> (World, Pos, BurrowId, CitizenId) {
        let mut map = Map::new(2, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for x in 0..32 {
            for y in 0..5 {
                map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        let stair = Pos::new(HALL_STAIR, 2, Z);
        map.set(stair, Tile::new(material::STONE, Shape::Stair));
        map.reveal_from([Pos::new(0, 0, Z)]);
        let mut w = World::new(map);
        let lever = Pos::new(HALL_STAIR + 2, 2, Z);
        for x in [HALL_STAIR + 3, HALL_STAIR - run] {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(x, 2, Z),
            });
        }
        for (p, kind) in [(stair, MechKind::Hatch), (lever, MechKind::Lever)] {
            w.submit(Command::PlaceMechanism {
                area: Area::single(p),
                kind,
            });
        }
        w.submit(Command::LinkSignal {
            source: lever,
            target: stair,
            on: true,
        });
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(HALL_STAIR + 1, 0, Z), Pos::new(31, 4, Z)),
            on: true,
        });
        w.apply_pending();
        w.forget_hand_areas();
        w.raise_alert(burrow, true);
        let runner = w.citizens.iter().nth(1).expect("two").0;
        (w, stair, burrow, runner)
    }

    const HALL_STAIR: i32 = 16;

    /// A megabeast `far` tiles west of the hall's stair.
    fn beast_west(w: &mut World, far: i32) {
        w.place_beast(Pos::new(HALL_STAIR - far, 2, Z));
    }

    fn wanted(w: &mut World, burrow: BurrowId) -> bool {
        let outside = w.held_outside(burrow);
        w.gate_wanted_shut(burrow, &outside)
    }

    #[test]
    fn the_gate_waits_for_one_who_can_outrun_the_threat_and_not_for_one_who_cannot() {
        let (mut w, _, burrow, _) = hall(4);
        assert!(!wanted(&mut w, burrow), "no hostile on the map");
        beast_west(&mut w, 12);
        assert_eq!(w.monsters.list.len(), 1);
        let (mut near, _, shelter, _) = hall(10);
        beast_west(&mut near, 11);
        assert!(wanted(&mut near, shelter), "the beast gets there first");
        let (mut far, _, shelter, _) = hall(1);
        beast_west(&mut far, 16);
        assert!(!wanted(&mut far, shelter), "a step away");
    }

    #[test]
    fn a_threat_on_the_heels_of_the_gate_shuts_it_on_anyone() {
        let (mut w, _, burrow, _) = hall(1);
        beast_west(&mut w, 2);
        assert!(wanted(&mut w, burrow));
    }

    #[test]
    fn a_raid_not_yet_on_the_map_does_not_shut_out_one_walking_in() {
        let (mut w, stair, _, _) = hall(10);
        w.raid = true;
        run_until(&mut w, 1, |_| false);
        w.update_alert();
        assert!(
            !w.mechs
                .values()
                .any(|m| matches!(m, Mech::Lever(l) if l.queued))
        );
        assert!(!shut(&w, stair));
    }

    #[test]
    fn one_who_is_not_coming_does_not_hold_the_gate() {
        for case in ["jailed", "up a tree", "errand outside", "no way", "baby"] {
            let (mut w, _, burrow, id) = hall(4);
            assert!(!wanted(&mut w, burrow), "{case}");
            let at = w.citizens.get(id).unwrap().pos;
            match case {
                "jailed" => {
                    w.citizens.get_mut(id).unwrap().jail = Some(crate::world::Jail {
                        cell: at,
                        until: u64::MAX,
                        crime: 0,
                    });
                }
                "up a tree" => {
                    w.citizens.get_mut(id).unwrap().perch = Some(crate::world::Perch {
                        height: 2,
                        down: false,
                    });
                }
                "errand outside" => {
                    w.citizens.get_mut(id).unwrap().errand = Some(crate::world::Errand {
                        need: crate::world::needs::Need::Thirst,
                        at: Pos::new(0, 0, Z),
                    });
                }
                "no way" => {
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        w.map.set(
                            at.offset(dx, dy, 0),
                            Tile::new(material::STONE, Shape::Wall),
                        );
                    }
                }
                _ => {
                    let mut reg = crate::Register::lineage(3, 6);
                    let baby = reg.living()[0];
                    reg.set_age(baby, 0);
                    w.set_people(reg);
                    w.citizens.get_mut(id).unwrap().person = Some(baby);
                }
            }
            assert!(wanted(&mut w, burrow), "{case}");
        }
    }

    #[test]
    fn a_beast_walled_off_from_the_gate_shuts_nothing() {
        let (mut w, _, burrow, _) = hall(4);
        for y in 0..5 {
            w.map.set(
                Pos::new(HALL_STAIR - 6, y, Z),
                Tile::new(material::STONE, Shape::Wall),
            );
        }
        beast_west(&mut w, 8);
        assert!(!wanted(&mut w, burrow));
    }

    #[test]
    fn the_gate_opens_again_for_the_locked_out_once_and_not_on_a_step_back() {
        let (mut w, stair, burrow, _) = hall(6);
        beast_west(&mut w, 7);
        assert!(wanted(&mut w, burrow), "the beast is on their heels");
        w.pull_lever(Pos::new(HALL_STAIR + 2, 2, Z));
        assert!(shut(&w, stair));
        let mut opened = Vec::new();
        for far in 8..=12 {
            w.monsters.list[0].pos = Pos::new(HALL_STAIR - far, 2, Z);
            opened.push(!wanted(&mut w, burrow));
        }
        assert!(!opened[0] && !opened[1], "{opened:?}");
        assert!(opened.is_sorted(), "{opened:?}");
    }

    #[test]
    fn a_players_lever_does_not_readmit_while_the_threat_is_about() {
        for own in [false, true] {
            let (mut w, stair, _, _) = hall(2);
            let lever = Pos::new(HALL_STAIR + 2, 2, Z);
            if own {
                w.note_manual(&Command::PlaceMechanism {
                    area: Area::single(lever),
                    kind: MechKind::Lever,
                });
            }
            w.pull_lever(lever);
            w.raid = true;
            w.update_alert();
            let queued = matches!(w.mechs.get(&lever), Some(Mech::Lever(l)) if l.queued);
            assert_eq!(queued, !own);
            assert!(shut(&w, stair));
        }
    }

    #[test]
    fn a_hand_raised_alert_orders_no_pull() {
        let (mut w, stair, burrow, _) = hall(1);
        w.release_alert();
        w.forget_hand_areas();
        w.raise_alert(burrow, false);
        beast_west(&mut w, 2);
        w.update_alert();
        assert!(
            !w.mechs
                .values()
                .any(|m| matches!(m, Mech::Lever(l) if l.queued))
        );
        w.pull_lever(Pos::new(HALL_STAIR + 2, 2, Z));
        w.update_alert();
        assert!(shut(&w, stair));
        assert!(
            !w.mechs
                .values()
                .any(|m| matches!(m, Mech::Lever(l) if l.queued))
        );
    }

    /// `gated()` with `n` more adults, the first `armed` of them in one
    /// squad, each with a spear and, when `armour`, a helm too.
    fn guarded(n: usize, armed: usize, armour: bool) -> (World, Vec<CitizenId>, BurrowId) {
        let (mut w, _, burrow) = gated();
        w.alert.auto = true;
        for i in 0..n {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(2 + (i % 5) as i32, 1 + (i / 5) as i32, Z),
            });
        }
        w.apply_pending();
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        w.add_squad();
        for &id in ids.iter().take(armed) {
            w.join_squad(0, id);
            let worn = &mut w.citizens.get_mut(id).unwrap().arms.worn;
            let gear = |kind| Worn {
                kind,
                material: material::STONE,
                quality: crate::Quality::Plain,
            };
            worn.push(gear(ItemKind::Spear));
            if armour {
                worn.push(gear(ItemKind::Helm));
            }
        }
        (w, ids, burrow)
    }

    #[test]
    fn auto_sets_fight_against_a_giant_when_three_guards_hold_weapons() {
        let (mut w, _, _) = guarded(4, 3, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert!(w.alert.raised && w.alert.by_auto);
        assert_eq!(w.alert.level, AlertLevel::Fight);
        assert!(w.alert.level_by_auto);
    }

    #[test]
    fn two_armed_guards_or_one_bare_hand_leave_the_level_off_against_a_giant() {
        let (mut w, _, _) = guarded(4, 2, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert!(w.alert.raised);
        assert_eq!(w.alert.level, AlertLevel::Off);
        let (mut w, ids, _) = guarded(4, 3, false);
        w.citizens.get_mut(ids[1]).unwrap().arms.worn.clear();
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Off);
    }

    #[test]
    fn a_great_monster_leaves_the_level_off_against_that_same_guard_and_all_shelter() {
        let (mut w, ids, _) = guarded(4, 3, true);
        w.place_beast(Pos::new(7, 4, Z));
        w.update_alert();
        assert!(w.alert.raised);
        assert_eq!(w.alert.level, AlertLevel::Off);
        assert!(!w.alert.level_by_auto);
        assert!(ids.iter().all(|&id| w.sheltered(id)), "someone left out");
    }

    #[test]
    fn a_full_armoured_squad_sets_fight_against_a_great_monster() {
        let (mut w, _, _) = guarded(12, 12, true);
        w.place_beast(Pos::new(7, 4, Z));
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Fight);
        let (mut w, _, _) = guarded(12, 12, false);
        w.place_beast(Pos::new(7, 4, Z));
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Off, "weapons alone");
        let (mut w, _, _) = guarded(12, 11, true);
        w.place_beast(Pos::new(7, 4, Z));
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Off, "eleven armoured");
    }

    #[test]
    fn the_level_goes_back_to_off_when_auto_lifts_the_alert() {
        let (mut w, _, _) = guarded(4, 3, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Fight);
        let wolf = w.animals.iter().next().expect("the wolf").0;
        w.animals.remove(wolf);
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Fight, "held while it lingers");
        w.tick += DAY_TICKS;
        w.update_alert();
        w.tick += 1;
        w.update_alert();
        assert!(!w.alert.raised);
        assert_eq!(w.alert.level, AlertLevel::Off);
        assert!(!w.alert.level_by_auto);
    }

    #[test]
    fn a_level_the_player_set_is_left_alone() {
        let (mut w, _, _) = guarded(4, 3, false);
        w.apply(Command::SetAlertLevel {
            level: AlertLevel::Ready,
        });
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Ready);
        assert!(!w.alert.level_by_auto);
        w.alert.lift_at = Some(0);
        w.release_alert();
        assert_eq!(w.alert.level, AlertLevel::Ready);
        let (mut w, _, burrow) = guarded(4, 3, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        w.apply(Command::SetAlertLevel {
            level: AlertLevel::Ready,
        });
        assert!(!w.alert.level_by_auto, "the player took it over");
        w.raise_alert(burrow, false);
        w.update_alert();
        assert_eq!(w.alert.level, AlertLevel::Ready);
    }

    #[test]
    fn a_sheltered_squad_member_does_not_go_out_to_a_monster_at_level_off() {
        let (mut w, ids, burrow) = guarded(4, 3, true);
        w.raise_alert(burrow, true);
        let beast_at = Pos::new(7, 4, Z);
        w.place_beast(beast_at);
        let member = ids[0];
        w.citizens.get_mut(member).unwrap().pos = Pos::new(6, 4, Z);
        let fighters = w.citizens_meet_monsters();
        assert!(!fighters.contains(&member));
        w.alert.level = AlertLevel::Fight;
        assert!(w.citizens_meet_monsters().contains(&member));
    }

    #[test]
    fn a_player_raise_takes_over_the_level_auto_set_but_an_auto_one_does_not() {
        let (mut w, _, burrow) = guarded(4, 3, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert!(w.alert.level_by_auto);
        w.raise_alert(burrow, true);
        assert!(w.alert.level_by_auto, "auto raising again keeps it");
        w.raise_alert(burrow, false);
        assert!(!w.alert.level_by_auto);
        assert_eq!(w.alert.level, AlertLevel::Fight);
        w.release_alert();
        assert_eq!(w.alert.level, AlertLevel::Fight, "the player's now");
    }

    #[test]
    fn auto_leaves_the_level_off_for_an_alert_the_player_raised_or_none_raised() {
        let (mut w, _, burrow) = guarded(4, 3, false);
        w.raise_alert(burrow, false);
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert!(w.alert.raised && !w.alert.by_auto);
        assert_eq!(w.alert.level, AlertLevel::Off);
        let (mut w, _, burrow) = guarded(4, 3, false);
        w.burrows.get_mut(&burrow).unwrap().tiles.clear();
        w.spawn_animal(Pos::new(6, 3, Z), Species::DireWolf, false);
        w.update_alert();
        assert!(!w.alert.raised);
        assert_eq!(w.alert.level, AlertLevel::Off);
    }

    /// The cellar as the shelter, its lever inside, with two below and no
    /// work for either.
    fn shelter_below() -> (World, Pos, BurrowId, [CitizenId; 2]) {
        let (mut w, hatch) = cellar(Pos::new(1, 3, Z));
        let ids = [3, 4].map(|x| {
            let id = w.add_citizen(Pos::new(x, 3, Z), None);
            w.citizens.get_mut(id).unwrap().labors = Labors::NONE;
            id
        });
        w.submit(Command::AddBurrow);
        w.apply_pending();
        let burrow = *w.burrows.keys().next().expect("added");
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::new(Pos::new(0, 0, Z), Pos::new(7, 4, Z)),
            on: true,
        });
        w.apply_pending();
        (w, hatch, burrow, ids)
    }

    fn thirst(w: &mut World, id: CitizenId) {
        let need = crate::world::needs::Need::Thirst;
        w.citizens
            .get_mut(id)
            .unwrap()
            .needs
            .set(need, need.def().urgent + 1);
    }

    fn turns(w: &mut World, hatch: Pos, ticks: u64) -> Vec<bool> {
        let mut seen = vec![shut(w, hatch)];
        for _ in 0..ticks {
            w.step();
            w.check_invariants().unwrap();
            if seen.last() != Some(&shut(w, hatch)) {
                seen.push(shut(w, hatch));
            }
        }
        seen
    }

    #[test]
    fn a_thirsty_one_in_a_raid_opens_the_gate_once_and_it_shuts_once_behind_them() {
        let (mut w, hatch, burrow, ids) = shelter_below();
        w.raise_alert(burrow, true);
        assert_eq!(turns(&mut w, hatch, 600), [false, true]);
        thirst(&mut w, ids[0]);
        assert_eq!(turns(&mut w, hatch, 1500), [true, false, true]);
    }

    #[test]
    fn a_pull_still_waiting_when_the_alert_lifts_is_done_and_those_inside_can_undo_it() {
        let (mut w, hatch, burrow, ids) = shelter_below();
        w.raise_alert(burrow, true);
        w.update_alert();
        w.release_alert();
        assert_eq!(turns(&mut w, hatch, 600), [false, true], "the late pull");
        thirst(&mut w, ids[0]);
        assert_eq!(turns(&mut w, hatch, 600), [true, false]);
    }

    #[test]
    fn an_unheld_one_still_inside_keeps_the_way_open_and_one_outside_does_not() {
        let (mut w, _, burrow, ids) = shelter_below();
        w.raise_alert(burrow, true);
        w.alert.held = [ids[1]].into();
        assert!(!w.held_in_need(burrow));
        thirst(&mut w, ids[0]);
        assert!(w.held_in_need(burrow), "inside");
        w.citizens.get_mut(ids[0]).unwrap().pos = Pos::new(3, 3, Z + 1);
        assert!(!w.held_in_need(burrow), "outside");
        w.citizens.get_mut(ids[0]).unwrap().pos = Pos::new(3, 3, Z);
        w.citizens.get_mut(ids[0]).unwrap().jail = Some(crate::world::Jail {
            cell: Pos::new(3, 3, Z),
            until: u64::MAX,
            crime: 0,
        });
        assert!(!w.held_in_need(burrow), "jailed");
    }
}
