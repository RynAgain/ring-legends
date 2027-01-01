// A baked chunk, with the water put back in where its art leaves room.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import ring_legends::water::{water_at, from_above};

@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(TONEMAP_IN_SHADER)
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Layer {
    // The tile of the map at a point of the world: its x and y, as weights
    // of the point's own and a shift.
    across: vec4<f32>,
    down: vec4<f32>,
    light: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> layer: Layer;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var art: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var nearest: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var smoothly: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<storage, read> secs: f32;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var around: sampler;

fn bright(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let here = vec3(in.world_position.xy, 1.0);
    let at = vec2(dot(layer.across.xyz, here), dot(layer.down.xyz, here));
    let wide = max(fwidth(at.x), fwidth(at.y));
    let baked = textureSample(art, nearest, in.uv);
    if baked.a < 0.002 {
        discard;
    }
    var c = baked.rgb;
    if baked.a < 0.998 {
        let w = water_at(picture, smoothly, at);
        let share = (1.0 - baked.a) * 255.0 / 254.0;
        let water = clamp(from_above(noise, around, at, w, wide, secs), vec3(0.0), vec3(1.0));
        c = linear(bright(c) + share * water);
    }
    var out = vec4(c * layer.light, 1.0);
@if(TONEMAP_IN_SHADER)
    out = tonemapping::tone_mapping(out, view.color_grading);
@if(SRGB_OUTPUT)
    out = vec4(linear_to_srgb(out.rgb), out.a);
@if(OKLAB_OUTPUT)
    out = vec4(linear_rgb_to_oklab(out.rgb), out.a);
    return out;
}
