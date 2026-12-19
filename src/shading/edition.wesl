// Balatro-inspired optical edition shader layered cleanly over Bevy PBR lighting.
// Modes (edition.params.x):
//   0 = Foil        (metallic diagonal specular sheen + cool edge glint)
//   1 = Holographic (shifting cyan-magenta-lavender prismatic diagonal bands)
//   2 = Polychrome  (iridescent rainbow spectral oil-slick sheen across view angle)
//   3 = Negative    (deep indigo-obsidian core with high-contrast neon rim)
// Smooth view-angle math only — zero high-frequency noise or flicker.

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
    // Soft cosine rainbow palette tuned for sunlit ruins (luminous without neon clipping).
    let a = vec3<f32>(0.54, 0.56, 0.62);
    let b = vec3<f32>(0.46, 0.44, 0.38);
    let c = vec3<f32>(1.0, 1.0, 1.0);
    let d = vec3<f32>(0.00, 0.33, 0.67);
    return a + b * cos(TAU * (c * t + d));
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);

    let mode = i32(round(edition.params.x));
    let strength = edition.params.y;
    let t = edition.params.z;
    let hue_shift = edition.params.w;

    let n = normalize(pbr_input.world_normal);
    let v = normalize(view_bindings::view.world_position.xyz - in.world_position.xyz);
    let ndotv = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = pow(1.0 - ndotv, 2.2);

    // Combine view-normal tilt and object-space world position for smooth card-like sweep.
    let wp = in.world_position.xyz;
    let diag = wp.x * 0.72 + wp.y * 1.15 - wp.z * 0.58;
    let view_phase = n.x * 0.45 + n.y * 0.35 + (1.0 - ndotv) * 0.95;

    var rgb = out.color.rgb;
    if mode == 0 {
        // FOIL: sleek brushed silver-turquoise sheen sweeping diagonally.
        let band = pow(0.5 + 0.5 * sin(diag * 3.1 - t * 1.35 + view_phase * 2.4), 6.0);
        let glint = mix(vec3<f32>(0.78, 0.92, 1.0), vec3<f32>(1.0, 0.92, 0.74), 0.5 + 0.5 * sin(diag * 1.2 + t * 0.6));
        rgb += glint * (band * 0.48 + fresnel * 0.52) * strength;
    } else if mode == 1 {
        // HOLOGRAPHIC: crisp cyan-magenta-lavender interference bands.
        let stripe = 0.5 + 0.5 * sin(diag * 6.5 - t * 1.8 + view_phase * 4.2);
        let fine = 0.5 + 0.5 * sin(diag * 13.0 + t * 0.9 - view_phase * 2.5);
        let holo = mix(
            vec3<f32>(0.16, 0.92, 0.98),
            vec3<f32>(0.96, 0.34, 0.88),
            smoothstep(0.2, 0.8, stripe),
        );
        let edge_tint = mix(holo, vec3<f32>(0.78, 0.82, 1.0), fine * 0.45);
        rgb += edge_tint * (fresnel * 0.82 + pow(stripe, 4.0) * 0.36) * strength;
    } else if mode == 2 {
        // POLYCHROME: Balatro iridescent rainbow Fresnel oil-slick shimmer.
        let wave = view_phase * 1.25 + diag * 0.38 - t * 0.32 + hue_shift;
        let rainbow = spectral(wave);
        let sheen = 0.24 + 0.76 * fresnel;
        let pulse = 0.88 + 0.16 * sin(t * 2.4 + diag * 2.0);
        rgb = mix(rgb, rgb * 0.62 + rainbow * 0.92, clamp(sheen * 0.65 * strength, 0.0, 0.82));
        rgb += rainbow * fresnel * 0.55 * pulse * strength;
    } else {
        // NEGATIVE: deep indigo-obsidian core with blazing violet-cyan rim.
        let core = vec3<f32>(0.08, 0.06, 0.18);
        let rim = mix(
            vec3<f32>(0.55, 0.25, 1.0),
            vec3<f32>(0.22, 0.96, 0.92),
            0.5 + 0.5 * sin(diag * 2.8 - t * 1.6 + view_phase * 2.0),
        );
        rgb = mix(rgb * 0.38 + core * 0.62, rim * 1.65, clamp(fresnel * 1.15, 0.0, 1.0)) * max(0.7, strength * 0.85);
        rgb += rim * pow(fresnel, 1.6) * 0.65 * strength;
    }

    out.color = vec4<f32>(rgb, out.color.a);
    return out;
}
