// Architectural PBR courtyard floor: carved travertine flagstones with subtle brass inlay
// lines, wind-drifted sand patches, fine stone cracks and reflective shallow water basins.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Ground {
    // rgb: cool slate tint used in recessed seams and deep basins.
    shade: vec4<f32>,
    // Ripple strength, crack strength, number of ponds, number of rings.
    marks: vec4<f32>,
    water: vec4<f32>,
    // Warm brushed brass inlay colour.
    trim: vec4<f32>,
    // Centre x and z, radius.
    ponds: array<vec4<f32>, 4>,
    // Centre x and z, age in seconds, strength.
    rings: array<vec4<f32>, 16>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;

const RING_LIFE: f32 = 0.9;
const TAU: f32 = 6.2831853;

// Integer bit-mix hash: uniform across GPUs and free of sine-precision artefacts.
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

fn grad2(cell: vec2<f32>) -> vec2<f32> {
    let angle = hash22(cell).x * TAU;
    return vec2<f32>(cos(angle), sin(angle));
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(grad2(cell), f);
    let b = dot(grad2(cell + vec2<f32>(1.0, 0.0)), f - vec2<f32>(1.0, 0.0));
    let c = dot(grad2(cell + vec2<f32>(0.0, 1.0)), f - vec2<f32>(0.0, 1.0));
    let d = dot(grad2(cell + vec2<f32>(1.0, 1.0)), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y) * 0.72 + 0.5;
}

fn cell_edge(p: vec2<f32>, time: f32) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    var first = 8.0;
    var second = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2<f32>(f32(x), f32(y));
            var point = hash22(cell + offset);
            point = 0.5 + 0.36 * sin(point * TAU + time);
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

fn water_caustic(p: vec2<f32>, time: f32) -> f32 {
    let warp = vec2<f32>(
        noise(p * 0.85 + vec2<f32>(time * 0.14, 0.0)) - 0.5,
        noise(p * 0.85 + vec2<f32>(7.3, -time * 0.11)) - 0.5,
    ) * 0.52;
    let q = p + warp;
    let near = cell_edge(q * 0.92 + vec2<f32>(time * 0.09, time * 0.06), time * 0.7);
    let far = cell_edge(q * 1.42 - vec2<f32>(time * 0.07, time * 0.05), time * 0.5);
    let primary = pow(1.0 - smoothstep(0.0, 0.28, near), 1.5);
    let secondary = pow(1.0 - smoothstep(0.0, 0.22, far), 1.7) * 0.45;
    return clamp(max(primary, secondary), 0.0, 1.0);
}

struct SurfaceSample {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
}

fn courtyard_stone(p: vec2<f32>, base: vec3<f32>) -> SurfaceSample {
    // Large architectural ashlar slabs (4m x 4m grid) with staggered value shifts.
    let tile_size = 4.0;
    let tile_uv = p / tile_size;
    let tile_id = floor(tile_uv);
    let tile_f = fract(tile_uv);
    let tile_rand = hash22(tile_id).x;

    // Fine stone grain so close and far views feel tactile instead of flat.
    let micro = noise(p * 3.8) * 0.55 + noise(p * 1.15 + 4.3) * 0.45;
    var color = base * (0.94 + tile_rand * 0.09 + (micro - 0.5) * 0.07);
    var roughness = 0.84 + (micro - 0.5) * 0.14 + (tile_rand - 0.5) * 0.06;
    var metallic = 0.0;

    // Thin carved mortar seams between slabs.
    let seam_d = min(min(tile_f.x, 1.0 - tile_f.x), min(tile_f.y, 1.0 - tile_f.y)) * tile_size;
    let seam_aa = max(fwidth(seam_d), 0.025);
    let seam = 1.0 - smoothstep(0.015, 0.015 + seam_aa + 0.03, seam_d);
    color = mix(color, color * ground.shade.rgb * 0.88, seam * 0.65);
    roughness = mix(roughness, 0.96, seam);

    // Subtle Fez / Viewfinder sacred-geometry compass medallion & courtyard inlay lines.
    let r = length(p);
    let ang = atan2(p.y, p.x);
    let ring_d = min(min(abs(r - 2.3), abs(r - 5.6)), min(abs(r - 6.05), abs(r - 10.6)));
    let axis_d = min(abs(p.x), abs(p.y));
    let diag_d = min(abs(p.x - p.y), abs(p.x + p.y)) * 0.70710678;
    let axis_mask = step(2.3, r) * step(r, 11.6);
    let diag_mask = step(2.3, r) * step(r, 5.6);
    let tick_d = abs(fract((ang / TAU) * 16.0 + 0.5) - 0.5) * r * (TAU / 16.0);
    let tick_mask = step(5.6, r) * step(r, 6.05);
    let center_diamond = abs(p.x) + abs(p.y);
    let diamond_ring = abs(center_diamond - 1.15);
    var inlay_d = min(ring_d, diamond_ring);
    inlay_d = min(inlay_d, mix(10.0, axis_d, axis_mask));
    inlay_d = min(inlay_d, mix(10.0, diag_d, diag_mask));
    inlay_d = min(inlay_d, mix(10.0, tick_d, tick_mask));
    let inlay_aa = max(fwidth(inlay_d), 0.02);
    let brass = (1.0 - smoothstep(0.036, 0.036 + inlay_aa, inlay_d)) * 0.78;
    // Recessed slate diamond inset right at the courtyard center.
    let inset_aa = max(fwidth(center_diamond), 0.02);
    let inset = 1.0 - smoothstep(0.95, 0.95 + inset_aa, center_diamond);
    color = mix(color, color * ground.shade.rgb * 1.12, inset * 0.42);
    color = mix(color, ground.trim.rgb, brass);
    roughness = mix(roughness, 0.28, brass);
    metallic = mix(metallic, 0.88, brass);

    // Subtle tile corner bevel ticks on the 4m slab intersections for architectural craft.
    let corner_dist = length((tile_f - round(tile_f)) * tile_size);
    let stud_aa = max(fwidth(corner_dist), 0.015);
    let corner_stud = (1.0 - smoothstep(0.09, 0.09 + stud_aa, corner_dist)) * 0.48;
    color = mix(color, ground.trim.rgb, corner_stud);
    roughness = mix(roughness, 0.35, corner_stud);
    metallic = mix(metallic, 0.75, corner_stud);

    // Wind-drifted sand washing lightly across parts of the stone court.
    let wind = vec2<f32>(0.62, 0.78);
    let phase = dot(p, wind) * 1.45 + noise(p * 0.30) * 2.2 + noise(p * 0.92) * 0.28;
    let s = fract(phase);
    let crest = smoothstep(0.0, 0.08, s) * (1.0 - smoothstep(0.11, 0.22, s));
    let lee = smoothstep(0.19, 0.26, s) * (1.0 - smoothstep(0.32, 0.44, s));
    let patch_mask = smoothstep(0.42, 0.72, noise(p * 0.16 + 11.0));
    color *= 1.0 + (crest * 0.09 - lee * 0.08) * patch_mask * ground.marks.x;
    roughness = mix(roughness, 0.96, patch_mask * 0.45 * ground.marks.x);

    // Subtle hairline weathering cracks in the travertine.
    let crack_warp = vec2<f32>(noise(p * 1.35 + 2.1), noise(p * 1.35 + 9.7)) - 0.5;
    let edge = cell_edge(p * 0.55 + crack_warp * 0.2, 0.0);
    let crack_aa = max(fwidth(edge) * 1.2, 0.018);
    let crack = (1.0 - smoothstep(0.008, 0.008 + crack_aa + 0.018, edge))
        * smoothstep(0.48, 0.72, noise(p * 0.14 + 31.0));
    color *= 1.0 - crack * ground.marks.y * (1.0 - patch_mask) * 0.42;

    return SurfaceSample(color, clamp(roughness, 0.12, 0.98), metallic);
}

