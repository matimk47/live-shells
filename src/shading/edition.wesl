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
    let t = view_bindings::globals.time;
    // How squarely the facet meets a fixed key from the upper left.
    let key_dir = normalize(vec3<f32>(-0.45, 0.8, 0.4));
    let key = dot(n, key_dir) * 0.5 + 0.5;
    let step_tone = floor(key * 4.0) / 3.0;
    let turn = fract(dot(n, vec3<f32>(0.73, 0.31, 0.57)) * 1.7 + edition.params.w);

    var rgb = out.color.rgb * (0.45 + step_tone * 0.75);
    if mode == 0 {
        let metal = pbr_input.material.metallic;
        if metal > 0.05 {
            // Faceted metallic reflection: cool sunlit sky above, warm stone bounce below,
            // crisp sun lobe, Schlick Fresnel edge shine, and a slow diagonal gleam.
            let r = reflect(-v, n);
            let ndv = max(dot(n, v), 0.0);
            let fresnel = 0.28 + 0.72 * pow(1.0 - ndv, 3.0);
            let sky_mix = smoothstep(-0.2, 0.75, r.y);
            let env_ground = vec3<f32>(0.42, 0.33, 0.25);
            let env_horizon = vec3<f32>(0.96, 0.90, 0.80);
            let env_sky = vec3<f32>(0.70, 0.86, 1.05);
            let horizon_band = exp(-abs(r.y) * 5.0);
            var env = mix(env_ground, env_sky, sky_mix);
            env = mix(env, env_horizon, horizon_band * 0.65);

            let sun_spec = pow(max(dot(r, key_dir), 0.0), 18.0) * 1.45;
            let glint = pow(max(dot(r, normalize(vec3<f32>(0.55, 0.65, -0.5))), 0.0), 28.0) * 0.65;
            let sweep = smoothstep(0.90, 1.0, abs(sin((wp.x * 0.35 + wp.y * 0.5 + wp.z * 0.35) + t * 0.9 + turn * 2.0)));

            let tint = pbr_input.material.base_color.rgb;
            let reflected = (env * tint * 1.25 + (sun_spec + glint) * mix(vec3<f32>(1.0), tint, 0.35) + tint * sweep * 0.32) * (0.65 + 0.35 * step_tone);
            rgb = mix(rgb, reflected, clamp(metal * (0.58 + 0.42 * fresnel) * clamp(strength, 0.4, 1.25), 0.0, 0.96));
        }
    } else if mode == 1 {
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
