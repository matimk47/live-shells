// The clearing's floor, drawn from world coordinates: wind-rippled sand, faint stone cracks and
// shallow ponds with a foam shore, caustics and the rings left by whatever crosses them.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import live_shells::shading::light::sun_level;

struct Ground {
    // rgb: what shade multiplies by.
    shade: vec4<f32>,
    // Ripple strength, crack strength, number of ponds, number of rings.
    marks: vec4<f32>,
    water: vec4<f32>,
    // Centre x and z, radius.
    ponds: array<vec4<f32>, 4>,
    // Centre x and z, age in seconds, strength.
    rings: array<vec4<f32>, 16>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;

const RING_LIFE: f32 = 0.9;

fn hash2(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash2(cell).x;
    let b = hash2(cell + vec2<f32>(1.0, 0.0)).x;
    let c = hash2(cell + vec2<f32>(0.0, 1.0)).x;
    let d = hash2(cell + vec2<f32>(1.0, 1.0)).x;
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// Distance to the nearest edge between cells; the cells drift when `time` moves.
fn cell_edge(p: vec2<f32>, time: f32) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    var first = 8.0;
    var second = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2<f32>(f32(x), f32(y));
            var point = hash2(cell + offset);
            point = 0.5 + 0.4 * sin(point * 6.2831 + time);
            let d = length(offset + point - f);
            if d < first {
                second = first;
                first = d;
            } else if d < second {
                second = d;
            }
        }
    }
    return second - first;
}

fn sand(p: vec2<f32>, base: vec3<f32>) -> vec3<f32> {
    var color = base;
    // Broad tonal drifts, so large flats are not one value.
    color *= 1.0 + (noise(p * 0.16 + 3.0) - 0.5) * 0.07;

    // Ripples: a lit crest and the shadow just behind it, only in patches.
    let wind = vec2<f32>(0.62, 0.78);
    let phase = dot(p, wind) * 1.5 + noise(p * 0.35) * 2.4 + noise(p * 1.1) * 0.35;
    let s = fract(phase);
    let crest = smoothstep(0.0, 0.07, s) * (1.0 - smoothstep(0.1, 0.2, s));
    let lee = smoothstep(0.18, 0.25, s) * (1.0 - smoothstep(0.3, 0.42, s));
    let patch_mask = smoothstep(0.42, 0.68, noise(p * 0.19 + 11.0));
    color *= 1.0 + (crest * 0.13 - lee * 0.11) * patch_mask * ground.marks.x;

    // Cracks in the stone showing through elsewhere.
    let edge = cell_edge(p * 0.6 + noise(p * 2.0) * 0.08, 0.0);
    let crack = (1.0 - smoothstep(0.015, 0.05, edge)) * smoothstep(0.48, 0.66, noise(p * 0.14 + 31.0));
    color *= 1.0 - crack * ground.marks.y * (1.0 - patch_mask) * 0.6;
    return color;
}

fn floor_color(p: vec2<f32>, base: vec3<f32>, time: f32) -> vec3<f32> {
    var color = sand(p, base);

    // Signed distance to the nearest shore, made irregular.
    var shore = 100.0;
    for (var i = 0; i < i32(ground.marks.z); i++) {
        let pond = ground.ponds[i];
        let wobble = (noise(p * 1.1) - 0.5) * 0.7 + (noise(p * 0.45 + 5.0) - 0.5) * 0.6;
        shore = min(shore, length(p - pond.xy) - pond.z + wobble);
    }
    if shore > 0.45 {
        return color;
    }
    if shore > 0.0 {
        // Damp sand.
        return color * mix(0.8, 1.0, smoothstep(0.05, 0.45, shore));
    }

    let white = vec3<f32>(1.0);
    let depth = -shore;
    var water = mix(ground.water.rgb, white, 0.28);
    water = mix(water, ground.water.rgb, smoothstep(0.35, 0.55, depth));
    water = mix(water, ground.water.rgb * 0.72, smoothstep(0.95, 1.25, depth));

    let near = cell_edge(p * 1.25 + vec2<f32>(time * 0.16, time * 0.11), time * 0.9);
    let far = cell_edge(p * 1.9 - vec2<f32>(time * 0.12, time * 0.09), time * 0.7);
    let caustic = max(
        1.0 - smoothstep(0.02, 0.1, near),
        (1.0 - smoothstep(0.02, 0.08, far)) * 0.55,
    );
    water = mix(water, white, caustic * 0.3);

    for (var i = 0; i < i32(ground.marks.w); i++) {
        let ring = ground.rings[i];
        let radius = 0.2 + ring.z * 1.8;
        let off = abs(length(p - ring.xy) - radius);
        let line = (1.0 - smoothstep(0.035, 0.08, off)) * max(1.0 - ring.z / RING_LIFE, 0.0);
        water = mix(water, white, line * ring.w);
    }

    // A foam line lapping just inside the shore.
    let lap = sin(time * 1.8 + p.x * 2.3 + p.y * 1.7) * 0.035;
    let foam = 1.0 - smoothstep(0.07, 0.11, abs(depth - 0.11 - lap));
    return mix(water, white, foam * 0.85);
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(vertex, is_front);
    let base = input.material.base_color;
    let color = floor_color(vertex.world_position.xz, base.rgb, view_bindings::globals.time);
    let level = sun_level(vertex.world_position, input.world_normal, vertex.position.xy);

    var out: FragmentOutput;
    out.color = vec4<f32>(color * mix(ground.shade.rgb, vec3<f32>(1.0), level), 1.0);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
