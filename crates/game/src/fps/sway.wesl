// The mesh shader of Bevy's own materials, but for the wind: the second
// pair of texture coordinates is how far a corner blows and its own beat.

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(packed, packed.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(packed.instance_index);
    var at = mesh_functions::mesh_position_local_to_world(
        world_from_local, vec4<f32>(vertex.position, 1.0));
@if(VERTEX_UVS_B) {
    // Gusts run over the field from the west.
    let t = globals.time;
    let beat = t * 1.9 - at.x * 0.45 - at.z * 0.2 + vertex.uv_b.y;
    let gust = 0.55 + 0.45 * sin(t * 0.37 - at.x * 0.11);
    at.x += vertex.uv_b.x * gust * (0.6 + sin(beat));
    at.z += vertex.uv_b.x * gust * 0.5 * sin(beat * 0.73 + 1.3);
}
    out.world_position = at;
    out.position = position_world_to_clip(at.xyz);
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;
@if(VERTEX_COLORS)
    out.color = vertex.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = packed.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        packed.instance_index, world_from_local[3]);
    return out;
}
