//! Measures the balance of a world's history: living people of each folk
//! by year, goblin camps, and where the great beasts lie.
//!
//! `balance [seeds] [years]` prints, for each world size, a row of living
//! people by folk every `STEP` years for each seed, then the beasts.

use sim::{ATLAS_SIZES, Atlas, Folk, SettlementKind, Worldgen};

const STEP: i32 = 25;
const FOLKS: [Folk; 6] = [
    Folk::Men,
    Folk::Dwarf,
    Folk::Elf,
    Folk::Orc,
    Folk::Goblin,
    Folk::HalfElf,
];

fn living_by_folk(atlas: &Atlas) -> [usize; 6] {
    let mut out = [0; 6];
    for id in atlas.people.living() {
        let folk = atlas.people.get(id).folk;
        if let Some(i) = FOLKS.iter().position(|&f| f == folk) {
            out[i] += 1;
        }
    }
    out
}

fn camps(atlas: &Atlas) -> usize {
    let standing = |i: usize| !atlas.people.lore.is_ruin(i as sim::SettlementId);
    atlas
        .settlements
        .iter()
        .enumerate()
        .filter(|&(i, s)| s.kind == SettlementKind::Camp && standing(i))
        .count()
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let years: i32 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(250);
    for &size in &ATLAS_SIZES {
        println!("== world size {size} ({seeds} seeds, {years} years)");
        for seed in 1..=seeds {
            let mut run = Worldgen::start(Atlas::generate_land(seed, size), seed);
            println!("seed {seed}");
            println!("  year   men dwarf   elf   orc goblin half | camps warrens");
            loop {
                if run.year() % STEP == 0 {
                    let atlas = run.atlas();
                    let n = living_by_folk(atlas);
                    let warrens = atlas
                        .settlements
                        .iter()
                        .filter(|s| s.kind == SettlementKind::Warren)
                        .count();
                    println!(
                        "  {:4} {:5} {:5} {:5} {:5} {:6} {:4} | {:5} {:7}",
                        run.year(),
                        n[0],
                        n[1],
                        n[2],
                        n[3],
                        n[4],
                        n[5],
                        camps(atlas),
                        warrens
                    );
                }
                if run.year() >= years {
                    break;
                }
                run.step();
            }
            let atlas = run.finish();
            let beasts = &atlas.people.lore.beasts;
            let slain = beasts.iter().filter(|b| b.slain.is_some()).count();
            let above = beasts.iter().filter(|b| b.loose()).count();
            let born = beasts.iter().filter(|b| b.layer == 0).count();
            let freed = beasts.iter().filter(|b| b.freed.is_some()).count();
            let mut breaks: Vec<(i32, u16)> = atlas
                .people
                .history
                .entries()
                .iter()
                .filter_map(|e| match e.what {
                    sim::Happened::CavernBroken { place, .. } => Some((e.year, place)),
                    _ => None,
                })
                .collect();
            breaks.dedup();
            println!(
                "  cavern break-ins {} in {years} years, beasts freed {freed}",
                breaks.len()
            );
            println!(
                "  beasts {} (above ground {above}, born on surface {born}, bound {}, slain {slain})",
                beasts.len(),
                beasts.len() - above
            );
        }
    }
}
