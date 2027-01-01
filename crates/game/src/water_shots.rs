//! Pictures and frame times of water, for looking at by hand:
//! `RL_WATER=round1 cargo test --release -p game --bin ring-legends -- --ignored water_shots`.

use super::*;
use crate::fps::shots::{Walk, shoot};
use crate::rain::Rain;
use crate::rain::tests::{fort, look, pace, until};
use sim::{Tile, Water, Weather};

const CHUNKS: i32 = 8;
const MOMENTS: [f64; 4] = [0.0, 1.5, 3.0, 4.5];

fn file(name: &str) -> String {
    let home = std::env::var_os("HOME").expect("home");
    let round = std::env::var("RL_WATER").expect("RL_WATER names the folder");
    let dir = std::path::PathBuf::from(home)
        .join(".aki/reports/ring-legends-water")
        .join(round);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir.join(format!("{name}.png"))
        .to_str()
        .expect("a path")
        .to_owned()
}

fn liquid(map: &Map, p: Pos) -> bool {
    map.get(p).is_some_and(|t| t.shape() == Shape::Liquid)
}

/// The water tiles of the square, all on one level.
fn water(map: &Map) -> Vec<Pos> {
    let (sx, sy, sz) = map.size();
    (0..sz)
        .flat_map(|z| (0..sy).flat_map(move |y| (0..sx).map(move |x| Pos::new(x, y, z))))
        .filter(|&p| liquid(map, p))
        .collect()
}

