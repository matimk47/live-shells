// Carved architectural masonry shader layered over Bevy PBR lighting.
// Gives walls, pillars, and plinths world-space ashlar block courses, mortar grooves,
// warm sunlit cap gradients, subtle cool ground weathering, and faint mineral grain.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct StoneUniform {
    // rgb: cool recessed shadow/mortar tint, a: weathering strength
    shade: vec4<f32>,
    // rgb: warm sunlit mineral highlight tint, a: elapsed seconds (subtle slow dust sheen)
    accent: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> stone: StoneUniform;

fn hash21(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(bitcast<u32>(i32(p.x)), bitcast<u32>(i32(p.y)));
    var h = (q.x * 0x27d4eb2du) ^ (q.y * 0x165667b1u);
    h = (h ^ (h >> 15u)) * 0x85ebca6bu;
    h = (h ^ (h >> 13u)) * 0xc2b2ae35u;
    return f32((h ^ (h >> 16u)) & 0x00ffffffu) / f32(0x01000000u);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wp = in.world_position.xyz;
    let wn = normalize(pbr_input.world_normal);

    // Choose triplanar projection dominated by face orientation so masonry stays crisp on all sides.
    let abs_n = abs(wn);
    var uv = wp.xz * 0.42;
    let is_top = abs_n.y > 0.65;
    if !is_top {
        if abs_n.x > abs_n.z {
            uv = vec2<f32>(wp.z * 0.48, wp.y * 0.85);
        } else {
            uv = vec2<f32>(wp.x * 0.48, wp.y * 0.85);
        }
    }

    // Running-bond ashlar courses with subtle per-block tone variation.
    let row = floor(uv.y);
    let offset_x = select(0.0, 0.5, (i32(row) & 1) == 1);
    let cell = vec2<f32>(uv.x + offset_x, uv.y);
    let block_id = floor(cell);
    let f = fract(cell);
    let edge_x = min(f.x, 1.0 - f.x);
    let edge_y = min(f.y, 1.0 - f.y);
    let seam = 1.0 - smoothstep(0.02, 0.075, min(edge_x, edge_y));

    let block_var = (hash21(block_id) - 0.5) * 0.14;
    let grain = (value_noise(uv * 3.8) - 0.5) * 0.09 + (value_noise(uv * 11.0) - 0.5) * 0.04;

    var base = pbr_input.material.base_color.rgb;
    base *= 1.0 + block_var + grain;

    // Darken mortar joints cleanly with the region shadow colour.
    base = mix(base, stone.shade.rgb * 0.72, seam * 0.48);

    // Cool ground-level weathering near y = 0; warm sunlit limestone lift toward upper edges.
    if !is_top {
        let base_ao = 1.0 - smoothstep(-0.2, 0.85, wp.y);
        base = mix(base, stone.shade.rgb * 0.68, base_ao * 0.36 * stone.shade.a);
        let cap_glow = smoothstep(0.95, 2.2, wp.y);
        base = mix(base, base * 1.08 + stone.accent.rgb * 0.06, cap_glow * 0.5);
    } else {
        // Subtle sunlit sparkle / bevel dust on flat tops.
        let top_grain = value_noise(wp.xz * 2.6);
        base = mix(base, base + stone.accent.rgb * 0.07, top_grain * 0.35);
    }

    pbr_input.material.base_color = vec4<f32>(max(base, vec3<f32>(0.0)), pbr_input.material.base_color.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
