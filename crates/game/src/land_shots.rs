//! Pictures and frame times of the eight lands, for looking at by hand:
//! `RL_LANDS=round1 cargo test --release -p game --bin ring-legends -- --ignored land_shots`.

use super::*;
use crate::fps::shots::{Walk, shoot};
use crate::rain::tests::{fort, look, pace};
use crate::render::{Baked, iso};
use sim::Biome;
use std::cell::Cell;

const CHUNKS: i32 = 8;

fn file(name: &str) -> String {
    let home = std::env::var_os("HOME").expect("home");
    let round = std::env::var("RL_LANDS").expect("RL_LANDS names the folder");
    let dir = std::path::PathBuf::from(home)
        .join(".aki/reports/ring-legends-lands")
        .join(round);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir.join(format!("{name}.png"))
        .to_str()
        .expect("a path")
        .to_owned()
}

/// What is asked for in `RL_ONLY`, as names with commas between, or all.
fn wanted(name: &str) -> bool {
    std::env::var("RL_ONLY").map_or(true, |only| only.split(',').any(|n| n == name))
}

fn atlas() -> sim::Atlas {
    sim::Atlas::generate(9, 65)
}

/// A colony where the regions round its own are as `suits` them most.
fn place(atlas: &sim::Atlas, here: Biome, suits: impl Fn(&[Biome; 9]) -> i32) -> Sim {
    let last = atlas.size - 1;
    let round = |x: u32, y: u32| {
        std::array::from_fn(|i| atlas.get(x + i as u32 % 3 - 1, y + i as u32 / 3 - 1).biome)
    };
    let (x, y) = (1..last)
        .flat_map(|y| (1..last).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.get(x, y).biome == here)
        .max_by_key(|&(x, y)| suits(&round(x, y)))
        .expect("a place");
    println!("{here:?} at {x}, {y} in {:?}", round(x, y));
    let plan = founding::Plan::standard(&atlas.people, 1);
    let corner = atlas.start_corner(x, y, CHUNKS);
    site_sim_at(atlas, (x, y), corner, CHUNKS, &plan).expect("settled")
}

fn heart(atlas: &sim::Atlas, here: Biome) -> Sim {
    place(atlas, here, |round| {
        let own = round.iter().filter(|&&b| b == here).count() as i32;
        let wet = round.iter().any(|b| b.is_water());
        own - 9 * i32::from(wet != (here == Biome::Wetland))
    })
}

/// The open ground nearest `(x, y)` with the most of its surroundings on
/// its own level.
fn spot(sim: &Sim, (x, y): (i32, i32)) -> Pos {
    let map = sim.world.map();
    let (sx, sy, _) = map.size();
    let floor = |x: i32, y: i32| {
        map.top(x, y)
            .filter(|&p| map.get(p).is_some_and(|t| t.shape() == Shape::Floor))
    };
    (y - 16..y + 16)
        .step_by(4)
        .flat_map(|y| (x - 16..x + 16).step_by(4).map(move |x| (x, y)))
        .filter(|&(x, y)| x > 2 && y > 2 && x < sx - 3 && y < sy - 3)
        .filter_map(|(x, y)| floor(x, y))
        .max_by_key(|p| {
            (-12..12)
                .flat_map(|dy| (-16..16).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| floor(p.x + dx, p.y + dy).is_some_and(|q| q.z == p.z))
                .count()
        })
        .expect("open ground")
}

fn views(walk: &mut Walk, at: Pos, name: &str) {
    for (view, iso) in [("flat", false), ("iso", true)] {
        for (how, zoom) in [("near", 1.0), ("far", 3.0)] {
            look(walk, at, iso, zoom);
            let target = walk.target.clone();
            shoot(
                &mut walk.app,
                target,
                &file(&format!("{name}-{view}-{how}")),
            );
        }
    }
}

