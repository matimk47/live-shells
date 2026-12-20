// Domain-warped animated VFX shader replacing flat circle decals and plain portal panes.
// Modes (fx.params.x):
//   0 = Enemy threat rune  (rotating double-chevron reticle + pulsing cardinal spikes)
//   1 = Blast rune         (heat-warped molten amber star + expanding shockwaves)
//   2 = Portal veil        (Hades-style swirling astral vortex curtain)
//   3 = Thermal spiral     (twisted turquoise plasma/steam vortex)
//   4 = Shockwave burst    (warped prismatic expanding ring)

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings as view_bindings,
};

struct FxUniform {
    // rgb: primary HDR colour, a: opacity/intensity multiplier
    color: vec4<f32>,
    // rgb: secondary accent colour, a: elapsed seconds
    accent: vec4<f32>,
    // x: mode (0..4), y: progress (0..1 for transient bursts), z: phase offset, w: warp strength
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> fx: FxUniform;

const TAU: f32 = 6.2831853;

fn hash21(p: vec2<f32>) -> f32 {
    let h = sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453;
    return fract(h);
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

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i++) {
        sum += amp * vnoise(p);
        p = p * 2.03 + vec2<f32>(13.1, 7.7);
        amp *= 0.5;
    }
    return sum;
}

