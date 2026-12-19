// Stone for walls, pillars and the plinth: flat colour per face, like every other solid here, with
// only a cool shade gathering at the foot and a warm lift towards the top.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct StoneUniform {
    // rgb: cool recessed shadow tint, a: weathering strength
    shade: vec4<f32>,
    // rgb: warm sunlit highlight tint
    accent: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> stone: StoneUniform;

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let height = in.world_position.y;
    let upright = abs(normalize(pbr_input.world_normal).y) < 0.65;

    var base = pbr_input.material.base_color.rgb;
    if upright {
        let foot = 1.0 - smoothstep(-0.2, 0.85, height);
        base = mix(base, stone.shade.rgb * 0.68, foot * 0.36 * stone.shade.a);
        let cap = smoothstep(0.95, 2.2, height);
        base = mix(base, base * 1.08 + stone.accent.rgb * 0.06, cap * 0.5);
    }
    pbr_input.material.base_color = vec4<f32>(max(base, vec3<f32>(0.0)), pbr_input.material.base_color.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
