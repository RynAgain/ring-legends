//! Measures how much worlds differ: mountain ranges, biome shares, rivers
//! and ore by type. `worldstats [seeds]` prints one block per world size.

use sim::{ATLAS_SIZES, Atlas, Biome, material};
use std::collections::HashMap;

const ORES: [(&str, u16); 5] = [
    ("copper", material::COPPER_ORE),
    ("tin", material::TIN_ORE),
    ("iron", material::IRON_ORE),
    ("silver", material::SILVER),
    ("gold", material::GOLD),
];
/// Plus the poorest and richest site of each world.
const SITES_PER_WORLD: usize = 6;

/// Sizes of the groups of touching cells where `pick` is true.
fn clumps(atlas: &Atlas, pick: impl Fn(u32, u32) -> bool) -> Vec<usize> {
    let n = atlas.size as i64;
    let mut seen = vec![false; (n * n) as usize];
    let mut out = Vec::new();
    for start in 0..n * n {
        let (sx, sy) = ((start % n) as u32, (start / n) as u32);
        if seen[start as usize] || !pick(sx, sy) {
            continue;
        }
        let mut stack = vec![start];
        seen[start as usize] = true;
        let mut size = 0;
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y) = (i % n, i / n);
            for (dx, dy) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= n || ny >= n {
                    continue;
                }
                let j = ny * n + nx;
                if !seen[j as usize] && pick(nx as u32, ny as u32) {
                    seen[j as usize] = true;
                    stack.push(j);
                }
            }
        }
        out.push(size);
    }
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

