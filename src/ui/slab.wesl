// A slab of cut stone: corners taken off, a flat face, a bevel of flat facets lit from the top
// left, a line of inlay, and the block's edge showing below it. With corners cut to half its
// width the same shape is one of the game's four-faced gems. Corners can be scooped out instead,
// and the inlay lit in places, like the channels of an old machine. The last shape is the round
// seal a shell's icon sits in.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Slab {
    face: vec4<f32>,
    lit: vec4<f32>,
    shade: vec4<f32>,
    side: vec4<f32>,
    inlay: vec4<f32>,
    // Corner cut, bevel width, depth of the edge below, inlay inset: all in UI pixels.
    cut: vec4<f32>,
    // x: physical pixels to a UI pixel. y: how strong the crease across the face is.
    // z: charged gem outline width, or the length of a charged seal's rays, in UI pixels. w: 0 cut corners, 1 scooped, 2 a round seal.
    tune: vec4<f32>,
    // Light running in the inlay.
    glow: vec4<f32>,
}

@group(1) @binding(0) var<uniform> slab: Slab;

const DIAGONAL: f32 = 0.70710678;

// Distance outside a rectangle of half size `half` with `cut` taken off each corner.
fn octagon(p: vec2<f32>, half: vec2<f32>, cut: f32) -> f32 {
    let q = abs(p);
    let straight = max(q.x - half.x, q.y - half.y);
    let corner = (q.x + q.y - (half.x + half.y - cut)) * DIAGONAL;
    return max(straight, corner);
}

// The same with a quarter circle scooped from each corner.
fn scooped(p: vec2<f32>, half: vec2<f32>, cut: f32) -> f32 {
    let q = abs(p) - half;
    return max(max(q.x, q.y), cut - length(q));
}

fn outline(p: vec2<f32>, half: vec2<f32>, cut: f32) -> f32 {
    if slab.tune.w > 0.5 {
        return scooped(p, half, cut);
    }
    return octagon(p, half, cut);
}

fn over(below: vec3<f32>, above: vec4<f32>, cover: f32) -> vec3<f32> {
    return mix(below, above.rgb, clamp(cover, 0.0, 1.0) * above.a);
}

