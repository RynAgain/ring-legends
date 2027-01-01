//! Moving water from above. A baked chunk leaves room where water shows,
//! and the graphics card fills it in, so nothing is drawn again for a wave.

use super::*;
use crate::water::Survey;
use bevy::asset::embedded_asset;
use bevy::ecs::system::SystemParam;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{ShaderRef, load_shader_library};
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

/// A baked chunk, with moving water where it leaves room.
#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub(crate) struct Above {
    #[uniform(0)]
    layer: Layer,
    #[texture(1, visibility(fragment))]
    #[sampler(2, visibility(fragment))]
    art: Handle<Image>,
    #[texture(3, visibility(fragment))]
    #[sampler(4, visibility(fragment))]
    picture: Handle<Image>,
    #[storage(5, read_only, visibility(fragment))]
    clock: Handle<ShaderBuffer>,
    #[texture(6, visibility(fragment))]
    #[sampler(7, visibility(fragment))]
    noise: Handle<Image>,
}

#[derive(ShaderType, Clone, Copy)]
struct Layer {
    across: Vec4,
    down: Vec4,
    light: f32,
}

impl Layer {
    fn new(view: (bool, u8), size: (i32, i32, i32), up: f32, light: f32) -> Layer {
        let at = |x, y| Vec2::from(iso_view::tile_of(view, size, Vec2::new(x, y), up));
        let from = at(0.0, 0.0);
        let (x, y) = (at(1.0, 0.0) - from, at(0.0, 1.0) - from);
        Layer {
            across: Vec4::new(x.x, y.x, from.x, 0.0),
            down: Vec4::new(x.y, y.y, from.y, 0.0),
            light,
        }
    }
}

impl Material2d for Above {
    fn fragment_shader() -> ShaderRef {
        "embedded://ring_legends/water_above.wesl".into()
    }

    /// Masked meshes write depth, which sorts them with the rest.
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Mask(0.5)
    }
}

pub(crate) fn plugin(app: &mut App) {
    // Loaded at once, which takes a renderer to hold it.
    if app.world().contains_resource::<Assets<Shader>>() {
        load_shader_library!(app, "water.wesl");
    }
    embedded_asset!(app, "water_above.wesl");
    app.add_plugins(Material2dPlugin::<Above>::default());
}

/// What it takes to show a chunk with its water apart: without a graphics
/// card there is none, and water is painted in with the rest.
#[derive(SystemParam)]
pub(crate) struct Pools<'w> {
    survey: Option<Res<'w, Survey>>,
    sheets: Option<ResMut<'w, Assets<Above>>>,
}

impl Pools<'_> {
    pub(crate) fn ready(&self) -> bool {
        self.sheets.is_some()
            && self
                .survey
                .as_ref()
                .is_some_and(|s| s.clock != Handle::default())
    }

    /// Shows the baked `art` of a level whose water lies `up` pixels above
    /// level 0, in the iso view, and is as bright as `light`.
    pub(crate) fn sheet(
        &mut self,
        art: Handle<Image>,
        view: (bool, u8),
        size: (i32, i32, i32),
        (up, light): (f32, f32),
    ) -> Option<Handle<Above>> {
        let survey = self.survey.as_ref()?;
        Some(self.sheets.as_mut()?.add(Above {
            layer: Layer::new(view, size, up, light),
            art,
            picture: survey.picture.clone(),
            clock: survey.clock.clone(),
            noise: survey.noise.clone(),
        }))
    }

    pub(crate) fn light(&mut self, sheet: &Handle<Above>, light: f32) {
        if let Some(mut sheet) = self.sheets.as_mut().and_then(|s| s.get_mut(sheet)) {
            sheet.layer.light = light;
        }
    }
}

/// Shows the new survey in the chunks drawn with the old one.
pub(crate) fn resurvey(
    survey: Res<Survey>,
    mut shown: Local<Handle<Image>>,
    sheets: Option<ResMut<Assets<Above>>>,
) {
    if *shown == survey.picture {
        return;
    }
    *shown = survey.picture.clone();
    for (_, sheet) in sheets.into_iter().flat_map(|s| s.into_inner().iter_mut()) {
        sheet.picture = shown.clone();
    }
}

/// A chunk with water in it seen from straight above.
#[derive(Component)]
pub(crate) struct Pool(pub(crate) usize);

/// The sprite of a chunk that is drawn by a [`Pool`] in its place.
#[derive(Component)]
pub(crate) struct Under;

#[cfg(test)]
#[path = "water_draw_tests.rs"]
mod tests;
