//! Plants blowing in the wind: the graphics card moves them, so no mesh is
//! ever built again for it.

use bevy::asset::embedded_asset;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

pub type Swaying = ExtendedMaterial<StandardMaterial, Sway>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Default)]
pub struct Sway {}

impl MaterialExtension for Sway {
    fn vertex_shader() -> ShaderRef {
        "embedded://ring_legends/fps/sway.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "sway.wesl");
    app.add_plugins(MaterialPlugin::<Swaying>::default());
}

/// Drawn with `picture` in the light of the sky, from both sides.
pub fn material(picture: Handle<Image>) -> Swaying {
    Swaying {
        base: StandardMaterial {
            base_color_texture: Some(picture),
            unlit: true,
            cull_mode: None,
            ..default()
        },
        extension: Sway {},
    }
}