/// The same colony at noon of a day `seasons` on, with nothing else changed:
/// a save opens with its tick, in bytes of seven bits.
fn later(sim: &Sim, seasons: u64) -> Sim {
    let mut bytes = sim.world.save_bytes();
    // After four letters and the version.
    let from = 8;
    let end = from
        + bytes[from..]
            .iter()
            .position(|b| b & 128 == 0)
            .expect("a tick")
        + 1;
    let mut tick = seasons * sim::SEASON_TICKS + sim::DAY_TICKS * 5 / 2;
    let mut new = Vec::new();
    while tick > 127 {
        new.push(tick as u8 | 128);
        tick >>= 7;
    }
    new.push(tick as u8);
    bytes.splice(from..end, new);
    Sim::running(sim::World::load_bytes(&bytes).expect("as saved"))
}

fn shots(sim: Sim, at: (i32, i32), name: &str) {
    for (seasons, when) in [(1, "summer"), (3, "winter")] {
        if std::env::var("RL_SEASON").is_ok_and(|only| only != when) {
            continue;
        }
        let at = spot(&sim, at);
        let mut walk = fort(later(&sim, seasons), at, true);
        let name = format!("{name}-{when}");
        views(&mut walk, at, &name);
        walk.enter();
        for (how, pitch) in [("out", -0.16), ("down", -0.7)] {
            let toward = Vec2::new(at.x as f32 + 6.5, at.y as f32 - 3.5);
            let file = file(&format!("{name}-fps-{how}"));
            walk.picture(at, toward, pitch, &file);
        }
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_the_lands() {
    let atlas = atlas();
    let middle = (CHUNKS * sim::CHUNK / 2, CHUNKS * sim::CHUNK / 2);
    for here in Biome::ALL.into_iter().filter(|b| !b.is_water()) {
        let name = here.name().to_lowercase();
        if wanted(&name) {
            shots(heart(&atlas, here), middle, &name);
        }
    }
}

/// A colony with one land on its whole east side and its own on the rest.
#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_a_border() {
    let atlas = atlas();
    for (here, there) in [
        (Biome::Meadow, Biome::Forest),
        (Biome::Steppe, Biome::Desert),
        (Biome::Forest, Biome::Mountains),
    ] {
        let name = format!("border-{}-{}", here.name(), there.name()).to_lowercase();
        if !wanted("border") {
            continue;
        }
        let sim = place(&atlas, here, |round| {
            let side = |i: usize| i % 3 == 2;
            let wet = round.iter().filter(|b| b.is_water()).count() as i32;
            let own = (0..9).filter(|&i| !side(i) && round[i] == here).count() as i32;
            let other = (0..9).filter(|&i| side(i) && round[i] == there).count() as i32;
            own + 4 * other + 6 * i32::from(round[5] == there) - 3 * wet
        });
        let side = CHUNKS * sim::CHUNK;
        shots(sim, (side - 20, side / 2), &name);
    }
}

/// The shore nearest the middle of the map, and which way the water lies.
fn shore(sim: &Sim) -> Option<(Pos, (i32, i32))> {
    let map = sim.world.map();
    let (sx, sy, sz) = map.size();
    let wet = |x: i32, y: i32| {
        let tiles = (0..sz).filter_map(|z| map.get(Pos::new(x, y, z)));
        let mut tiles = tiles.filter(|t| t.revealed() && t.shape() != Shape::Open);
        (tiles.next_back()).is_some_and(|t| t.shape() == Shape::Liquid)
    };
    (12..sy - 12)
        .flat_map(|y| (12..sx - 12).map(move |x| (x, y)))
        .filter(|&(x, y)| !wet(x, y))
        .flat_map(|(x, y)| [(1, 0), (0, 1), (-1, 0), (0, -1)].map(|to| (x, y, to)))
        .filter(|&(x, y, (dx, dy))| (2..6).all(|d| wet(x + dx * d, y + dy * d)))
        .min_by_key(|&(x, y, _)| (x - sx / 2).abs() + (y - sy / 2).abs())
        .and_then(|(x, y, to)| Some((map.top(x, y)?, to)))
}

/// The shores of the two lands with their own, and grass by the water.
#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_a_coast() {
    let atlas = atlas();
    for here in [Biome::Wetland, Biome::Desert] {
        let found = (1..=12).find_map(|wanted| {
            let seen = Cell::new(0);
            let sim = place(&atlas, here, |round| {
                let beside = [1, 3, 5, 7].iter().any(|&i| round[i].is_water());
                seen.set(seen.get() + i32::from(beside));
                i32::from(beside && seen.get() == wanted)
            });
            let (at, to) = shore(&sim)?;
            Some((sim, at, to))
        });
        let Some((sim, at, to)) = found else {
            println!("no shore in {here:?}");
            continue;
        };
        let name = format!("coast-{}", here.name()).to_lowercase();
        let mut walk = fort(later(&sim, 1), at, true);
        views(&mut walk, at, &name);
        walk.enter();
        let toward = Vec2::new(at.x as f32, at.y as f32);
        let toward = toward + Vec2::new(to.0 as f32, to.1 as f32) * 6.0 + 2.5;
        walk.picture(at, toward, -0.3, &file(&format!("{name}-fps")));
    }
}

