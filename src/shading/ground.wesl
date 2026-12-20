// The courtyard floor: samples the room's baked static albedo+occlusion and normal textures
// (produced once per room by `ground_bake.wesl`), then layers only the moving parts — drifting
// cloud shadows, animated compass runes, and faceted water pools with ripple rings.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Ground {
    shade: vec4<f32>,
    marks: vec4<f32>,
    water: vec4<f32>,
    trim: vec4<f32>,
    moss: vec4<f32>,
    glow: vec4<f32>,
    counts: vec4<f32>,
    // xy: baked floor min xz, zw: inverse size xz
    bake_bounds: vec4<f32>,
    ponds: array<vec4<f32>, 4>,
    rings: array<vec4<f32>, 16>,
    edges: array<vec4<f32>, 64>,
    posts: array<vec4<f32>, 16>,
    designs: array<vec4<f32>, 64>,
    cuts: array<vec4<f32>, 64>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var floor_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var floor_albedo_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var floor_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var floor_normal_sampler: sampler;

const RING_LIFE: f32 = 0.9;
const TAU: f32 = 6.2831853;

fn hash22(cell: vec2<f32>) -> vec2<f32> {
    var x = bitcast<u32>(i32(cell.x));
    var y = bitcast<u32>(i32(cell.y));
    var h1 = (x * 0x27d4eb2du) ^ (y * 0x165667b1u);
    var h2 = (x * 0x85ebca6bu) ^ (y * 0xc2b2ae35u);
    h1 = (h1 ^ (h1 >> 15u)) * 0x2c1b3c6du;
    h2 = (h2 ^ (h2 >> 15u)) * 0x297a2d39u;
    h1 = h1 ^ (h1 >> 12u);
    h2 = h2 ^ (h2 >> 12u);
    return vec2<f32>(f32(h1 & 0x00ffffffu), f32(h2 & 0x00ffffffu)) / f32(0x01000000u);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash22(cell).x;
    let b = hash22(cell + vec2<f32>(1.0, 0.0)).x;
    let c = hash22(cell + vec2<f32>(0.0, 1.0)).x;
    let d = hash22(cell + vec2<f32>(1.0, 1.0)).x;
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn fbm2(p: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    var q = p;
    var sum = noise(q) * 0.65;
    q = turn * q * 2.07 + vec2<f32>(11.3, 5.7);
    return sum + noise(q) * 0.35;
}

fn segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h);
}

struct Cell {
    id: vec2<f32>,
    point: vec2<f32>,
}

fn facets(p: vec2<f32>, time: f32) -> Cell {
    let cell = floor(p);
    let f = fract(p);
    var first2 = 64.0;
    var id = cell;
    var point = p;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2<f32>(f32(x), f32(y));
            var at = hash22(cell + offset);
            at = 0.5 + 0.36 * sin(at * TAU + time);
            let v = offset + at - f;
            let d2 = dot(v, v);
            if d2 < first2 {
                first2 = d2;
                id = cell + offset;
                point = cell + offset + at;
            }
        }
    }
    return Cell(id, point);
}

fn line_mask(d: f32, half_width: f32) -> f32 {
    let aa = max(fwidth(d), 0.012);
    return 1.0 - smoothstep(half_width, half_width + aa, d);
}

