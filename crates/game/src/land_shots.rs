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
        .join(".aki/reports")
        .join(std::env::var("RL_REPORT").unwrap_or("ring-legends-seasons".into()))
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

/// A time to see the lands at: its name, the day since the founding and how
/// deep snow lies.
pub(crate) type When = (&'static str, u64, u16);

const YEAR: [When; 6] = [
    ("1spring", 16, 0),
    ("2summer", 62, 0),
    ("3autumn", 104, 0),
    ("4winter", 140, 0),
    ("5dusted", 140, 120),
    ("6snowed", 140, 1000),
];

pub(crate) const DEEP_WINTER: When = YEAR[5];

/// The same colony at noon of another day, with nothing else changed: a
/// save opens with its tick, in bytes of seven bits, and ends with its snow,
/// the wrongs between realms, the mourners, the clothes, blood and a mark.
pub(crate) fn later(sim: &Sim, (_, day, depth): When) -> Sim {
    let mut bytes = sim.world.save_bytes();
    // After four letters and the version.
    let from = 8;
    let long = |bytes: &[u8]| bytes.iter().position(|b| b & 128 == 0).expect("an end") + 1;
    let seven = |mut n: u64| {
        let mut out = Vec::new();
        while n > 127 {
            out.push(n as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
        out
    };
    let end = from + long(&bytes[from..]);
    bytes.splice(from..end, seven(day * sim::DAY_TICKS + sim::DAY_TICKS / 2));
    let mark = bytes.pop().expect("the debug mark");
    let wrongs = postcard::to_allocvec(&sim.world.people().feuds).expect("wrongs");
    let graves = sim.world.mourning_bytes_for_tests();
    let clothes = postcard::to_allocvec(&sim.world.sets_to_save()).expect("clothes");
    let blood = sim.world.blood_bytes_for_tests();
    let own = wrongs.len() + graves.len() + clothes.len() + blood.len();
    let behind = bytes.split_off(bytes.len() - own);
    assert_eq!(bytes[bytes.len() - 2..], [0, 0], "no snow yet");
    bytes.truncate(bytes.len() - 2);
    bytes.extend(seven(u64::from(depth)));
    bytes.push(0);
    bytes.extend(behind);
    bytes.push(mark);
    let sim = Sim::running(sim::World::load_bytes(&bytes).expect("as saved"));
    assert_eq!(sim.world.snow_depth(), depth);
    sim
}

fn shots(sim: Sim, at: (i32, i32), name: &str) {
    for when in YEAR {
        if std::env::var("RL_SEASON").is_ok_and(|only| !when.0.contains(&only)) {
            continue;
        }
        let at = spot(&sim, at);
        let mut walk = fort(later(&sim, when), at, true);
        let name = format!("{name}-{}", when.0);
        views(&mut walk, at, &name);
        walk.enter();
        for (how, pitch) in [("out", -0.16), ("down", -0.7)] {
            let toward = Vec2::new(at.x as f32 + 6.5, at.y as f32 - 3.5);
            let file = file(&format!("{name}-fps-{how}"));
            walk.picture(at, toward, pitch, &file);
        }
    }
}

/// A house, a pit, a pond and orders, zones, goods and a scooped patch in
/// little and much snow.
#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_a_yard_in_snow() {
    for when in YEAR {
        if !matches!(when.0, "2summer" | "5dusted" | "6snowed") {
            continue;
        }
        let mut sim = crate::rain::tests::yard();
        let z = SURFACE;
        let area =
            |a: (i32, i32), b: (i32, i32)| Area::new(Pos::new(a.0, a.1, z), Pos::new(b.0, b.1, z));
        for (kind, a, b) in [
            (DigKind::Floor, (18, 37), (20, 38)),
            (DigKind::Channel, (22, 37), (24, 38)),
            (DigKind::Ramp, (26, 37), (27, 38)),
        ] {
            sim.world.submit(Command::Designate {
                area: area(a, b),
                order: sim::DigOrder::new(kind),
            });
        }
        for (kind, a, b) in [
            (sim::ZoneKind::Pasture, (40, 27), (44, 30)),
            (sim::ZoneKind::Temple, (14, 24), (17, 26)),
        ] {
            sim.world.submit(Command::SetZone {
                area: area(a, b),
                zone: Some(kind),
            });
        }
        sim.world.submit(Command::SetStockpile {
            area: area((14, 29), (18, 31)),
            on: true,
        });
        sim.world.submit(Command::SetFarm {
            area: area((31, 36), (33, 39)),
            on: true,
        });
        for (i, x) in (14..18).enumerate() {
            sim.world.submit(Command::AddItem {
                at: Pos::new(x, 30, z),
                kind: [sim::ItemKind::Pick, sim::ItemKind::Barrel][i % 2],
                material: [material::IRON_BAR, material::WOOD][i % 2],
            });
        }
        sim.world.apply_pending();
        let mut map = sim.world.world_map().clone();
        map.climate = Some(sim::Climate {
            temperature: 6,
            rain: 50,
        });
        sim.world.set_world_map(map);
        let mut sim = later(&sim, when);
        for (x, y) in (29..=32).flat_map(|x| (29..=30).map(move |y| (x, y))) {
            sim.world.take_snow(Pos::new(x, y, z), 1000);
        }
        let at = Pos::new(30, 31, z);
        let mut walk = fort(sim, at, true);
        let name = format!("yard-{}", when.0);
        for (up, how) in [(0, ""), (1, "-roof")] {
            views(&mut walk, at.offset(0, 0, up), &format!("{name}{how}"));
        }
        walk.enter();
        for (how, from, toward) in [
            ("house", (30, 34), (25.0, 28.0)),
            ("orders", (23, 33), (22.0, 38.0)),
            ("goods", (20, 31), (15.0, 30.0)),
            ("pond", (34, 31), (40.0, 35.0)),
        ] {
            let file = file(&format!("{name}-fps-{how}"));
            walk.picture(Pos::new(from.0, from.1, z), Vec2::from(toward), -0.3, &file);
        }
    }
}

/// One grown person of each folk in two rows beside the house in deep
/// snow, in their usual clothes and in their winter ones.
#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_winter_clothes_in_a_street() {
    let people = sim::Register::every_folk_for_tests(7);
    for (name, temperature) in [("usual", 20), ("winter", 5)] {
        let mut sim = crate::rain::tests::yard();
        let climate = |sim: &mut Sim, temperature| {
            let mut map = sim.world.world_map().clone();
            map.climate = Some(sim::Climate {
                temperature,
                rain: 50,
            });
            sim.world.set_world_map(map);
        };
        climate(&mut sim, temperature);
        sim.world.set_people(people.clone());
        for (i, folk) in sim::Folk::ALL.into_iter().enumerate() {
            let person = (0..people.len() as sim::PersonId)
                .rev()
                .filter(|&id| {
                    let p = people.get(id);
                    p.folk == folk && p.gone.is_none()
                })
                .filter(|&id| people.get(id).stage(people.year) == sim::LifeStage::Adult)
                .nth(i % 2)
                .expect("one of each folk");
            let at = Pos::new(11 + i as i32 % 5 * 2, 31 + i as i32 / 5 * 2, SURFACE);
            sim.world.submit(Command::SpawnPerson { at, person });
        }
        sim.world.apply_pending();
        climate(&mut sim, 5);
        let sim = later(&sim, DEEP_WINTER);
        let at = Pos::new(16, 32, SURFACE);
        let mut walk = fort(sim, at, true);
        for (view, iso) in [("flat", false), ("iso", true)] {
            for (how, zoom) in [("close", 0.4), ("near", 1.0)] {
                look(&mut walk, at, iso, zoom);
                let target = walk.target.clone();
                let file = file(&format!("street-{name}-{view}-{how}"));
                shoot(&mut walk.app, target, &file);
            }
        }
        walk.enter();
        for (how, from, toward) in [
            ("front", (15, 36), (15.5, 32.0)),
            ("close", (14, 35), (14.5, 33.0)),
            ("side", (9, 34), (20.0, 31.0)),
        ] {
            let file = file(&format!("street-{name}-fps-{how}"));
            let eye = Pos::new(from.0, from.1, SURFACE);
            walk.picture(eye, Vec2::from(toward), -0.1, &file);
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
        let mut walk = fort(later(&sim, YEAR[1]), at, true);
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

/// The frames after the land takes each step of a year, beside those after
/// the same colony was swapped in with no step taken.
#[test]
#[ignore = "timing with the GPU"]
fn frame_times_while_the_land_turns() {
    const STEPS: [(&str, u64, u16); 14] = [
        ("still", 62, 0),
        ("turning", 85, 0),
        ("turned", 104, 0),
        ("still", 104, 0),
        ("bare", 140, 0),
        ("snow 1", 140, 30),
        ("snow 2", 140, 100),
        ("snow 3", 140, 300),
        ("snow 4", 140, 1000),
        ("still", 140, 1000),
        ("melting 3", 140, 300),
        ("melting 2", 140, 100),
        ("melted", 140, 0),
        ("spring", 20, 0),
    ];
    let atlas = atlas();
    for here in [Biome::Meadow, Biome::Forest, Biome::Tundra] {
        let sim = heart(&atlas, here);
        let at = spot(&sim, (64, 64));
        let years = STEPS.map(|when| later(&sim, when).world.save_bytes());
        let mut walk = fort(later(&sim, STEPS[0]), at, false);
        let turned = |walk: &mut Walk, view: &str| {
            for round in 1..=3 {
                for ((name, ..), year) in STEPS.iter().zip(&years) {
                    let world = sim::World::load_bytes(year).expect("as saved");
                    walk.app.world_mut().resource_mut::<Sim>().world = world;
                    let mut times: Vec<f32> = (0..150)
                        .map(|_| {
                            let start = std::time::Instant::now();
                            walk.app.update();
                            start.elapsed().as_secs_f32() * 1000.0
                        })
                        .collect();
                    let first = times[0];
                    times.sort_by(f32::total_cmp);
                    let (middle, most) = (times[75], times[149]);
                    let land = here.name();
                    println!(
                        "TURN {land} {view} round {round} {name}: first {first:.2} ms, median {middle:.2}, most {most:.2}"
                    );
                }
            }
        };
        for (view, iso, zoom) in [
            ("flat", false, 1.0),
            ("iso", true, 1.0),
            ("flat far", false, 3.0),
            ("iso far", true, 3.0),
        ] {
            look(&mut walk, at, iso, zoom);
            turned(&mut walk, view);
        }
        walk.enter();
        walk.stand(at, Vec2::new(at.x as f32 + 6.5, at.y as f32 - 3.5), -0.16);
        turned(&mut walk, "first person");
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
