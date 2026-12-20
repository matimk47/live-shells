// The drop around the arena: the region's night-deep sky far below, two sheets of drifting mist
// lit from within by the region's glow, and stars seen through the gaps. Each layer slides at its
// own rate under the camera, so the void has depth.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings as view_bindings,
};

struct CloudUniform {
    // rgb: deep sky colour, a: elapsed seconds.
    deep: vec4<f32>,
    // rgb: mist colour, a: arena outer radius.
    mist: vec4<f32>,
    // rgb: glow colour, a: how dark the hour is.
    glow: vec4<f32>,
    // xy: the player's position on the ground, zw: arena center.
    at: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> cloud: CloudUniform;

fn hash21(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(bitcast<u32>(i32(p.x)), bitcast<u32>(i32(p.y)));
    var h = (q.x * 0x27d4eb2du) ^ (q.y * 0x165667b1u);
    h = (h ^ (h >> 15u)) * 0x85ebca6bu;
    h = (h ^ (h >> 13u)) * 0xc2b2ae35u;
    return f32((h ^ (h >> 16u)) & 0x00ffffffu) / f32(0x01000000u);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.54;
    let turn = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    for (var i = 0; i < 3; i++) {
        sum += noise(p) * amp;
        p = turn * p * 2.03 + vec2<f32>(11.3, 5.7);
        amp *= 0.5;
    }
    return sum;
}

fn fbm2(p: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    return noise(p) * 0.65 + noise(turn * p * 2.03 + vec2<f32>(11.3, 5.7)) * 0.35;
}

fn stars(p: vec2<f32>, t: f32, share: f32) -> f32 {
    let id = floor(p);
    if hash21(id + 31.0) > share {
        return 0.0;
    }
    let spot = 0.15 + 0.7 * vec2<f32>(hash21(id + 3.0), hash21(id + 9.0));
    let d = distance(fract(p), spot);
    let twinkle = 0.6 + 0.4 * sin(t * (0.7 + 2.0 * hash21(id + 5.0)) + hash21(id) * 40.0);
    return (1.0 - smoothstep(0.02, 0.09, d)) * twinkle + exp(-d * 14.0) * 0.25 * twinkle;
}

@fragment
fn fragment(vertex: VertexOutput) -> @location(0) vec4<f32> {
    let world = vertex.world_position.xz;
    let t = view_bindings::globals.time;
    let player = cloud.at.xy;
    let dark = cloud.glow.a;

    // Farther layers follow the player more closely, so they appear to lie deeper.
    let far = world - player * 0.75;
    let middle = world - player * 0.45;
    let near = world - player * 0.15;

    var color = cloud.deep.rgb * (0.55 + 0.45 * fbm2(far * 0.02));
    let pin = stars(far * 0.75, t, 0.22) * 0.8 + stars(middle * 0.33 + 17.0, t, 0.14);
    color += mix(vec3<f32>(1.0), cloud.glow.rgb, 0.45) * pin * (0.55 + 1.6 * dark);

    // Deep nebula and wisps: two octaves each keeps the soft void look at half the ALU cost.
    let warp = vec2<f32>(noise(far * 0.045 + t * 0.008), noise(far * 0.045 + vec2<f32>(7.0, 3.0) - t * 0.006));
    let deep_cloud = fbm2(far * 0.055 + warp * 2.2 + vec2<f32>(t * 0.01, 0.0));
    color = mix(color, cloud.mist.rgb * 0.55, smoothstep(0.42, 0.72, deep_cloud) * 0.85);
    let heart = smoothstep(0.60, 0.80, deep_cloud);
    color += cloud.glow.rgb * heart * heart * (0.10 + 0.12 * dark);

    // Wisps passing close under the plinth.
    let swirl = noise(near * 0.09 - vec2<f32>(t * 0.03, t * 0.012));
    let wisp = fbm2(middle * 0.11 + swirl * 2.6 + vec2<f32>(t * 0.022, 0.0));
    let veil = smoothstep(0.50, 0.82, wisp);
    color = mix(color, cloud.mist.rgb, veil * 0.62);
    let s = max(veil, 0.0);
    color += cloud.glow.rgb * (s * s * s) * 0.08;

    // A luminous collar where the plinth sinks into the mist.
    let radial = distance(world, cloud.at.zw);
    let collar = 1.0 - smoothstep(cloud.mist.a * 0.55, cloud.mist.a * 1.35, radial);
    color = mix(color, cloud.mist.rgb * 1.15, collar * (0.20 + 0.25 * swirl));

    return vec4<f32>(color, 1.0);
}