/// The square with `kind` of water that holds nearest to `share` of it.
pub(crate) fn place(atlas: &sim::Atlas, kind: Water, share: f32) -> Sim {
    let plan = founding::Plan::standard(&atlas.people, 1);
    let all = (CHUNKS * CHUNK).pow(2) as f32;
    let corners = || {
        (0..)
            .step_by(4)
            .take_while(|c| c + CHUNKS <= sim::REGION_CHUNKS)
    };
    let ((x, y), corner) = (0..atlas.size)
        .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y) && atlas.site(x, y).water == kind)
        .take(6)
        .flat_map(|at| corners().flat_map(move |cx| corners().map(move |cy| (at, (cx, cy)))))
        .filter_map(|(at, corner)| {
            let square = atlas.square(at.0, at.1, corner, CHUNKS).ok()?;
            let cells = (0..square.size).flat_map(|y| (0..square.size).map(move |x| (x, y)));
            let wet = cells.filter(|&(x, y)| square.at(x, y).water).count();
            Some(((at, corner), (wet as f32 / all - share).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("a place by the water")
        .0;
    site_sim_at(atlas, (x, y), corner, CHUNKS, &plan).expect("settled")
}

/// Dry ground beside the water, and the tile to look at from it.
fn bank(sim: &Sim) -> (Pos, Pos) {
    let map = sim.world.map();
    let (sx, sy, _) = map.size();
    let mut best = (0, Pos::new(0, 0, 0), Pos::new(0, 0, 0));
    for w in water(map) {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let Some(at) = map.top(w.x - dx, w.y - dy) else {
                continue;
            };
            let dry = map.get(at).is_some_and(|t| t.shape() == Shape::Floor)
                && (0..=1).contains(&(at.z - w.z));
            let inner = |v: i32, s: i32| v > s / 5 && v < s * 4 / 5;
            if !dry || !inner(at.x, sx) || !inner(at.y, sy) {
                continue;
            }
            let wet = (-3..=3)
                .flat_map(|side| (0..14).map(move |n| (side, n)))
                .filter(|&(side, n)| {
                    liquid(map, w.offset(dx * n + dy * side, dy * n + dx * side, 0))
                })
                .count();
            if wet > best.0 {
                best = (wet, at, w.offset(dx * 5, dy * 5, 0));
            }
        }
    }
    assert!(best.0 > 0, "no bank");
    (best.1, best.2)
}

/// Where to stand and where to look, for each picture of the dug water.
type Looks = Vec<(&'static str, Pos, Pos, f32)>;

/// A river with a channel dug beside it, and a pit one level lower that the
/// channel runs over into.
fn channel(mut sim: Sim) -> (Sim, Pos, Looks) {
    let (at, toward) = bank(&sim);
    let (dx, dy) = ((at.x - toward.x).signum(), (at.y - toward.y).signum());
    let mut map = sim.world.map().clone();
    let at = Pos::new(at.x, at.y, toward.z);
    let spot = |n: i32, side: i32| at.offset(dx * n + dy * side, dy * n + dx * side, 0);
    let mut open = |p: Pos| {
        for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            for q in (-2..=3).map(|z| p.offset(x, y, z)) {
                if let Some(tile) = map.get(q) {
                    map.set(q, tile.with_revealed(true));
                }
            }
        }
        for q in (0..=3).map(|z| p.offset(0, 0, z)) {
            let air = Tile::new(sim::material::AIR, Shape::Open);
            map.set(q, air.with_revealed(true));
        }
        let bed = Tile::new(sim::material::STONE, Shape::Floor);
        map.set(p.down(), bed.with_revealed(true));
    };
    for n in 0..14 {
        for side in 0..2 {
            open(spot(n, side));
        }
    }
    for n in 5..11 {
        for side in 4..9 {
            open(spot(n, side).down());
        }
    }
    for side in 2..4 {
        open(spot(8, side));
    }
    let plan = founding::Plan::standard(sim.world.people(), 1);
    let world_map = sim.world.world_map().clone();
    let home = spot(8, -5);
    let start = map.top(home.x, home.y).expect("ground");
    let ground = sim::Ground {
        map,
        start,
        trees: Vec::new(),
        plants: Vec::new(),
        animals: Vec::new(),
        magma: Vec::new(),
    };
    let people = sim.world.people().clone();
    sim = found(ground, people, &plan);
    sim.world.set_world_map(world_map);
    for _ in 0..12 {
        for n in [5, 7, 9, 11] {
            for side in 0..2 {
                sim.world.submit(sim::Command::PourWater {
                    area: sim::Area::single(spot(n, side).down()),
                    on: true,
                });
            }
        }
        for _ in 0..40 {
            sim.world.step();
        }
    }
    let top = |p: Pos| sim.world.map().top(p.x, p.y).expect("ground");
    let looks = vec![
        ("out", top(spot(8, 9)), spot(8, 2), -0.6),
        ("down", spot(8, 3).down(), spot(9, 0), -0.4),
        ("within", spot(8, 7).down().down(), spot(8, 2), 0.15),
        ("under", spot(11, 0).down(), spot(7, 0), 0.3),
    ];
    (sim, spot(8, 2), looks)
}

/// Takes the shaders as they lie in the folder `RL_SHADERS`, so that a
/// change to one shows without a build.
fn reshade(walk: &mut Walk) {
    let Some(from) = std::env::var_os("RL_SHADERS").map(std::path::PathBuf::from) else {
        return;
    };
    let world = walk.app.world();
    for name in ["water.wesl", "water_above.wesl", "fps/waves.wesl"] {
        let (file, place) = (from.join(name), std::path::Path::new("ring_legends"));
        let text = std::fs::read(&file).expect("a shader");
        let registry = world.resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>();
        registry.insert_asset(file, &place.join(name), text);
        let path = format!("embedded://ring_legends/{name}");
        world.resource::<AssetServer>().reload(path);
    }
    for _ in 0..30 {
        walk.app.update();
    }
}

fn moments(walk: &mut Walk, name: &str, mut take: impl FnMut(&mut Walk, &str)) {
    for (i, secs) in MOMENTS.into_iter().enumerate() {
        walk.app.world_mut().resource_mut::<Rain>().secs = 20.0 + secs;
        take(walk, &file(&format!("{name}-{}", i + 1)));
    }
}

fn from_above(walk: &mut Walk, at: Pos, name: &str, far: bool) {
    for (view, iso) in [("flat", false), ("iso", true)] {
        for (how, zoom) in [("near", 0.6), ("far", 3.0)] {
            if how == "far" && !far {
                continue;
            }
            look(walk, at, iso, zoom);
            moments(walk, &format!("{name}-{view}-{how}"), |walk, file| {
                let target = walk.target.clone();
                shoot(&mut walk.app, target, file);
            });
        }
    }
}

fn from_within(walk: &mut Walk, looks: &Looks, name: &str) {
    for &(how, at, toward, pitch) in looks {
        let toward = Vec2::new(toward.x as f32 + 0.5, toward.y as f32 + 0.5);
        moments(walk, &format!("{name}-fps-{how}"), |walk, file| {
            walk.picture(at, toward, pitch, file);
        });
    }
}

fn shots(mut sim: Sim, over: Pos, looks: &Looks, name: &str) {
    while sim.world.tick() % sim::DAY_TICKS != sim::DAY_TICKS / 2 {
        sim.world.step();
    }
    let mut walk = fort(sim, over, true);
    reshade(&mut walk);
    from_above(&mut walk, over, name, true);
    walk.enter();
    from_within(&mut walk, looks, name);
}

fn from_bank((at, toward): (Pos, Pos)) -> Looks {
    vec![("out", at, toward, -0.12), ("down", at, toward, -0.75)]
}

fn atlas() -> sim::Atlas {
    sim::Atlas::generate(9, 65)
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_water() {
    let atlas = atlas();
    let sea = place(&atlas, Water::Coast, 0.5);
    let view = bank(&sea);
    shots(sea, view.0, &from_bank(view), "coast");
    let lake = place(&atlas, Water::Lake, 0.5);
    let view = bank(&lake);
    shots(lake, view.0, &from_bank(view), "lake");
    let river = place(&atlas, Water::River, 0.05);
    let view = bank(&river);
    shots(river, view.0, &from_bank(view), "river");
    let (dug, over, looks) = channel(place(&atlas, Water::River, 0.05));
    shots(dug, over.down(), &looks, "channel");
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_water_by_night_and_in_rain() {
    let atlas = atlas();
    let mut sim = place(&atlas, Water::Coast, 0.5);
    let view = bank(&sim);
    until(&mut sim, Weather::Rain);
    let mut walk = fort(sim, view.0, true);
    reshade(&mut walk);
    from_above(&mut walk, view.0, "coast-rain", false);
    walk.enter();
    from_within(&mut walk, &from_bank(view), "coast-rain");
    for (name, kind, share) in [
        ("coast-night", Water::Coast, 0.5),
        ("river-night", Water::River, 0.05),
    ] {
        let mut sim = place(&atlas, kind, share);
        let view = bank(&sim);
        while sim.world.tick() % sim::DAY_TICKS != 1 {
            sim.world.step();
        }
        let mut walk = fort(sim, view.0, true);
        reshade(&mut walk);
        from_above(&mut walk, view.0, name, false);
        walk.enter();
        from_within(&mut walk, &from_bank(view), name);
    }
}

/// Each view at the shore with water filling most of the picture, and the
/// same inland with none.
#[test]
#[ignore = "timing with the GPU"]
fn frame_times_over_water() {
    let atlas = atlas();
    for (name, kind, share) in [("coast", Water::Coast, 0.7), ("inland", Water::Dry, 0.0)] {
        let sim = place(&atlas, kind, share);
        let (sx, sy, _) = sim.world.map().size();
        let (eye, at) = if name == "coast" {
            let (eye, toward) = bank(&sim);
            let out = |from: i32, to: i32| to + (to - from).signum() * 12;
            (
                (eye, toward),
                Pos::new(out(eye.x, toward.x), out(eye.y, toward.y), eye.z),
            )
        } else {
            let top = sim.world.map().top(sx / 2, sy / 2).expect("ground");
            ((top, top.offset(5, 0, 0)), top)
        };
        let mut walk = fort(sim, at, false);
        reshade(&mut walk);
        let timed = |walk: &mut Walk, view: &str| {
            let mut sim = walk.app.world_mut().resource_mut::<Sim>();
            (sim.paused, sim.speed) = (false, 0);
            for round in 1..=5 {
                let (middle, slow) = pace(walk);
                println!(
                    "TIME {name} {view} round {round}: median {middle:.3} ms, 95% {slow:.3} ms"
                );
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
        let toward = Vec2::new(eye.1.x as f32 + 0.5, eye.1.y as f32 + 0.5);
        walk.stand(eye.0, toward, -0.3);
        timed(&mut walk, "first person");
    }
}