fn evaluate_floor(p: vec2<f32>, base: vec3<f32>, time: f32) -> SurfaceSample {
    let stone = courtyard_stone(p, base);

    var shore = 100.0;
    for (var i = 0; i < i32(ground.marks.z); i++) {
        let pond = ground.ponds[i];
        let wobble = (noise(p * 0.65 + vec2<f32>(1.7, 3.1)) - 0.5) * 0.38
            + (noise(p * 0.30 + vec2<f32>(5.2, 8.9)) - 0.5) * 0.34;
        shore = min(shore, length(p - pond.xy) - pond.z + wobble);
    }
    if shore > 0.42 {
        return stone;
    }
    // Crisp recessed stone basin curb right around each pool.
    if shore > 0.0 {
        let curb = 1.0 - smoothstep(0.02, 0.28, shore);
        let wet_color = mix(stone.color, stone.color * ground.shade.rgb * 0.78, curb * 0.72);
        return SurfaceSample(wet_color, mix(stone.roughness, 0.42, curb * 0.7), stone.metallic);
    }

    let white = vec3<f32>(0.96, 0.98, 1.0);
    let depth = -shore;
    var water = mix(ground.water.rgb, white, 0.14);
    water = mix(water, ground.water.rgb * 0.85, smoothstep(0.28, 0.65, depth));
    water = mix(water, ground.water.rgb * ground.shade.rgb * 0.78, smoothstep(0.95, 1.55, depth));

    let caustic = water_caustic(p, time);
    water = mix(water, white, caustic * 0.22 * smoothstep(0.06, 0.35, depth));

    for (var i = 0; i < i32(ground.marks.w); i++) {
        let ring = ground.rings[i];
        let age = ring.z;
        let radius = 0.22 + age * 2.1;
        let off = abs(length(p - ring.xy) - radius);
        let fade = max(1.0 - age / RING_LIFE, 0.0);
        let line = (1.0 - smoothstep(0.025, 0.085, off)) * fade * fade;
        water = mix(water, white, line * ring.w);
    }

    let lap = sin(time * 1.7 + p.x * 2.0 + p.y * 1.5) * 0.022;
    let foam_d = abs(depth - 0.09 - lap);
    let aa = max(fwidth(foam_d) * 1.2, 0.02);
    let foam = 1.0 - smoothstep(0.025, 0.025 + aa + 0.025, foam_d);
    water = mix(water, white, foam * 0.65);

    return SurfaceSample(water, mix(0.08, 0.45, foam), 0.12);
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(vertex, is_front);
    let sample = evaluate_floor(
        vertex.world_position.xz,
        input.material.base_color.rgb,
        view_bindings::globals.time,
    );
    input.material.base_color = vec4<f32>(sample.color, 1.0);
    input.material.perceptual_roughness = sample.roughness;
    input.material.metallic = sample.metallic;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
