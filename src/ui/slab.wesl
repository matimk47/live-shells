// A slab of cut stone: corners taken off, a flat face, a bevel of flat facets lit from the top
// left, a line of inlay, and the block's edge showing below it. With corners cut to half its
// width the same shape is one of the game's four-faced gems.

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
    // z: charged gem outline width in UI pixels.
    tune: vec4<f32>,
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

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let scale = max(slab.tune.x, 0.01);
    let depth = slab.cut.z * scale;
    let half = vec2<f32>(in.size.x, in.size.y - depth) * 0.5;
    let cut = min(slab.cut.x * scale, min(half.x, half.y));
    let bevel = slab.cut.y * scale;
    let p = in.uv * in.size - half;

    let top = octagon(p, half, cut);
    // The edge below is the face drawn again, swept downwards.
    let drop = clamp(p.y, 0.0, depth);
    let whole = octagon(p - vec2<f32>(0.0, drop), half, cut);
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
        for (var i = 0u; i < 4u; i++) {
            let corner = vec2<f32>(select(-1.0, 1.0, (i & 1u) == 1u), select(-1.0, 1.0, i >= 2u));
            let away = (reach - dot(p, corner)) * DIAGONAL;
            if away < nearest {
                nearest = away;
                normal = corner * DIAGONAL;
            }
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
