// Cinematic post-processing pass after tonemapping:
// true screen-space optical shockwave & gravity-well warping with subtle chromatic refraction,
// gentle micro-sharpening, filmic S-curve contrast, cool-shadow / warm-highlight split toning,
// selective vibrance, warm sun-wash, slate-tinted vignette and subtle steady film grain.
// 8-bit mode drops the grain and rounds what is left to a few dithered shades and tints.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Post {
    // x: elapsed seconds, y: grain strength, z: vignette strength, w: grade.
    params: vec4<f32>,
    // Up to 6 active screen-space warps: xy = UV centre, z = UV radius, w = signed strength
    // (positive = expanding shockwave ripple, negative = inward gravitational vortex lens).
    warps: array<vec4<f32>, 6>,
    // x: 1 in 8-bit mode.
    retro: vec4<f32>,
}

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var texture_sampler: sampler;
@group(0) @binding(2) var<uniform> post: Post;

fn grain_hash(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(p);
    var h = (q.x * 0x27d4eb2du) ^ (q.y * 0x165667b1u);
    h = (h ^ (h >> 15u)) * 0x85ebca6bu;
    h = (h ^ (h >> 13u)) * 0xc2b2ae35u;
    return f32((h ^ (h >> 16u)) & 0x00ffffffu) / f32(0x01000000u) - 0.5;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// 4x4 ordered dither, as thresholds strictly between 0 and 1.
fn bayer(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(p) % vec2<u32>(4u);
    let x = q.x ^ q.y;
    let index = ((x & 1u) << 3u) | ((q.y & 1u) << 2u) | (x & 2u) | ((q.y & 2u) >> 1u);
    return (f32(index) + 0.5) / 16.0;
}

// Few shades and few tints, taken apart. Rounding red, green and blue on their own turns muted
// stone from pink to khaki when just one of them steps, so only the shade is dithered here and
// the tint is rounded whole. Steps are taken in (near enough) display space, not linear light.
fn palette_8bit(color: vec3<f32>, p: vec2<f32>) -> vec3<f32> {
    let shades = 10.0;
    let tints = 11.0;
    let shown = pow(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    let light = luma(shown);
    let nudge = (bayer(p) - 0.5) * 0.35;
    let shade = floor(light * shades + 0.5 + nudge) / shades;
    let red = floor((shown.r - light) * tints + 0.5) / tints;
    let blue = floor((shown.b - light) * tints + 0.5) / tints;
    // Green makes up whatever keeps the shade as it was.
    let green = -(red * 0.2126 + blue * 0.0722) / 0.7152;
    let level = clamp(shade + vec3<f32>(red, green, blue), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(level, vec3<f32>(2.2));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(screen_texture));
    let texel = 1.0 / max(dims, vec2<f32>(1.0));
    let aspect = dims.x / max(dims.y, 1.0);

    // Accumulate optical UV distortion + prismatic refraction split from active warps.
    var offset = vec2<f32>(0.0);
    var chroma_push = vec2<f32>(0.0);
    for (var i = 0; i < 6; i++) {
        let w = post.warps[i];
        let strength = w.w;
        let radius = w.z;
        if abs(strength) > 0.0001 && radius > 0.001 {
            var delta = in.uv - w.xy;
            delta.x *= aspect;
            let d = length(delta);
            if d < radius && d > 0.0005 {
                let dir = delta / d;
                let norm_d = d / radius;
                var push = 0.0;
                if strength > 0.0 {
                    // Expanding shockwave ring ripple peaking near the outer wave crest.
                    let wave = sin(norm_d * 9.424778) * (1.0 - norm_d) * smoothstep(0.0, 0.25, norm_d);
                    push = wave * strength;
                } else {
                    // Smooth gravitational vortex lens pulling inward with gentle swirl.
                    let pull = (1.0 - norm_d) * (1.0 - norm_d);
                    let swirl = vec2<f32>(-dir.y, dir.x) * pull * (-strength) * 0.55;
                    offset += vec2<f32>(swirl.x / aspect, swirl.y);
                    push = -pull * (-strength);
                }
                let uv_dir = vec2<f32>(dir.x / aspect, dir.y);
                offset += uv_dir * push;
                chroma_push += uv_dir * abs(push) * 0.52;
            }
        }
    }

    let base_uv = clamp(in.uv + offset, vec2<f32>(0.001), vec2<f32>(0.999));
    let sampled_g = textureSample(screen_texture, texture_sampler, base_uv);
    let chroma_len = length(chroma_push);
    var color = sampled_g.rgb;
    if chroma_len > 0.0002 {
        let r = textureSample(screen_texture, texture_sampler, clamp(base_uv + chroma_push, vec2<f32>(0.001), vec2<f32>(0.999))).r;
        let b = textureSample(screen_texture, texture_sampler, clamp(base_uv - chroma_push, vec2<f32>(0.001), vec2<f32>(0.999))).b;
        color = vec3<f32>(r, sampled_g.g, b);
    }

    // Gentle 2-tap diagonal unsharp mask keeps bevels, brass inlays and opal edges crisp.
    let a = textureSample(screen_texture, texture_sampler, clamp(base_uv + texel, vec2<f32>(0.001), vec2<f32>(0.999))).rgb;
    let b = textureSample(screen_texture, texture_sampler, clamp(base_uv - texel, vec2<f32>(0.001), vec2<f32>(0.999))).rgb;
    let avg = (a + b) * 0.5;
    color = max(color + (color - avg) * 0.16, vec3<f32>(0.0));

    let grade = post.params.w;

    // Crisp filmic S-curve contrast (deepens shadow pools while keeping sunlit stone crisp).
    let curved = mix(color, smoothstep(vec3<f32>(-0.02), vec3<f32>(0.98), color), 0.32 * grade);
    color = max(curved, vec3<f32>(0.0));

    // Split toning: velvety cool violet-slate shadows, warm sunlit highlights.
    let lum = clamp(luma(color), 0.0, 1.0);
    let shadow_mask = (1.0 - smoothstep(0.05, 0.48, lum)) * grade;
    let highlight_mask = smoothstep(0.45, 0.96, lum) * grade;
    let shadow_tint = vec3<f32>(0.80, 0.80, 1.06);
    let highlight_tint = vec3<f32>(1.08, 1.01, 0.90);
    color *= mix(vec3<f32>(1.0), shadow_tint, shadow_mask * 0.56);
    color *= mix(vec3<f32>(1.0), highlight_tint, highlight_mask * 0.34);

    // Selective vibrance lift so player, shells, foes, and projectiles pop off matte stone.
    let mx = max(color.r, max(color.g, color.b));
    let mn = min(color.r, min(color.g, color.b));
    let sat = mx - mn;
    let vibrance = (1.0 - sat) * 0.36 * grade;
    color = max(mix(vec3<f32>(lum), color, 1.0 + vibrance), vec3<f32>(0.0));

    // Subtle warm sun-wash (kept restrained so corners never look milky or washed out).
    let sun_d = length((in.uv - vec2<f32>(0.08, 0.04)) * vec2<f32>(0.9, 1.15));
    let sun_s = max(1.0 - sun_d * 0.85, 0.0);
    let sun_wash = sun_s * sun_s * sun_s;
    color += vec3<f32>(0.045, 0.032, 0.014) * sun_wash * grade;

    // Cinematic radial vignette tinted subtly cool slate at the outer corners.
    let centered = in.uv - vec2<f32>(0.5);
    let dist = length(centered * vec2<f32>(1.18, 1.02));
    let vig_t = smoothstep(0.38, 0.96, dist) * post.params.z;
    color = mix(color, color * vec3<f32>(0.26, 0.25, 0.39), vig_t);

    if post.retro.x > 0.5 {
        return vec4<f32>(palette_8bit(color, in.position.xy), sampled_g.a);
    }

    // Fine static photographic grain (no high-frequency frame strobing).
    let grain = grain_hash(in.position.xy) * post.params.y;
    color = max(color + vec3<f32>(grain), vec3<f32>(0.0));

    return vec4<f32>(color, sampled_g.a);
}
