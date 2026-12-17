use std::collections::VecDeque;

use crate::{Map, Pos, Shape};

/// Calls `f` for every tile a walker on `p` can step to: the eight
/// horizontal neighbours (diagonals only when both sides are open, so nobody
/// squeezes between two walls), the stair above or below, and ramp moves.
/// A ramp climbs to the walkable tile one level up and one tile over in a
/// cardinal direction, and only when the space above the ramp is open.
pub fn for_each_step(map: &Map, p: Pos, mut f: impl FnMut(Pos)) {
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let n = p.offset(dx, dy, 0);
        if map.walkable(n) {
            f(n);
        }
    }
    for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        let n = p.offset(dx, dy, 0);
        if map.walkable(n) && map.walkable(p.offset(dx, 0, 0)) && map.walkable(p.offset(0, dy, 0)) {
            f(n);
        }
    }
    if is_stair(map, p) {
        for n in [p.up(), p.down()] {
            if is_stair(map, n) {
                f(n);
            }
        }
    }
    let ramp_here = is_open_ramp(map, p);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if ramp_here {
            let up = p.offset(dx, dy, 1);
            if map.walkable(up) {
                f(up);
            }
        }
        let down = p.offset(dx, dy, -1);
        if is_open_ramp(map, down) {
            f(down);
        }
    }
}

fn is_open_ramp(map: &Map, p: Pos) -> bool {
    map.get(p).is_some_and(|t| t.shape() == Shape::Ramp)
        && map.get(p.up()).is_some_and(|t| t.shape() == Shape::Open)
}

fn is_stair(map: &Map, p: Pos) -> bool {
    map.get(p).is_some_and(|t| t.shape() == Shape::Stair)
}

/// Breadth-first search with buffers reused between calls, so searches do
/// not allocate once warmed up.
#[derive(Default)]
pub struct Search {
    stamp: Vec<u32>,
    parent: Vec<u32>,
    current: u32,
    queue: VecDeque<u32>,
    exhausted: bool,
    start: usize,
    /// Tiles a careful search reaches only when it has no other way.
    hazard: Vec<bool>,
    hazards: Vec<usize>,
    /// Hazard tiles a search met, waiting until the safe ones run out.
    deferred: Vec<u32>,
}

impl Search {
    pub fn new(volume: usize) -> Search {
        Search {
            stamp: vec![0; volume],
            parent: vec![0; volume],
            current: 0,
            queue: VecDeque::new(),
            exhausted: false,
            start: 0,
            hazard: vec![false; volume],
            hazards: Vec::new(),
            deferred: Vec::new(),
        }
    }

    /// Marks the tiles careful searches avoid: they cross one only when
    /// nothing is found without. An empty list costs a search nothing.
    pub fn set_hazards(&mut self, map: &Map, tiles: impl IntoIterator<Item = Pos>) {
        let mut next: Vec<usize> = tiles.into_iter().filter_map(|p| map.index(p)).collect();
        next.sort_unstable();
        next.dedup();
        if next == self.hazards {
            return;
        }
        for &i in &self.hazards {
            self.hazard[i] = false;
        }
        for &i in &next {
            self.hazard[i] = true;
        }
        self.hazards = next;
    }

    /// Stamp of the most recent search. Tiles it visited keep this stamp
    /// until a later search visits them again.
    pub fn last_stamp(&self) -> u32 {
        self.current
    }

    /// Whether the most recent search visited every tile reachable from its
    /// start, rather than stopping early on a good enough goal.
    pub fn exhausted(&self) -> bool {
        self.exhausted
    }

    pub fn visited_by(&self, map: &Map, p: Pos, stamp: u32) -> bool {
        map.index(p).is_some_and(|i| self.stamp[i] == stamp)
    }

    /// Best tile where `goal` returns `Some((rank, _))`: the lowest rank
    /// wins, the nearest in steps among equals. The search stops as soon as
    /// it finds a tile ranked `good_enough` or lower. On success, `path`
    /// holds the steps from `start` to that tile in reverse order, without
    /// `start` itself, so the next step is `path.last()`. The rank is
    /// returned with the goal's value.
    ///
    /// Tiles marked with [`Search::set_hazards`] are crossed only when no
    /// goal is found without them.
    pub fn best<R>(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        good_enough: u8,
        goal: impl FnMut(Pos) -> Option<(u8, R)>,
    ) -> Option<(Pos, (u8, R))> {
        self.best_with(map, start, path, good_enough, true, goal)
    }

    /// [`Search::best`] for walkers who do not mind hazards (raiders).
    pub fn best_unwary<R>(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        good_enough: u8,
        goal: impl FnMut(Pos) -> Option<(u8, R)>,
    ) -> Option<(Pos, (u8, R))> {
        self.best_with(map, start, path, good_enough, false, goal)
    }