fn rune_emit(p: vec2<f32>, time: f32, occlusion: f32) -> vec3<f32> {
    let r2 = dot(p, p);
    if r2 > 6.8 * 6.8 || r2 < 4.7 * 4.7 {
        return vec3<f32>(0.0);
    }
    let r = sqrt(r2);
    let ang = atan2(p.y, p.x);
    let turn = ang / TAU * 24.0;
    let sector = floor(turn);
    let u = (fract(turn) - 0.5) * r * (TAU / 24.0);
    let v = r - 5.35;
    var rune_d = 10.0;
    let bits = hash22(vec2<f32>(sector, 91.0));
    if abs(v) < 0.45 && abs(u) < 0.45 {
        if bits.x > 0.25 {
            rune_d = min(rune_d, segment_distance(vec2<f32>(u, v), vec2<f32>(-0.22, -0.3), vec2<f32>(-0.22, 0.3)));
        }
        if bits.y > 0.4 {
            rune_d = min(rune_d, segment_distance(vec2<f32>(u, v), vec2<f32>(-0.22, 0.3), vec2<f32>(0.22, 0.0)));
        }
        if fract(bits.x * 7.0) > 0.45 {
            rune_d = min(rune_d, segment_distance(vec2<f32>(u, v), vec2<f32>(0.22, -0.3), vec2<f32>(0.22, 0.3)));
        }
        if fract(bits.y * 9.0) > 0.5 {
            rune_d = min(rune_d, segment_distance(vec2<f32>(u, v), vec2<f32>(-0.22, -0.3), vec2<f32>(0.22, -0.3)));
        }
        rune_d = min(rune_d, segment_distance(vec2<f32>(u, v), vec2<f32>(-0.05, -0.05), vec2<f32>(0.1, 0.12)));
    }
    let chase = 0.55 + 0.45 * sin(time * 0.9 - sector * 0.26 * 2.0);
    let rune = line_mask(rune_d, 0.035);
    let halo = exp(-max(rune_d, 0.0) * 9.0) * 0.16 * smoothstep(0.45, 0.12, rune_d);
    let emit = ground.glow.rgb * ground.glow.a * chase * (rune * 0.9 + halo)
        + ground.glow.rgb * ground.glow.a * 0.25 * line_mask(abs(r - 6.0), 0.03);
    return emit * (1.0 - occlusion * 0.7);
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(vertex, is_front);
    let p = vertex.world_position.xz;
    let time = view_bindings::globals.time;
    let uv = clamp((p - ground.bake_bounds.xy) * ground.bake_bounds.zw, vec2<f32>(0.0), vec2<f32>(1.0));
    let baked = textureSample(floor_albedo, floor_albedo_sampler, uv);
    let norm_rg = textureSample(floor_normal, floor_normal_sampler, uv).rg * 2.0 - 1.0;

    var color = baked.rgb;
    var normal = normalize(vec3<f32>(norm_rg.x, 1.0, norm_rg.y));
    var roughness = 0.92;
    var emit = vec3<f32>(0.0);

    if ground.counts.w < 0.5 {
        emit = rune_emit(p, time, baked.a);
    }

    let pond_count = i32(ground.marks.z);
    if pond_count > 0 {
        var shore = 100.0;
        for (var i = 0; i < pond_count; i++) {
            let pond = ground.ponds[i];
            let d = length(p - pond.xy) - pond.z;
            if d < 0.6 {
                let wobble = (noise(p * 0.65 + vec2<f32>(1.7, 3.1)) - 0.5) * 0.42
                    + (noise(p * 0.30 + vec2<f32>(5.2, 8.9)) - 0.5) * 0.36;
                shore = min(shore, d + wobble);
            }
        }
        if shore <= 0.0 {
            let aa = max(fwidth(p.x), fwidth(p.y));
            let wave = facets(p * 1.35, time * 0.8);
            let at = wave.point / 1.35;
            var depth = 100.0;
            for (var i = 0; i < pond_count; i++) {
                let pond = ground.ponds[i];
                depth = min(depth, length(at - pond.xy) - pond.z);
            }
            depth = -depth;
            let roll = hash22(wave.id);
            var water = ground.water.rgb * 1.1;
            if depth > 0.55 {
                water = ground.water.rgb * 0.62;
            }
            if depth > 1.3 {
                water = ground.water.rgb * ground.shade.rgb * 1.2 + ground.water.rgb * 0.1;
            }
            water *= 0.88 + roll.x * 0.24;

            for (var i = 0; i < i32(ground.marks.w); i++) {
                let ring = ground.rings[i];
                let age = ring.z;
                let radius = 0.22 + age * 2.1;
                let off = abs(length(p - ring.xy) - radius);
                let fade = max(1.0 - age / RING_LIFE, 0.0);
                let line = (1.0 - smoothstep(0.05, 0.05 + aa, off)) * fade;
                water = mix(water, vec3<f32>(0.9, 0.97, 1.0), line * ring.w);
            }

            let lap = sin(time * 1.7 + p.x * 2.0 + p.y * 1.5) * 0.03;
            let foam = 1.0 - smoothstep(0.13 + lap, 0.13 + lap + aa, -shore);
            water = mix(water, vec3<f32>(0.82, 0.94, 0.94), foam);

            let tip = vec2<f32>(sin(time * 1.3 + roll.x * TAU), cos(time * 1.1 + roll.y * TAU)) * 0.16;
            color = water;
            normal = normalize(vec3<f32>(tip.x * (1.0 - foam), 1.0, tip.y * (1.0 - foam)));
            roughness = 0.45;
            let flash = pow(max(0.0, sin(time * 0.9 + roll.y * 40.0)), 30.0) * step(0.72, roll.x);
            emit = (ground.water.rgb * (0.08 * ground.glow.a) + vec3<f32>(0.5, 0.75, 0.8) * flash * (1.0 - foam))
                * (1.0 - baked.a * 0.7);
        }
    }

    // Clouds drifting over the court.
    let cloud = smoothstep(0.50, 0.70, fbm2(p * 0.05 + time * vec2<f32>(0.035, 0.018)));
    color *= 1.0 - cloud * 0.24;

    input.material.base_color = vec4<f32>(color, 1.0);
    input.material.perceptual_roughness = roughness;
    input.material.metallic = 0.0;
    input.N = normal;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    out.color = vec4<f32>(out.color.rgb + emit, out.color.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
