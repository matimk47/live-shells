//! Draws generated rooms from above as SVG files, to check a layout without opening the game.
//!
//! `cargo run -p sim --example roommap -- OUT_DIR [DEPTH] [SEED]`

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sim::content::{Inlay, Obstacle, PatchKind, Purpose, Role, ShapeDefinition, WallKind};
use sim::registry::Catalog;
use sim::worldgen::{self, ClearingPlan, Loadout};

/// Pixels to the metre.
const SCALE: f32 = 10.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().expect("an output directory"));
    let depth: u32 = args.next().map_or(8, |a| a.parse().expect("a depth"));
    let seed: u64 = args.next().map_or(1, |a| a.parse().expect("a seed"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content");
    let catalog = Catalog::load(&root).expect("content loads");
    std::fs::create_dir_all(&out).expect("the output directory");
    for room in &catalog.content.shapes {
        let loadout = Loadout::default();
        let depth = match room.purpose {
            Purpose::Sanctum => worldgen::WARDEN_INTERVAL,
            _ => depth,
        };
        let plan = worldgen::generate_in(&catalog, seed, 0, depth, true, &loadout, Some(&room.id));
        let path = out.join(format!("{}.svg", room.id));
        std::fs::write(&path, draw(&catalog, &plan)).expect("the map is written");
    }
}

fn draw(catalog: &Catalog, plan: &ClearingPlan) -> String {
    let room: &ShapeDefinition = &plan.room;
    let reach = room.boundary.iter().fold((0.0f32, 0.0f32), |m, p| {
        (m.0.max(p.0.abs()), m.1.max(p.1.abs()))
    });
    let (w, h) = ((reach.0 + 2.0) * 2.0 * SCALE, (reach.1 + 2.0) * 2.0 * SCALE);
    let x = |v: f32| v * SCALE + w / 2.0;
    let y = |v: f32| v * SCALE + h / 2.0;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" font-family="sans-serif"><rect width="100%" height="100%" fill="#1c1a24"/>"##
    );
    let points: String = room
        .boundary
        .iter()
        .map(|p| format!("{},{} ", x(p.0), y(p.1)))
        .collect();
    let _ = write!(
        svg,
        r##"<polygon points="{points}" fill="#cbbfa8" stroke="#6b5b4a" stroke-width="6"/>"##
    );
    for inlay in &room.inlays {
        match *inlay {
            Inlay::Strip {
                center,
                half,
                rotation_deg,
                ..
            } => {
                let (cx, cy) = (x(center.0), y(center.1));
                let _ = write!(
                    svg,
                    r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#a89a80" transform="rotate({rotation_deg} {cx} {cy})"/>"##,
                    cx - half.0 * SCALE,
                    cy - half.1 * SCALE,
                    half.0 * 2.0 * SCALE,
                    half.1 * 2.0 * SCALE
                );
            }
            Inlay::Ring {
                center,
                radius,
                width,
                ..
            } => {
                let _ = write!(
                    svg,
                    r##"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="#a89a80" stroke-width="{}"/>"##,
                    x(center.0),
                    y(center.1),
                    radius * SCALE,
                    width * SCALE
                );
            }
        }
    }
    let mut circle = |cx: f32, cy: f32, r: f32, fill: &str, extra: &str| {
        let _ = write!(
            svg,
            r##"<circle cx="{}" cy="{}" r="{}" fill="{fill}" {extra}/>"##,
            x(cx),
            y(cy),
            r * SCALE
        );
    };
    for pond in &room.water {
        circle(
            pond.center.0,
            pond.center.1,
            pond.radius,
            "#5aa9c9",
            r##"opacity="0.55""##,
        );
    }
    for decor in &room.decor {
        circle(
            decor.at.0,
            decor.at.1,
            decor.kind.radius(),
            "#a0522d",
            r##"stroke="#4a2510""##,
        );
    }
    let mut labels = String::new();
    for decor in &room.decor {
        let _ = write!(
            labels,
            r##"<text x="{}" y="{}" font-size="8" fill="#2a1508" text-anchor="middle">{:?}</text>"##,
            x(decor.at.0),
            y(decor.at.1) + 3.0,
            decor.kind
        );
    }
    for obstacle in &room.obstacles {
        if let Obstacle::Pillar { center, radius, .. } = obstacle {
            circle(center.0, center.1, *radius, "#5b5468", r##"stroke="#222""##);
        }
    }
    for post in &room.posts {
        circle(
            post.at.0,
            post.at.1,
            0.5,
            "none",
            r##"stroke="#c0203a" stroke-width="2""##,
        );
    }
    for (id, pos, _) in &plan.spawns {
        let Some((def, foe)) = catalog.entity_def(id) else {
            continue;
        };
        let fill = if foe { "#e0405a" } else { "#f0a030" };
        circle(pos.x, pos.y, def.radius, fill, r##"opacity="0.85""##);
        let short: String = def.id.chars().take(7).collect();
        let _ = write!(
            labels,
            r##"<text x="{}" y="{}" font-size="10" fill="#111" text-anchor="middle">{short}</text>"##,
            x(pos.x),
            y(pos.y) + 3.0
        );
    }
    for post in room.posts.iter().filter(|p| p.role != Role::Any) {
        let _ = write!(
            labels,
            r##"<text x="{}" y="{}" font-size="9" fill="#8a1028" text-anchor="middle">{:?}</text>"##,
            x(post.at.0),
            y(post.at.1) - 9.0,
            post.role
        );
    }
    for obstacle in &room.obstacles {
        if let Obstacle::Wall { points, kind, .. } = obstacle {
            let colour = match kind {
                WallKind::Stone => "#5b5468",
                WallKind::Mirror => "#20c0e0",
                WallKind::Cracked => "#d06020",
                WallKind::Grate => "#8a6a20",
            };
            let points: String = points
                .iter()
                .map(|p| format!("{},{} ", x(p.0), y(p.1)))
                .collect();
            let _ = write!(
                svg,
                r##"<polyline points="{points}" fill="none" stroke="{colour}" stroke-width="6" stroke-linecap="round"/>"##
            );
        }
    }
    for patch in &room.patches {
        let colour = match patch.kind {
            PatchKind::Ice => "#bfeaff",
            PatchKind::Tar => "#3a2a18",
            PatchKind::Boost => "#40d0a0",
            PatchKind::Spike => "#b03030",
        };
        let (cx, cy) = (x(patch.center.0), y(patch.center.1));
        let (hx, hy) = (patch.half.0 * SCALE, patch.half.1 * SCALE);
        let _ = write!(
            svg,
            r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{colour}" opacity="0.45" transform="rotate({} {cx} {cy})"/>"##,
            cx - hx,
            cy - hy,
            hx * 2.0,
            hy * 2.0,
            patch.rotation_deg
        );
    }
    let mut door = |p: (f32, f32), fill: &str| {
        let _ = write!(
            svg,
            r##"<rect x="{}" y="{}" width="{}" height="10" fill="{fill}"/>"##,
            x(p.0) - 2.25 * SCALE,
            y(p.1) - 5.0,
            4.5 * SCALE
        );
    };
    door(room.entrance, "#40a060");
    for &exit in &room.exits {
        door(exit, "#e0b030");
    }
    let _ = write!(
        svg,
        r##"{labels}<text x="10" y="20" font-size="18" fill="#fff">{} — {}</text></svg>"##,
        room.id, room.name
    );
    svg
}