    fn best_with<R>(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        good_enough: u8,
        careful: bool,
        mut goal: impl FnMut(Pos) -> Option<(u8, R)>,
    ) -> Option<(Pos, (u8, R))> {
        let careful = careful && !self.hazards.is_empty();
        path.clear();
        self.deferred.clear();
        self.exhausted = false;
        self.queue.clear();
        self.current = self.current.wrapping_add(1);
        if self.current == 0 {
            self.stamp.fill(0);
            self.current = 1;
        }
        let Some(start_index) = map.index(start) else {
            self.exhausted = true;
            return None;
        };
        self.stamp[start_index] = self.current;
        self.start = start_index;
        self.queue.push_back(start_index as u32);

        let mut found: Option<(usize, u8, R)> = None;
        loop {
            let Some(i) = self.queue.pop_front() else {
                if found.is_none() && !self.deferred.is_empty() {
                    self.queue.extend(self.deferred.drain(..));
                    continue;
                }
                break;
            };
            let p = map.pos_of(i as usize);
            if let Some((rank, r)) = goal(p)
                && found.as_ref().is_none_or(|(_, best, _)| rank < *best)
            {
                found = Some((i as usize, rank, r));
                if rank <= good_enough {
                    break;
                }
            }
            let (stamp, parent, queue, current) = (
                &mut self.stamp,
                &mut self.parent,
                &mut self.queue,
                self.current,
            );
            let (hazard, deferred) = (&self.hazard, &mut self.deferred);
            for_each_step(map, p, |n| {
                let ni = map.index(n).expect("steps stay inside the map");
                if stamp[ni] != current {
                    stamp[ni] = current;
                    parent[ni] = i;
                    if careful && hazard[ni] {
                        deferred.push(ni as u32);
                    } else {
                        queue.push_back(ni as u32);
                    }
                }
            });
        }
        self.exhausted = self.queue.is_empty()
            && self.deferred.is_empty()
            && found
                .as_ref()
                .is_none_or(|(_, rank, _)| *rank > good_enough);
        let (end, rank, r) = found?;
        self.path_to(map, map.pos_of(end), path);
        Some((map.pos_of(end), (rank, r)))
    }

