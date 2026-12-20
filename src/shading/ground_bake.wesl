// One-shot offscreen bake of the static courtyard floor (flagstones, bevels, cracks, inlays,
// moss tufts, static medallion base, pool damp rims and wall/pillar occlusion).
// Runs once per room or palette change into two textures sampled cheaply by `ground.wesl`.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

struct GroundBake {
    // rgb: linear base stone color, a: mode (0.0 = albedo+occ, 1.0 = normal.xz)
    base: vec4<f32>,
    // xy: world min xz, zw: world size xz
    bounds: vec4<f32>,
    // rgb: shadow tint of the region
    shade: vec4<f32>,
    // x: ripple, y: crack strength, z: pond count, w: reserved
    marks: vec4<f32>,
    // Warm brass inlay colour
    trim: vec4<f32>,
    // rgb: growth colour, a: how much of it there is
    moss: vec4<f32>,
    // x: edge count, y: post count, z: inlay count, w: hub compass flag
    counts: vec4<f32>,
    // Centre x and z, radius
    ponds: array<vec4<f32>, 4>,
    // Walls and rim as segments: a.x, a.z, b.x, b.z
    edges: array<vec4<f32>, 64>,
    // Pillars: centre x and z, radius
    posts: array<vec4<f32>, 16>,
    designs: array<vec4<f32>, 64>,
    cuts: array<vec4<f32>, 64>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> bake: GroundBake;

const TAU: f32 = 6.2831853;
const ROW: f32 = 2.15;
const WIDE: f32 = 3.05;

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

struct Flag {
    d: f32,
    dir: vec2<f32>,
    id: vec2<f32>,
    centre: vec2<f32>,
    local: vec2<f32>,
}

fn joint(index: f32, seed: f32, spacing: f32, spread: f32) -> f32 {
    return (index + (hash22(vec2<f32>(index, seed)).x - 0.5) * spread) * spacing;
}

fn interval(at: f32, seed: f32, spacing: f32, spread: f32) -> vec3<f32> {
    var index = floor(at / spacing);
    var low = joint(index, seed, spacing, spread);
    var high = joint(index + 1.0, seed, spacing, spread);
    if at < low {
        index -= 1.0;
        high = low;
        low = joint(index, seed, spacing, spread);
    } else if at >= high {
        index += 1.0;
        low = high;
        high = joint(index + 1.0, seed, spacing, spread);
    }
    return vec3<f32>(index, low, high);
}

fn paving(p: vec2<f32>) -> Flag {
    let wobble = vec2<f32>(noise(p * 1.1 + 3.1), noise(p * 1.1 + 17.7)) - 0.5;
    let q = p + wobble * 0.10;
    let course = interval(q.y, 751.0, ROW, 0.42);
    let row = course.x;
    var bottom = course.y;
    var top = course.z;
    let x = q.x + hash22(vec2<f32>(row, 7.0)).x * WIDE;
    let slab = interval(x, row, WIDE, 0.62);
    let column = slab.x;
    let left = slab.y;
    let right = slab.z;
    var id = vec2<f32>(column, row * 3.0);
    if top - bottom > ROW && hash22(vec2<f32>(column * 5.0 + 1.0, row * 9.0 + 2.0)).y < 0.35 {
        let mid = bottom + (top - bottom) * (0.42 + hash22(vec2<f32>(row, column)).y * 0.16);
        if q.y < mid {
            top = mid;
            id.y += 1.0;
        } else {
            bottom = mid;
            id.y += 2.0;
        }
    }
    let across = select(vec2<f32>(x - left, -1.0), vec2<f32>(right - x, 1.0), right - x < x - left);
    let along = select(vec2<f32>(q.y - bottom, -1.0), vec2<f32>(top - q.y, 1.0), top - q.y < q.y - bottom);
    let corner = (across.x + along.x - 0.14) * 0.7071;
    let d = min(min(across.x, along.x), corner);
    var dir = select(vec2<f32>(0.0, along.y), vec2<f32>(across.y, 0.0), across.x < along.x);
    if corner < min(across.x, along.x) {
        dir = vec2<f32>(across.y, along.y) * 0.7071;
    }
    let centre = vec2<f32>((left + right) * 0.5 - (x - q.x), (bottom + top) * 0.5);
    return Flag(d, dir, id, centre, q - centre);
}

fn segment_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h);
}

