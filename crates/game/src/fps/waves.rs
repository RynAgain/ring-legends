//! Water round the eye. The graphics card moves it, so no mesh is ever
//! built again for a wave.

use crate::land::Land;
use crate::water::{Survey, Waters, roll};
use bevy::asset::embedded_asset;
use bevy::math::vec3;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

pub type Waving = ExtendedMaterial<StandardMaterial, Waves>;

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct Waves {
    /// What the light of the sky tints water under it by.
    #[uniform(100)]
    day: Vec4,
    #[texture(101)]
    #[sampler(102)]
    picture: Handle<Image>,
    #[storage(103, read_only)]
    clock: Handle<ShaderBuffer>,
    #[texture(104)]
    #[sampler(105)]
    noise: Handle<Image>,
    /// The bed near the shore.
    #[uniform(106)]
    bed: Vec4,
}

impl MaterialExtension for Waves {
    fn vertex_shader() -> ShaderRef {
        "embedded://ring_legends/fps/waves.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://ring_legends/fps/waves.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "waves.wesl");
    app.add_plugins(MaterialPlugin::<Waving>::default());
}

/// What the bed near the shore of a land is made of, in linear light.
fn bed(land: Land) -> Vec3 {
    match land {
        Land::Meadow | Land::Forest | Land::Steppe => vec3(0.47, 0.40, 0.25),
        Land::Wetland => vec3(0.17, 0.12, 0.075),
        Land::Desert => vec3(0.72, 0.56, 0.31),
        Land::Tundra => vec3(0.38, 0.40, 0.38),
        Land::Hills | Land::Mountains => vec3(0.32, 0.32, 0.31),
    }
}

pub fn material(survey: &Survey, land: Land) -> Waving {
    Waving {
        base: StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        },
        extension: Waves {
            day: Vec4::ONE,
            picture: survey.picture.clone(),
            clock: survey.clock.clone(),
            noise: survey.noise.clone(),
            bed: bed(land).extend(1.0),
        },
    }
}

/// Brings `waves` up to the light of the sky and the newest survey.
pub fn follow(waves: &mut Assets<Waving>, handle: &Handle<Waving>, sky: Color, survey: &Survey) {
    let day = sky.to_linear().to_vec4();
    let old = |w: &Waving| w.extension.day != day || w.extension.picture != survey.picture;
    if waves.get(handle).is_some_and(old)
        && let Some(mut waves) = waves.get_mut(handle)
    {
        waves.extension.day = day;
        waves.extension.picture = survey.picture.clone();
    }
}

/// Tiles between waves and seconds between them, as in water.wesl.
const APART: f32 = 2.6;
const BEAT: f32 = 7.0;
/// The highest waves lift water, in tiles.
pub const HIGHEST: f32 = 0.17;

fn hills(p: Vec2) -> f32 {
    let (cell, f) = (p.floor().as_ivec2(), p - p.floor());
    let s = f * f * (3.0 - 2.0 * f);
    let along = |y: i32| roll(cell.x, y).lerp(roll(cell.x + 1, y), s.x);
    along(cell.y).lerp(along(cell.y + 1), s.y)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far waves lift the water at `at`, in step with `lift` in water.wesl,
/// for what must lie on it.
pub fn lift(waters: &Waters, at: Vec2, secs: f32) -> f32 {
    let (off, swell) = waters.sample(at);
    let phase = off / APART + secs / BEAT + 1.7 * hills(at * 0.13) + 0.35 * hills(at * 0.5);
    let f = phase.rem_euclid(1.0);
    let crest = (-5.0 * f).exp().max(smooth(0.86, 1.0, f));
    let near = 1.0 - 0.6 * smooth(2.5, 6.0, off);
    HIGHEST * swell * smooth(0.5, 2.0, off) * near * crest
}
