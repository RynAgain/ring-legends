use super::super::shots::Walk;
use super::*;
use crate::rain::tests::{FALLS, Z, pictures, until, yard};
use sim::Weather;

fn eye(at: Pos, toward: Pos) -> Transform {
    let spot = |p: Pos| Vec3::new(p.x as f32 + 0.5, p.z as f32 * LEVEL + 1.1, p.y as f32 + 0.5);
    Transform::from_translation(spot(at)).looking_at(spot(toward), Vec3::Y)
}

/// The corners of all that falls in a few moments, where they are in the
/// fort.
fn corners(sim: &Sim, eye: &Transform) -> Vec<Vec3> {
    let mut tops = Tops::default();
    tops.follow(sim.era, sim.world.map());
    [0.1, 1.37, 9.02, 400.6]
        .into_iter()
        .flat_map(|secs| falling(&sim.world, &mut tops, eye, secs).positions)
        .map(|p| Vec3::from(p) + eye.translation)
        .collect()
}

const IN_THE_ROOM: Pos = Pos::new(25, 28, Z);
const DOORWAY: Pos = Pos::new(25, 30, Z);

#[test]
fn from_under_a_roof_it_rains_outside_alone() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        let seen = corners(&sim, &eye(IN_THE_ROOM, DOORWAY));
        let roof = (Z + 1) as f32 * LEVEL;
        let under =
            |c: &&Vec3| (22.1..28.9).contains(&c.x) && (25.1..30.9).contains(&c.z) && c.y < roof;
        assert_eq!(seen.iter().filter(under).count(), 0, "{weather:?}");
        let outside = |c: &&Vec3| (25.0..26.0).contains(&c.x) && (31.0..36.0).contains(&c.z);
        assert!(
            seen.iter().filter(outside).count() > 40,
            "{weather:?}: nothing falls before the door"
        );
    }
}

#[test]
fn a_shaft_gets_rain_to_its_foot_and_the_room_off_it_none() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        let foot = Pos::new(34, 26, Z - 3);
        let seen = corners(&sim, &eye(foot, foot.offset(1, 0, 0)));
        let low = |c: &&Vec3| c.y < (Z - 2) as f32 * LEVEL;
        assert!(seen.iter().filter(low).count() > 20, "{weather:?}");
        let off = |c: &&Vec3| !(32.9..36.1).contains(&c.x) || !(24.9..28.1).contains(&c.z);
        assert_eq!(seen.iter().filter(low).filter(off).count(), 0);
    }
}

#[test]
fn drops_land_on_the_water_and_on_the_ground_round_the_eye() {
    let mut sim = yard();
    until(&mut sim, Weather::Rain);
    let shore = Pos::new(37, 31, Z);
    let seen = corners(&sim, &eye(shore, shore.offset(0, 3, 0)));
    let lowest = |from: f32, to: f32| {
        seen.iter()
            .filter(|c| (36.0..42.0).contains(&c.x) && (from..to).contains(&c.z))
            .map(|c| c.y)
            .fold(f32::MAX, f32::min)
    };
    let ground = Z as f32 * LEVEL;
    assert!((lowest(33.0, 36.0) - ground - 0.8 * LEVEL).abs() < 0.05);
    assert!((lowest(28.0, 31.0) - ground).abs() < 0.05);
}

#[test]
fn nothing_falls_in_the_eye_itself() {
    let mut sim = yard();
    until(&mut sim, Weather::Storm);
    let eye = eye(Pos::new(30, 32, Z), Pos::new(30, 36, Z));
    for c in corners(&sim, &eye) {
        assert!(c.distance(eye.translation) > NEAR / 2.0);
    }
}

fn picture(walk: &mut Walk, at: Pos, toward: Pos, pitch: f32, name: &str) {
    let toward = Vec2::new(toward.x as f32 + 0.5, toward.y as f32 + 0.5);
    for moment in 1..=2 {
        walk.app.world_mut().resource_mut::<Rain>().secs = 20.0 + 0.11 * f64::from(moment);
        let file = pictures().join(format!("fps-{name}-{moment}.png"));
        walk.picture(at, toward, pitch, file.to_str().expect("a path"));
    }
}

#[test]
#[ignore = "draws with the GPU"]
fn pictures_of_what_falls_round_the_eye() {
    for weather in FALLS {
        let mut sim = yard();
        until(&mut sim, weather);
        while sim.world.tick() % sim::DAY_TICKS != sim::DAY_TICKS / 2 {
            sim.world.step();
        }
        assert_eq!(sim.world.weather(), weather);
        let mut walk = Walk::on(sim, true);
        walk.enter();
        let name = format!("{weather:?}").to_lowercase();
        let mut shot = |view: &str, at: (i32, i32), toward: (i32, i32), pitch: f32| {
            picture(
                &mut walk,
                Pos::new(at.0, at.1, Z),
                Pos::new(toward.0, toward.1, Z),
                pitch,
                &format!("{view}-{name}"),
            );
        };
        shot("open", (30, 38), (31, 25), 0.0);
        shot("door", (25, 27), (25, 34), 0.0);
        shot("roof", (25, 34), (25, 28), 0.05);
        shot("pond", (38, 30), (39, 36), -0.3);
        // From the edge of the roof, over the water.
        let (at, toward) = (Pos::new(28, 30, Z + 1), Pos::new(38, 34, Z));
        picture(&mut walk, at, toward, -0.2, &format!("above-{name}"));
    }
}
