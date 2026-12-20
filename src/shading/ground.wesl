// The courtyard floor in flat facets, like the rest of the world: chamfered slabs each in one of a
// few tones, moss in angular patches creeping from the walls, carved glowing runes, and pools
// faceted like cut glass. No grain or speckle anywhere; shape and light carry the detail.

import bevy_pbr::render::{
    forward_io::{FragmentOutput, VertexOutput},
    mesh_view_bindings as view_bindings,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Ground {
    // rgb: shadow tint of the region.
    shade: vec4<f32>,
    // Sand drift strength, crack strength, number of ponds, number of rings.
    marks: vec4<f32>,
    water: vec4<f32>,
    // Warm brass inlay colour.
    trim: vec4<f32>,
    // rgb: growth colour, a: how much of it there is.
    moss: vec4<f32>,
    // rgb: glow colour, a: strength, which rises towards night.
    glow: vec4<f32>,
    // Edge, post and inlay counts, then hub compass flag.
    counts: vec4<f32>,
    // Centre x and z, radius.
    ponds: array<vec4<f32>, 4>,
    // Centre x and z, age in seconds, strength.
    rings: array<vec4<f32>, 16>,
    // Walls and rim as segments: a.x, a.z, b.x, b.z.
    edges: array<vec4<f32>, 64>,
    // Pillars: centre x and z, radius.
    posts: array<vec4<f32>, 16>,
    designs: array<vec4<f32>, 64>,
    cuts: array<vec4<f32>, 64>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;

const RING_LIFE: f32 = 0.9;
const TAU: f32 = 6.2831853;
const ROW: f32 = 2.15;
const WIDE: f32 = 3.05;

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

fn fbm(p: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    var q = p;
    var sum = noise(q) * 0.55;
    q = turn * q * 2.07 + vec2<f32>(11.3, 5.7);
    sum += noise(q) * 0.30;
    q = turn * q * 2.11 + vec2<f32>(3.1, 17.9);
    return sum + noise(q) * 0.15;
}

struct Flag {
    // Distance in metres to the stone's edge.
    d: f32,
    // Outward direction of the nearest edge.
    dir: vec2<f32>,
    id: vec2<f32>,
    // Middle of the stone, and where the point lies from it.
    centre: vec2<f32>,
    local: vec2<f32>,
}

// Adjacent courses share each boundary. With offsets below half a cell,
// the containing interval is always the nominal one or its immediate neighbour.
fn joint(index: f32, seed: f32, spacing: f32, spread: f32) -> f32 {
    return (index + (hash22(vec2<f32>(index, seed)).x - 0.5) * spread) * spacing;
}

// Cell index and its two limits.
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
    // Edges and corners are cut flat, so each chamfer is one facet.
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

// Distance from the nearest wall, rim or pillar.
fn clearance(p: vec2<f32>) -> f32 {
    var near = 100.0;
    for (var i = 0; i < i32(ground.counts.x); i++) {
        let e = ground.edges[i];
        near = min(near, segment_distance(p, e.xy, e.zw) - 0.3);
    }
    for (var i = 0; i < i32(ground.counts.y); i++) {
        let post = ground.posts[i];
        near = min(near, length(p - post.xy) - post.z);
    }
    return max(near, 0.0);
}

struct Cell {
    id: vec2<f32>,
    // Middle of the facet in the same space as the point asked about.
    point: vec2<f32>,
    // Distance to the border with the next facet.
    edge: f32,
}

// Irregular polygons, drifting if `time` moves.
fn facets(p: vec2<f32>, time: f32) -> Cell {
    let cell = floor(p);
    let f = fract(p);
    var first = 8.0;
    var second = 8.0;
    var id = cell;
    var point = p;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2<f32>(f32(x), f32(y));
            var at = hash22(cell + offset);
            at = 0.5 + 0.36 * sin(at * TAU + time);
            let d = length(offset + at - f);
            if d < first {
                second = first;
                first = d;
                id = cell + offset;
                point = cell + offset + at;
            } else if d < second {
                second = d;
            }
        }
    }
    return Cell(id, point, second - first);
}

struct SurfaceSample {
    color: vec3<f32>,
    normal: vec3<f32>,
    roughness: f32,
    metallic: f32,
    // Added after lighting.
    emit: vec3<f32>,
}

fn line_mask(d: f32, half_width: f32) -> f32 {
    let aa = max(fwidth(d), 0.012);
    return 1.0 - smoothstep(half_width, half_width + aa, d);
}

