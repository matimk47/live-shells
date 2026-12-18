// Cinematic post-processing pass after tonemapping:
// gentle micro-sharpening, filmic S-curve contrast, cool-shadow / warm-highlight split toning,
// selective vibrance, warm sun-wash, slate-tinted vignette and subtle steady film grain.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Post {
    // x: elapsed seconds (unused when static), y: grain strength, z: vignette strength, w: grade.
    params: vec4<f32>,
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

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(screen_texture));
    let texel = 1.0 / max(dims, vec2<f32>(1.0));

    let sampled = textureSample(screen_texture, texture_sampler, in.uv);
    var color = sampled.rgb;

    // Gentle 4-tap unsharp mask so bevels, brass inlays and opal edges stay crisp without shimmer.
    let n = textureSample(screen_texture, texture_sampler, in.uv + vec2<f32>(0.0, -texel.y)).rgb;
    let s = textureSample(screen_texture, texture_sampler, in.uv + vec2<f32>(0.0, texel.y)).rgb;
    let e = textureSample(screen_texture, texture_sampler, in.uv + vec2<f32>(texel.x, 0.0)).rgb;
    let w = textureSample(screen_texture, texture_sampler, in.uv + vec2<f32>(-texel.x, 0.0)).rgb;
    let avg = (n + s + e + w) * 0.25;
    color = max(color + (color - avg) * 0.10, vec3<f32>(0.0));

    let grade = post.params.w;

    // Filmic S-curve contrast (deepens shadow pools while keeping sunlit stone warm and clear).
    let curved = mix(color, smoothstep(vec3<f32>(-0.04), vec3<f32>(1.04), color), 0.42 * grade);
    color = max(curved, vec3<f32>(0.0));

    // Split toning: velvety cool violet-slate shadows, sunlit golden-honey highlights.
    let lum = clamp(luma(color), 0.0, 1.0);
    let shadow_mask = (1.0 - smoothstep(0.05, 0.48, lum)) * grade;
    let highlight_mask = smoothstep(0.45, 0.96, lum) * grade;
    let shadow_tint = vec3<f32>(0.85, 0.84, 1.07);
    let highlight_tint = vec3<f32>(1.08, 1.01, 0.90);
    color *= mix(vec3<f32>(1.0), shadow_tint, shadow_mask * 0.48);
    color *= mix(vec3<f32>(1.0), highlight_tint, highlight_mask * 0.36);

    // Selective vibrance lift on interactive colours (shells, scarf, apertures).
    let mx = max(color.r, max(color.g, color.b));
    let mn = min(color.r, min(color.g, color.b));
    let sat = mx - mn;
    let vibrance = (1.0 - sat) * 0.24 * grade;
    color = max(mix(vec3<f32>(lum), color, 1.0 + vibrance), vec3<f32>(0.0));

    // Soft warm atmospheric sun-wash entering from the upper-left corner.
    let sun_d = length((in.uv - vec2<f32>(0.08, 0.04)) * vec2<f32>(0.9, 1.15));
    let sun_wash = pow(max(1.0 - sun_d * 0.82, 0.0001), 2.6);
    color += vec3<f32>(0.11, 0.075, 0.03) * sun_wash * grade;

    // Cinematic radial vignette tinted subtly cool slate at the outer corners.
    let centered = in.uv - vec2<f32>(0.5);
    let dist = length(centered * vec2<f32>(1.18, 1.02));
    let vig_t = smoothstep(0.36, 0.96, dist) * post.params.z;
    color = mix(color, color * vec3<f32>(0.34, 0.32, 0.46), vig_t);

    // Fine static photographic grain (no high-frequency frame strobing).
    let grain = grain_hash(in.position.xy) * post.params.y;
    color = max(color + vec3<f32>(grain), vec3<f32>(0.0));

    return vec4<f32>(color, sampled.a);
}
