//! Stools and ladders. A dig or a wall one or two levels above every tile
//! someone can stand on asks for a step. The worker fetches the nearest
//! free one, carries it to a tile beside the work, sets it down and works
//! from it. Nobody else may take a step while it is claimed, and nobody
//! may path over it: a step is no stair. When the work is done the worker
//! takes it to the next job that needs one, or to a stockpile.

use super::stores::room;
use super::{CitizenId, ItemId, ItemKind, Piece, World, digorder::Waits, open_jobs_above};
use crate::{Event, Labors, Pos};

/// The step a worker fetches, carries or stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Climb {
    pub item: ItemId,
    /// Lifted, and on the way to `spot`.
    pub carrying: bool,
    /// Set down at `spot`, with the worker up on it.
    pub up: bool,
    /// Where the step is set down, or will be.
    pub spot: Pos,
}

impl Climb {
    /// On the way to pick up `item`, to set it down at `spot`.
    pub(super) fn fetching(item: ItemId, spot: Pos) -> Climb {
        Climb {
            item,
            carrying: false,
            up: false,
            spot,
        }
    }
}

/// The most levels the free steps of a region (stools, ladders) lift.
pub(super) fn lift_of(free: [u32; 2]) -> u8 {
    if free[1] > 0 {
        2
    } else {
        u8::from(free[0] > 0)
    }
}

impl World {
    /// Levels the step a citizen stands on lifts them; 0 on the ground.
    pub(super) fn lift(&self, cid: CitizenId) -> u8 {
        self.citizens
            .get(cid)
            .and_then(|c| c.climb)
            .filter(|k| k.up)
            .map_or(0, |k| self.items.get(k.item).expect("live").kind.reach())
    }

    /// Free stools and ladders by region label.
    pub(super) fn free_steps(&self) -> Vec<[u32; 2]> {
        let mut out = vec![[0; 2]; self.reach.labels()];
        for (_, item) in self.items.iter() {
            let reach = item.kind.reach();
            if reach == 0 || item.carrier.is_some() {
                continue;
            }
            if let Some(r) = self.reach.region(&self.map, item.at) {
                out[r as usize][usize::from(reach - 1)] += 1;
            }
        }
        out
    }

    /// Takes a claimed step off the free count of its region.
    pub(super) fn take_stock(&self, stock: &mut [[u32; 2]], item: ItemId) {
        let item = self.items.get(item).expect("live");
        if let Some(r) = self.reach.region(&self.map, item.at) {
            let n = &mut stock[r as usize][usize::from(item.kind.reach() - 1)];
            *n = n.saturating_sub(1);
        }
    }

    /// Claims the nearest free step from `start` that lifts `up` levels:
    /// a stool for one, else a ladder. `path` is left leading to it.
    pub(super) fn claim_step(
        &mut self,
        cid: CitizenId,
        start: Pos,
        up: u8,
        path: &mut Vec<Pos>,
    ) -> Option<ItemId> {
        let kinds: &[ItemKind] = if up == 1 {
            &[ItemKind::Stool, ItemKind::Ladder]
        } else {
            &[ItemKind::Ladder]
        };
        for &kind in kinds {
            if let Some((_, item)) = self.item_for(start, kind, path) {
                self.claim_item(item, cid);
                return Some(item);
            }
        }
        None
    }

    /// Sends a citizen already at `spot` for a step that lifts `up`
    /// levels. False when none is free.
    pub(super) fn begin_climb(&mut self, cid: CitizenId, spot: Pos, up: u8) -> bool {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.claim_step(cid, at, up, &mut path);
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path = path;
        if let Some(item) = found {
            citizen.climb = Some(Climb::fetching(item, spot));
        }
        found.is_some()
    }

