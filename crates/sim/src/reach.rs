//! Connected regions of walkable tiles, so the world can tell at once
//! whether anything at all can be reached instead of searching to the end.
//!
//! Steps are symmetric (see [`for_each_step`]), so a region is every tile
//! a walker can reach from any tile in it. Digs that only add tiles or
//! links merge regions in place. Digs that can split one rebuild all.

use crate::path::for_each_step;
use crate::{Map, Pos};

/// What a test counts and switches: whole rebuilds, and a rebuild after
/// each tile of a batch as if it were closed on its own.
#[cfg(test)]
pub(crate) mod probe {
    use std::cell::Cell;

    thread_local! {
        pub static REBUILDS: Cell<usize> = const { Cell::new(0) };
        pub static EACH_TILE: Cell<bool> = const { Cell::new(false) };
    }
}

#[derive(Default)]
pub struct Reach {
    /// Region of each tile, 0 for tiles nobody can stand on.
    label: Vec<u32>,
    /// Tiles per region, indexed by label. Merged-away labels hold 0.
    size: Vec<u32>,
    queue: Vec<usize>,
}

impl Reach {
    pub fn new(map: &Map) -> Reach {
        let mut reach = Reach {
            label: vec![0; map.volume()],
            size: vec![0],
            queue: Vec::new(),
        };
        reach.rebuild(map);
        reach
    }

    /// Region of the tile at `p`, if someone can stand there.
    pub fn region(&self, map: &Map, p: Pos) -> Option<u32> {
        map.index(p).map(|i| self.label[i]).filter(|&l| l != 0)
    }

    /// Tiles in the region labelled `label`.
    pub fn size_of(&self, label: u32) -> u32 {
        self.size[label as usize]
    }

    /// One past the highest label in use, for tables indexed by region.
    pub fn labels(&self) -> usize {
        self.size.len()
    }

    pub fn rebuild(&mut self, map: &Map) {
        #[cfg(test)]
        probe::REBUILDS.set(probe::REBUILDS.get() + 1);
        self.label.fill(0);
        self.size.clear();
        self.size.push(0);
        for i in 0..self.label.len() {
            if self.label[i] == 0 && map.tiles()[i].walkable() {
                let l = self.size.len() as u32;
                self.size.push(0);
                self.flood(map, i, 0, l);
            }
        }
    }

    /// Updates regions after the tile at `p` became walkable or gained
    /// steps, without losing any: it joins every region it now touches.
    pub fn link(&mut self, map: &Map, p: Pos) {
        let Some(i) = map.index(p) else {
            return;
        };
        let mut touching = Vec::new();
        for_each_step(map, p, |n| {
            let ni = map.index(n).expect("steps stay inside the map");
            touching.push((self.label[ni], ni));
        });
        if self.label[i] != 0 {
            touching.push((self.label[i], i));
        }
        touching.sort_unstable();
        touching.dedup_by_key(|(l, _)| *l);
        let Some(&(keep, _)) = touching.iter().max_by_key(|(l, _)| self.size[*l as usize]) else {
            let l = self.size.len() as u32;
            self.size.push(1);
            self.label[i] = l;
            return;
        };
        for &(old, start) in &touching {
            if old != keep {
                self.flood(map, start, old, keep);
                self.size[old as usize] = 0;
            }
        }
        if self.label[i] == 0 {
            self.label[i] = keep;
            self.size[keep as usize] += 1;
        }
    }

    /// Relabels the tiles labelled `from` connected to `start` as `to`.
    fn flood(&mut self, map: &Map, start: usize, from: u32, to: u32) {
        self.label[start] = to;
        self.size[to as usize] += 1;
        self.queue.clear();
        self.queue.push(start);
        while let Some(i) = self.queue.pop() {
            let (label, size, queue) = (&mut self.label, &mut self.size, &mut self.queue);
            for_each_step(map, map.pos_of(i), |n| {
                let ni = map.index(n).expect("steps stay inside the map");
                if label[ni] == from {
                    label[ni] = to;
                    size[to as usize] += 1;
                    queue.push(ni);
                }
            });
        }
    }

    /// Whether these regions split the map exactly as a fresh build does.
    pub fn matches(&self, map: &Map) -> bool {
        let fresh = Reach::new(map);
        let mut to_fresh = std::collections::HashMap::new();
        let mut from_fresh = std::collections::HashMap::new();
        self.label.iter().zip(&fresh.label).all(|(&a, &b)| {
            (a == 0) == (b == 0)
                && *to_fresh.entry(a).or_insert(b) == b
                && *from_fresh.entry(b).or_insert(a) == a
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shape, Tile, material};

    /// Two floor rooms at z 1 split by a wall column at x 5.
    fn two_rooms() -> Map {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..4 {
            for x in (0..11).filter(|&x| x != 5) {
                map.set(Pos::new(x, y, 1), Tile::new(material::STONE, Shape::Floor));
            }
        }
        map
    }

    #[test]
    fn walls_split_regions_and_a_dig_joins_them() {
        let mut map = two_rooms();
        let mut reach = Reach::new(&map);
        let (a, b) = (Pos::new(0, 0, 1), Pos::new(10, 3, 1));
        assert_ne!(reach.region(&map, a), reach.region(&map, b));
        assert_eq!(reach.region(&map, Pos::new(5, 0, 1)), None);

        let door = Pos::new(5, 2, 1);
        map.set(door, Tile::new(material::STONE, Shape::Floor));
        reach.link(&map, door);
        assert_eq!(reach.region(&map, a), reach.region(&map, b));
        assert!(reach.matches(&map));
    }

    #[test]
    fn a_lone_dug_tile_starts_its_own_region() {
        let mut map = two_rooms();
        let mut reach = Reach::new(&map);
        let pocket = Pos::new(3, 10, 1);
        map.set(pocket, Tile::new(material::STONE, Shape::Floor));
        reach.link(&map, pocket);
        assert!(reach.region(&map, pocket).is_some());
        assert_ne!(
            reach.region(&map, pocket),
            reach.region(&map, Pos::new(0, 0, 1))
        );
        assert!(reach.matches(&map));
    }

    #[test]
    fn stairs_join_levels() {
        let mut map = two_rooms();
        map.set(Pos::new(2, 2, 3), Tile::new(material::STONE, Shape::Floor));
        let mut reach = Reach::new(&map);
        for z in 1..=3 {
            let p = Pos::new(2, 2, z);
            map.set(p, Tile::new(material::STONE, Shape::Stair));
            reach.link(&map, p);
        }
        assert_eq!(
            reach.region(&map, Pos::new(2, 2, 3)),
            reach.region(&map, Pos::new(0, 0, 1))
        );
        assert!(reach.matches(&map));

        map.set(Pos::new(2, 2, 2), Tile::new(material::STONE, Shape::Wall));
        assert!(!reach.matches(&map), "a split needs a rebuild");
        reach.rebuild(&map);
        assert_ne!(
            reach.region(&map, Pos::new(2, 2, 3)),
            reach.region(&map, Pos::new(0, 0, 1))
        );
    }
}
