use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::map::CHUNK;
use crate::{Map, Pos, Shape};

/// Calls `f` for every tile a walker on `p` can step to: the eight
/// horizontal neighbours (diagonals only when both sides are open, so nobody
/// squeezes between two walls), the stair above or below, and ramp moves.
/// A running lift joins the lift tiles above and below it. A ramp climbs to the walkable tile one level up and one tile over in a
/// cardinal direction, and only when the space above the ramp is open.
pub fn for_each_step(map: &Map, p: Pos, mut f: impl FnMut(Pos)) {
    let Some(i) = map.index(p) else {
        return;
    };
    // Away from a chunk's side edges every horizontal neighbour sits at a
    // fixed offset in the tile slice, so the eight lookups skip the index
    // arithmetic.
    let (lx, ly) = (p.x % CHUNK, p.y % CHUNK);
    if (1..CHUNK - 1).contains(&lx) && (1..CHUNK - 1).contains(&ly) {
        let tiles = map.tiles();
        let at = |dx: i32, dy: i32| tiles[(i as i32 + dx + dy * CHUNK) as usize];
        let open = [
            at(1, 0).walkable(),
            at(-1, 0).walkable(),
            at(0, 1).walkable(),
            at(0, -1).walkable(),
        ];
        for (k, (dx, dy)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
            if open[k] {
                f(p.offset(dx, dy, 0));
            }
        }
        for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (side_x, side_y) = (
                open[if dx > 0 { 0 } else { 1 }],
                open[if dy > 0 { 2 } else { 3 }],
            );
            if side_x && side_y && at(dx, dy).walkable() {
                f(p.offset(dx, dy, 0));
            }
        }
        let here = tiles[i];
        let ramp_here = here.shape() == Shape::Ramp && is_open_ramp(map, p);
        if here.shape() == Shape::Stair && !here.blocked() {
            for n in [p.up(), p.down()] {
                if is_stair(map, n) {
                    f(n);
                }
            }
        }
        if here.lift() {
            for n in [p.up(), p.down()] {
                if map.get(n).is_some_and(|t| t.lift() && t.walkable()) {
                    f(n);
                }
            }
        }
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
        return;
    }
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
    if map.get(p).is_some_and(|t| t.lift()) {
        for n in [p.up(), p.down()] {
            if map.get(n).is_some_and(|t| t.lift() && t.walkable()) {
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
    map.get(p)
        .is_some_and(|t| t.shape() == Shape::Stair && !t.blocked())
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
    cost: Vec<u32>,
    recording: bool,
    visits: Vec<u32>,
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
            cost: Vec::new(),
            recording: false,
            visits: Vec::new(),
        }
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

    /// Starts or stops noting how many tiles each search visits, for the
    /// soak's measurements. Off by default, so play pays nothing.
    pub fn record(&mut self, on: bool) {
        self.recording = on;
    }

    /// Tiles visited by each search since the last call, oldest first.
    pub fn take_visits(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.visits)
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
    pub fn best<R>(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        good_enough: u8,
        mut goal: impl FnMut(Pos) -> Option<(u8, R)>,
    ) -> Option<(Pos, (u8, R))> {
        path.clear();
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
        let mut popped = 0u32;
        while let Some(i) = self.queue.pop_front() {
            popped += 1;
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
            for_each_step(map, p, |n| {
                let ni = map.index(n).expect("steps stay inside the map");
                if stamp[ni] != current {
                    stamp[ni] = current;
                    parent[ni] = i;
                    queue.push_back(ni as u32);
                }
            });
        }
        if self.recording {
            self.visits.push(popped);
        }
        self.exhausted = self.queue.is_empty()
            && found
                .as_ref()
                .is_none_or(|(_, rank, _)| *rank > good_enough);
        let (end, rank, r) = found?;
        self.path_to(map, map.pos_of(end), path);
        Some((map.pos_of(end), (rank, r)))
    }

    /// The way to the tile `score` rates highest, told how many steps off
    /// each one is. Nought is no goal; of equals, the nearest. `most` is the
    /// best any tile that many steps off or further could rate, and ends
    /// the search once nothing can beat what was found.
    pub fn richest(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        mut score: impl FnMut(Pos, u32) -> u64,
        most: impl Fn(u32) -> u64,
    ) -> Option<Pos> {
        path.clear();
        self.exhausted = false;
        self.queue.clear();
        self.current = self.current.wrapping_add(1);
        if self.current == 0 {
            self.stamp.fill(0);
            self.current = 1;
        }
        let start_index = map.index(start)?;
        self.stamp[start_index] = self.current;
        self.start = start_index;
        self.queue.push_back(start_index as u32);
        let (mut best, mut end) = (0, None);
        let (mut steps, mut left, mut popped) = (0, 1, 0u32);
        while let Some(i) = self.queue.pop_front() {
            popped += 1;
            let p = map.pos_of(i as usize);
            let found = score(p, steps);
            if found > best {
                (best, end) = (found, Some(p));
            }
            let (stamp, parent, queue, current) = (
                &mut self.stamp,
                &mut self.parent,
                &mut self.queue,
                self.current,
            );
            for_each_step(map, p, |n| {
                let ni = map.index(n).expect("steps stay inside the map");
                if stamp[ni] != current {
                    stamp[ni] = current;
                    parent[ni] = i;
                    queue.push_back(ni as u32);
                }
            });
            left -= 1;
            if left == 0 {
                (steps, left) = (steps + 1, self.queue.len());
                if end.is_some() && best >= most(steps) {
                    break;
                }
            }
        }
        if self.recording {
            self.visits.push(popped);
        }
        self.exhausted = self.queue.is_empty();
        self.path_to(map, end?, path);
        end
    }

    /// The cheapest way to the nearest-by-cost tile where `goal` holds,
    /// where each step costs 1 plus whatever `extra` says entering that
    /// tile costs. Slower than [`Search::best`], so used only when some
    /// tiles are to be avoided. `path` is filled as `best` does.
    pub fn cheapest(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        extra: impl Fn(Pos) -> u32,
        mut goal: impl FnMut(Pos) -> bool,
    ) -> Option<Pos> {
        path.clear();
        self.exhausted = false;
        self.current = self.current.wrapping_add(1);
        if self.current == 0 {
            self.stamp.fill(0);
            self.current = 1;
        }
        if self.cost.len() != self.stamp.len() {
            self.cost = vec![0; self.stamp.len()];
        }
        let start_index = map.index(start)?;
        self.stamp[start_index] = self.current;
        self.cost[start_index] = 0;
        self.start = start_index;
        let mut heap = BinaryHeap::new();
        heap.push(Reverse((0u32, start_index as u32)));
        while let Some(Reverse((cost, i))) = heap.pop() {
            let i = i as usize;
            if cost > self.cost[i] {
                continue;
            }
            let p = map.pos_of(i);
            if goal(p) {
                self.path_to(map, p, path);
                return Some(p);
            }
            let (stamp, costs, parent, current) = (
                &mut self.stamp,
                &mut self.cost,
                &mut self.parent,
                self.current,
            );
            for_each_step(map, p, |n| {
                let ni = map.index(n).expect("steps stay inside the map");
                let next = cost.saturating_add(1).saturating_add(extra(n));
                if stamp[ni] != current || next < costs[ni] {
                    stamp[ni] = current;
                    costs[ni] = next;
                    parent[ni] = i as u32;
                    heap.push(Reverse((next, ni as u32)));
                }
            });
        }
        self.exhausted = true;
        None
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
    fn cheapest_goes_round_costly_tiles_and_through_them_when_it_must() {
        let mut map = open_floor();
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let (start, goal) = (Pos::new(0, 5, 0), Pos::new(4, 5, 0));
        let costly = |p: Pos| u32::from(p == Pos::new(2, 5, 0)) * 500;
        let found = search.cheapest(&map, start, &mut path, costly, |p| p == goal);
        assert_eq!(found, Some(goal));
        assert_eq!(path.len(), 4, "a diagonal detour is as short");
        assert!(!path.contains(&Pos::new(2, 5, 0)));
        for y in [0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] {
            map.set(Pos::new(2, y, 0), Tile::new(material::STONE, Shape::Wall));
        }
        let found = search.cheapest(&map, start, &mut path, costly, |p| p == goal);
        assert_eq!(found, Some(goal));
        assert!(path.contains(&Pos::new(2, 5, 0)), "no other way");
        map.set(Pos::new(2, 5, 0), Tile::new(material::STONE, Shape::Wall));
        assert_eq!(
            search.cheapest(&map, start, &mut path, costly, |p| p == goal),
            None
        );
        assert!(search.exhausted());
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
}