// The compass set into the middle of every court: brass rings and a band of runes that shine.
fn medallion(p: vec2<f32>, time: f32, s: ptr<function, SurfaceSample>) {
    let r = length(p);
    let ang = atan2(p.y, p.x);
    let disc = 1.0 - smoothstep(6.6, 6.75, r);
    let ring_d = min(min(abs(r - 2.3), abs(r - 4.7)), min(abs(r - 6.0), abs(r - 6.6)));
    let star = max(abs(p.x), abs(p.y)) * 0.42 + (abs(p.x) + abs(p.y)) * 0.4;
    let star_d = min(abs(star - 1.35), abs(abs(p.x) + abs(p.y) - 1.0));
    let spoke = abs(fract(ang / TAU * 8.0 + 0.5) - 0.5) * r * (TAU / 8.0);
    let spoke_d = select(10.0, spoke, r > 2.3 && r < 4.7);

    // Twenty-four runes, each a different few strokes of a three by three figure.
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

    (*s).color *= mix(1.0, 0.82, disc);
    let brass = max(line_mask(ring_d, 0.045), max(line_mask(star_d, 0.04), line_mask(spoke_d, 0.03)));
    (*s).color = mix((*s).color, ground.trim.rgb * 0.8, brass * 0.58);
    (*s).roughness = mix((*s).roughness, 0.7, brass);

    // The runes light up one after another, slowly, round the ring.
    let chase = 0.55 + 0.45 * sin(time * 0.9 - sector * 0.26 * 2.0);
    let rune = line_mask(rune_d, 0.035);
    (*s).color = mix((*s).color, (*s).color * 0.45, rune);
    let halo = exp(-max(rune_d, 0.0) * 9.0) * 0.16;
    (*s).emit += ground.glow.rgb * ground.glow.a * chase * (rune * 0.9 + halo * step(rune_d, 0.45));
    (*s).emit += ground.glow.rgb * ground.glow.a * 0.25 * line_mask(abs(r - 6.0), 0.03);
}

// Signed distance to the nearest edge of each union. Crossing two paths
// of one tone leaves a continuous surface instead of a seam at the overlap.
fn inlay_distances(p: vec2<f32>) -> vec3<f32> {
    var distances = vec3<f32>(100.0);
    for (var i = 0; i < i32(ground.counts.z); i++) {
        let design = ground.designs[i];
        let cut = ground.cuts[i];
        let delta = p - design.xy;
        var d: f32;
        if cut.z > 0.5 {
            d = abs(length(delta) - design.z) - design.w;
        } else {
            let local = vec2<f32>(dot(delta, cut.xy), dot(delta, vec2<f32>(-cut.y, cut.x)));
            let sides = abs(local) - design.zw;
            d = max(sides.x, sides.y);
        }
        // Not `distances[tone] = ...`: Direct3D's FXC cannot write to a
        // component chosen at run time, and the whole floor fails to compile.
        let chosen = vec3<i32>(i32(cut.w)) == vec3<i32>(0, 1, 2);
        distances = select(distances, min(distances, vec3<f32>(d)), chosen);
    }
    return distances;
}

fn flagstones(p: vec2<f32>, base: vec3<f32>, time: f32) -> SurfaceSample {
    let flag = paving(p);
    let r = hash22(flag.id);

    // One of four tones to a stone, warmer or cooler now and then.
    var color = base * (0.91 + floor(r.x * 4.0) * 0.05);
    color *= mix(vec3<f32>(1.0), vec3<f32>(1.055, 1.0, 0.945), step(0.8, r.y));
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.945, 0.98, 1.055), step(r.y, 0.18));
    // Whole stones weathered together in broad patches.
    let weather = fbm(flag.centre * 0.085);
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.86, 0.87, 0.93), step(0.58, weather));
    color *= mix(1.0, 1.07, step(weather, 0.38));

    let aa = max(fwidth(p.x), fwidth(p.y));
    // Change the stone before cracks, bevels, mortar and moss are applied.
    // Recess the cut edge and keep the warm trim narrow even at a distance.
    let cuts = inlay_distances(p);
    let fill = vec3<f32>(1.0) - smoothstep(vec3<f32>(-aa), vec3<f32>(aa), cuts);
    color *= mix(vec3<f32>(1.0), vec3<f32>(1.21, 1.18, 1.15), fill.x);
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.69, 0.72, 0.78), fill.y);
    color = mix(color, ground.trim.rgb * (0.78 + r.x * 0.18), fill.z * 0.66);
    let groove = min(abs(cuts.x), min(abs(cuts.y), abs(cuts.z)));
    color *= 0.87 + 0.13 * smoothstep(0.0, 0.045 + aa, groove);

    let tilt = (r - 0.5) * 0.09;
    var slope = tilt;
    // A few stones are split across, the two halves settled at different angles.
    if fract(r.x * 13.0) < ground.marks.y * 0.3 {
        let turn = fract(r.y * 17.0) * TAU;
        let line = dot(flag.local, vec2<f32>(cos(turn), sin(turn))) + (fract(r.x * 29.0) - 0.5) * 0.4;
        slope += vec2<f32>(cos(turn), sin(turn)) * select(-0.09, 0.09, line > 0.0);
        color *= 1.0 - (1.0 - smoothstep(0.01, 0.012 + aa, abs(line))) * 0.21;
    }

    // The chamfer round each stone.
    let chamfer = 1.0 - smoothstep(0.085 - aa * 0.5, 0.085 + aa * 0.5, flag.d);
    let lean = mix(slope, flag.dir * 0.38, chamfer);
    var normal = normalize(vec3<f32>(lean.x, 1.0, lean.y));
    color *= 1.0 - chamfer * 0.04;

    let gap = 1.0 - smoothstep(0.03 - aa * 0.5, 0.03 + aa * 0.5, flag.d);
    let mortar = base * ground.shade.rgb * 1.1;
    color = mix(color, mortar, gap * 0.56);

    // Growth in angular patches: each little facet is all moss or none.
    let tuft = facets(p * 3.2, 0.0);
    let at = tuft.point / 3.2;
    let stone = paving(at);
    let near = clearance(at);
    let cover = fbm(at * 0.24 + 4.0) + exp(-near * 0.75) * 0.34 + (1.0 - smoothstep(0.0, 0.3, stone.d)) * 0.1;
    let roll = hash22(tuft.id + 41.0);
    let growth = step(0.86, cover + (roll.x - 0.5) * 0.12) * ground.moss.a;
    if growth > 0.5 {
        color = ground.moss.rgb * select(0.78, 1.08, roll.y > 0.55);
        normal = normalize(vec3<f32>((roll.x - 0.5) * 0.5, 1.0, (roll.y - 0.5) * 0.5));
    }

    return SurfaceSample(color, normal, 0.92, 0.0, vec3<f32>(0.0));
}

