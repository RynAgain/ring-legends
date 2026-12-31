//! The arena without a window: builds the sandbox world, spawns what
//! the flags ask for, steps it and prints a summary and the state hash.
//!
//! cargo run --release -p tools --bin arena -- --ticks 2000 --animals 6 --items 10
//!
//! `--chunks N` sets the map to N by N chunks (default 4), `--citizens N`
//! adds citizens to the four it starts with, `--animals N` puts wild
//! animals of each common kind around the middle, `--items N` makes N of every
//! item, and `--ticks N` steps the world that long.

use std::process::ExitCode;

use sim::{Command, ItemKind, Pos, Species, arena_middle, arena_world, material};

struct Args {
    chunks: i32,
    citizens: i32,
    animals: i32,
    items: i32,
    ticks: u64,
}

fn parse() -> Result<Args, String> {
    let mut args = Args {
        chunks: 4,
        citizens: 0,
        animals: 0,
        items: 0,
        ticks: 1000,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a number"))?;
        let n: i64 = value.parse().map_err(|_| format!("{flag}: not a number"))?;
        match flag.as_str() {
            "--chunks" => args.chunks = n.clamp(1, 16) as i32,
            "--citizens" => args.citizens = n.clamp(0, 200) as i32,
            "--animals" => args.animals = n.clamp(0, 50) as i32,
            "--items" => args.items = n.clamp(0, 50) as i32,
            "--ticks" => args.ticks = n.max(0) as u64,
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut world = arena_world(args.chunks);
    let middle = arena_middle(args.chunks);
    let spot =
        |i: i32, dx: i32, dy: i32| Pos::new(middle.x + dx + i % 7, middle.y + dy + i / 7, middle.z);
    for i in 0..args.citizens {
        world.submit(Command::SpawnCitizen {
            at: spot(i, -8, -8),
        });
    }
    for species in Species::ALL {
        for i in 0..args.animals {
            world.submit(Command::SpawnAnimal {
                at: spot(i, 8, -8),
                species,
            });
        }
    }
    for kind in ItemKind::ALL {
        for i in 0..args.items {
            world.submit(Command::AddItem {
                at: spot(i, -8, 8),
                kind,
                material: material::IRON_BAR,
            });
        }
    }
    for _ in 0..args.ticks {
        world.step();
    }
    println!(
        "arena tick {} citizens {} hash {:016x}",
        world.tick(),
        world.citizens().iter().count(),
        world.state_hash()
    );
    ExitCode::SUCCESS
}
