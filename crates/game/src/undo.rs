//! Undo for what the player marked or planned: a stack of the tiles each
//! order added, taken back with cancel orders while no work has started.
//! Kept by the client, so saves do not change.

use sim::{Area, Command, Pos, World};
use std::collections::BTreeSet;

/// Orders kept; the oldest fall off.
const DEPTH: usize = 50;

#[derive(Default)]
pub struct Undo {
    /// The world these orders were given in (see `Sim::era`).
    era: u64,
    /// The tiles each order added, newest last.
    orders: Vec<Vec<Pos>>,
    /// The newest order is a brush stroke still being painted.
    stroke: bool,
}

impl Undo {
    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }

    /// Submits `command`, remembering which tiles it marked if it is one
    /// that can be taken back. With `more` it joins the brush stroke the
    /// last order began, so one undo takes back the whole stroke.
    pub fn submit(&mut self, world: &mut World, era: u64, command: Command, more: bool) {
        let Some(area) = area_of(&command) else {
            world.submit(command);
            return;
        };
        if self.era != era {
            self.era = era;
            self.orders.clear();
        }
        if !more {
            self.stroke = false;
        }
        world.apply_pending();
        let before = marked(world, area);
        world.submit(command);
        world.apply_pending();
        let added: Vec<Pos> = marked(world, area).difference(&before).copied().collect();
        if added.is_empty() {
            return;
        }
        match self.orders.last_mut() {
            Some(last) if more && self.stroke => last.extend(added),
            _ => {
                self.orders.push(added);
                self.stroke = true;
            }
        }
        if self.orders.len() > DEPTH {
            self.orders.remove(0);
        }
    }

    /// Cancels the newest order's tiles that no one has started on. Says
    /// what happened when nothing could be taken back.
    pub fn undo(&mut self, world: &mut World, era: u64) -> Option<String> {
        if self.era != era {
            self.orders.clear();
        }
        let tiles = self.orders.pop()?;
        let mut left = 0;
        for p in tiles {
            if !marked(world, Area::single(p)).contains(&p) {
                continue;
            }
            if started(world, p) {
                left += 1;
            } else {
                world.submit(Command::CancelDesignation {
                    area: Area::single(p),
                });
            }
        }
        (left > 0).then(|| format!("{left} already started, left"))
    }
}

/// The area an order of marks or plans covers.
fn area_of(command: &Command) -> Option<Area> {
    match *command {
        Command::Designate { area, .. }
        | Command::PlanFurniture { area, .. }
        | Command::PlanWall { area, .. }
        | Command::PlanFloor { area, .. }
        | Command::PlanStairwell { area }
        | Command::Flatten { area }
        | Command::PlanReplace { area, .. }
        | Command::PlanRamp { area }
        | Command::PlanMechanism { area, .. }
        | Command::PlanMechanismOf { area, .. }
        | Command::PlanPiece { area, .. } => Some(area),
        _ => None,
    }
}

/// The tiles in `area` with a dig job, a building site, a planned site or
/// floor, or a stairwell.
fn marked(world: &World, area: Area) -> BTreeSet<Pos> {
    let jobs = world.jobs().iter().map(|(_, j)| j.target);
    let sites = world.sites().keys().copied();
    let planned = world.planned_sites().keys().copied();
    let roofs = world.planned_roofs().iter().copied();
    let wells = world.stairwells().keys().copied();
    jobs.chain(sites)
        .chain(planned)
        .chain(roofs)
        .chain(wells)
        .filter(|&p| area.contains(p))
        .collect()
}

