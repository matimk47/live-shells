// Layered procedural cloud sea shader: domain-warped quintic gradient fBM with directional
// height-derivative self-shading (warm golden sunlit crests, cool peach-lavender troughs),
// gentle contact mist hugging the arena plinth and seamless horizon fade.

import bevy_pbr::render::forward_io::VertexOutput;

struct CloudUniform {
    // rgb: sunlit cloud crest colour, a: elapsed seconds.
    crest: vec4<f32>,
    // rgb: shaded cloud trough colour, a: arena half-radius for plinth contact mist.
    trough: vec4<f32>,
    // rgb: distant horizon mist / fog colour, a: unused.
    horizon: vec4<f32>,
    // xy: sun direction on XZ plane (towards sun), zw: arena center XZ.
    sun: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> cloud: CloudUniform;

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

fn grad2(cell: vec2<f32>) -> vec2<f32> {
    let angle = hash22(cell).x * TAU;
    return vec2<f32>(cos(angle), sin(angle));
}

fn gnoise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(grad2(cell), f);
    let b = dot(grad2(cell + vec2<f32>(1.0, 0.0)), f - vec2<f32>(1.0, 0.0));
    let c = dot(grad2(cell + vec2<f32>(0.0, 1.0)), f - vec2<f32>(0.0, 1.0));
    let d = dot(grad2(cell + vec2<f32>(1.0, 1.0)), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y) * 0.72 + 0.5;
}

// 4-octave billowing fBM rotated slightly between octaves to break any axis alignment.
fn billow_fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.52;
    let rot = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    for (var i = 0; i < 4; i++) {
        // Soft abs-inverted ridge gives rounded cumulus tops instead of sharp valleys.
        let n = gnoise(p) * 2.0 - 1.0;
        let billow = 1.0 - abs(n);
        sum += billow * billow * amp;
        p = rot * p * 2.04 + vec2<f32>(11.3, 5.7);
        amp *= 0.49;
    }
    return sum;
}

fn cloud_height(p: vec2<f32>, t: f32) -> f32 {
    let drift_a = vec2<f32>(t * 0.045, t * 0.022);
    let drift_b = vec2<f32>(t * 0.026, -t * 0.015);
    let warp = vec2<f32>(
        gnoise(p * 0.05 + drift_b),
        gnoise(p * 0.05 + vec2<f32>(9.1, 4.7) + drift_b),
    ) - 0.5;
    let q = p * 0.068 + warp * 1.45 + drift_a;
    let main = billow_fbm(q);
    let fine = billow_fbm(p * 0.145 - drift_a * 0.7 + warp * 0.8);
    return main * 0.74 + fine * 0.26;
}

@fragment
fn fragment(vertex: VertexOutput) -> @location(0) vec4<f32> {
    let world_xz = vertex.world_position.xz;
    let t = cloud.crest.a;
    let sun_dir = normalize(cloud.sun.xy);
    let rel = world_xz - cloud.sun.zw;
    let radial = length(rel);

    // Sample main cloud deck and a second lower parallax deck.
    let h = cloud_height(world_xz, t);
    let h_sun = cloud_height(world_xz + sun_dir * 2.4, t);
    let h_low = cloud_height(world_xz * 0.72 + vec2<f32>(18.4, -9.2), t * 0.55);

    // Directional slope shading fakes real volumetric sunlit cloud thickness.
    let slope = clamp((h - h_sun) * 3.6 + 0.52, 0.0, 1.0);
    let density = smoothstep(0.28, 0.78, h);
    let lower_mix = smoothstep(0.22, 0.76, h_low);

    // Deep troughs show cool dusty lavender-peach; sunlit tops glow warm creamy ivory.
    var color = mix(cloud.trough.rgb * 0.88, cloud.trough.rgb, lower_mix);
    let lit_factor = clamp(slope * 0.78 + density * 0.34, 0.0, 1.0);
    let billow_col = mix(cloud.trough.rgb, cloud.crest.rgb, smoothstep(0.18, 0.86, lit_factor));
    color = mix(color, billow_col, smoothstep(0.12, 0.65, h));

    // Soft silver-gold rim highlight along ridges facing the sun.
    let rim = smoothstep(0.56, 0.92, slope) * smoothstep(0.45, 0.82, h);
    color += vec3<f32>(0.12, 0.09, 0.05) * rim;

    // Soft luminous mist collar hugging the courtyard plinth & causeway foundations so no hard
    // wall edges ever cut out against a flat background.
    let arena_r = cloud.trough.a;
    let contact_mist = 1.0 - smoothstep(arena_r * 0.78, arena_r * 1.48, radial);
    color = mix(color, cloud.crest.rgb, contact_mist * 0.42);

    // Subtle seamless horizon fade into the region fog colour.
    let far_fade = smoothstep(38.0, 92.0, radial);
    color = mix(color, cloud.horizon.rgb, far_fade * 0.88);

    return vec4<f32>(color, 1.0);
}
