use super::*;
use crate::water_shots::place;
use sim::{Tile, Water as Asked};

fn kinds(sim: &Sim) -> Vec<(Kind, usize)> {
    let waters = Waters::of(sim.world.map(), sim.world.world_map());
    [Kind::Sea, Kind::Lake, Kind::River, Kind::Pond]
        .into_iter()
        .map(|kind| {
            let of = |&i: &usize| waters.level[i] >= 0 && waters.kind[i] == kind;
            (kind, (0..waters.level.len()).filter(of).count())
        })
        .collect()
}

#[test]
fn the_sea_a_lake_and_a_river_are_told_apart_at_real_places() {
    let atlas = sim::Atlas::generate(9, 65);
    for (asked, share, kind) in [
        (Asked::Coast, 0.5, Kind::Sea),
        (Asked::Lake, 0.5, Kind::Lake),
        (Asked::River, 0.04, Kind::River),
    ] {
        let found = kinds(&place(&atlas, asked, share));
        let all: usize = found.iter().map(|k| k.1).sum();
        let most = found.iter().max_by_key(|k| k.1).expect("water");
        assert_eq!(most.0, kind, "{asked:?}: {found:?}");
        assert!(most.1 * 10 > all * 8, "{asked:?}: {found:?}");
    }
    let dry = kinds(&place(&atlas, Asked::Dry, 0.0));
    assert!(dry.iter().all(|k| k.1 == 0), "{dry:?}");
}

/// Flat ground with open water where `wet` says.
pub(crate) fn ground(wet: impl Fn(i32, i32) -> bool) -> Map {
    let mut map = Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for (x, y) in (0..64).flat_map(|x| (0..64).map(move |y| (x, y))) {
        if wet(x, y) {
            let water = Tile::new(sim::material::WATER, Shape::Liquid).with_revealed(true);
            map.set(Pos::new(x, y, SURFACE), water);
        }
    }
    map
}

fn waters(map: &Map) -> Waters {
    Waters::of(map, &WorldMap::default())
}

fn on(x: i32, y: i32) -> Pos {
    Pos::new(x, y, SURFACE)
}

#[test]
fn a_dug_pond_is_a_pond_and_water_let_in_a_channel() {
    let map = ground(|x, y| (20..26).contains(&x) && (20..25).contains(&y));
    let waters = waters(&map);
    let corner = waters.at(on(20, 20), 0).expect("water");
    assert_eq!(corner.kind, Kind::Pond);
    // North and west, and the three corners there.
    assert_eq!(corner.shore, 0b1101_1001, "{:b}", corner.shore);
    let middle = waters.at(on(22, 22), 0).expect("water");
    assert_eq!(middle.shore, 0);
    assert!(middle.depth > corner.depth);
    assert_eq!(waters.at(on(30, 30), 0), None);
    assert_eq!(waters.at(on(22, 22).up(), 0), None);
    let dug = |deep| waters.at(on(30, 30), deep).expect("flowing water");
    assert!((1..7).all(|d| dug(d).kind == Kind::Channel && dug(d).depth < dug(d + 1).depth));
}

#[test]
fn a_river_runs_on_along_its_course_to_the_open_water_it_meets() {
    // East, then south into a lake.
    let river = |x: i32, y: i32| {
        (10..13).contains(&y) && x < 33 || (30..33).contains(&x) && (10..40).contains(&y)
    };
    let waters = waters(&ground(|x, y| river(x, y) || y >= 40));
    assert_eq!(waters.at(on(5, 11), 0).unwrap().kind, Kind::River);
    assert_eq!(waters.at(on(31, 55), 0).unwrap().kind, Kind::Lake);
    assert!(waters.run(on(5, 11)).dot(Vec2::X) > 0.5);
    assert!(waters.run(on(31, 25)).dot(Vec2::Y) > 0.5);
    assert!(waters.run(on(31, 55)).length() < 0.1);
    for (x, y) in (0..64).flat_map(|x| (0..36).map(move |y| (x, y))) {
        if river(x, y) {
            assert!(waters.run(on(x, y)).length() > 0.5, "{x}, {y} stands still");
        }
    }
}

#[test]
fn a_shore_is_as_far_as_it_is_and_the_edge_of_the_map_is_none() {
    let waters = waters(&ground(|x, _| x >= 30));
    for x in 30..64 {
        for y in 0..64 {
            let off = waters.offshore((y * 64 + x) as usize);
            let want = (x as f32 - 30.0 + 0.5).min(REACH);
            assert!((off - want).abs() < 0.3, "{x}, {y}: {off} for {want}");
        }
    }
}

#[test]
fn looking_over_the_water_again_waits_for_its_shore_to_change() {
    let mut app = App::new();
    let mut sim = new_sim(1, 4);
    let mut map = ground(|x, _| x >= 40);
    sim.world = World::new(map.clone());
    app.insert_resource(sim)
        .init_resource::<Survey>()
        .init_resource::<Assets<Image>>()
        .add_systems(Update, survey);
    app.update();
    let picture = |app: &App| app.world().resource::<Survey>().picture.clone();
    let first = picture(&app);
    let mut dig = |app: &mut App, p: Pos| {
        map.set(p, Tile::new(sim::material::AIR, Shape::Open));
        app.world_mut().resource_mut::<Sim>().world = World::new(map.clone());
        app.update();
    };
    dig(&mut app, on(5, 5));
    assert_eq!(picture(&app), first);
    dig(&mut app, on(40, 20));
    assert_ne!(picture(&app), first);
}

#[test]
fn water_stands_still_when_the_game_does() {
    use bevy::render::storage::ShaderBuffer;
    let mut app = App::new();
    let mut sim = Sim::running(crate::rain::tests::yard().world);
    sim.world = World::new(ground(|x, _| x >= 40));
    app.insert_resource(sim)
        .init_resource::<Survey>()
        .init_resource::<crate::rain::Rain>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<ShaderBuffer>>()
        .add_systems(Update, (crate::rain::pass, survey).chain());
    let mut frame = |paused: bool| {
        let mut sim = app.world_mut().resource_mut::<Sim>();
        sim.paused = paused;
        if !paused {
            sim.world.step();
        }
        app.update();
        let all = app.world().resource::<Assets<ShaderBuffer>>();
        let survey = app.world().resource::<Survey>();
        (survey.told(all), survey.picture.clone())
    };
    let first = frame(false);
    let second = frame(false);
    assert_ne!(first.0, second.0, "water moves in play");
    assert_eq!(first.1, second.1, "and nothing else is made again for it");
    assert_eq!(frame(true), second);
    assert_eq!(frame(true), second);
    assert_ne!(frame(false).0, second.0);
}