/// Whether digging or building at `p` has begun.
fn started(world: &World, p: Pos) -> bool {
    let dug = world
        .jobs()
        .iter()
        .any(|(_, j)| j.target == p && j.progress > 0);
    let built = world
        .sites()
        .get(&p)
        .is_some_and(|s| s.progress > 0 || s.brought() > 0);
    dug || built
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{DigKind, DigOrder, Map, Rng};

    fn world() -> World {
        World::new(Map::layered(2, 2, 1, 10, &mut Rng::new(3)))
    }

    fn dig(area: Area) -> Command {
        Command::Designate {
            area,
            order: DigOrder::new(DigKind::Floor),
        }
    }

    fn box_at(x: i32, y: i32) -> Area {
        Area::new(Pos::new(x, y, 2), Pos::new(x + 2, y + 2, 2))
    }

    fn job_count(w: &World) -> usize {
        w.jobs().iter().count()
    }

    #[test]
    fn undoing_a_dig_order_removes_its_jobs_and_restores_the_hash() {
        let mut w = world();
        let mut u = Undo::default();
        let a = box_at(4, 4);
        u.submit(&mut w, 1, dig(a), false);
        assert_eq!(job_count(&w), 9);
        assert!(w.map().get(Pos::new(4, 4, 2)).unwrap().designated());
        assert!(!u.is_empty());
        assert!(u.undo(&mut w, 1).is_none());
        w.apply_pending();
        assert_eq!(job_count(&w), 0);
        assert!(!w.map().get(Pos::new(4, 4, 2)).unwrap().designated());
        assert!(u.is_empty());
    }

    #[test]
    fn undo_takes_back_the_newest_order_first_and_keeps_older_marks() {
        let mut w = world();
        let mut u = Undo::default();
        u.submit(&mut w, 1, dig(box_at(1, 1)), false);
        u.submit(&mut w, 1, dig(box_at(8, 8)), false);
        assert_eq!(job_count(&w), 18);
        u.undo(&mut w, 1);
        w.apply_pending();
        assert_eq!(job_count(&w), 9);
        assert!(w.jobs().iter().all(|(_, j)| j.target.x < 5));
    }

    #[test]
    fn a_brush_stroke_is_one_undo_and_a_new_order_starts_a_new_one() {
        let mut w = world();
        let mut u = Undo::default();
        u.submit(&mut w, 1, dig(Area::single(Pos::new(3, 3, 2))), false);
        u.submit(&mut w, 1, dig(Area::single(Pos::new(4, 3, 2))), true);
        u.submit(&mut w, 1, dig(Area::single(Pos::new(5, 3, 2))), true);
        u.submit(&mut w, 1, dig(Area::single(Pos::new(9, 9, 2))), false);
        assert_eq!(job_count(&w), 4);
        u.undo(&mut w, 1);
        w.apply_pending();
        assert_eq!(job_count(&w), 3);
        u.undo(&mut w, 1);
        w.apply_pending();
        assert_eq!(job_count(&w), 0);
    }

    #[test]
    fn an_empty_undo_does_nothing_and_a_new_world_forgets_the_stack() {
        let mut w = world();
        let mut u = Undo::default();
        assert!(u.is_empty());
        assert!(u.undo(&mut w, 1).is_none());
        u.submit(&mut w, 1, dig(box_at(4, 4)), false);
        assert!(u.undo(&mut w, 2).is_none());
        w.apply_pending();
        assert_eq!(job_count(&w), 9, "another era's orders are not undone");
        assert!(u.is_empty());
    }

    #[test]
    fn orders_that_mark_nothing_are_not_kept_and_other_commands_pass_through() {
        let mut w = world();
        let mut u = Undo::default();
        u.submit(&mut w, 1, dig(box_at(4, 4)), false);
        u.submit(&mut w, 1, dig(box_at(4, 4)), false);
        assert_eq!(u.orders.len(), 1, "a repeat marks no new tile");
        u.submit(
            &mut w,
            1,
            Command::SpawnCitizen {
                at: Pos::new(1, 1, 10),
            },
            false,
        );
        assert_eq!(u.orders.len(), 1);
    }

    #[test]
    fn only_the_newest_fifty_orders_are_kept() {
        let mut w = world();
        let mut u = Undo::default();
        for i in 0..60 {
            let p = Pos::new(i % 20, i / 20, 2);
            u.submit(&mut w, 1, dig(Area::single(p)), false);
        }
        assert_eq!(u.orders.len(), DEPTH);
    }

    #[test]
    fn a_job_that_has_begun_is_left_and_the_count_is_said() {
        let mut w = world();
        let mut u = Undo::default();
        let shaft = Command::Designate {
            area: Area::new(Pos::new(8, 8, 7), Pos::new(8, 8, 10)),
            order: DigOrder::new(DigKind::Stair),
        };
        u.submit(&mut w, 1, shaft, false);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(4, 4, 10),
        });
        for kind in [sim::ItemKind::Pick, sim::ItemKind::Axe] {
            w.submit(Command::AddItem {
                at: Pos::new(4, 4, 10),
                kind,
                material: sim::material::STONE,
            });
        }
        let mut begun = false;
        for _ in 0..3000 {
            w.step();
            if w.jobs().iter().any(|(_, j)| j.progress > 0) {
                begun = true;
                break;
            }
        }
        assert!(begun, "the digger never started");
        let said = u.undo(&mut w, 1);
        assert_eq!(said.as_deref(), Some("1 already started, left"));
    }

    #[test]
    fn a_stroke_does_not_join_the_order_before_a_repeat_that_marked_nothing() {
        let mut w = world();
        let mut u = Undo::default();
        u.submit(&mut w, 1, dig(Area::single(Pos::new(3, 3, 2))), false);
        u.submit(&mut w, 1, dig(Area::single(Pos::new(3, 3, 2))), false);
        u.submit(&mut w, 1, dig(Area::single(Pos::new(9, 9, 2))), true);
        u.undo(&mut w, 1);
        w.apply_pending();
        assert_eq!(job_count(&w), 1);
        assert!(w.jobs().iter().all(|(_, j)| j.target.x == 3));
    }

    #[test]
    fn a_site_with_materials_brought_but_no_work_has_started() {
        let mut w = world();
        let mut u = Undo::default();
        let wall = Command::PlanWall {
            area: Area::single(Pos::new(6, 6, 10)),
            material: None,
        };
        u.submit(&mut w, 1, wall, false);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(4, 4, 10),
        });
        w.submit(Command::AddGoods {
            at: Pos::new(5, 4, 10),
            material: sim::material::STONE,
            amount: 20,
        });
        let mut carried = false;
        for _ in 0..3000 {
            w.step();
            let site = w.sites().get(&Pos::new(6, 6, 10));
            if site.is_some_and(|s| s.progress == 0 && s.brought() > 0) {
                carried = true;
                break;
            }
        }
        assert!(
            carried,
            "materials never reached the site before work began"
        );
        let said = u.undo(&mut w, 1);
        assert_eq!(said.as_deref(), Some("1 already started, left"));
    }
}