// The point of the flat facet that `p` falls in, so that flowing effects move in cut pieces.
fn facet(p: vec2<f32>) -> vec2<f32> {
    let cell = floor(p);
    var best = 8.0;
    var at = p;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = cell + vec2<f32>(f32(x), f32(y));
            let point = c + 0.15 + 0.7 * vec2<f32>(hash21(c), hash21(c + vec2<f32>(7.3, 2.9)));
            let d = distance(p, point);
            if d < best {
                best = d;
                at = point;
            }
        }
    }
    return at;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let mode = i32(round(fx.params.x));
    let progress = clamp(fx.params.y, 0.0, 1.0);
    let phase = fx.params.z;
    let warp_amt = fx.params.w;
    let t = view_bindings::globals.time + phase;

    // Centered UV in -1..1
    let p = (in.uv - vec2<f32>(0.5)) * 2.0;
    let r = length(p);
    let a = atan2(p.y, p.x);

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    if mode == 0 {
        // ENEMY THREAT SIGIL: sharp rotating geometric reticle + glowing spokes (not a plain circle!)
        let pulse = 0.85 + 0.15 * sin(t * 4.2);
        let wobble = 0.03 * sin(a * 8.0 + t * 3.0) * warp_amt;
        let rw = r + wobble;

        // Broken 4-arc outer runic ring.
        let arc_mask = smoothstep(0.05, 0.25, abs(sin((a + t * 1.15) * 2.0)));
        let outer = (1.0 - smoothstep(0.025, 0.075, abs(rw - 0.86))) * arc_mask;

        // Crisp counter-rotating 8-point inner diamond ring.
        let inner_r = 0.66 + 0.06 * cos((a - t * 1.8) * 4.0);
        let inner = 1.0 - smoothstep(0.015, 0.055, abs(r - inner_r));

        // 4 razor cardinal fang spikes pointing inward.
        let spoke_ang = abs(sin((a + t * 0.55) * 2.0));
        let spikes = smoothstep(0.92, 0.99, spoke_ang) * smoothstep(0.56, 0.72, r) * (1.0 - smoothstep(0.92, 1.0, r));

        // Soft warning floor sheen inside.
        let fill = (1.0 - smoothstep(0.0, 0.92, r)) * 0.16;

        let energy = outer * 1.15 + inner * 0.85 + spikes * 1.35 + fill;
        rgb = mix(fx.color.rgb, fx.accent.rgb, inner * 0.45 + spikes * 0.65) * energy * pulse;
        alpha = clamp(energy * fx.color.a * pulse, 0.0, 0.95);
    } else if mode == 1 {
        // EXPLOSIVE CRYSTAL BLAST RUNE: heat-warped molten amber star + outward shockwave waves.
        let heat = vec2<f32>(sin(p.y * 6.0 - t * 2.4), cos(p.x * 6.0 + t * 2.1)) * 0.045 * warp_amt;
        let pw = p + heat;
        let rw = length(pw);
        let aw = atan2(pw.y, pw.x);

        let star = 0.72 + 0.14 * cos((aw + t * 0.4) * 6.0);
        let rim = 1.0 - smoothstep(0.02, 0.065, abs(rw - star));
        let outer = (1.0 - smoothstep(0.015, 0.045, abs(rw - 0.94))) * smoothstep(0.15, 0.55, sin(aw * 12.0 - t * 2.2));
        let wave_r = fract(t * 0.55);
        let wave = (1.0 - smoothstep(0.0, 0.09, abs(rw - wave_r * 0.94))) * (1.0 - wave_r);
        let glow = pow(max(1.0 - rw, 0.0), 2.8) * 0.32;

        let energy = rim * 1.1 + outer * 0.75 + wave * 0.85 + glow;
        rgb = mix(fx.color.rgb, fx.accent.rgb, wave + glow * 1.5) * energy;
        alpha = clamp(energy * fx.color.a, 0.0, 0.92);
    } else if mode == 2 {
        // EXIT GATE PORTAL VEIL: domain-warped swirling Hades-like astral energy curtain.
        let piece = facet(p * 4.5) / 4.5;
        let q = vec2<f32>(
            fbm(piece * 2.4 + vec2<f32>(t * 0.35, -t * 0.25)),
            fbm(piece * 2.4 + vec2<f32>(-t * 0.28, t * 0.42)),
        );
        let off = length(piece);
        let swirl_angle = atan2(piece.y, piece.x) + (1.0 - off) * 1.8 - t * 0.9;
        let swirl_p = vec2<f32>(cos(swirl_angle), sin(swirl_angle)) * off + (q - 0.5) * 0.65 * warp_amt;
        let n = fbm(swirl_p * 3.1 + vec2<f32>(0.0, -t * 0.65));

        // UV zero is at the crown. Follow the arch down to its spring line,
        // then carry the light straight down the jambs to the sill.
        let frame_dist = max(p.y, length(vec2<f32>(p.x, min(p.y, 0.0))));
        let edge_frame = smoothstep(0.78, 0.97, frame_dist);
        let vignette = 1.0 - smoothstep(0.93, 1.0, frame_dist);
        let bands = floor(smoothstep(0.32, 0.82, n) * 3.0 + 0.5) / 3.0;
        let energy = (0.35 + bands * 1.15 + edge_frame * 0.95) * vignette;
        rgb = mix(fx.color.rgb, fx.accent.rgb, bands * 0.65 + edge_frame * 0.5) * energy;
        alpha = clamp(energy * fx.color.a, 0.0, 0.94);
    } else if mode == 3 {
        // THERMAL VENT SPIRAL: twisted UV plasma/steam vortex.
        let piece = facet(p * 6.0) / 6.0;
        let off = length(piece);
        let twist = atan2(piece.y, piece.x) + off * 4.5 - t * 2.8;
        let spiral = step(0.5, 0.5 + 0.5 * sin(twist * 3.0));
        let n = fbm(vec2<f32>(cos(twist), sin(twist)) * off * 3.2 - vec2<f32>(0.0, t * 1.4));
        let core = pow(max(1.0 - r * 1.05, 0.0), 1.8);
        let ring = 1.0 - smoothstep(0.02, 0.09, abs(r - 0.72 - 0.04 * sin(a * 4.0 + t * 3.0)));
        let energy = (spiral * n * 1.15 + core * 0.9 + ring * 0.85) * (1.0 - smoothstep(0.78, 1.0, r));
        rgb = mix(fx.color.rgb, fx.accent.rgb, core * 0.6 + spiral * 0.35) * energy;
        alpha = clamp(energy * fx.color.a, 0.0, 0.95);
    } else {
        // SHOCKWAVE BURST: warped prismatic expanding shock ring with jagged energy filaments.
        let dist_t = mix(0.18, 0.92, progress);
        let fade = (1.0 - progress) * (1.0 - progress);
        let disp = (fbm(vec2<f32>(cos(a), sin(a)) * 2.5 + vec2<f32>(t * 1.8, progress * 3.0)) - 0.5) * 0.18 * warp_amt;
        let rw = r + disp;
        let width = mix(0.16, 0.04, progress);
        let main_ring = 1.0 - smoothstep(0.0, width, abs(rw - dist_t));
        let echo_ring = (1.0 - smoothstep(0.0, width * 0.65, abs(rw - dist_t * 0.72))) * 0.65;
        let rays = pow(max(0.5 + 0.5 * sin(a * 14.0 + t * 6.0), 0.0), 6.0) * main_ring * 0.8;
        let energy = (main_ring + echo_ring + rays) * fade;
        rgb = mix(fx.color.rgb, fx.accent.rgb, echo_ring + rays) * energy * 1.45;
        alpha = clamp(energy * fx.color.a, 0.0, 1.0);
    }

    return vec4<f32>(rgb, alpha);
}