/// Centre of the cells of the largest clump where `pick` is true, as a share
/// of the distance from the map's middle to its edge, and the number of clumps
/// of at least `min` cells.
fn largest_centre(atlas: &Atlas, pick: impl Fn(u32, u32) -> bool) -> Option<f32> {
    let n = atlas.size as i64;
    let mut seen = vec![false; (n * n) as usize];
    let mut best: Option<(usize, f32)> = None;
    for start in 0..n * n {
        if seen[start as usize] || !pick((start % n) as u32, (start / n) as u32) {
            continue;
        }
        let mut stack = vec![start];
        seen[start as usize] = true;
        let (mut count, mut sx, mut sy) = (0usize, 0i64, 0i64);
        while let Some(i) = stack.pop() {
            count += 1;
            let (x, y) = (i % n, i / n);
            sx += x;
            sy += y;
            for (dx, dy) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= n || ny >= n {
                    continue;
                }
                let j = ny * n + nx;
                if !seen[j as usize] && pick(nx as u32, ny as u32) {
                    seen[j as usize] = true;
                    stack.push(j);
                }
            }
        }
        if best.is_none_or(|(c, _)| count > c) {
            let mid = (n - 1) as f32 / 2.0;
            let (cx, cy) = (sx as f32 / count as f32, sy as f32 / count as f32);
            let dist = ((cx - mid).powi(2) + (cy - mid).powi(2)).sqrt() / mid;
            best = Some((count, dist));
        }
    }
    best.map(|(_, d)| d)
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    for (w, &size) in ATLAS_SIZES.iter().enumerate() {
        println!("== world size {size} ({seeds} seeds)");
        let mut share: HashMap<Biome, Vec<f32>> = HashMap::new();
        let (mut ranges, mut biggest, mut mountain_share, mut rivers, mut big_ranges) =
            (vec![], vec![], vec![], vec![], vec![]);
        let (mut centre, mut landmasses): (Vec<f32>, Vec<usize>) = (vec![], vec![]);
        let mut ore: Vec<Vec<usize>> = vec![vec![]; ORES.len()];
        for seed in 1..=seeds {
            let atlas = Atlas::generate(seed, size);
            let cells = (size * size) as f32;
            for b in Biome::ALL {
                let c = atlas.regions().iter().filter(|r| r.biome == b).count();
                share.entry(b).or_default().push(c as f32 / cells * 100.0);
            }
            let range = clumps(&atlas, |x, y| atlas.get(x, y).biome == Biome::Mountains);
            let total: usize = range.iter().sum();
            let min_range = (size as usize / 20).max(3);
            ranges.push(range.iter().filter(|&&s| s >= min_range).count());
            big_ranges.push(range.first().copied().unwrap_or(0));
            biggest.push(if total == 0 {
                0.0
            } else {
                range[0] as f32 / total as f32 * 100.0
            });
            mountain_share.push(total as f32 / cells * 100.0);
            centre.extend(largest_centre(&atlas, |x, y| {
                atlas.get(x, y).biome == Biome::Mountains
            }));
            let min_land = (size as usize * size as usize / 100).max(4);
            let land = clumps(&atlas, |x, y| !atlas.get(x, y).biome.is_water());
            landmasses.push(land.iter().filter(|&&s| s >= min_land).count());
            rivers.push(atlas.regions().iter().filter(|r| r.river).count());
            if w == 0 || seed <= 5 {
                sample_ore(&atlas, &mut ore);
            }
        }
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let fmin = |v: &[f32]| v.iter().cloned().fold(f32::MAX, f32::min);
        let fmax = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max);
        let u = |v: &[usize]| v.iter().map(|&x| x as f32).collect::<Vec<_>>();
        println!(
            "mountain ranges (>= {} cells) per world: min {} avg {:.1} max {}",
            (size / 20).max(3),
            ranges.iter().min().unwrap(),
            avg(&u(&ranges)),
            ranges.iter().max().unwrap()
        );
        println!(
            "largest range, cells: min {} avg {:.0} max {}; share of all mountain: avg {:.0}%",
            big_ranges.iter().min().unwrap(),
            avg(&u(&big_ranges)),
            big_ranges.iter().max().unwrap(),
            avg(&biggest)
        );
        println!(
            "largest range centre, share of the way from middle to edge: min {:.2} avg {:.2} max {:.2}",
            fmin(&centre),
            avg(&centre),
            fmax(&centre)
        );
        println!(
            "landmasses (>= {} cells): {}",
            (size as usize * size as usize / 100).max(4),
            landmasses
                .iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
        println!(
            "mountain share of map: min {:.1}% avg {:.1}% max {:.1}%",
            fmin(&mountain_share),
            avg(&mountain_share),
            fmax(&mountain_share)
        );
        println!(
            "river cells: min {} avg {:.0} max {}",
            rivers.iter().min().unwrap(),
            avg(&u(&rivers)),
            rivers.iter().max().unwrap()
        );
        for b in Biome::ALL {
            let v = &share[&b];
            println!(
                "  {:9} min {:5.1}% avg {:5.1}% max {:5.1}%",
                b.name(),
                fmin(v),
                avg(v),
                fmax(v)
            );
        }
        if !ore[0].is_empty() {
            let total: Vec<usize> = (0..ore[0].len())
                .map(|k| ore[0][k] + ore[1][k] + ore[2][k])
                .collect();
            let lead = |k: usize| (0..3).max_by_key(|&i| ore[i][k]).unwrap();
            let leads: Vec<usize> = (0..3)
                .map(|i| (0..total.len()).filter(|&k| lead(k) == i).count())
                .collect();
            println!(
                "copper+tin+iron per site: min {} avg {:.0} max {}; sites led by copper/tin/iron: {}/{}/{}",
                total.iter().min().unwrap(),
                avg(&u(&total)),
                total.iter().max().unwrap(),
                leads[0],
                leads[1],
                leads[2]
            );
            println!("ore tiles per 4x4-chunk site ({} sites):", ore[0].len());
            for (i, (name, _)) in ORES.iter().enumerate() {
                let v = &ore[i];
                let zero = v.iter().filter(|&&c| c == 0).count();
                println!(
                    "  {:7} min {:4} avg {:6.1} max {:4}  sites with none: {}",
                    name,
                    v.iter().min().unwrap(),
                    avg(&u(v)),
                    v.iter().max().unwrap(),
                    zero
                );
            }
        }
    }
}

fn sample_ore(atlas: &Atlas, ore: &mut [Vec<usize>]) {
    let land: Vec<(u32, u32)> = (0..atlas.size)
        .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y))
        .collect();
    let mut sites: Vec<(u32, u32)> = (0..SITES_PER_WORLD)
        .map(|k| land[(k * 2 + 1) * land.len() / (SITES_PER_WORLD * 2)])
        .collect();
    sites.push(
        *land
            .iter()
            .min_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap(),
    );
    sites.push(
        *land
            .iter()
            .max_by_key(|&&(x, y)| atlas.site(x, y).ore)
            .unwrap(),
    );
    for (x, y) in sites {
        let g = atlas.ground(x, y, 4, 2);
        for (i, &(_, m)) in ORES.iter().enumerate() {
            ore[i].push(g.map.tiles().iter().filter(|t| t.material() == m).count());
        }
    }
}