    /// The path from the most recent search's start to `to`, a tile it
    /// visited, in the same order as [`Search::best`] gives it.
    pub fn path_to(&self, map: &Map, to: Pos, path: &mut Vec<Pos>) {
        path.clear();
        let mut at = map.index(to).expect("inside the map");
        assert_eq!(self.stamp[at], self.current, "the last search reached it");
        while at != self.start {
            path.push(map.pos_of(at));
            at = self.parent[at] as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tile, material};

    fn nearest(
        search: &mut Search,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        target: Pos,
    ) -> Option<Pos> {
        search
            .best(map, start, path, 0, |p| (p == target).then_some((0, ())))
            .map(|(p, _)| p)
    }

    fn open_floor() -> Map {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..16 {
            for x in 0..16 {
                map.set(Pos::new(x, y, 0), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map
    }

    #[test]
    fn finds_shortest_path_with_diagonals() {
        let map = open_floor();
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let target = Pos::new(4, 4, 0);
        let found = nearest(&mut search, &map, Pos::new(0, 0, 0), &mut path, target);
        assert_eq!(found, Some(target));
        assert_eq!(path.len(), 4);
        assert_eq!(path[0], target);
    }

    #[test]
    fn best_prefers_low_rank_over_distance() {
        let map = open_floor();
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let near = Pos::new(1, 0, 0);
        let far = Pos::new(9, 0, 0);
        let found = search.best(&map, Pos::new(0, 0, 0), &mut path, 0, |p| {
            (p == near)
                .then_some((3, "near"))
                .or((p == far).then_some((1, "far")))
        });
        assert_eq!(found, Some((far, (1, "far"))));
        assert!(search.exhausted());
        assert_eq!(path.len(), 9);
        let found = search.best(&map, Pos::new(0, 0, 0), &mut path, 3, |p| {
            (p == near)
                .then_some((3, "near"))
                .or((p == far).then_some((1, "far")))
        });
        assert_eq!(found, Some((near, (3, "near"))));
        assert!(!search.exhausted());
    }

    #[test]
    fn path_to_any_tile_the_last_search_reached() {
        let map = open_floor();
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let start = Pos::new(0, 0, 0);
        let (near, far) = (Pos::new(2, 0, 0), Pos::new(6, 3, 0));
        let found = nearest(&mut search, &map, start, &mut path, far);
        assert_eq!(found, Some(far));
        let to_far = path.clone();
        search.path_to(&map, near, &mut path);
        assert_eq!(path, [near, Pos::new(1, 0, 0)]);
        search.path_to(&map, far, &mut path);
        assert_eq!(path, to_far);
        search.path_to(&map, start, &mut path);
        assert!(path.is_empty());
    }

    #[test]
    fn no_corner_cutting_between_walls() {
        let mut map = open_floor();
        map.set(Pos::new(1, 0, 0), Tile::new(material::STONE, Shape::Wall));
        map.set(Pos::new(0, 1, 0), Tile::new(material::STONE, Shape::Wall));
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let found = nearest(
            &mut search,
            &map,
            Pos::new(0, 0, 0),
            &mut path,
            Pos::new(1, 1, 0),
        );
        assert_eq!(found, None);
    }

    #[test]
    fn ramps_connect_levels_both_ways() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let low = Pos::new(1, 1, 0);
        let high = Pos::new(2, 1, 1);
        map.set(low, Tile::new(material::STONE, Shape::Ramp));
        map.set(low.up(), Tile::new(material::AIR, Shape::Open));
        map.set(high, Tile::new(material::STONE, Shape::Floor));
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        assert!(nearest(&mut search, &map, low, &mut path, high).is_some());
        assert!(nearest(&mut search, &map, high, &mut path, low).is_some());

        map.set(low.up(), Tile::new(material::STONE, Shape::Wall));
        assert!(nearest(&mut search, &map, low, &mut path, high).is_none());
    }

    #[test]
    fn stairs_connect_levels() {
        let mut map = open_floor();
        map.set(Pos::new(2, 2, 0), Tile::new(material::STONE, Shape::Stair));
        map.set(Pos::new(2, 2, 1), Tile::new(material::STONE, Shape::Stair));
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let up = Pos::new(2, 2, 1);
        assert!(nearest(&mut search, &map, Pos::new(0, 0, 0), &mut path, up).is_some());
        assert_eq!(path.len(), 3);
    }

    /// A strip of floor `rows` tiles wide, 12 long.
    fn strip(rows: i32) -> Map {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..rows {
            for x in 0..12 {
                map.set(Pos::new(x, y, 0), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map
    }

    fn walk(search: &mut Search, map: &Map, unwary: bool) -> Vec<Pos> {
        let mut path = Vec::new();
        let target = Pos::new(10, 0, 0);
        let goal = |p: Pos| (p == target).then_some((0, ()));
        let start = Pos::new(0, 0, 0);
        let found = if unwary {
            search.best_unwary(map, start, &mut path, 0, goal)
        } else {
            search.best(map, start, &mut path, 0, goal)
        };
        assert!(found.is_some());
        path
    }

    #[test]
    fn a_careful_search_goes_round_a_hazard() {
        let map = strip(2);
        let mut search = Search::new(map.volume());
        let hazard = Pos::new(5, 0, 0);
        search.set_hazards(&map, [hazard]);
        assert!(!walk(&mut search, &map, false).contains(&hazard));
        assert_eq!(walk(&mut search, &map, false).len(), 10, "no longer way");
    }

    #[test]
    fn a_careful_search_crosses_a_hazard_when_it_is_the_only_way() {
        let map = strip(1);
        let mut search = Search::new(map.volume());
        let hazard = Pos::new(5, 0, 0);
        search.set_hazards(&map, [hazard]);
        let path = walk(&mut search, &map, false);
        assert!(path.contains(&hazard));
        assert_eq!(path.len(), 10);
    }

    #[test]
    fn a_hazard_in_the_way_is_a_longer_walk_not_a_wall() {
        let mut map = strip(2);
        map.set(Pos::new(5, 1, 0), Tile::new(material::STONE, Shape::Wall));
        let mut search = Search::new(map.volume());
        let hazard = Pos::new(5, 0, 0);
        search.set_hazards(&map, [hazard]);
        assert!(walk(&mut search, &map, false).contains(&hazard));
    }

    #[test]
    fn an_unwary_search_ignores_hazards_and_clearing_them_restores_the_walk() {
        let map = strip(2);
        let mut search = Search::new(map.volume());
        let hazard = Pos::new(5, 0, 0);
        search.set_hazards(&map, [hazard]);
        assert!(walk(&mut search, &map, true).contains(&hazard));
        search.set_hazards(&map, []);
        assert!(walk(&mut search, &map, false).contains(&hazard));
    }

    #[test]
    fn a_far_safe_goal_beats_a_near_one_behind_a_hazard() {
        let map = strip(1);
        let mut search = Search::new(map.volume());
        search.set_hazards(&map, [Pos::new(2, 0, 0)]);
        let mut path = Vec::new();
        let (near, far) = (Pos::new(4, 0, 0), Pos::new(0, 0, 0));
        let found = search.best(&map, Pos::new(1, 0, 0), &mut path, 0, |p| {
            (p == near || p == far).then_some((0, ()))
        });
        assert_eq!(found.map(|f| f.0), Some(far));
    }
}