#[test]
#[ignore = "timing with the GPU"]
fn frame_times_of_the_lands() {
    let atlas = atlas();
    for here in [Biome::Meadow, Biome::Wetland, Biome::Steppe, Biome::Tundra] {
        let name = here.name();
        let sim = heart(&atlas, here);
        let at = spot(&sim, (64, 64));
        bakes(&sim, at.z, name);
        let mut walk = fort(sim, at, false);
        let timed = |walk: &mut Walk, view: &str| {
            let mut sim = walk.app.world_mut().resource_mut::<Sim>();
            (sim.paused, sim.speed) = (false, 0);
            for round in 1..=5 {
                let (middle, slow) = pace(walk);
                println!("TIME {name} {view} round {round}: median {middle:.3} ms, 95% {slow:.3}");
            }
            walk.app.world_mut().resource_mut::<Sim>().paused = true;
        };
        for (view, iso, zoom) in [
            ("flat", false, 1.0),
            ("iso", true, 1.0),
            ("flat far", false, 3.0),
            ("iso far", true, 3.0),
        ] {
            look(&mut walk, at, iso, zoom);
            timed(&mut walk, view);
        }
        walk.enter();
        walk.stand(at, Vec2::new(at.x as f32 + 6.5, at.y as f32 - 3.5), -0.16);
        timed(&mut walk, "first person");
    }
}

/// How long the marks of a level, its chunks in both views from above and
/// the whole colony in first person take, and the pictures the last asks for.
fn bakes(sim: &Sim, z: i32, name: &str) {
    let (world, map, art) = (&sim.world, sim.world.map(), Baked::new());
    let (wide, tall) = (map.size().0 / CHUNK, map.size().1 / CHUNK);
    let chunks = || (0..tall).flat_map(|cy| (0..wide).map(move |cx| (cx, cy)));
    let count = (wide * tall) as f32;
    let decor = systems::level_decor(world, z, false);
    let px = render::Art::px(&art);
    let frame = iso::Frame::new(0, (map.size().0, map.size().1));
    let stamps = iso::Stamps::new(0, px);
    let mut out = vec![0; ((CHUNK * px).pow(2) * 4) as usize];
    let clock = |what: &str, each: f32, run: &mut dyn FnMut()| {
        for round in 0..=5 {
            let start = std::time::Instant::now();
            run();
            let took = start.elapsed().as_secs_f32() * 1000.0 / each;
            if round == 0 {
                println!("FIRST {name} {what}: {took:.3} ms");
            } else {
                println!("TIME {name} {what} round {round}: median {took:.3} ms");
            }
        }
    };
    clock("marks", 1.0, &mut || {
        std::hint::black_box(systems::level_decor(world, z, false));
    });
    clock("flat chunk", count, &mut || {
        for at in chunks() {
            render::draw_chunk(&art, map, &decor, z, false, at, &mut out);
        }
    });
    clock("iso chunk", count, &mut || {
        for at in chunks() {
            let baked = iso::bake_layer(&art, map, &decor, &stamps, frame, at, (z, z), false);
            std::hint::black_box(baked);
        }
    });
    let grid = crate::fps::shots::grid(world);
    let mut pictures = 0;
    clock("first person build", 1.0, &mut || {
        pictures = crate::fps::shots::build(&grid);
    });
    println!("ATLAS {name}: {pictures} pictures");
}