// A bronze ring round a dark face, broken by four lit slots, standing on a thick edge.
// Charged, it is set on a sunburst that fills the rest of the node.
fn seal(p: vec2<f32>, reach: f32, depth: f32, scale: f32) -> vec4<f32> {
    let rays = slab.tune.z * scale;
    let radius = reach - rays;
    let drop = clamp(p.y, 0.0, depth);
    let whole = length(p - vec2<f32>(0.0, drop)) - radius;
    let r = length(p) - radius;
    let ring = slab.cut.y * scale;
    var color = slab.side.rgb;
    // Dark lip, ring, dark groove, face.
    let lit = clamp(0.5 - dot(normalize(p + vec2<f32>(0.001)), vec2<f32>(0.44, 0.9)) * 0.5, 0.0, 1.0);
    let metal = mix(slab.shade, slab.inlay, lit);
    let lip = 1.2 * scale;
    color = over(color, metal, 0.5 - (r + lip));
    // The slots lie on the diagonals.
    let slot = abs(abs(p.x) - abs(p.y)) * DIAGONAL - 2.2 * scale;
    color = over(color, slab.side, min(0.5 - (r + lip), 0.5 - (slot - 1.1 * scale)));
    color = over(color, slab.glow, min(0.5 - (r + lip), 0.5 - slot));
    color = over(color, slab.side, 0.5 - (r + lip + ring));
    // The face is two flat facets, split across.
    let facet = select(slab.face, slab.lit, p.x * 0.5 + p.y < 0.0);
    color = over(color, facet, 0.5 - (r + lip + ring + 1.1 * scale));
    let cover = clamp(0.5 - whole, 0.0, 1.0);
    if rays <= 0.0 {
        return vec4<f32>(color, cover);
    }
    // Twelve points, each with a lit and a shaded side and a dark edge.
    let turn = fract(atan2(p.y, p.x) / 6.2831853 * 12.0) - 0.5;
    let beyond = (r - rays * (1.0 - 1.7 * abs(turn))) * 0.75;
    let point = mix(slab.inlay.rgb, slab.glow.rgb, select(0.0, 1.0, turn > 0.0));
    let burst = mix(slab.side.rgb, point, clamp(0.5 - (beyond + 1.6 * scale), 0.0, 1.0));
    let spread = clamp(0.5 - beyond, 0.0, 1.0);
    return vec4<f32>(mix(burst, color, cover), max(cover, spread));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let scale = max(slab.tune.x, 0.01);
    let depth = slab.cut.z * scale;
    let half = vec2<f32>(in.size.x, in.size.y - depth) * 0.5;
    // Small pieces keep shallow scoops, or there would be no side left between them.
    let most = min(half.x, half.y) * select(1.0, 0.42, slab.tune.w > 0.5);
    let cut = min(slab.cut.x * scale, most);
    let bevel = slab.cut.y * scale;
    let p = in.uv * in.size - half;

    if slab.tune.w > 1.5 {
        return seal(p, min(half.x, half.y), depth, scale);
    }

    let top = outline(p, half, cut);
    // The edge below is the face drawn again, swept downwards.
    let drop = clamp(p.y, 0.0, depth);
    let whole = outline(p - vec2<f32>(0.0, drop), half, cut);
    let cover = clamp(0.5 - whole, 0.0, 1.0);
    if cover <= 0.0 {
        return vec4<f32>(0.0);
    }

    var color: vec4<f32>;
    if top <= 0.5 {
        color = slab.face;
        // One long crease, so that a broad face is not one flat tone.
        if slab.tune.y > 0.0 && p.x * 0.55 / half.x + p.y / half.y > 0.42 {
            color = mix(color, slab.shade, slab.tune.y);
        }

        // Which of the eight edges is nearest decides which way this facet leans.
        let reach = half.x + half.y - cut;
        var nearest = half.x - p.x;
        var normal = vec2<f32>(1.0, 0.0);
        if half.x + p.x < nearest {
            nearest = half.x + p.x;
            normal = vec2<f32>(-1.0, 0.0);
        }
        if half.y - p.y < nearest {
            nearest = half.y - p.y;
            normal = vec2<f32>(0.0, 1.0);
        }
        if half.y + p.y < nearest {
            nearest = half.y + p.y;
            normal = vec2<f32>(0.0, -1.0);
        }
        let q = abs(p);
        var away = (reach - (q.x + q.y)) * DIAGONAL;
        if slab.tune.w > 0.5 {
            away = length(q - half) - cut;
        }
        if away < nearest {
            nearest = away;
            normal = vec2<f32>(
                select(-DIAGONAL, DIAGONAL, p.x >= 0.0),
                select(-DIAGONAL, DIAGONAL, p.y >= 0.0),
            );
        }

        if nearest < bevel {
            let light = dot(normal, vec2<f32>(-0.44, -0.9));
            if light > 0.0 {
                color = mix(slab.face, slab.lit, light);
            } else {
                color = mix(slab.face, slab.shade, -light);
            }
        } else if slab.inlay.a > 0.0 {
            let line = abs(nearest - slab.cut.w * scale) - 0.6 * scale;
            let ink = clamp(0.5 - line, 0.0, 1.0) * slab.inlay.a;
            color = vec4<f32>(mix(color.rgb, slab.inlay.rgb, ink), color.a);
            if slab.glow.a > 0.0 {
                // A lit run in the middle of the top and foot, ending in small square nodes,
                // and a lit stud inside each corner.
                let run = min(half.x * 0.34, 90.0 * scale);
                let level = abs(q.y - (half.y - slab.cut.w * scale));
                let light = max(
                    min(run - q.x, 1.1 * scale - level),
                    2.6 * scale - max(abs(q.x - run), level),
                );
                let stud = q - (half - vec2<f32>(cut * 0.72 + slab.cut.w * scale));
                let corner = 3.0 * scale - (abs(stud.x) + abs(stud.y));
                let shine = clamp(max(light, corner) + 0.5, 0.0, 1.0);
                color = vec4<f32>(mix(color.rgb, slab.glow.rgb, shine * slab.glow.a), color.a);
            }
        }
    } else {
        color = slab.side;
        if p.x < cut - half.x {
            color = mix(slab.side, slab.shade, 0.6);
        }
    }
    // Trace the full silhouette, including the lower edge. A dark inner
    // line separates the gold from shells that are already yellow.
    if slab.tune.z > 0.0 {
        let inset = -whole - slab.tune.z * scale;
        let rim = 1.0 - smoothstep(-0.5, 0.5, inset);
        let core = smoothstep(-0.5, 0.5, inset - 0.7 * scale);
        let inner = mix(slab.side.rgb, color.rgb, core);
        color = vec4<f32>(mix(inner, slab.inlay.rgb, rim), color.a);
    }
    return vec4<f32>(color.rgb, color.a * cover);
}
