//! Roads on the world map (see 14, Roads). A realm builds them during
//! history between its own towns, and between the seats of realms at peace
//! whose lands touch. A road is a run of neighbouring regions over land;
//! where it crosses a river it has a bridge, and it never crosses water.
//! Walking a road region costs about half the days (see `road_days`).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::atlas::Atlas;
use crate::settlement::{SettlementId, crossing_days, neighbours, road_days};

/// The most days a new road may cost to walk by the way it takes.
pub const ROAD_REACH: u32 = 60;
/// Seats of two realms are joined only when a town of one stands this close
/// to a town of the other, in regions.
pub const TOUCH_REACH: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Road {
    pub from: SettlementId,
    pub to: SettlementId,
    /// The year it was finished.
    pub year: i32,
    /// The regions it runs through, both ends included.
    pub cells: Vec<(u32, u32)>,
}

impl Road {
    /// Regions on it where it crosses a river.
    pub fn bridges(&self, atlas: &Atlas) -> Vec<(u32, u32)> {
        self.cells
            .iter()
            .copied()
            .filter(|&(x, y)| atlas.get(x, y).river)
            .collect()
    }
}

/// Which regions any of `roads` run through, row by row.
pub fn grid(size: u32, roads: &[Road]) -> Vec<bool> {
    let mut on = vec![false; (size * size) as usize];
    for road in roads {
        for &(x, y) in &road.cells {
            on[(y * size + x) as usize] = true;
        }
    }
    on
}

/// Days to walk into a region, with the roads in `on`; 0 for water.
pub fn days_into(atlas: &Atlas, on: &[bool], x: u32, y: u32) -> u8 {
    let here = atlas.get(x, y);
    if on[(y * atlas.size + x) as usize] {
        road_days(here.biome)
    } else {
        crossing_days(here.biome, here.river)
    }
}

/// The cheapest way over land from any of `starts` to a region `goal` says
/// yes to, in walking days no more than `reach`, both ends included. The
/// way begins at whichever start is nearest.
pub fn cheapest(
    atlas: &Atlas,
    on: &[bool],
    starts: &[(u32, u32)],
    goal: impl Fn((u32, u32)) -> bool,
    reach: u32,
) -> Option<Vec<(u32, u32)>> {
    let size = atlas.size;
    let index = |(x, y): (u32, u32)| (y * size + x) as usize;
    let mut best = vec![u32::MAX; (size * size) as usize];
    let mut came = vec![u32::MAX; best.len()];
    let mut open = BinaryHeap::new();
    for &s in starts {
        best[index(s)] = 0;
        open.push(Reverse((0u32, s)));
    }
    while let Some(Reverse((d, at))) = open.pop() {
        if d > best[index(at)] {
            continue;
        }
        if d > 0 && goal(at) {
            let mut way = vec![at];
            while came[index(*way.last().expect("not empty"))] != u32::MAX {
                let c = came[index(*way.last().expect("not empty"))];
                way.push((c % size, c / size));
            }
            way.reverse();
            return Some(way);
        }
        for n in neighbours(size, at.0, at.1) {
            let cost = u32::from(days_into(atlas, on, n.0, n.1));
            let next = d + cost;
            if cost > 0 && next <= reach && next < best[index(n)] {
                best[index(n)] = next;
                came[index(n)] = index(at) as u32;
                open.push(Reverse((next, n)));
            }
        }
    }
    None
}
