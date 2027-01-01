//! Rain, storms and snow round the eye: the same drops as over the fort,
//! falling on the same tiles at the same moments.

use super::scene::{BRIM, LAKE, LEVEL};
use super::view::{Scenery, Session, eye_transform, outdoor_colour, sky_step};
use super::waves;
use crate::Sim;
use crate::rain::{Life, Quads, Rain, Top, Tops, drops, ring, specks, style, wet};
use crate::water::{ROUND, Survey, Waters};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::prelude::*;
use sim::{Pos, Shape, World};

/// Tiles away drops are still drawn; past it the fog and their size leave
/// nothing to see.
const FAR: i32 = 15;
/// From how high drops fall, in tiles, and how many levels over the eye at
/// least, so a pit does not leave a hole in the rain.
const HEIGHT: f32 = 6.0;
const OVERHEAD: i32 = 3;
/// A drop closer than this would fill the picture.
const NEAR: f32 = 1.0;
/// Width over distance of the thinnest line that does not break up.
const HAIR: f32 = 0.0034;
/// The camera dulls bright colours; this keeps the drops lighter than the sky.
const BRIGHT: f32 = 2.2;

pub(super) struct Shower {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    day: u8,
}

/// Height of what a drop lands on in column `top`.
fn surface(world: &World, p: Pos, top: Top) -> f32 {
    let inside = match top.shape {
        Shape::Wall => LEVEL,
        Shape::Liquid => LAKE,
        Shape::Ramp | Shape::Stair => LEVEL / 2.0,
        Shape::Floor | Shape::Open => world
            .flowing_water()
            .get(&p)
            .map_or(0.0, |&deep| BRIM * f32::from(deep) / 7.0),
    };
    p.z as f32 * LEVEL + inside
}

/// Everything falling near `eye`, as offsets from it.
/// `waters` has waves lift what lands on them.
fn falling(
    world: &World,
    waters: Option<&Waters>,
    tops: &mut Tops,
    eye: &Transform,
    secs: f64,
) -> Quads {
    let mut out = Quads::default();
    let Some(style) = style(world.weather()) else {
        return out;
    };
    let map = world.map();
    let at = eye.translation;
    let (ex, ey) = (at.x.floor() as i32, at.z.floor() as i32);
    let level = (at.y / LEVEL).floor() as i32;
    let (right, up_way) = (*eye.right(), *eye.up());
    for y in ey - FAR..=ey + FAR {
        for x in ex - FAR..=ex + FAR {
            if (x - ex).pow(2) + (y - ey).pow(2) > FAR * FAR {
                continue;
            }
            let Some(top) = tops.at(map, (x, y)).filter(|top| top.seen) else {
                continue;
            };
            let p = Pos::new(x, y, top.z);
            let floor = surface(world, p, top);
            let water = wet(world, p, top.shape);
            let waves = waters.filter(|_| top.shape == Shape::Liquid);
            let lift = |x: f32, y: f32| {
                waves.map_or(0.0, |w| {
                    waves::lift(w, Vec2::new(x, y), (secs % ROUND) as f32)
                })
            };
            let height = HEIGHT.max((level + OVERHEAD - top.z) as f32 * LEVEL);
            // Slanting in, a drop must not pass through a roof or a wall.
            let mut clear = |at: Vec3| {
                let (x, y) = (at.x.floor() as i32, at.z.floor() as i32);
                tops.at(map, (x, y)).is_none_or(|top| {
                    top.seen && surface(world, Pos::new(x, y, top.z), top) <= at.y + 0.01
                })
            };
            drops(style, (x, y), height, 1.0, secs, |drop| {
                let (x, y) = drop.at;
                let ground = Vec3::new(x, floor + lift(x, y), y);
                let mut square = |middle: Vec3, side: f32, colour| {
                    let middle = middle - at;
                    let side = side.max(middle.length() * HAIR) / 2.0;
                    let (a, b) = (right * side, up_way * side);
                    let corners = [-a - b, a - b, a + b, b - a];
                    out.add(corners.map(|c| middle + c), colour);
                };
                match drop.life {
                    Life::Falling(up) => {
                        let foot = ground + Vec3::new(drop.aside, up, 0.0);
                        let away = foot.distance(at);
                        if away < NEAR || !clear(foot) {
                            return;
                        }
                        let colour = style.rgba(drop.fade);
                        if style.snow {
                            square(foot, style.width * 0.5, colour);
                            return;
                        }
                        let along = Vec3::new(style.slant, 1.0, 0.0).normalize() * style.length;
                        if !clear(foot + along) {
                            return;
                        }
                        let across = along.cross(foot - at).normalize_or_zero()
                            * (away * HAIR).max(style.width * 0.2)
                            / 2.0;
                        let foot = foot - at;
                        let corners = [
                            foot - across,
                            foot + across,
                            foot + along + across,
                            foot + along - across,
                        ];
                        out.add(corners, colour);
                    }
                    Life::Landed(f) => {
                        let colour = style.rgba(1.0 - f);
                        if style.snow {
                            square(ground + Vec3::Y * 0.03, style.width * 0.5, colour);
                            return;
                        }
                        for (x, y, side) in specks(f) {
                            let speck = ground + right * x + Vec3::Y * (y + 0.03);
                            if clear(speck) {
                                square(speck, side * 0.5, colour);
                            }
                        }
                        if water {
                            let place = |(x, y): (f32, f32)| {
                                let on = Vec2::new(ground.x + x, ground.z + y);
                                Vec3::new(on.x, floor + lift(on.x, on.y) + 0.02, on.y) - at
                            };
                            let mut last: Option<[Vec3; 2]> = None;
                            for pair in ring(f) {
                                let [inner, outer] = pair.map(place);
                                if let Some([a, b]) = last.replace([inner, outer]) {
                                    out.add([a, b, outer, inner], colour);
                                }
                            }
                        }
                    }
                }
            });
        }
    }
    out
}

fn light(day: u8) -> Color {
    Color::from(outdoor_colour(day).to_linear() * BRIGHT).with_alpha(1.0)
}

pub(super) fn rain(
    mut commands: Commands,
    sim: Res<Sim>,
    mut rain: ResMut<Rain>,
    session: Option<ResMut<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    survey: Res<Survey>,
) {
    let Some(mut session) = session else {
        return;
    };
    let rain = &mut *rain;
    rain.tops.follow(sim.era, sim.world.map());
    let eye = eye_transform(&session);
    let quads = falling(
        &sim.world,
        Some(&survey.waters),
        &mut rain.tops,
        &eye,
        rain.secs,
    );
    if quads.is_empty() {
        if let Some(shower) = session.shower.take() {
            commands.entity(shower.entity).despawn();
        }
        return;
    }
    let day = sky_step(sim.world.tick());
    // At the eye, so it is drawn after any water behind it.
    let place = Transform::from_translation(eye.translation);
    if let Some(shower) = &mut session.shower {
        let _ = meshes.insert(&shower.mesh, quads.mesh());
        commands.entity(shower.entity).insert(place);
        if shower.day != day
            && let Some(mut material) = materials.get_mut(&shower.material)
        {
            shower.day = day;
            material.base_color = light(day);
        }
        return;
    }
    let mesh = meshes.add(quads.mesh());
    let material = materials.add(StandardMaterial {
        base_color: light(day),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let drawn_as = (
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        place,
        NoFrustumCulling,
        Scenery,
    );
    session.shower = Some(Shower {
        entity: commands.spawn(drawn_as).id(),
        mesh,
        material,
        day,
    });
}

#[cfg(test)]
#[path = "rain_tests.rs"]
mod tests;
