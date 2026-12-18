// The sun in hard bands, shared by everything that is shaded.

import bevy_pbr::render::{
    mesh_view_bindings as view_bindings,
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows::fetch_directional_shadow,
};

// How lit a point is: 0 in shade, about half where the sun grazes, 1 in full sun.
fn sun_level(world_position: vec4<f32>, normal: vec3<f32>, frag_coord: vec2<f32>) -> f32 {
    if view_bindings::lights.n_directional_lights == 0u {
        return 1.0;
    }
    let light = &view_bindings::lights.directional_lights[0];
    let facing = dot(normal, (*light).direction_to_light);

    var shadow = 1.0;
    if ((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let from_world = view_bindings::view.view_from_world;
        let view_z = dot(
            vec4<f32>(from_world[0].z, from_world[1].z, from_world[2].z, from_world[3].z),
            world_position,
        );
        shadow = fetch_directional_shadow(0u, world_position, normal, view_z, frag_coord);
    }

    // Band edges are softened by about a pixel so they do not crawl.
    let soft = fwidth(facing) + 0.01;
    let grazed = smoothstep(0.04 - soft, 0.04 + soft, facing);
    let full = smoothstep(0.42 - soft, 0.42 + soft, facing);
    return (grazed * 0.55 + full * 0.45) * smoothstep(0.35, 0.65, shadow);
}
