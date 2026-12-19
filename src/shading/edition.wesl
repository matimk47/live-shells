// The special finishes, cut as gems: every triangle is one flat facet with its own tone, so shells,
// crystals and mirrors belong to the same faceted world as the stone.
//   0 = Foil        (cool steps of the object's own colour)
//   1 = Holographic (facets turning between cyan and magenta)
//   2 = Polychrome  (a rainbow dealt out facet by facet, for charged things)
//   3 = Negative    (dark stone with a few violet facets burning)

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct EditionUniform {
    // x: mode (0..3), y: intensity (0..2), z: elapsed seconds, w: optional hue offset
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> edition: EditionUniform;

const TAU: f32 = 6.2831853;

fn spectral(t: f32) -> vec3<f32> {
    return vec3<f32>(0.55) + vec3<f32>(0.45) * cos(TAU * (vec3<f32>(t) + vec3<f32>(0.0, 0.33, 0.67)));
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wp = in.world_position.xyz;
    let v = normalize(view_bindings::view.world_position.xyz - wp);
    var n = normalize(cross(dpdx(wp), dpdy(wp)));
    n *= select(-1.0, 1.0, dot(n, v) >= 0.0);
    pbr_input.N = n;
    pbr_input.world_normal = n;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);

    let mode = i32(round(edition.params.x));
    let strength = edition.params.y;
    let t = edition.params.z;
    // How squarely the facet meets a fixed key from the upper left.
    let key = dot(n, normalize(vec3<f32>(-0.45, 0.8, 0.4))) * 0.5 + 0.5;
    let step_tone = floor(key * 4.0) / 3.0;
    let turn = fract(dot(n, vec3<f32>(0.73, 0.31, 0.57)) * 1.7 + edition.params.w);

    var rgb = out.color.rgb * (0.45 + step_tone * 0.75);
    if mode == 1 {
        let holo = mix(vec3<f32>(0.2, 0.9, 1.0), vec3<f32>(1.0, 0.35, 0.9), step(0.5, fract(turn + t * 0.25)));
        rgb = mix(rgb, holo * (0.25 + step_tone * 0.6), 0.34 * min(strength, 1.4));
    } else if mode == 2 {
        let hue = spectral(floor(fract(turn + t * 0.18) * 6.0) / 6.0);
        rgb = mix(rgb, hue * (0.5 + step_tone), 0.4 * min(strength, 1.6));
    } else if mode == 3 {
        let burning = step(0.72, fract(turn + t * 0.3));
        rgb = mix(rgb * 0.3 + vec3<f32>(0.03, 0.02, 0.09), vec3<f32>(0.75, 0.3, 1.5) * max(strength, 0.7), burning);
    }

    out.color = vec4<f32>(rgb, out.color.a);
    return out;
}