fn evaluate_floor(p: vec2<f32>, base: vec3<f32>, time: f32) -> SurfaceSample {
    var shore = 100.0;
    for (var i = 0; i < i32(ground.marks.z); i++) {
        let pond = ground.ponds[i];
        let wobble = (noise(p * 0.65 + vec2<f32>(1.7, 3.1)) - 0.5) * 0.42
            + (noise(p * 0.30 + vec2<f32>(5.2, 8.9)) - 0.5) * 0.36;
        shore = min(shore, length(p - pond.xy) - pond.z + wobble);
    }

    let near = clearance(p);
    var s = flagstones(p, base, time);
    if ground.counts.w < 0.5 {
        medallion(p, time, &s);
    }

    if shore > 0.0 {
        // A damp rim of darker stone round each pool.
        if shore < 0.45 {
            s.color *= vec3<f32>(0.62, 0.68, 0.76);
        }
    } else {
        let aa = max(fwidth(p.x), fwidth(p.y));
        let wave = facets(p * 1.35, time * 0.8);
        let at = wave.point / 1.35;
        var depth = 100.0;
        for (var i = 0; i < i32(ground.marks.z); i++) {
            let pond = ground.ponds[i];
            depth = min(depth, length(at - pond.xy) - pond.z);
        }
        depth = -depth;
        let roll = hash22(wave.id);
        // Three flat depths, each facet tipped its own way.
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

        // A crisp white lip that laps in and out.
        let lap = sin(time * 1.7 + p.x * 2.0 + p.y * 1.5) * 0.03;
        let inside = -shore;
        let foam = 1.0 - smoothstep(0.13 + lap, 0.13 + lap + aa, inside);
        water = mix(water, vec3<f32>(0.82, 0.94, 0.94), foam);

        let tip = vec2<f32>(sin(time * 1.3 + roll.x * TAU), cos(time * 1.1 + roll.y * TAU)) * 0.16;
        s.color = water;
        s.normal = normalize(vec3<f32>(tip.x * (1.0 - foam), 1.0, tip.y * (1.0 - foam)));
        s.roughness = 0.45;
        s.metallic = 0.0;
        // Now and then a whole facet catches the light.
        let flash = pow(max(0.0, sin(time * 0.9 + roll.y * 40.0)), 30.0) * step(0.72, roll.x);
        s.emit = ground.water.rgb * (0.08 * ground.glow.a) + vec3<f32>(0.5, 0.75, 0.8) * flash * (1.0 - foam);
    }

    // Stone meeting stone holds the shade.
    let occlusion = exp(-near * 1.5);
    s.color *= mix(vec3<f32>(1.0), ground.shade.rgb * 1.5, occlusion * 0.72);
    s.emit *= 1.0 - occlusion * 0.7;

    // Clouds drifting over the court.
    let cloud = smoothstep(0.50, 0.70, fbm(p * 0.05 + time * vec2<f32>(0.035, 0.018)));
    s.color *= 1.0 - cloud * 0.24;
    return s;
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
    input.N = sample.normal;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    out.color = vec4<f32>(out.color.rgb + sample.emit, out.color.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
