// Ground patches and floor traps in the world's flat facets, measured in metres:
//   mode 0 = Ice   (a sheet of pale crystal plates with bright seams)
//   mode 1 = Tar   (a flat black pool with round bubbles)
//   mode 2 = Boost (a dark inlaid channel with solid chevrons lighting in turn)
//   mode 3 = Spike (bronze-framed pit; the sockets fill with red light as it arms)

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings as view_bindings,
};

struct PatchUniform {
    // xy: half extents in metres.
    half: vec4<f32>,
    // rgb: the region's glow colour, a: elapsed seconds.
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

struct Cell {
    id: vec2<f32>,
    edge: f32,
}

// Irregular flat plates.
fn plates(p: vec2<f32>) -> Cell {
    let cell = floor(p);
    var first = 8.0;
    var second = 8.0;
    var id = cell;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = cell + vec2<f32>(f32(x), f32(y));
            let at = c + 0.15 + 0.7 * vec2<f32>(hash2(c), hash2(c + vec2<f32>(7.3, 2.9)));
            let d = distance(p, at);
            if d < first {
                second = first;
                first = d;
                id = c;
            } else if d < second {
                second = d;
            }
        }
    }
    return Cell(id, second - first);
}

// A rectangle with its corners cut flat.
fn cut_box(p: vec2<f32>, half: vec2<f32>, cut: f32) -> f32 {
    let q = abs(p) - half;
    return max(max(q.x, q.y), (q.x + q.y + cut) * 0.7071);
}

fn inside(d: f32) -> f32 {
    let aa = max(fwidth(d), 0.01);
    return 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
}

fn ice(p: vec2<f32>, half: vec2<f32>, t: f32, seed: f32) -> vec4<f32> {
    let plate = plates(p * 1.1 + seed);
    let roll = hash2(plate.id);
    var d = cut_box(p, half - 0.04, 0.6);
    var col = mix(vec3<f32>(0.12, 0.40, 0.55), vec3<f32>(0.36, 0.68, 0.80), floor(roll * 3.0) * 0.5);
    let seam = inside(plate.edge - 0.045);
    col = mix(col, vec3<f32>(0.78, 0.94, 1.0), seam * 0.85);
    // Plates light up as a slow sweep crosses them.
    let sweep = step(0.93, fract((plate.id.x + plate.id.y) * 0.11 - t * 0.14 + roll * 0.08));
    col += vec3<f32>(0.3, 0.42, 0.5) * sweep;
    let rim = 1.0 - inside(d + 0.13);
    col = mix(col, vec3<f32>(0.70, 0.90, 0.98), rim);
    return vec4<f32>(col, inside(d) * 0.94);
}

fn tar(p: vec2<f32>, half: vec2<f32>, t: f32, seed: f32) -> vec4<f32> {
    // The shore wanders in straight runs.
    let turn = atan2(p.y / half.y, p.x / half.x) * 2.2 + seed;
    let a = hash2(vec2<f32>(floor(turn), seed));
    let b = hash2(vec2<f32>(floor(turn) + 1.0, seed));
    let d = cut_box(p, half - 0.06, 0.8) + mix(a, b, fract(turn)) * 0.24;
    var col = vec3<f32>(0.012, 0.006, 0.022);
    if d > -0.22 {
        col = vec3<f32>(0.11, 0.045, 0.17);
    }
    if d > -0.07 {
        col = vec3<f32>(0.34, 0.17, 0.50);
    }
    let grid = p * 1.2;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let id = floor(grid) + vec2<f32>(f32(x), f32(y));
            let at = id + vec2<f32>(hash2(id + seed), hash2(id + 3.1));
            let age = fract(t * (0.2 + 0.2 * hash2(id + 9.0)) + hash2(id));
            let radius = (0.05 + 0.2 * hash2(id + 5.0)) * min(age * 1.6, 1.0);
            if d < -0.3 && age < 0.9 {
                let off = grid - at;
                col = mix(col, vec3<f32>(0.13, 0.055, 0.2), inside(length(off) - radius));
                col = mix(col, vec3<f32>(0.55, 0.36, 0.75), inside(length(off + radius * 0.35) - radius * 0.3));
            }
        }
    }
    return vec4<f32>(col, inside(d) * 0.97);
}

