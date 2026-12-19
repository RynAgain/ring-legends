//! Ley lines: the world's magic network (see 02 step 3 and 05). Worldgen
//! seeds nodes, links the strong ones, and leaves each region a ley
//! strength and a corruption level, both 0 to 100, from the land seed alone.

use crate::atlas::{Atlas, Region, hash, layered};

/// Regions between the corners of the grid that holds one node each.
const BLOCK: u32 = 12;
/// Nodes at or above this strength are joined by lines.
const STRONG: u8 = 60;
/// A line never runs longer than this many regions between nodes.
const LINK_REACH: i64 = 2 * BLOCK as i64;
/// Lines each strong node reaches for, nearest first.
const LINKS: usize = 2;

/// A place where the ley gathers: a site of power waiting for doc 05.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LeyNode {
    pub x: u32,
    pub y: u32,
    /// 0 to 100.
    pub strength: u8,
}

/// What a region is like, from its ley strength and corruption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Good,
    Evil,
    Savage,
    Neutral,
}

impl Alignment {
    pub fn name(self) -> &'static str {
        match self {
            Alignment::Good => "Good",
            Alignment::Evil => "Evil",
            Alignment::Savage => "Savage",
            Alignment::Neutral => "Neutral",
        }
    }
}

/// How the ley and corruption of a region read as a label. Water has none.
pub fn alignment(region: &Region) -> Alignment {
    match () {
        _ if region.biome.is_water() => Alignment::Neutral,
        _ if region.corruption >= 50 => Alignment::Evil,
        _ if region.corruption >= 25 => Alignment::Savage,
        _ if region.corruption < 10 && region.ley >= 30 => Alignment::Good,
        _ => Alignment::Neutral,
    }
}

pub fn ley_word(ley: u8) -> &'static str {
    match ley {
        0..=9 => "none",
        10..=29 => "weak",
        30..=54 => "steady",
        _ => "strong",
    }
}

pub fn corruption_word(corruption: u8) -> &'static str {
    match corruption {
        0..=9 => "clean",
        10..=24 => "tainted",
        25..=49 => "corrupt",
        _ => "foul",
    }
}

/// The nodes, the lines joining them, and each region's ley and corruption,
/// written into `regions`.
pub(crate) fn grow(seed: u64, size: u32, regions: &mut [Region]) -> (Vec<LeyNode>, Vec<[u32; 2]>) {
    let nodes = place_nodes(seed, size, regions);
    let lines = link(&nodes);
    let n = size as usize;
    let mut ley = vec![0i32; n * n];
    for (i, cell) in ley.iter_mut().enumerate() {
        let (x, y) = ((i % n) as f32, (i / n) as f32);
        *cell = (layered(seed, 11, x, y, 20.0, 2) * 30.0) as i32;
    }
    let mut add = |x: i64, y: i64, amount: i32| {
        if x >= 0 && y >= 0 && x < size as i64 && y < size as i64 {
            ley[y as usize * n + x as usize] += amount;
        }
    };
    for node in &nodes {
        for dy in -4i64..=4 {
            for dx in -4i64..=4 {
                let d2 = (dx * dx + dy * dy) as i32;
                if d2 < 16 {
                    let power = i32::from(node.strength) * (16 - d2) / 16;
                    add(node.x as i64 + dx, node.y as i64 + dy, power);
                }
            }
        }
    }
    for &[a, b] in &lines {
        for (x, y) in line_cells(nodes[a as usize], nodes[b as usize]) {
            add(x, y, 40);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                add(x + dx, y + dy, 15);
            }
        }
    }
    for (i, region) in regions.iter_mut().enumerate() {
        region.ley = ley[i].clamp(0, 100) as u8;
        let (x, y) = ((i % n) as f32, (i / n) as f32);
        let taint = layered(seed, 12, x, y, 16.0, 2);
        let level = ((taint - 0.58) / 0.42 * 100.0).clamp(0.0, 100.0) as u8;
        region.corruption = if region.biome.is_water() { 0 } else { level };
    }
    (nodes, lines)
}

/// One node in each block of the grid, on land, with a strength from the seed.
fn place_nodes(seed: u64, size: u32, regions: &[Region]) -> Vec<LeyNode> {
    let mut nodes = Vec::new();
    for by in 0..size.div_ceil(BLOCK) {
        for bx in 0..size.div_ceil(BLOCK) {
            let h = hash(seed, 13, bx as i64, by as i64);
            let x = bx * BLOCK + (h % BLOCK as u64) as u32;
            let y = by * BLOCK + ((h >> 16) % BLOCK as u64) as u32;
            if x >= size || y >= size || regions[(y * size + x) as usize].biome.is_water() {
                continue;
            }
            let strength = ((h >> 32) % 101) as u8;
            nodes.push(LeyNode { x, y, strength });
        }
    }
    nodes
}

/// Each strong node reaches for its nearest strong neighbours.
fn link(nodes: &[LeyNode]) -> Vec<[u32; 2]> {
    let strong: Vec<usize> = (0..nodes.len())
        .filter(|&i| nodes[i].strength >= STRONG)
        .collect();
    let mut lines: Vec<[u32; 2]> = Vec::new();
    for &a in &strong {
        let mut near: Vec<(i64, usize)> = strong
            .iter()
            .filter(|&&b| b != a)
            .map(|&b| (distance2(nodes[a], nodes[b]), b))
            .filter(|&(d, _)| d <= LINK_REACH * LINK_REACH)
            .collect();
        near.sort();
        for &(_, b) in near.iter().take(LINKS) {
            let line = [a.min(b) as u32, a.max(b) as u32];
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    lines.sort();
    lines
}

fn distance2(a: LeyNode, b: LeyNode) -> i64 {
    let (dx, dy) = (a.x as i64 - b.x as i64, a.y as i64 - b.y as i64);
    dx * dx + dy * dy
}

/// The regions a straight line from one node to another crosses.
pub fn line_cells(a: LeyNode, b: LeyNode) -> Vec<(i64, i64)> {
    let (ax, ay, bx, by) = (a.x as i64, a.y as i64, b.x as i64, b.y as i64);
    let steps = (bx - ax).abs().max((by - ay).abs()).max(1);
    (0..=steps)
        .map(|s| (ax + (bx - ax) * s / steps, ay + (by - ay) * s / steps))
        .collect()
}

impl Atlas {
    /// Ley strength of a region, 0 to 100.
    pub fn ley_at(&self, x: u32, y: u32) -> u8 {
        self.get(x, y).ley
    }

    /// The `count` strongest nodes, strongest first, ties by place. The seam
    /// for sites of power (05).
    pub fn strongest_nodes(&self, count: usize) -> Vec<LeyNode> {
        let mut nodes = self.ley_nodes.clone();
        nodes.sort_by_key(|n| (std::cmp::Reverse(n.strength), n.y, n.x));
        nodes.truncate(count);
        nodes
    }

    /// Every ley line as the regions it crosses.
    pub fn ley_line_cells(&self) -> Vec<Vec<(i64, i64)>> {
        self.ley_lines
            .iter()
            .map(|&[a, b]| line_cells(self.ley_nodes[a as usize], self.ley_nodes[b as usize]))
            .collect()
    }
}
