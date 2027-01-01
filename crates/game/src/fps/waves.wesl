// Water in first person. The first of the texture coordinates is 1 where it
// falls. The second pair is how full
// its tile is, or below 0 for open water, which waves lift, and whether it
// lies under the sky.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings::{view, fog},
    pbr_functions::main_pass_post_lighting_processing,
    pbr_types::{pbr_input_new, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
    view_transformations::position_world_to_clip,
};
import ring_legends::water::{water_at, lift, from_above, slopes, hills, edge, foam, roll};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> day: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var smoothly: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> secs: f32;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var around: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> bed_color: vec4<f32>;

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(packed, packed.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(packed.instance_index);
    var at = mesh_functions::mesh_position_local_to_world(
        world_from_local, vec4<f32>(vertex.position, 1.0));
    if vertex.uv_b.x < 0.0 {
        at.y += lift(noise, around, at.xz, water_at(picture, smoothly, at.xz), secs);
    }
    out.world_position = at;
    out.position = position_world_to_clip(at.xyz);
    out.uv = vertex.uv;
    out.uv_b = vertex.uv_b;
    out.color = vertex.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = packed.instance_index;
    return out;
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return pow((max(c, vec3(0.0)) + 0.055) / 1.055, vec3(2.4));
}

const CLEAR: vec3<f32> = vec3(0.270, 0.520, 0.590);
const MURK: vec3<f32> = vec3(0.090, 0.230, 0.390);

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let place = in.world_position.xyz;
    let wide = max(length(dpdx(place)), length(dpdy(place)));
    // The pictures round it have 32 pixels a tile.
    let spot = select(place, (floor(place * 32.0) + 0.5) / 32.0, wide < 0.045);
    let at = spot.xz;
    let ray = view.world_position.xyz - in.world_position.xyz;
    let v = normalize(ray);
    let w = water_at(picture, smoothly, at);
    let open = in.uv_b.x < 0.0;
    let fine = 1.0 - smoothstep(0.03, 0.4, wide);
    let tilt = slopes(at, secs) * fine;
    // How straight down the eye looks on it.
    let down = clamp(abs(v.y) - dot(tilt, v.xz) * 0.35, 0.0, 1.0);

    var c: vec3<f32>;
    var cover: f32;
    if in.uv.x > 0.5 {
        let across = at.x + at.y;
        let thread = hills(noise, around, vec2(across * 7.0, spot.y * 1.1 + secs * 2.6)) * 0.6
            + hills(noise, around, vec2(across * 15.0 + 9.0, spot.y * 2.3 + secs * 3.4)) * 0.4;
        c = mix(CLEAR * 0.85, vec3(0.86, 0.94, 0.97), smoothstep(0.42, 0.7, thread) * 0.7);
        c = linear(c);
        cover = 0.9;
    } else if open {
        c = linear(from_above(noise, around, at, w, wide, secs));
        // The bed, shifted a little by the water over it.
        let bed = at - v.xz / max(abs(v.y), 0.35) * 0.1 + tilt * 0.05;
        let grain = roll(vec2<i32>(floor(bed * 16.0)));
        let sand = mix(bed_color.rgb * vec3(0.64, 0.62, 0.56), bed_color.rgb,
            0.5 * hills(noise, around, bed.yx * 2.3) + 0.5 * mix(0.5, grain, fine));
        let clear = (1.0 - smoothstep(0.2, 2.6, w.off)) * smoothstep(0.15, 0.7, down);
        c = mix(c, sand * vec3(0.75, 1.0, 0.95), clear * 0.55);
        // Where a wave has drawn back, its bed lies wet and bare.
        let dry = 1.0 - smoothstep(-0.08, 0.08, w.off - edge(noise, around, at, secs));
        let foams = floor(clamp(foam(noise, around, at, w, secs), 0.0, 1.0) * 4.0 + 0.5) / 4.0;
        let bare = mix(sand * 0.72, vec3(0.85, 0.92, 0.94), foams * 0.9);
        c = mix(c, bare, dry * smoothstep(0.3, 0.9, w.swell) * 0.9);
        cover = 1.0;
    } else {
        let deep = clamp(in.uv_b.x, 0.0, 1.0);
        c = linear(mix(CLEAR, MURK, deep));
        cover = mix(0.5, 0.86, deep);
    }
    c *= 1.0 + clamp(dot(tilt, vec2(0.2, -0.13)), -0.16, 0.2);
    let sky = select(vec3(0.03), fog.base_color.rgb / max(day.rgb, vec3(0.2)), in.uv_b.y > 0.5);
    let glance = pow(1.0 - down, 4.0);
    c = mix(c, sky, glance * 0.65);
    c += vec3(0.5, 0.5, 0.42) * smoothstep(0.85, 1.0, dot(tilt, vec2(0.7, -0.7))) * 0.25 * in.uv_b.y;
    cover = max(cover, glance * 0.9);
    if !front {
        // From below: the sky, broken up.
        c = mix(linear(MURK), sky, 0.25 + 0.5 * clamp(length(tilt), 0.0, 1.0));
        cover = 0.8;
    }
    c *= in.color.rgb * mix(vec3(1.0), day.rgb, in.uv_b.y);

    var input = pbr_input_new();
    input.frag_coord = in.position;
    input.world_position = in.world_position;
    input.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input, vec4(c, cover));
    return out;
}
