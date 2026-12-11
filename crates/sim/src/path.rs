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
pub struct Search {
    stamp: Vec<u32>,
    parent: Vec<u32>,
    current: u32,
    queue: VecDeque<u32>,
}

impl Search {
    pub fn new(volume: usize) -> Search {
        Search {
            stamp: vec![0; volume],
            parent: vec![0; volume],
            current: 0,
            queue: VecDeque::new(),
        }
    }

    /// Stamp of the most recent search. Tiles it visited keep this stamp
    /// until a later search visits them again.
    pub fn last_stamp(&self) -> u32 {
        self.current
    }

    pub fn visited_by(&self, map: &Map, p: Pos, stamp: u32) -> bool {
        map.index(p).is_some_and(|i| self.stamp[i] == stamp)
    }

    /// Nearest tile (in steps) where `goal` returns `Some`. On success,
    /// `path` holds the steps from `start` to that tile in reverse order,
    /// without `start` itself, so the next step is `path.last()`.
    pub fn nearest<R>(
        &mut self,
        map: &Map,
        start: Pos,
        path: &mut Vec<Pos>,
        mut goal: impl FnMut(Pos) -> Option<R>,
    ) -> Option<(Pos, R)> {
        path.clear();
        self.queue.clear();
        self.current = self.current.wrapping_add(1);
        if self.current == 0 {
            self.stamp.fill(0);
            self.current = 1;
        }
        let start_index = map.index(start)?;
        self.stamp[start_index] = self.current;
        self.queue.push_back(start_index as u32);

        while let Some(i) = self.queue.pop_front() {
            let p = map.pos_of(i as usize);
            if let Some(r) = goal(p) {
                let mut at = i as usize;
                while at != start_index {
                    path.push(map.pos_of(at));
                    at = self.parent[at] as usize;
                }
                return Some((p, r));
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
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tile, material};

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
        let found = search.nearest(&map, Pos::new(0, 0, 0), &mut path, |p| {
            (p == target).then_some(())
        });
        assert_eq!(found, Some((target, ())));
        assert_eq!(path.len(), 4);
        assert_eq!(path[0], target);
    }

    #[test]
    fn no_corner_cutting_between_walls() {
        let mut map = open_floor();
        map.set(Pos::new(1, 0, 0), Tile::new(material::STONE, Shape::Wall));
        map.set(Pos::new(0, 1, 0), Tile::new(material::STONE, Shape::Wall));
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let found = search.nearest(&map, Pos::new(0, 0, 0), &mut path, |p| {
            (p == Pos::new(1, 1, 0)).then_some(())
        });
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
        assert!(
            search
                .nearest(&map, low, &mut path, |p| (p == high).then_some(()))
                .is_some()
        );
        assert!(
            search
                .nearest(&map, high, &mut path, |p| (p == low).then_some(()))
                .is_some()
        );

        map.set(low.up(), Tile::new(material::STONE, Shape::Wall));
        assert!(
            search
                .nearest(&map, low, &mut path, |p| (p == high).then_some(()))
                .is_none()
        );
    }

    #[test]
    fn stairs_connect_levels() {
        let mut map = open_floor();
        map.set(Pos::new(2, 2, 0), Tile::new(material::STONE, Shape::Stair));
        map.set(Pos::new(2, 2, 1), Tile::new(material::STONE, Shape::Stair));
        let mut search = Search::new(map.volume());
        let mut path = Vec::new();
        let up = Pos::new(2, 2, 1);
        assert!(
            search
                .nearest(&map, Pos::new(0, 0, 0), &mut path, |p| (p == up)
                    .then_some(()))
                .is_some()
        );
        assert_eq!(path.len(), 3);
    }
}