fn boost(p: vec2<f32>, half: vec2<f32>, t: f32) -> vec4<f32> {
    let d = cut_box(p, half - 0.02, 0.45);
    var col = vec3<f32>(0.012, 0.045, 0.06);
    // A flat frame with its two faces lit differently.
    if d > -0.2 {
        col = vec3<f32>(0.05, 0.20, 0.23);
    }
    if d > -0.09 {
        col = vec3<f32>(0.10, 0.75, 0.70);
    }
    let along = p.y - abs(p.x) * 0.6;
    let lane = along / 1.0 + t * 2.0;
    let chevron = inside(abs(fract(lane) - 0.3) - 0.17) * inside(abs(p.x) - (half.x - 0.34))
        * inside(abs(p.y) - (half.y - 0.3));
    // One chevron in three burns brightest, so the run reads even when still.
    let step_of = fract(floor(lane) / 3.0);
    col = mix(col, vec3<f32>(0.16, 1.0, 0.9) * (0.5 + 2.0 * step(0.6, step_of)), chevron);
    return vec4<f32>(col, inside(d) * 0.95);
}

fn spikes(p: vec2<f32>, half: vec2<f32>, t: f32, state: f32) -> vec4<f32> {
    let d = cut_box(p, half - 0.02, 0.3);

    var heat = vec3<f32>(0.0);
    var bronze = vec3<f32>(0.20, 0.12, 0.045);
    if state > 1.5 {
        heat = vec3<f32>(3.4, 0.55, 0.16);
        bronze = vec3<f32>(0.9, 0.42, 0.12);
    } else if state > 0.0 {
        let pulse = 0.55 + 0.45 * sin(t * (10.0 + state * 18.0));
        heat = vec3<f32>(2.6, 0.28, 0.08) * state * pulse;
        bronze = mix(bronze, vec3<f32>(0.75, 0.22, 0.08), state);
    } else if state > -0.5 {
        heat = vec3<f32>(0.14, 0.012, 0.01);
    }
    if state < -1.5 {
        bronze = vec3<f32>(0.045, 0.048, 0.065);
    }

    var col = vec3<f32>(0.016, 0.012, 0.018);
    // Frame of flat faces: the two towards the light are brighter.
    if d > -0.24 {
        let q = p / half;
        let facing = select(select(1.5, 0.55, q.y > 0.0), select(1.15, 0.75, q.x > 0.0), abs(q.x) > abs(q.y));
        let dash = step(0.5, fract((p.x + p.y) * 2.2));
        col = bronze * facing * mix(0.65, 1.2, dash);
    }

    // One square socket under each spike.
    let cell = half * 0.56;
    var near = 10.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let off = abs(p - vec2<f32>(f32(x), f32(y)) * cell);
            near = min(near, off.x + off.y);
        }
    }
    col = mix(col, bronze, inside(near - 0.34));
    col = mix(col, vec3<f32>(0.004) + heat, inside(near - 0.22));
    return vec4<f32>(col, inside(d) * 0.97);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let half = gp.half.xy;
    let p = (in.uv * 2.0 - 1.0) * half;
    let t = view_bindings::globals.time;
    let seed = gp.params.w;
    let mode = i32(round(gp.params.x));

    var out: vec4<f32>;
    if mode == 0 {
        out = ice(p, half, t, seed);
    } else if mode == 1 {
        out = tar(p, half, t, seed);
    } else if mode == 2 {
        out = boost(p, half, t);
    } else {
        out = spikes(p, half, t, gp.params.y);
    }
    if out.a < 0.01 {
        discard;
    }
    return out;
}
