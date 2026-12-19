//! Tree climbing. Anyone can climb a grown tree or a grown fruit tree
//! without a ladder, at half walking speed, and come down again whenever
//! they like. They climb to pick ripe fruit, to fell a grown tree from
//! above, and to get out of the way of raiders, who cannot climb. A
//! citizen up a tree stays on its tile; a step is only a quicker way up.

use super::{CitizenId, MOVE_TICKS, World};
use crate::Pos;

/// Levels a climber goes up a tree.
pub const TREE_LEVELS: u16 = 2;
/// Ticks to climb one level: half walking speed.
pub const CLIMB_TICKS: u16 = 2 * MOVE_TICKS as u16;
/// Height of a climber at the top of a tree.
pub const TREE_TOP: u16 = CLIMB_TICKS * TREE_LEVELS;
/// Most steps a citizen runs to a tree to get away from raiders.
pub const FLEE_TREE_STEPS: usize = 8;

/// A citizen up a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Perch {
    /// Ticks of climbing up from the ground, up to [`TREE_TOP`].
    pub height: u16,
    /// On the way down.
    pub down: bool,
}

impl Perch {
    /// Far enough up that nobody on the ground can strike them.
    pub fn out_of_reach(&self) -> bool {
        self.height >= CLIMB_TICKS
    }
}

impl World {
    /// A tree a climber can go up stands at `p`.
    pub(super) fn tree_at(&self, p: Pos) -> bool {
        self.trees.get(&p).is_some_and(|t| t.grown())
            || self
                .plants
                .get(&p)
                .is_some_and(|b| b.grown() && b.kind.windfall().is_some())
    }

    /// True once the citizen is high enough to work from, starting the
    /// climb of the tree they stand under if they are not up yet.
    pub(super) fn reach_up(&mut self, cid: CitizenId) -> bool {
        let citizen = self.citizens.get_mut(cid).expect("live");
        if citizen.climb.is_some_and(|k| k.up) {
            return true;
        }
        match citizen.perch {
            Some(perch) => perch.height >= TREE_TOP && !perch.down,
            None => {
                citizen.perch = Some(Perch {
                    height: 0,
                    down: false,
                });
                false
            }
        }
    }

    /// Climbs, waits at the top or climbs down. True when it used the
    /// citizen's tick.
    pub(super) fn work_perch(&mut self, cid: CitizenId) -> bool {
        let citizen = self.citizens.get(cid).expect("live");
        let Some(perch) = citizen.perch else {
            return false;
        };
        let at = citizen.pos;
        if !self.tree_at(at) {
            self.drop_perch(cid);
            return true;
        }
        let working = citizen.forage.is_some() || citizen.fell.is_some();
        let down = perch.down || !(working || self.raider_near(at));
        let citizen = self.citizens.get_mut(cid).expect("live");
        if down {
            if perch.height <= 1 {
                citizen.perch = None;
            } else {
                citizen.perch = Some(Perch {
                    height: perch.height - 1,
                    down: true,
                });
            }
            return true;
        }
        if perch.height < TREE_TOP {
            citizen.perch = Some(Perch {
                height: perch.height + 1,
                down: false,
            });
            return true;
        }
        false
    }

    /// Climbing down always works: straight to the ground.
    pub(super) fn drop_perch(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.perch = None;
    }