    /// Walkable tiles from which a step lifting up to `lift` levels
    /// reaches the tile `p`.
    pub(super) fn up_stands(&self, p: Pos, lift: u8) -> Vec<Pos> {
        let mut out = Vec::new();
        for dz in 1..=i32::from(lift) {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let q = p.offset(dx, dy, -dz);
                    if self.map.walkable(q) {
                        out.push(q);
                    }
                }
            }
        }
        out
    }

    /// Picks the step up, carries it to its spot and sets it down for
    /// the citizen to climb. True when it used the citizen's tick.
    pub(super) fn work_climb(&mut self, cid: CitizenId) -> bool {
        let citizen = self.citizens.get(cid).expect("live");
        let climb = citizen.climb.expect("called for climbers");
        let (at, busy) = (
            citizen.pos,
            citizen.job.is_some() || citizen.build.is_some() || citizen.forage.is_some(),
        );
        if climb.up {
            if busy {
                return false;
            }
            self.settle_climb(cid);
            return true;
        }
        if !busy {
            self.drop_climb(cid);
            return true;
        }
        if !climb.carrying {
            if at != self.items.get(climb.item).expect("live").at {
                self.drop_climb(cid);
                return true;
            }
            self.lift_item(climb.item);
            self.citizens.get_mut(cid).expect("live").climb = Some(Climb {
                carrying: true,
                ..climb
            });
            if !self.walk_to(cid, climb.spot) {
                self.drop_climb(cid);
            }
            return true;
        }
        if at == climb.spot {
            self.set_down(cid, climb);
        } else {
            self.drop_climb(cid);
        }
        true
    }

    /// Sets a carried step down where the citizen stands and puts them
    /// up on it.
    fn set_down(&mut self, cid: CitizenId, climb: Climb) {
        let at = self.citizens.get(cid).expect("live").pos;
        self.items.get_mut(climb.item).expect("live").at = at;
        self.item_at.entry(at).or_default().push(climb.item);
        self.goods_version += 1;
        self.citizens.get_mut(cid).expect("live").climb = Some(Climb {
            carrying: false,
            up: true,
            ..climb
        });
    }

    /// Sends the citizen along a path to `to`, false if there is none.
    fn walk_to(&mut self, cid: CitizenId, to: Pos) -> bool {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == to).then_some((0, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        found.is_some()
    }

    /// A worker up on a step with nothing left to do there climbs down.
    pub(super) fn settle_climb_if_done(&mut self, cid: CitizenId) {
        let done = self.citizens.get(cid).is_some_and(|c| {
            c.climb.is_some_and(|k| k.up)
                && c.job.is_none()
                && c.build.is_none()
                && c.forage.is_none()
        });
        if done {
            self.settle_climb(cid);
        }
    }

    /// Climbs down, picks the step up and takes it to the next job that
    /// needs one, or to a stockpile, or leaves it free where it stands.
    fn settle_climb(&mut self, cid: CitizenId) {
        let climb = self
            .citizens
            .get(cid)
            .and_then(|c| c.climb)
            .expect("called for climbers");
        let reach = self.items.get(climb.item).expect("live").kind.reach();
        let next = self
            .next_dig(cid, reach)
            .or_else(|| self.next_wall(cid, reach));
        if let Some(spot) = next {
            self.lift_item(climb.item);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.climb = Some(Climb {
                carrying: true,
                up: false,
                spot,
                ..climb
            });
            return;
        }
        self.citizens.get_mut(cid).expect("live").climb = None;
        if !self.carry_to_stockpile(cid, climb.item, false) {
            self.release_item(climb.item, self.citizens.get(cid).expect("live").pos, false);
        }
    }

    /// Takes the nearest open dig job above the ground that a step of
    /// `reach` serves, sending the citizen to its spot. The spot, if any.
    fn next_dig(&mut self, cid: CitizenId, reach: u8) -> Option<Pos> {
        let citizen = self.citizens.get(cid).expect("live");
        if self.open_jobs() == 0
            || !citizen.labors.contains(Labors::MINING)
            || citizen.burrow.is_some()
            || self.sheltered(cid)
        {
            return None;
        }
        let at = citizen.pos;
        self.ensure_dig_depth();
        let mut path = std::mem::take(&mut self.scratch_path);
        let mut hits = Vec::new();
        let waits = Waits::new(&self.trees, &self.orchard, &self.dig_depth, &self.job_at);
        let (map, reach_map, jobs) = (&self.map, &self.reach, &self.jobs);
        let found = self.search.best(map, at, &mut path, 0, |p| {
            hits.clear();
            open_jobs_above(map, reach_map, jobs, &waits, p, reach, &mut hits);
            hits.iter().copied().min_by_key(|(rank, _)| *rank)
        });
        let Some((spot, (_, job_id))) = found else {
            self.scratch_path = path;
            return None;
        };
        self.count_open(job_id, -1);
        self.jobs.get_mut(job_id).expect("live").worker = Some(cid);
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.job = Some(job_id);
        std::mem::swap(&mut citizen.path, &mut path);
        self.scratch_path = path;
        self.events.push(Event::JobAssigned {
            job: job_id,
            citizen: cid,
        });
        Some(spot)
    }

    /// Takes the nearest supplied wall site that nobody reaches from the
    /// ground, if a step of `reach` serves it. The spot, if any.
    fn next_wall(&mut self, cid: CitizenId, reach: u8) -> Option<Pos> {
        let citizen = self.citizens.get(cid).expect("live");
        if !citizen.labors.contains(Labors::BUILDING) {
            return None;
        }
        let at = citizen.pos;
        let region = self.reach.region(&self.map, at)?;
        let near = |p: Pos| (p.x - at.x).abs() + (p.y - at.y).abs() + (p.z - at.z).abs();
        let (site, spot) = self
            .sites
            .iter()
            .filter(|(_, s)| {
                matches!(s.piece, Piece::Wall | Piece::Floor) && s.builder.is_none() && s.supplied()
            })
            .filter(|&(&p, _)| !self.grounded_site(p, region))
            .filter_map(|(&p, _)| {
                self.up_stands(p, reach)
                    .into_iter()
                    .filter(|&q| self.reach.region(&self.map, q) == Some(region))
                    .min_by_key(|&q| near(q))
                    .map(|q| (p, q))
            })
            .min_by_key(|&(_, q)| near(q))?;
        let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == spot).then_some((0, ()))
        });
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path = path;
        found?;
        citizen.build = Some(super::Build {
            site,
            fetch: None,
            item: None,
            up: Some(spot),
        });
        self.sites.get_mut(&site).expect("listed").builder = Some(cid);
        Some(spot)
    }

    /// Whether builders in `region` can work the site on `p` from the
    /// ground.
    pub(super) fn grounded_site(&self, p: Pos, region: u32) -> bool {
        self.site_stands(p)
            .into_iter()
            .any(|q| self.reach.region(&self.map, q) == Some(region))
    }

    /// Sends the citizen carrying `item` to the nearest stockpile tile
    /// with room. False when there is none, and nothing changes. An item
    /// already `lifted` is in hand, off the ground.
    pub(super) fn carry_to_stockpile(
        &mut self,
        cid: CitizenId,
        item: ItemId,
        lifted: bool,
    ) -> bool {
        let at = self.citizens.get(cid).expect("live").pos;
        let mut path = std::mem::take(&mut self.scratch_path);
        let (stockpile, room) = (&self.stockpile, room!(self));
        let kind = self.items.get(item).expect("live").kind;
        let found = self.search.best(&self.map, at, &mut path, 0, |q| {
            (stockpile.contains(&q) && room.items(q, kind) > 0).then_some((0, ()))
        });
        let Some((to, _)) = found else {
            self.scratch_path = path;
            return false;
        };
        if !lifted {
            self.lift_item(item);
        }
        *self.items_bound.entry(to).or_default() += 1;
        let citizen = self.citizens.get_mut(cid).expect("live");
        std::mem::swap(&mut citizen.path, &mut path);
        self.scratch_path = path;
        citizen.carry = Some(super::Carry {
            item,
            to,
            carrying: true,
        });
        true
    }

    /// Ends a citizen's climb. A step still being carried goes down
    /// where they stand; one set down is free again.
    pub(super) fn drop_climb(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(climb) = citizen.climb.take() else {
            return;
        };
        let at = citizen.pos;
        self.release_item(climb.item, at, climb.carrying);
    }

    /// Frees every step lying on `p` that someone fetched or stands on.
    pub(super) fn release_climbs_at(&mut self, p: Pos) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| {
                c.climb
                    .is_some_and(|k| !k.carrying && self.items.get(k.item).expect("live").at == p)
            })
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_climb(cid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Area, Command, DigKind, DigOrder, ItemKind, Map, Shape, Tile, Violation, material,
    };

    const Z: i32 = 5;

    fn climbing() -> World {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..5 {
            for x in 0..8 {
                map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map.reveal_from([Pos::new(0, 0, Z)]);
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, Z),
        });
        w.submit(Command::AddItem {
            at: Pos::new(0, 0, Z),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(6, 4, Z),
            kind: ItemKind::Stool,
            material: material::WOOD,
        });
        w.submit(Command::Designate {
            area: Area::single(Pos::new(4, 2, Z + 1)),
            order: DigOrder::new(DigKind::Floor),
        });
        for _ in 0..600 {
            w.step();
            if w.citizens
                .iter()
                .any(|(_, c)| c.climb.is_some_and(|k| k.up))
            {
                return w;
            }
        }
        panic!("nobody climbed");
    }

    #[test]
    fn standing_up_with_no_job_is_a_violation() {
        let mut w = climbing();
        assert_eq!(w.check_invariants(), Ok(()));
        let cid = w.citizens.iter().next().expect("one").0;
        w.citizens.get_mut(cid).expect("live").job = None;
        assert!(matches!(
            w.check_invariants(),
            Err(Violation::StuckOnStep { .. })
        ));
    }

    #[test]
    fn standing_up_off_the_step_is_a_violation() {
        let mut w = climbing();
        let cid = w.citizens.iter().next().expect("one").0;
        w.citizens.get_mut(cid).expect("live").pos = Pos::new(1, 1, Z);
        assert!(matches!(
            w.check_invariants(),
            Err(Violation::StuckOnStep { .. })
        ));
    }

    #[test]
    fn the_step_goes_on_to_a_supplied_wall_the_ground_cannot_reach() {
        let ledge = Pos::new(5, 2, Z + 1);
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..5 {
            for x in 0..8 {
                map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map.set(
            ledge,
            Tile::new(material::STONE, Shape::Floor).with_revealed(true),
        );
        map.reveal_from([Pos::new(0, 0, Z)]);
        let mut w = World::new(map);
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, Z),
        });
        w.submit(Command::AddItem {
            at: Pos::new(0, 0, Z),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        w.submit(Command::AddItem {
            at: Pos::new(6, 4, Z),
            kind: ItemKind::Stool,
            material: material::WOOD,
        });
        w.submit(Command::PlanWall {
            area: Area::single(ledge),
            material: None,
        });
        w.apply_pending();
        let block = super::super::build::BUILD_MATERIALS
            .iter()
            .position(|&m| m == material::BLOCK)
            .expect("blocks build");
        w.sites.get_mut(&ledge).expect("planned").delivered[block] = 1;
        w.submit(Command::Designate {
            area: Area::single(Pos::new(4, 2, Z + 1)),
            order: DigOrder::new(DigKind::Floor),
        });
        let mut dug = false;
        let mut dropped_between = false;
        for _ in 0..1500 {
            w.step();
            w.check_invariants().unwrap();
            let c = w.citizens.iter().next().expect("one").1;
            dug |= w.jobs.is_empty();
            if dug && !w.sites.is_empty() && c.climb.is_none() {
                dropped_between = true;
            }
        }
        assert!(dug);
        assert!(w.sites.is_empty(), "the wall went up");
        assert!(!dropped_between);
    }
}
