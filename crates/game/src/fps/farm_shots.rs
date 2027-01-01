//! Pictures and timing of crops and wild plants, for looking at by hand:
//! `cargo test -p game --bin ring-legends -- --ignored fps::farm_shots`.
//! Pictures go to `$FARM_OUT`.

use super::mesh;
use super::scene::{Grid, LEVEL};
use super::shots::{Stage, Walk};
use crate::rain::Rain;
use crate::render::{Decor, PlantLook, PlotLook, PlotStage, TREE_FORMS};
use crate::{FLAT_DEPTH, SURFACE, Sim};
use bevy::prelude::*;
use sim::{
    Area, CHUNK, Climate, Command, CropKind, Map, PlantKind, Pos, Season, Shape, Tile, Weather,
    World, material,
};
use std::time::{Duration, Instant};

const Z: i32 = SURFACE;
/// The level of the mushroom farm.
const DEEP: i32 = SURFACE - 3;
const SEASONS: [Season; 4] = [
    Season::Spring,
    Season::Summer,
    Season::Autumn,
    Season::Winter,
];

fn out(name: &str) -> String {
    let dir = std::env::var("FARM_OUT").expect("FARM_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    format!("{dir}/{name}")
}

fn ground(chunks: i32, z: i32) -> Map {
    Map::layered(chunks, chunks, FLAT_DEPTH, z, &mut sim::Rng::new(3))
}

/// Twenty by twenty plots of the surface crops, five rows each, a room
/// deep down with the cave crops, and a meadow. Farmers sow it all and then
/// leave it alone.
fn farm() -> Sim {
    let mut map = ground(4, Z);
    for (x, y) in (36..50).flat_map(|x| (10..22).map(move |y| (x, y))) {
        let soil = Tile::new(material::SOIL, Shape::Floor).with_revealed(true);
        map.set(Pos::new(x, y, DEEP), soil);
    }
    for (x, y) in (35..=50).flat_map(|x| (9..=22).map(move |y| (x, y))) {
        for z in DEEP..=DEEP + 1 {
            let p = Pos::new(x, y, z);
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    let mut world = World::new(map);
    world.set_migration(false);
    let mut climate = world.world_map().clone();
    climate.climate = Some(Climate {
        temperature: 20,
        rain: 60,
    });
    world.set_world_map(climate);
    let field = |x0, x1, y0, y1, z| Area::new(Pos::new(x0, y0, z), Pos::new(x1, y1, z));
    let fields = [
        (CropKind::Sunroot, field(8, 27, 8, 12, Z)),
        (CropKind::Flax, field(8, 27, 13, 17, Z)),
        (CropKind::Goldgrain, field(8, 27, 18, 22, Z)),
        (CropKind::Hopvine, field(8, 27, 23, 27, Z)),
        (CropKind::Dimcap, field(38, 42, 11, 14, DEEP)),
        (CropKind::Mirecap, field(44, 48, 11, 14, DEEP)),
        (CropKind::Palemalt, field(38, 42, 17, 20, DEEP)),
        (CropKind::Silkcap, field(44, 48, 17, 20, DEEP)),
    ];
    for i in 0..40 {
        let at = Pos::new(8 + i % 20, 29 + i / 20, Z);
        world.submit(Command::SpawnCitizen { at });
    }
    for i in 0..8 {
        let at = Pos::new(39 + i, 15, DEEP);
        world.submit(Command::SpawnCitizen { at });
    }
    let stock = |world: &mut World, at, material, amount| {
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    };
    for at in [Pos::new(30, 18, Z), Pos::new(43, 16, DEEP)] {
        stock(&mut world, at, material::FOOD, 2000);
        stock(&mut world, at, material::DRINK, 2000);
    }
    for (kind, area) in fields {
        world.submit(Command::SetFarm { area, on: true });
        let at = if kind.surface() {
            Pos::new(29, area.max().y - 2, Z)
        } else {
            Pos::new(43, 16, DEEP)
        };
        stock(&mut world, at, kind.seed(), 400);
    }
    world.apply_pending();
    for (kind, area) in fields {
        for at in area.positions() {
            world.submit(Command::SetPlotCrop {
                at,
                crop: Some(kind),
                field: false,
            });
        }
    }
    for (i, (x, y)) in (34..58)
        .flat_map(|y| (8..34).map(move |x| (x, y)))
        .enumerate()
    {
        let mut rng = sim::Rng::mixed(i as u64);
        let kind = match rng.range_i32(0, 20) {
            0..=8 => PlantKind::Grass,
            9 | 10 => PlantKind::Shrub,
            11 | 12 => PlantKind::Berrybush,
            13 if x % 4 == 0 => PlantKind::Apple,
            13 if x % 4 == 2 => PlantKind::Pear,
            _ => continue,
        };
        world.submit(Command::PlantWild {
            at: Pos::new(x, y, Z),
            kind,
            grown: rng.range_i32(0, 5) > 0,
        });
    }
    world.apply_pending();
    println!(
        "{} plots, {} plants",
        world.farms().len(),
        world.plants().len()
    );
    while world.farms().values().any(|p| p.crop.is_none()) {
        world.step();
        assert!(world.tick() < 9_000, "the fields are never sown");
    }
    println!("all sown at tick {}", world.tick());
    let all: Vec<_> = world.citizens().iter().map(|(id, _)| id).collect();
    for citizen in all {
        world.submit(Command::SetLabors {
            citizen,
            labors: sim::Labors::NONE,
        });
    }
    Sim::running(world)
}

/// How many plots are ripe, and how far the others are in tenths.
fn grown(world: &World) -> [usize; 11] {
    let mut counts = [0; 11];
    for crop in world.farms().values().filter_map(|p| p.crop) {
        counts[usize::from(crop.growth * 10 / crop.kind.ripe_at())] += 1;
    }
    counts
}

/// Lets the fields grow until `ripe` plots are, and then till noon.
fn until_ripe(sim: &mut Sim, ripe: usize) {
    while grown(&sim.world)[10] < ripe || sim.world.tick() % sim::DAY_TICKS != sim::DAY_TICKS / 2 {
        sim.world.step();
        assert!(sim.world.tick() < 20_000, "the fields never ripen");
    }
    let world = &sim.world;
    println!("tick {}: {:?}", world.tick(), grown(world));
}

fn all_ripe(sim: &mut Sim) {
    until_ripe(sim, sim.world.farms().len());
}

fn look(walk: &mut Walk, at: Pos, toward: (f32, f32), pitch: f32, name: &str) {
    let toward = Vec2::new(toward.0, toward.1);
    walk.picture(at, toward, pitch, &out(name));
}

#[test]
#[ignore = "draws with the GPU to $FARM_OUT"]
fn pictures_of_the_farm() {
    let mut sim = farm();
    until_ripe(&mut sim, 30);
    let bytes = sim.world.save_bytes();
    all_ripe(&mut sim);
    let young = Sim::running(World::load_bytes(&bytes).expect("as saved"));
    for (name, sim) in [("growing", young), ("ripe", sim)] {
        let mut walk = Walk::on(sim, true);
        walk.enter();
        let mut shot = |view: &str, at: (i32, i32, i32), toward, pitch| {
            let at = Pos::new(at.0, at.1, at.2);
            look(&mut walk, at, toward, pitch, &format!("{view}-{name}.png"));
        };
        shot("sunroot", (18, 13, Z), (18.5, 8.0), -0.35);
        shot("flax", (18, 18, Z), (18.5, 13.0), -0.3);
        shot("grain", (18, 23, Z), (18.5, 18.0), -0.25);
        shot("hops", (18, 28, Z), (18.5, 23.0), -0.2);
        shot("along", (29, 20, Z), (10.0, 19.0), -0.15);
        shot("far", (30, 32, Z), (16.0, 16.0), -0.12);
        shot("down", (18, 20, Z), (18.5, 19.0), -1.1);
        shot("cave", (43, 16, DEEP), (40.0, 12.0), -0.35);
        shot("cave-malt", (43, 19, DEEP), (38.0, 18.5), -0.3);
        shot("cave-silk", (43, 19, DEEP), (48.0, 18.5), -0.3);
        shot("meadow", (20, 33, Z), (20.0, 48.0), -0.15);
        shot("meadow-near", (20, 40, Z), (23.0, 44.0), -0.5);
    }
}

#[test]
#[ignore = "draws with the GPU to $FARM_OUT"]
fn pictures_of_the_farm_in_rain_and_at_dusk() {
    let mut sim = farm();
    all_ripe(&mut sim);
    for _ in 0..60 * sim::DAY_TICKS {
        if sim.world.weather() == Weather::Rain
            && sim.world.tick() % sim::DAY_TICKS == sim::DAY_TICKS / 2
        {
            break;
        }
        sim.world.step();
    }
    println!("{:?} at tick {}", sim.world.weather(), sim.world.tick());
    let mut walk = Walk::on(sim, true);
    walk.enter();
    walk.app.world_mut().resource_mut::<Rain>().secs = 20.11;
    let eye = Pos::new(29, 24, Z);
    look(&mut walk, eye, (18.0, 18.0), -0.15, "rain.png");
    walk.hour(sim::DAY_TICKS * 9 / 10);
    look(&mut walk, eye, (18.0, 18.0), -0.15, "dusk.png");
}

const STAGES: [PlotStage; 4] = [
    PlotStage::Sown,
    PlotStage::Sprout,
    PlotStage::Half,
    PlotStage::Ripe,
];

fn plot(kind: CropKind, stage: usize, fed: bool) -> PlotLook {
    PlotLook {
        crop: Some(kind),
        stage: STAGES[stage],
        fed,
        soil: false,
    }
}

/// Plants laid out on open ground, looked at one tile after another.
fn sheet(name: &str, across: usize, all: &[Decor]) {
    let z = 3;
    let side = all.len().div_ceil(10) as i32 * 3 + 3;
    let map = ground(side.max(33) / CHUNK + 1, z);
    let (wide, _, _) = map.size();
    let at = |i: usize| Pos::new(2 + i as i32 % 10 * 3, 2 + i as i32 / 10 * 3, z);
    let grid = Grid::build(&map, |level| {
        let mut decor = vec![Decor::default(); (wide * wide) as usize];
        if level == z {
            for (i, &d) in all.iter().enumerate() {
                let p = at(i);
                decor[(p.y * wide + p.x) as usize] = d;
                if d.plot.is_some() {
                    decor[(p.y * wide + p.x + 1) as usize] = d;
                }
            }
        }
        decor
    });
    let views = all
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let (p, wide) = (at(i), if d.plot.is_some() { 1.0 } else { 0.5 });
            let foot = Vec3::new(p.x as f32 + wide, z as f32 * LEVEL + 0.3, p.y as f32 + 0.5);
            (foot + Vec3::new(0.25, 0.55, 1.35), foot)
        })
        .collect();
    Stage::new(&grid).sheet(name, across, views);
}

#[test]
#[ignore = "draws with the GPU to $YARD_OUT"]
fn sheets_of_every_plant() {
    let crops: Vec<Decor> = CropKind::ALL
        .into_iter()
        .flat_map(|kind| (0..4).map(move |stage| plot(kind, stage, kind == CropKind::Flax)))
        .map(|plot| Decor {
            plot: Some(plot),
            ..default()
        })
        .collect();
    sheet("crops.png", 4, &crops);
    let wild = |kind, grown, ripe, season, form, marked| Decor {
        plant: Some(PlantLook {
            kind,
            grown,
            ripe,
            season,
            marked,
            form,
            land: crate::land::Land::Meadow,
            wet: false,
        }),
        ..default()
    };
    let kinds: Vec<Decor> = PlantKind::ALL
        .into_iter()
        .flat_map(|kind| {
            let young = wild(kind, false, false, Season::Summer, 0, false);
            let grown = SEASONS.map(|s| wild(kind, true, false, s, 1, false));
            let ripe = wild(kind, true, true, Season::Autumn, 1, false);
            [young].into_iter().chain(grown).chain([ripe])
        })
        .collect();
    sheet("wild.png", 6, &kinds);
    let orchard: Vec<Decor> = [PlantKind::Apple, PlantKind::Pear]
        .into_iter()
        .flat_map(|kind| {
            (0..TREE_FORMS).map(move |n| wild(kind, true, true, Season::Summer, n, n == 7))
        })
        .collect();
    sheet("orchard.png", 4, &orchard);
}

/// What a frame costs with the whole field before the eye, and what one
/// chunk full of crops costs to build.
#[test]
#[ignore = "timing"]
fn costs_of_a_large_farm() {
    use bevy::render::render_resource::PollType;
    use bevy::render::renderer::RenderDevice;
    let mut sim = farm();
    all_ripe(&mut sim);
    let mut walk = Walk::on(sim, false);
    walk.enter();
    for (what, at, yaw) in [
        ("the field", Pos::new(18, 29, Z), 0.0),
        ("the meadow", Pos::new(20, 33, Z), std::f32::consts::PI),
    ] {
        let mut s = walk.session();
        s.eye = super::walk::Eye::at(at);
        s.yaw = yaw;
        s.pitch = -0.15;
        for _ in 0..120 {
            walk.app.update();
        }
        for waits in [false, true] {
            let mut frames: Vec<Duration> = (0..600)
                .map(|_| {
                    let start = Instant::now();
                    walk.app.update();
                    if waits {
                        let device = walk.app.world().resource::<RenderDevice>();
                        device.poll(PollType::wait_indefinitely()).expect("drawn");
                    }
                    start.elapsed()
                })
                .collect();
            frames.sort();
            println!(
                "{what}{}: median frame {:?}, 90th {:?}, 99th {:?}",
                if waits { ", drawn to the end" } else { "" },
                frames[300],
                frames[540],
                frames[594]
            );
        }
    }
    let grid = walk.session().grid.clone();
    let mut atlas = super::atlas::Atlas::default();
    for (what, chunk) in [
        ("16x16 plots less the edge", (0, 0)),
        ("the field's right half", (1, 0)),
        ("meadow", (0, 2)),
        ("bare ground", (3, 3)),
    ] {
        let chunk = (chunk.0, chunk.1, Z / CHUNK);
        let mut built = mesh::build(&grid, &mut atlas, chunk);
        let mut times: Vec<Duration> = (0..60)
            .map(|_| {
                let start = Instant::now();
                built = mesh::build(&grid, &mut atlas, chunk);
                start.elapsed()
            })
            .collect();
        times.sort();
        let triangles: usize = built.layers.iter().map(mesh::Quads::triangles).sum();
        let (near, far) = built.patches.iter().fold((0, 0), |(near, far), p| {
            (near + p.near.triangles(), far + p.far.triangles())
        });
        println!(
            "chunk, {what}: median {:?}, {triangles} triangles and {near} of plants, {far} from afar",
            times[30]
        );
    }
    println!("{} textures", atlas.len());
}