fn clearance(p: vec2<f32>) -> f32 {
    var near = 100.0;
    let edge_count = i32(bake.counts.x);
    for (var i = 0; i < edge_count; i++) {
        let e = bake.edges[i];
        near = min(near, segment_distance(p, e.xy, e.zw) - 0.3);
    }
    let post_count = i32(bake.counts.y);
    for (var i = 0; i < post_count; i++) {
        let post = bake.posts[i];
        near = min(near, length(p - post.xy) - post.z);
    }
    return max(near, 0.0);
}

struct Cell {
    id: vec2<f32>,
    point: vec2<f32>,
}

fn facets_static(p: vec2<f32>) -> Cell {
    let cell = floor(p);
    let f = fract(p);
    var first2 = 64.0;
    var id = cell;
    var point = p;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2<f32>(f32(x), f32(y));
            let at = 0.5 + (hash22(cell + offset) - 0.5) * 0.72;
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

fn line_mask(d: f32, half_width: f32, aa: f32) -> f32 {
    let w = max(aa, 0.012);
    return 1.0 - smoothstep(half_width, half_width + w, d);
}

fn inlay_distances(p: vec2<f32>) -> vec3<f32> {
    var distances = vec3<f32>(100.0);
    let count = i32(bake.counts.z);
    for (var i = 0; i < count; i++) {
        let design = bake.designs[i];
        let cut = bake.cuts[i];
        let delta = p - design.xy;
        var d: f32;
        if cut.z > 0.5 {
            d = abs(length(delta) - design.z) - design.w;
        } else {
            let local = vec2<f32>(dot(delta, cut.xy), dot(delta, vec2<f32>(-cut.y, cut.x)));
            let sides = abs(local) - design.zw;
            d = max(sides.x, sides.y);
        }
        // Keep `select` so Direct3D's FXC compiles cleanly.
        let chosen = vec3<i32>(i32(cut.w)) == vec3<i32>(0, 1, 2);
        distances = select(distances, min(distances, vec3<f32>(d)), chosen);
    }
    return distances;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = bake.bounds.xy + in.uv * bake.bounds.zw;
    let aa = max(bake.bounds.z, bake.bounds.w) / 4096.0;
    let base = bake.base.rgb;
    let flag = paving(p);
    let r = hash22(flag.id);

    var color = base * (0.91 + floor(r.x * 4.0) * 0.05);
    color *= mix(vec3<f32>(1.0), vec3<f32>(1.055, 1.0, 0.945), step(0.8, r.y));
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.945, 0.98, 1.055), step(r.y, 0.18));
    let weather = fbm2(flag.centre * 0.085);
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.86, 0.87, 0.93), step(0.58, weather));
    color *= mix(1.0, 1.07, step(weather, 0.38));

    let cuts = inlay_distances(p);
    let fill = vec3<f32>(1.0) - smoothstep(vec3<f32>(-aa), vec3<f32>(aa), cuts);
    color *= mix(vec3<f32>(1.0), vec3<f32>(1.21, 1.18, 1.15), fill.x);
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.69, 0.72, 0.78), fill.y);
    color = mix(color, bake.trim.rgb * (0.78 + r.x * 0.18), fill.z * 0.66);
    let groove = min(abs(cuts.x), min(abs(cuts.y), abs(cuts.z)));
    color *= 0.87 + 0.13 * smoothstep(0.0, 0.045 + aa, groove);

    let tilt = (r - 0.5) * 0.09;
    var slope = tilt;
    if fract(r.x * 13.0) < bake.marks.y * 0.3 {
        let turn = fract(r.y * 17.0) * TAU;
        let line = dot(flag.local, vec2<f32>(cos(turn), sin(turn))) + (fract(r.x * 29.0) - 0.5) * 0.4;
        slope += vec2<f32>(cos(turn), sin(turn)) * select(-0.09, 0.09, line > 0.0);
        color *= 1.0 - (1.0 - smoothstep(0.01, 0.012 + aa, abs(line))) * 0.21;
    }

    let chamfer = 1.0 - smoothstep(0.085 - aa * 0.5, 0.085 + aa * 0.5, flag.d);
    let lean = mix(slope, flag.dir * 0.38, chamfer);
    var normal = normalize(vec3<f32>(lean.x, 1.0, lean.y));
    color *= 1.0 - chamfer * 0.04;

    let gap = 1.0 - smoothstep(0.03 - aa * 0.5, 0.03 + aa * 0.5, flag.d);
    let mortar = base * bake.shade.rgb * 1.1;
    color = mix(color, mortar, gap * 0.56);

    let near = clearance(p);
    if bake.moss.a > 0.01 {
        let tuft = facets_static(p * 3.2);
        let at = tuft.point / 3.2;
        let stone = paving(at);
        let at_near = clearance(at);
        let cover = fbm2(at * 0.24 + 4.0) + exp(-at_near * 0.75) * 0.34 + (1.0 - smoothstep(0.0, 0.3, stone.d)) * 0.1;
        let roll = hash22(tuft.id + 41.0);
        let growth = step(0.86, cover + (roll.x - 0.5) * 0.12) * bake.moss.a;
        if growth > 0.5 {
            color = bake.moss.rgb * select(0.78, 1.08, roll.y > 0.55);
            normal = normalize(vec3<f32>((roll.x - 0.5) * 0.5, 1.0, (roll.y - 0.5) * 0.5));
        }
    }

    if bake.base.a > 0.5 {
        return vec4<f32>(normal.x * 0.5 + 0.5, normal.z * 0.5 + 0.5, 0.0, 1.0);
    }

    if bake.counts.w < 0.5 {
        let r2 = dot(p, p);
        if r2 <= 6.8 * 6.8 {
            let dist = sqrt(r2);
            let ang = atan2(p.y, p.x);
            let disc = 1.0 - smoothstep(6.6, 6.75, dist);
            let ring_d = min(min(abs(dist - 2.3), abs(dist - 4.7)), min(abs(dist - 6.0), abs(dist - 6.6)));
            let star = max(abs(p.x), abs(p.y)) * 0.42 + (abs(p.x) + abs(p.y)) * 0.4;
            let star_d = min(abs(star - 1.35), abs(abs(p.x) + abs(p.y) - 1.0));
            let spoke = abs(fract(ang / TAU * 8.0 + 0.5) - 0.5) * dist * (TAU / 8.0);
            let spoke_d = select(10.0, spoke, dist > 2.3 && dist < 4.7);
            color *= mix(1.0, 0.82, disc);
            let brass = max(
                line_mask(ring_d, 0.045, aa),
                max(line_mask(star_d, 0.04, aa), line_mask(spoke_d, 0.03, aa)),
            );
            color = mix(color, bake.trim.rgb * 0.8, brass * 0.58);
            let turn = ang / TAU * 24.0;
            let sector = floor(turn);
            let u = (fract(turn) - 0.5) * dist * (TAU / 24.0);
            let v = dist - 5.35;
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
            color = mix(color, color * 0.45, line_mask(rune_d, 0.035, aa));
        }
    }

    var shore = 100.0;
    let pond_count = i32(bake.marks.z);
    for (var i = 0; i < pond_count; i++) {
        let pond = bake.ponds[i];
        let wobble = (noise(p * 0.65 + vec2<f32>(1.7, 3.1)) - 0.5) * 0.42
            + (noise(p * 0.30 + vec2<f32>(5.2, 8.9)) - 0.5) * 0.36;
        shore = min(shore, length(p - pond.xy) - pond.z + wobble);
    }
    if shore > 0.0 && shore < 0.45 {
        color *= vec3<f32>(0.62, 0.68, 0.76);
    }

    let occlusion = exp(-near * 1.5);
    color *= mix(vec3<f32>(1.0), bake.shade.rgb * 1.5, occlusion * 0.72);
    return vec4<f32>(color, occlusion);
}