    /// Everyone up the tree at `p` comes down, because it is gone.
    pub(super) fn drop_perches_at(&mut self, p: Pos) {
        let up: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.pos == p && c.perch.is_some())
            .map(|(id, _)| id)
            .collect();
        for cid in up {
            self.drop_perch(cid);
        }
    }

    /// The tree tile nearest to a citizen who is running from `close`
    /// raiders, within [`FLEE_TREE_STEPS`] and not beside any of them.
    /// The path is left leading there.
    pub(super) fn flee_to_tree(&mut self, cid: CitizenId, close: &[Pos]) -> bool {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let (map, trees, plants) = (&self.map, &self.trees, &self.plants);
        let found = self.search.best(map, at, &mut path, 0, |p| {
            let tree = trees.get(&p).is_some_and(|t| t.grown())
                || plants
                    .get(&p)
                    .is_some_and(|b| b.grown() && b.kind.windfall().is_some());
            let safe = close
                .iter()
                .all(|r| r.z != p.z || (r.x - p.x).abs() > 1 || (r.y - p.y).abs() > 1);
            (tree && safe).then_some((0, ()))
        });
        let near = found.is_some() && !path.is_empty() && path.len() <= FLEE_TREE_STEPS;
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path = if near { path } else { Vec::new() };
        near
    }

    /// Tree climbers are only ever on a tree.
    pub(super) fn perches_consistent(&self) -> Result<(), CitizenId> {
        for (cid, c) in self.citizens.iter() {
            if let Some(perch) = c.perch
                && (!self.tree_at(c.pos) || perch.height > TREE_TOP)
            {
                return Err(cid);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Violation;
    use crate::world::fight::tests::{M, Z, scene};

    const TREE: Pos = Pos::new(M - 7, M, Z);

    fn grove(folk: usize, raiders: usize) -> World {
        let mut w = scene(folk, raiders);
        w.plant_tree(TREE, true);
        assert!(w.tree_at(TREE));
        w
    }

    fn citizen(w: &World) -> CitizenId {
        w.citizens.iter().next().expect("someone").0
    }

    fn perched(w: &World, height: u16) -> bool {
        w.citizens
            .iter()
            .any(|(_, c)| c.perch.is_some_and(|p| p.height == height))
    }

    fn up_a_tree(w: &mut World, cid: CitizenId) {
        let c = w.citizens.get_mut(cid).expect("live");
        c.pos = TREE;
        c.path.clear();
        c.perch = Some(Perch {
            height: TREE_TOP,
            down: false,
        });
    }

    #[test]
    fn the_unarmed_run_up_a_tree_and_raiders_cannot_hurt_them() {
        let mut w = grove(1, 2);
        let mut up = 0;
        for _ in 0..600 {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
            up += u32::from(perched(&w, TREE_TOP));
        }
        assert!(up > 400, "up the tree while the raiders are about");
        assert!(w.citizens.iter().all(|(_, c)| c.body.harm() == 0));
    }

    #[test]
    fn raiders_beside_a_tree_cannot_strike_the_climber() {
        let mut w = grove(1, 2);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        for _ in 0..400 {
            for (i, id) in w
                .raiders
                .iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
                .into_iter()
                .enumerate()
            {
                let r = w.raiders.get_mut(id).expect("live");
                r.pos = TREE.offset(1, i as i32, 0);
                r.path.clear();
            }
            w.step();
        }
        let c = w.citizens.get(cid).expect("alive");
        assert_eq!(c.body.harm(), 0);
        assert!(c.perch.is_some_and(|p| p.height == TREE_TOP));
    }

    #[test]
    fn the_climber_comes_down_once_the_raiders_are_gone() {
        let mut w = grove(1, 2);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        w.step();
        assert!(w.citizens.get(cid).expect("live").perch.is_some());
        let ids: Vec<_> = w.raiders.iter().map(|(id, _)| id).collect();
        for id in ids {
            w.slay_raider(id);
        }
        for _ in 0..TREE_TOP {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()));
        }
        assert!(w.citizens.get(cid).expect("live").perch.is_none());
    }

    #[test]
    fn a_fighter_comes_down_to_fight() {
        let mut w = grove(3, 1);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        w.step();
        assert!(w.citizens.get(cid).expect("live").perch.is_none());
    }

    #[test]
    fn an_abandoned_task_brings_the_climber_straight_down() {
        let mut w = grove(1, 0);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        w.abandon(cid);
        assert!(w.citizens.get(cid).expect("live").perch.is_none());
    }

    #[test]
    fn a_tree_that_goes_brings_the_climber_down() {
        let mut w = grove(1, 0);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        w.drop_tree(TREE);
        assert!(w.citizens.get(cid).expect("live").perch.is_none());
        assert_eq!(w.check_invariants(), Ok(()));
    }

    #[test]
    fn up_where_there_is_no_tree_is_a_violation() {
        let mut w = grove(1, 0);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        assert_eq!(w.check_invariants(), Ok(()));
        w.citizens.get_mut(cid).expect("live").pos = TREE.offset(1, 0, 0);
        assert_eq!(
            w.check_invariants(),
            Err(Violation::StuckInTree { citizen: cid })
        );
    }

    #[test]
    fn a_sapling_cannot_be_climbed() {
        let mut w = scene(1, 0);
        w.plant_tree(TREE, false);
        assert!(!w.tree_at(TREE));
    }

    #[test]
    fn height_and_direction_are_in_the_hash() {
        let mut w = grove(1, 0);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        let top = w.state_hash();
        w.citizens.get_mut(cid).expect("live").perch = Some(Perch {
            height: TREE_TOP - 1,
            down: false,
        });
        let lower = w.state_hash();
        w.citizens.get_mut(cid).expect("live").perch = Some(Perch {
            height: TREE_TOP - 1,
            down: true,
        });
        let down = w.state_hash();
        w.citizens.get_mut(cid).expect("live").perch = None;
        let ground = w.state_hash();
        let all = [top, lower, down, ground];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn a_climber_saves_and_loads_the_same() {
        let mut w = grove(1, 0);
        let cid = citizen(&w);
        up_a_tree(&mut w, cid);
        let copy = World::load_bytes(&w.save_bytes()).expect("loads");
        assert_eq!(
            copy.citizens.get(cid).expect("live").perch,
            w.citizens.get(cid).expect("live").perch
        );
        assert_eq!(copy.state_hash(), w.state_hash());
    }

    #[test]
    fn a_climber_one_level_up_is_already_out_of_reach() {
        let low = Perch {
            height: CLIMB_TICKS,
            down: false,
        };
        assert!(low.out_of_reach());
        assert!(
            !Perch {
                height: CLIMB_TICKS - 1,
                down: false
            }
            .out_of_reach()
        );
    }

    #[test]
    fn nobody_runs_to_a_tree_that_is_too_far_away() {
        let mut w = scene(1, 1);
        let far = Pos::new(M - 4 + FLEE_TREE_STEPS as i32 + 3, M + 3, Z);
        w.plant_tree(far, true);
        let cid = citizen(&w);
        let raiders: Vec<Pos> = w.raiders.iter().map(|(_, r)| r.pos).collect();
        assert!(!w.flee_to_tree(cid, &raiders));
        assert!(w.citizens.get(cid).expect("live").path.is_empty());
        let near = Pos::new(M - 4, M + 2, Z);
        w.plant_tree(near, true);
        assert!(w.flee_to_tree(cid, &raiders));
        assert_eq!(w.citizens.get(cid).expect("live").path.first(), Some(&near));
    }
}
