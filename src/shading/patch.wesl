// Animated ground-patch & floor-trap shader:
//   mode 0 = Ice   (crystalline glacial sheen, frost bevel border, diagonal facet glint)
//   mode 1 = Tar   (dark viscous bubbling amber-umber bog with glossy oil swirl)
//   mode 2 = Boost (scrolling turquoise & brass chevron slipstream strip)
//   mode 3 = Spike (recessed bronze pressure grate; warms amber->crimson while Armed/Active)

import bevy_pbr::render::forward_io::VertexOutput;

struct PatchUniform {
    // rgb: primary color, a: opacity
    color: vec4<f32>,
    // rgb: accent color, a: elapsed seconds
    accent: vec4<f32>,
    // x: mode (0..3), y: trap state/progress (0 idle, 0..1 armed, 2 active, -1 cooldown),
    // z: aspect (half.x / half.y), w: phase seed
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> gp: PatchUniform;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let p = uv * 2.0 - 1.0;
    let t = gp.accent.w;
    let mode = i32(round(gp.params.x));
    let state = gp.params.y;
    let aspect = max(gp.params.z, 0.25);
    let seed = gp.params.w;

    // Rounded rectangle mask so every patch blends into stone with a crisp carved rim.
    let q = abs(p) - vec2<f32>(0.88, 0.88);
    let sdf = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - 0.10;
    let mask = 1.0 - smoothstep(-0.02, 0.04, sdf);
    if mask < 0.01 {
        discard;
    }
    let rim = smoothstep(-0.14, -0.02, sdf) * mask;

    var col = gp.color.rgb;
    var alpha = mask * gp.color.a;

    if mode == 0 {
        // Ice: glacial cyan crystalline slab with diagonal specular sweep & crack veins.
        let wp = vec2<f32>(p.x * aspect, p.y) * 2.2 + seed;
        let n1 = vnoise(wp * 1.4);
        let n2 = vnoise(wp * 3.1 - vec2<f32>(2.3, 1.1));
        let crack = smoothstep(0.47, 0.50, abs(n1 - 0.5) * 2.0 + n2 * 0.22);
        let sweep = pow(max(0.0, 1.0 - abs(fract((p.x + p.y) * 0.45 - t * 0.12) - 0.5) * 6.0), 2.0);
        let body = mix(vec3<f32>(0.50, 0.82, 0.94), vec3<f32>(0.86, 0.97, 1.0), n2 * 0.55 + crack * 0.28);
        col = body + vec3<f32>(0.55, 0.82, 1.0) * sweep * 0.45 + vec3<f32>(0.90, 0.98, 1.0) * rim * 0.55;
        alpha = mask * (0.76 + rim * 0.20);
    } else if mode == 1 {
        // Tar: viscous amber-umber bog with slow undulating oil-slick iridescence & bubbles.
        let wp = vec2<f32>(p.x * aspect, p.y) * 1.9 + seed;
        let swirl = vnoise(wp + vec2<f32>(sin(t * 0.35 + wp.y), cos(t * 0.28 + wp.x)) * 0.35);
        let bubbles = smoothstep(0.76, 0.86, vnoise(wp * 3.6 + vec2<f32>(0.0, t * 0.4)));
        let sheen = sin(swirl * 10.0 + t * 0.6) * 0.5 + 0.5;
        let base = mix(vec3<f32>(0.08, 0.06, 0.07), vec3<f32>(0.24, 0.15, 0.11), swirl);
        let oil = mix(vec3<f32>(0.36, 0.22, 0.12), vec3<f32>(0.18, 0.24, 0.28), sheen);
        col = mix(base, oil, 0.38) + vec3<f32>(0.88, 0.62, 0.28) * bubbles * 0.42;
        alpha = mask * (0.86 + rim * 0.10);
    } else if mode == 2 {
        // Boost: scrolling turquoise & brass chevron runway pointing along local -Y (uv -y).
        let lane = fract(uv.y * 4.5 + t * 2.4);
        let chev = abs(p.x) * 0.68;
        let stripe = smoothstep(0.18, 0.05, abs(fract(lane - chev) - 0.5));
        let rail = smoothstep(0.74, 0.88, abs(p.x));
        let bg = vec3<f32>(0.08, 0.28, 0.32);
        let glow = vec3<f32>(0.26, 1.35, 1.25);
        let brass = vec3<f32>(0.95, 0.78, 0.38);
        col = mix(bg, glow, stripe * 0.92) + brass * rail * 0.72;
        alpha = mask * (0.58 + stripe * 0.36 + rail * 0.25);
    } else {
        // Spike trap: recessed bronze grate grid; pulses warm amber -> fiery crimson when Armed/Active.
        let gx = abs(fract(p.x * 2.5 + 0.5) - 0.5);
        let gy = abs(fract(p.y * 2.5 + 0.5) - 0.5);
        let bar = smoothstep(0.12, 0.04, min(gx, gy));
        let hole = 1.0 - smoothstep(0.24, 0.34, length(vec2<f32>(gx, gy)));
        var core = vec3<f32>(0.10, 0.08, 0.09);
        var frame = vec3<f32>(0.42, 0.34, 0.24);
        if state > 1.5 {
            // Active eruption flash!
            core = vec3<f32>(1.9, 0.42, 0.22);
            frame = vec3<f32>(1.4, 0.88, 0.35);
        } else if state > 0.0 {
            // Armed telegraph pulse climbing quickly.
            let pulse = 0.55 + 0.45 * sin(t * (10.0 + state * 18.0));
            core = mix(vec3<f32>(0.55, 0.20, 0.12), vec3<f32>(1.65, 0.45, 0.18), state * pulse);
            frame = mix(frame, vec3<f32>(1.1, 0.52, 0.24), state * 0.75);
        } else if state < -1.5 {
            // Disabled after room clear: dark cooled shutter grate, completely safe.
            core = vec3<f32>(0.06, 0.07, 0.09);
            frame = vec3<f32>(0.18, 0.20, 0.24);
        } else if state < -0.5 {
            // Cooldown muted slate.
            frame = vec3<f32>(0.24, 0.24, 0.28);
        }
        col = mix(vec3<f32>(0.18, 0.15, 0.14), core, hole) + frame * (bar * 0.65 + rim * 0.85);
        alpha = mask * 0.90;
    }

    return vec4<f32>(col, alpha);
}
