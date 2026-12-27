//! Dumps the fort plan as text for the renderer.
//!
//! cargo run -p tools --bin fortplan > plan.txt
//!
//! `P <phase index> <name>` heads a phase and `S ...` lines give its
//! counts, `E` lines the extra orders. Then one `C <phase> <part> <x> <y> <z> <use> <dig> <piece>` line
//! a cell, with `-` for none.

use sim::fortplan::{self, Extra, Use};

fn main() {
    eprintln!(
        "longest bed to dining walk: {:?}",
        fortplan::longest_bed_walk()
    );
    for (i, phase) in fortplan::plan().iter().enumerate() {
        let s = phase.stats();
        println!("P {i} {}", phase.name);
        println!(
            "S {i} dig={} stone={} walls={} doors={} floors={} beds={} benches={} furniture={} labour={} levels={:?}",
            s.dig,
            s.stone,
            s.walls,
            s.doors,
            s.floors,
            s.beds,
            s.benches,
            s.other_furniture,
            s.labour(),
            s.levels
        );
        for e in &phase.extras {
            match *e {
                Extra::Farm { x, y, w, h, z } => println!("E {i} farm {x} {y} {w} {h} {z}"),
                Extra::Mech {
                    kind,
                    x,
                    y,
                    w,
                    h,
                    z,
                } => {
                    println!("E {i} {kind:?} {x} {y} {w} {h} {z}");
                }
            }
        }
        for (n, part) in phase.parts.iter().enumerate() {
            for ((x, y, z), c) in part.cells() {
                let u: Use = part
                    .uses
                    .get(&(x, y, z))
                    .copied()
                    .expect("every cell has a use");
                let dig = c.dig.map_or("-".to_string(), |d| format!("{d:?}"));
                let piece = c.furniture.map_or("-".to_string(), |f| format!("{f:?}"));
                println!(
                    "C {i} {n} {x} {y} {z} {} {dig} {piece} {}{}{}",
                    u.name(),
                    u8::from(c.wall),
                    u8::from(c.door),
                    u8::from(c.zone.is_some()),
                );
            }
        }
    }
}
