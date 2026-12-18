// Cel shading: the material's colour in full sun, pulled towards the region's shadow tint in
// hard steps, plus whatever the material emits.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
};
import live_shells::shading::light::sun_level;

struct Toon {
    // rgb: what the unlit side is multiplied by. a: strength of the bright edge.
    shade: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> toon: Toon;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(vertex, is_front);
    input.material.base_color = alpha_discard(
        input.material.flags,
        input.material.alpha_cutoff,
        input.material.base_color,
    );
    let base = input.material.base_color;
    let level = sun_level(vertex.world_position, input.world_normal, vertex.position.xy);
    var color = base.rgb * mix(toon.shade.rgb, vec3<f32>(1.0), level);

    // A bright edge where a surface turns away, on the sunny side only.
    let to_eye = normalize(view_bindings::view.world_position.xyz - vertex.world_position.xyz);
    let edge = smoothstep(0.55, 0.65, 1.0 - dot(input.world_normal, to_eye));
    color += base.rgb * edge * level * toon.shade.a;

    var out: FragmentOutput;
    out.color = vec4<f32>(color + input.material.emissive.rgb, base.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
