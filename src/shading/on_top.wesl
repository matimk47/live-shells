// Flat colour drawn in front of everything else in the world, while the pieces wearing it still
// hide one another as usual: the stages over the doors.

import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_clip};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> color: vec4<f32>;

@vertex
fn vertex(
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    let clip = mesh_position_local_to_clip(get_world_from_local(instance), vec4<f32>(position, 1.0));
    // Depth runs backwards, 1 at the lens, and the world stays far below a quarter. Lifting
    // the stage past that puts it in front without reordering its own surfaces.
    return vec4<f32>(clip.xy, 0.25 * clip.w + 8.0 * clip.z, clip.w);
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return color;
}
