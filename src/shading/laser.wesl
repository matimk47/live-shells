// Layered volumetric 3D beam shader inspired by stylized action-RPG ("gacha") orbital lasers.
// Modes (ls.params.x):
//   0 = Plasma sheath   (Fresnel volumetric outer cylinder with fast axial energy streaks)
//   1 = Helical ribbons (counter-rotating double-spiral energy bands racing down the beam)
//   2 = Muzzle sigil    (spinning geometric octagonal/star charge aperture ring)
//   3 = Telegraph lane  (translucent volumetric aim cylinder with forward scrolling chevrons)
//   4 = Impact burst    (cross-flare plasma star + concentric impact shockwave rings)

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings as view_bindings,
};

struct LaserUniform {
    // rgb: primary HDR glow color, a: opacity/intensity multiplier
    color: vec4<f32>,
    // rgb: secondary/core HDR accent color, a: elapsed seconds
    accent: vec4<f32>,
    // x: mode (0..4), y: beam length in meters, z: intensity/hot pulse, w: phase seed
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ls: LaserUniform;

const TAU: f32 = 6.2831853;

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let mode = i32(round(ls.params.x));
    let beam_len = max(ls.params.y, 0.5);
    let pulse = max(ls.params.z, 0.1);
    let t = view_bindings::globals.time + ls.params.w;

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    if mode == 0 {
        // VOLUMETRIC PLASMA SHEATH on an open-ended cylinder oriented along +Y (muzzle -> impact).
        let n = normalize(in.world_normal);
        let v = normalize(view_bindings::view.world_position.xyz - in.world_position.xyz);
        let ndotv = abs(dot(n, v));

        // Bright tubular center core + sharp glowing silhouette rim for unmistakable 3D volume.
        let core_body = pow(ndotv, 1.5);
        let rim = pow(1.0 - ndotv, 2.2) * 0.9;

        // Flow from muzzle (uv.y = 1) toward impact (uv.y = 0) at uniform meters/second.
        let along = (1.0 - in.uv.y) * beam_len;
        let streak_a = vnoise(vec2<f32>(in.uv.x * 14.0, along * 0.85 - t * 14.0));
        let streak_b = vnoise(vec2<f32>(in.uv.x * 26.0 + 3.1, along * 1.45 - t * 22.0));
        let surge = 0.55 + 0.45 * sin(along * 1.6 - t * 20.0 + streak_a * 2.5);
        let plasma = smoothstep(0.22, 0.85, streak_a * 0.65 + streak_b * 0.45);

        // Soft end-flare brightening near both muzzle and impact point.
        let end_fade = smoothstep(0.0, 0.035, in.uv.y) * smoothstep(0.0, 0.035, 1.0 - in.uv.y);
        let flare_ends = (1.0 - smoothstep(0.0, 0.14, 1.0 - in.uv.y)) * 0.6
            + (1.0 - smoothstep(0.0, 0.12, in.uv.y)) * 0.5;

        let energy = (core_body * (0.75 + plasma * 0.9) + rim * 0.72 + flare_ends) * surge * pulse * end_fade;
        rgb = mix(ls.color.rgb, ls.accent.rgb, clamp(core_body * 0.7 + flare_ends * 0.6, 0.0, 1.0)) * energy;
        alpha = clamp(energy * ls.color.a, 0.0, 1.0);
    } else if mode == 1 {
        // COUNTER-ROTATING HELICAL ENERGY RIBBONS spiraling rapidly down the beam.
        let n = normalize(in.world_normal);
        let v = normalize(view_bindings::view.world_position.xyz - in.world_position.xyz);
        let ndotv = abs(dot(n, v));

        let along = (1.0 - in.uv.y) * beam_len;
        let angle = in.uv.x * TAU;

        // Primary double helix racing forward.
        let h1 = 0.5 + 0.5 * sin(angle * 2.0 - along * 1.25 + t * 17.0);
        let band1 = smoothstep(0.76, 0.97, h1);

        // Finer counter-rotating secondary helix.
        let h2 = 0.5 + 0.5 * sin(angle * 3.0 + along * 1.75 - t * 23.0);
        let band2 = smoothstep(0.84, 0.99, h2);

        // Occasional traveling shock rings hugging the cylinder.
        let ring_wave = pow(max(0.5 + 0.5 * sin(along * 0.9 - t * 15.0), 0.0), 16.0);

        let end_fade = smoothstep(0.0, 0.04, in.uv.y) * smoothstep(0.0, 0.04, 1.0 - in.uv.y);
        let fresnel_boost = 0.45 + 0.85 * pow(1.0 - ndotv, 1.2);
        let energy = (band1 * 1.25 + band2 * 0.85 + ring_wave * 1.35) * fresnel_boost * pulse * end_fade;
        rgb = mix(ls.color.rgb, ls.accent.rgb, clamp(band2 * 0.8 + ring_wave, 0.0, 1.0)) * energy;
        alpha = clamp(energy * ls.color.a, 0.0, 1.0);
    } else if mode == 2 {
        // SPINNING MAGIC APERTURE SIGIL (muzzle charge ring / firing iris).
        let p = (in.uv - vec2<f32>(0.5)) * 2.0;
        let r = length(p);
        let a = atan2(p.y, p.x);

        // Outer dashed octagonal rune ring.
        let seg_mask = smoothstep(0.0, 0.25, abs(sin((a + t * 2.4) * 4.0)));
        let outer = (1.0 - smoothstep(0.025, 0.08, abs(r - 0.84))) * seg_mask;

        // Counter-rotating sharp 8-point star iris.
        let star_r = 0.52 + 0.14 * cos((a - t * 3.8) * 4.0);
        let star = 1.0 - smoothstep(0.02, 0.075, abs(r - star_r));

        // 4 cardinal flare spikes.
        let cross_s = pow(max(abs(cos((a + t * 1.5) * 2.0)), 0.0), 18.0) * (1.0 - smoothstep(0.18, 0.98, r));

        // Blazing iris center.
        let core = pow(max(1.0 - r * 2.1, 0.0), 2.2) * 1.35;

        let mask = 1.0 - smoothstep(0.92, 1.0, r);
        let energy = (outer * 1.05 + star * 1.15 + cross_s * 1.2 + core) * pulse * mask;
        rgb = mix(ls.color.rgb, ls.accent.rgb, clamp(star * 0.45 + core * 0.85 + cross_s * 0.5, 0.0, 1.0)) * energy;
        alpha = clamp(energy * ls.color.a, 0.0, 1.0);
    } else if mode == 3 {
        // TELEGRAPH VOLUMETRIC LANE: scrolling chevron bands + crisp outer warning rails.
        let n = normalize(in.world_normal);
        let v = normalize(view_bindings::view.world_position.xyz - in.world_position.xyz);
        let ndotv = abs(dot(n, v));

        let along = (1.0 - in.uv.y) * beam_len;
        let chevron = sin((along * 2.2 - t * 12.0) + abs(in.uv.x - 0.5) * 8.0);
        let dashes = smoothstep(0.55, 0.95, chevron);
        let rim = pow(1.0 - ndotv, 1.6);
        let center_line = pow(ndotv, 5.0) * 0.65;

        let end_fade = smoothstep(0.0, 0.04, in.uv.y) * smoothstep(0.0, 0.04, 1.0 - in.uv.y);
        let energy = (rim * 0.85 + dashes * 0.55 + center_line) * pulse * end_fade;
        rgb = mix(ls.color.rgb, ls.accent.rgb, center_line + dashes * 0.35) * energy;
        alpha = clamp(energy * ls.color.a, 0.0, 0.92);
    } else {
        // IMPACT FLARE / SCORCH STAR: cross-flare rays + pulsing concentric plasma rings.
        let p = (in.uv - vec2<f32>(0.5)) * 2.0;
        let r = length(p);
        let a = atan2(p.y, p.x);

        let glow = pow(max(1.0 - r, 0.0), 2.4) * 1.25;
        let rays = pow(max(abs(cos((a - t * 2.6) * 2.0)), 0.0), 14.0) * pow(max(1.0 - r, 0.0), 1.3) * 1.3;
        let wave_r = fract(t * 2.2);
        let wave = (1.0 - smoothstep(0.0, 0.11, abs(r - wave_r * 0.95))) * (1.0 - wave_r);
        let static_ring = 1.0 - smoothstep(0.02, 0.08, abs(r - 0.58 - 0.04 * sin(a * 6.0 + t * 5.0)));

        let mask = 1.0 - smoothstep(0.92, 1.0, r);
        let energy = (glow + rays + wave * 1.15 + static_ring * 0.7) * pulse * mask;
        rgb = mix(ls.color.rgb, ls.accent.rgb, clamp(glow * 0.75 + rays * 0.65, 0.0, 1.0)) * energy;
        alpha = clamp(energy * ls.color.a, 0.0, 1.0);
    }

    return vec4<f32>(rgb, alpha);
}
