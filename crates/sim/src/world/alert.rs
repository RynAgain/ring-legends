//! The alert: a burrow named as the shelter, where civilians stay while it
//! is raised, and a level for those who could fight. Civilians drop work
//! outside the shelter and walk to it; work inside it carries on. With
//! auto on, a raid seen coming raises it and it lifts a day after the
//! band has left. An alert raised by auto also works the gates: once
//! every held civilian is inside the shelter, or [`GATE_GRACE`] ticks
//! after it was raised, each lever linked to an open hatch is queued for
//! a pull so the hatch shuts, and when auto lifts the alert they are
//! pulled again so the hatches open. Until squads exist, `Ready` holds able adults in place
//! without fleeing and `Fight` has them stand and fight even outnumbered.

use std::collections::{BTreeMap, BTreeSet};

use super::mechanism::Mech;
use super::{Burrow, BurrowId, Citizen, CitizenId, World};
use crate::{DAY_TICKS, Happened, Labors, LifeStage, Pos, Priority};

/// Ticks after an auto alert is raised that its gates shut even with
/// civilians still outside, so one who cannot get in does not keep the
/// way open for the raid.
pub const GATE_GRACE: u64 = 300;

/// Tiles from the shelter at which a great monster shuts the gate.
const BEAST_CLOSE: i32 = 14;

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
            self.work_hatches(false);
        }
        self.alert.raised = false;
        self.alert.by_auto = false;
        self.alert.lift_at = None;
        self.alert.gate_at = None;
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
        self.raid || self.bands.iter().any(|b| !b.hidden())
    }

    /// The tile whose burrow rule a puller of the lever at `lever` is held
    /// to. The lever of an auto alert's gate lies on the open side of the
    /// hatch, outside the shelter, so those held may still go and pull it:
    /// against a great monster, and to open the way for one held who is
    /// pressed for food or drink the shelter lacks, or a gate shut by a
    /// lesser threat would keep them in until they died.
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
        let outside = self.held_outside(shelter);
        let all_in = outside.is_empty();
        for id in outside {
            self.send_to_shelter(id, shelter);
        }
        let late = self.alert.gate_at.is_some_and(|t| self.tick >= t) && self.under_raid()
            || self.beast_close(shelter);
        if self.alert.by_auto {
            let shut = (all_in || late) && !self.held_in_need(shelter);
            self.work_hatches(shut);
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

    /// Whether a great monster is within [`BEAST_CLOSE`] tiles of the
    /// shelter: near enough to be at the gate before the held are in.
    fn beast_close(&self, shelter: BurrowId) -> bool {
        let tiles = &self.burrows[&shelter].tiles;
        self.monsters.list.iter().filter(|m| m.great()).any(|m| {
            tiles
                .iter()
                .any(|t| (t.x - m.pos.x).abs().max((t.y - m.pos.y).abs()) <= BEAST_CLOSE)
        })
    }

    /// Whether one held inside is pressed for food or drink the shelter
    /// does not have: the way out stays open for them.
    fn held_in_need(&self, shelter: BurrowId) -> bool {
        let tiles = &self.burrows[&shelter].tiles;
        let from = if self.monsters.great_here() {
            super::needs::Stage::Critical
        } else {
            super::needs::Stage::Urgent
        };
        self.alert.held.iter().any(|&id| {
            self.citizens.get(id).is_some_and(|c| {
                c.needs.pressing().any(|(need, stage)| {
                    stage >= from
                        && !need.relief().is_empty()
                        && !tiles.iter().any(|&p| self.relief_at(need, p))
                })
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
    /// wanted, shut or open. A lever already waiting for a pull is left.
    fn work_hatches(&mut self, shut: bool) {
        let levers: Vec<Pos> = self
            .mechs
            .iter()
            .filter_map(|(&p, m)| match m {
                Mech::Lever(l) if !l.queued => Some((p, l)),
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
            .map(|(id, _)| id)
            .filter(|&id| self.is_civilian(id) && !(giant && self.giant_hunter(id)))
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
    use crate::{Area, Command, Map, MechKind, Shape, Tile, material};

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

    /// A gated room with its lever on the open side of the hatch, off the
    /// shelter, as the auto fort builds it, and a megabeast `far` tiles
    /// beyond the shelter's east edge, walled in so it stays put.
    fn beast_at_the_gate(far: i32, split: bool) -> (World, Pos, BurrowId) {
        let (mut w, stair, burrow) = gated_with(split);
        let lever = Pos::new(1, 1, Z);
        w.submit(Command::PaintBurrow {
            burrow,
            area: Area::single(lever),
            on: false,
        });
        if split {
            w.submit(Command::PaintBurrow {
                burrow,
                area: Area::single(Pos::new(7, 4, Z)),
                on: false,
            });
            w.submit(Command::SpawnCitizen {
                at: Pos::new(7, 4, Z),
            });
        }
        w.apply_pending();
        w.place_beast(Pos::new(7 + far, 4, Z));
        w.raise_alert(burrow, true);
        (w, stair, burrow)
    }

    #[test]
    fn a_beast_near_gets_the_gate_shut_by_a_held_citizen_though_the_lever_is_outside() {
        let (mut w, stair, _) = beast_at_the_gate(BEAST_CLOSE, false);
        run_until(&mut w, 1500, |w| shut(w, stair));
        assert!(shut(&w, stair), "no one went out to pull the lever");
    }

    #[test]
    fn a_beast_far_off_leaves_the_gate_open_for_those_still_out() {
        let (mut w, stair, _) = beast_at_the_gate(BEAST_CLOSE + 1, true);
        run_until(&mut w, 400, |w| shut(w, stair));
        assert!(!shut(&w, stair), "the gate shut on those held outside");
    }

    #[test]
    fn a_beast_near_shuts_the_gate_on_those_still_out() {
        let (mut w, stair, _) = beast_at_the_gate(BEAST_CLOSE, true);
        run_until(&mut w, 1500, |w| shut(w, stair));
        assert!(shut(&w, stair), "the gate stayed open for the beast");
    }

    #[test]
    fn a_beast_at_the_gate_waits_for_a_critical_need_before_the_gate_opens() {
        let (mut w, stair, _) = beast_at_the_gate(BEAST_CLOSE, false);
        run_until(&mut w, 1500, |w| shut(w, stair));
        let c = w.citizens.iter().next().expect("someone").0;
        let need = crate::world::needs::Need::Thirst;
        w.citizens
            .get_mut(c)
            .unwrap()
            .needs
            .set(need, need.def().urgent + 1);
        run_until(&mut w, 300, |w| !shut(w, stair));
        assert!(
            shut(&w, stair),
            "the gate opened on the beast for an urgent need"
        );
    }
}
