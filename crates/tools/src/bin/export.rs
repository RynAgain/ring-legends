//! Writes a world's map and legends to files, the same every run for a
//! seed and size (see 10, "Map and legends export").
//!
//! `export SEED [SIZE] [YEARS] [DIR]` writes `world-SEED-SIZE.ppm` (one
//! pixel a region, scaled up 4 times, roads and places marked, ruins in
//! orange) and `world-SEED-SIZE.txt` (realms, places, great works and
//! every record of the history, as plain sentences).

use sim::{Atlas, Biome, Holder, Names, SettlementKind, plain};
use std::fmt::Write as _;
use std::path::PathBuf;

const SCALE: u32 = 4;
const DEFAULT_YEARS: i32 = 250;

fn biome_color(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [38, 66, 128],
        Biome::Lake => [66, 118, 186],
        Biome::Meadow => [124, 170, 84],
        Biome::Forest => [46, 110, 54],
        Biome::Wetland => [72, 128, 104],
        Biome::Steppe => [178, 168, 98],
        Biome::Desert => [222, 200, 140],
        Biome::Tundra => [196, 206, 206],
        Biome::Hills => [134, 122, 82],
        Biome::Mountains => [142, 132, 132],
    }
}

/// One colour a region: land by biome, rivers blue, roads pale, places on top.
fn region_colors(atlas: &Atlas) -> Vec<[u8; 3]> {
    let size = atlas.size;
    let mut out: Vec<[u8; 3]> = atlas
        .regions()
        .iter()
        .map(|r| {
            if r.volcano {
                [214, 60, 24]
            } else if r.river {
                [70, 120, 220]
            } else {
                biome_color(r.biome)
            }
        })
        .collect();
    let at = |x: u32, y: u32| (y * size + x) as usize;
    for road in &atlas.roads {
        for &(x, y) in &road.cells {
            out[at(x, y)] = [210, 190, 150];
        }
    }
    for (i, s) in atlas.settlements.iter().enumerate() {
        out[at(s.x, s.y)] = if atlas.people.lore.is_ruin(i as sim::SettlementId) {
            [255, 150, 0]
        } else {
            match s.kind {
                SettlementKind::Town => [255, 244, 210],
                SettlementKind::Warren => [170, 40, 40],
                SettlementKind::Camp => [225, 120, 90],
            }
        };
    }
    out
}

fn ppm(atlas: &Atlas) -> Vec<u8> {
    let colors = region_colors(atlas);
    let side = atlas.size * SCALE;
    let mut out = format!("P6\n{side} {side}\n255\n").into_bytes();
    for y in 0..side {
        for x in 0..side {
            let c = colors[((y / SCALE) * atlas.size + x / SCALE) as usize];
            out.extend(c);
        }
    }
    out
}

fn legends(atlas: &Atlas) -> String {
    let names = Names {
        people: &atlas.people,
        settlements: &atlas.settlements,
        factions: &atlas.factions,
        first_king: atlas.first_elven_king,
        length: atlas.years,
        history_seed: atlas.history_seed,
    };
    let lore = &atlas.people.lore;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}: land seed {}, history seed {}, {} years, {} by {} regions",
        atlas.name, atlas.seed, atlas.history_seed, atlas.years, atlas.size, atlas.size
    );
    out.push_str("\nRealms\n");
    for faction in &atlas.factions {
        let ruler = faction
            .ruler
            .map(|r| format!(", ruled by {}", atlas.people.get(r).name()))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{} ({} folk){ruler}",
            faction.name,
            faction.folk.name()
        );
    }
    out.push_str("\nPlaces\n");
    for (i, s) in atlas.settlements.iter().enumerate() {
        let ruin = lore
            .ruins
            .iter()
            .find(|r| usize::from(r.place) == i)
            .map(|r| format!(", in ruins since year {}", r.since))
            .unwrap_or_default();
        let realm = &atlas.factions[usize::from(s.faction)].name;
        let _ = writeln!(out, "{} at {},{} of the {realm}{ruin}", s.name, s.x, s.y);
    }
    out.push_str("\nGreat works\n");
    for a in &lore.artifacts {
        let fate = match a.holder {
            Holder::Person(p) => format!("held by {}", atlas.people.get(p).name()),
            Holder::Place(p) => format!("kept in {}", atlas.settlements[usize::from(p)].name),
            Holder::Lost => "lost".to_string(),
            Holder::Colony => "kept by the colony".to_string(),
        };
        let _ = writeln!(
            out,
            "{}, a {} made in year {} by {}, {fate}",
            a.name,
            a.work.name().to_lowercase(),
            a.made,
            atlas.people.get(a.maker).name()
        );
    }
    out.push_str("\nHistory\n");
    for entry in atlas.people.history.entries() {
        let _ = writeln!(out, "{}", plain(&entry.sentence(&names)));
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, default: u64| {
        args.get(i)
            .map(|a| a.parse().unwrap_or_else(|_| panic!("not a number: {a}")))
            .unwrap_or(default)
    };
    if args.is_empty() {
        eprintln!("usage: export SEED [SIZE] [YEARS] [DIR]");
        std::process::exit(2);
    }
    let seed = number(0, 0);
    let size = number(1, 65) as u32;
    let years = number(2, DEFAULT_YEARS as u64) as i32;
    let dir = PathBuf::from(args.get(3).map_or(".", String::as_str));
    let atlas = Atlas::generate_with(seed, seed, size, years);
    let stem = format!("world-{seed}-{size}");
    let map = dir.join(format!("{stem}.ppm"));
    let text = dir.join(format!("{stem}.txt"));
    std::fs::write(&map, ppm(&atlas)).expect("write the map");
    std::fs::write(&text, legends(&atlas)).expect("write the legends");
    println!("{} and {}", map.display(), text.display());
}
