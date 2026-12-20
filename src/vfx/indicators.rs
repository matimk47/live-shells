//! Hybrid offscreen indicators:
//! - Diegetic floor compass diamonds orbiting the skater pointing to offscreen/sitting shells.
//! - UI-safe directional chevrons pointing to open exit gates and offscreen enemies (scaled up
//!   when few enemies remain, with rotating arrow tips so direction stays unmistakable even when
//!   pushed clear of HUD elements).

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use sim::shell::ShellState;

use crate::camera::PixelMode;
use crate::session::{RunPhase, Session, TransitionPhase};
use crate::style::Style;
use crate::ui::Paused;

const COMPASS_RADIUS: f32 = 2.35;
const EDGE_MARGIN_PX: f32 = 42.0;
const MAX_PIPS: usize = 10;

#[derive(Component)]
struct ShellTick {
    index: usize,
    mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct EdgePip {
    slot: usize,
}

#[derive(Component)]
struct EdgePipCore(usize);

#[derive(Component)]
struct EdgePipArrow(usize);

#[derive(Component)]
struct EdgePipHalo(usize);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup_pips)
        .add_systems(Update, (sync_shell_ticks, update_edge_pips));
}

fn setup_pips(mut commands: Commands) {
    for slot in 0..MAX_PIPS {
        let root = commands
            .spawn((
                EdgePip { slot },
                Node {
                    position_type: PositionType::Absolute,
                    width: px(20.0),
                    height: px(20.0),
                    left: px(0.0),
                    top: px(0.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                GlobalZIndex(20),
                Visibility::Hidden,
            ))
            .id();

        let halo = commands
            .spawn((
                EdgePipHalo(slot),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(24.0),
                    height: px(24.0),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::srgba(1.0, 0.36, 0.42, 0.0)),
                UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4)),
            ))
            .id();

        let core = commands
            .spawn((
                EdgePipCore(slot),
                Node {
                    width: px(12.0),
                    height: px(12.0),
                    border: UiRect::all(px(1.8)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.95, 0.25, 0.35, 0.85)),
                BorderColor::all(Color::srgba(1.0, 0.96, 0.88, 0.9)),
                UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4)),
            ))
            .id();

        // Crisp vector chevron (`┐` rotated to point straight along `dir`) so markers clearly
        // point toward the offscreen enemy even when inset away from HUD corners.
        let arrow = commands
            .spawn((
                EdgePipArrow(slot),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(9.0),
                    height: px(9.0),
                    border: UiRect {
                        left: px(0.0),
                        bottom: px(0.0),
                        top: px(2.5),
                        right: px(2.5),
                    },
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::srgba(1.0, 0.94, 0.80, 0.92)),
                UiTransform::default(),
            ))
            .id();

        commands.entity(root).add_children(&[halo, core, arrow]);
    }
}

fn sync_shell_ticks(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<Session>,
    style: Res<Style>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ticks: Query<(Entity, &ShellTick, &mut Transform, &mut Visibility)>,
    mut built_slots: Local<usize>,
) {
    let count = session.game.shells.len();
    if *built_slots != count {
        for (e, ..) in &ticks {
            commands.entity(e).despawn();
        }
        *built_slots = count;
        let mesh = meshes.add(Cuboid::new(0.24, 0.05, 0.44));
        for i in 0..count {
            let mat = materials.add(StandardMaterial {
                base_color: style.shell_color,
                emissive: LinearRgba::from(style.shell_color) * 1.6,
                unlit: true,
                ..default()
            });
            commands.spawn((
                ShellTick {
                    index: i,
                    mat: mat.clone(),
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
            ));
        }
        return;
    }

    let (cam, cam_xform) = camera.into_inner();
    let vp_size = cam
        .logical_viewport_size()
        .unwrap_or(Vec2::new(1280.0, 720.0));
    let player = session.game.player.pos;
    let pulse = 1.0 + (time.elapsed_secs() * 6.5).sin() * 0.14;

    for (_, tick, mut transform, mut vis) in &mut ticks {
        let Some(shell) = session.game.shells.get(tick.index) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        if !shell.is_out() {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let dist = shell.pos.distance(player);
        // A thirtieth of the height, whatever the size being drawn to.
        let margin = vp_size.y / 30.0;
        let offscreen = cam
            .world_to_viewport(cam_xform, Vec3::new(shell.pos.x, 0.5, shell.pos.y))
            .map_or(true, |vp| {
                vp.x < margin
                    || vp.x > vp_size.x - margin
                    || vp.y < margin
                    || vp.y > vp_size.y - margin
            });
        // Show the diegetic floor tick whenever a shell rests beyond 7m or sits offscreen.
        if !offscreen && dist < 7.5 && shell.state != ShellState::Sitting {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let dir = (shell.pos - player).normalize_or(Vec2::NEG_Y);
        let yaw = -dir.x.atan2(-dir.y);
        let orbit = player + dir * COMPASS_RADIUS;
        let sc = if offscreen { 1.15 * pulse } else { 0.85 };
        transform.translation = Vec3::new(orbit.x, 0.16, orbit.y);
        transform.rotation = Quat::from_rotation_y(yaw);
        transform.scale = Vec3::new(sc, 1.0, sc * if offscreen { 1.3 } else { 1.0 });
        vis.set_if_neq(Visibility::Inherited);

        let kit_col = session
            .game
            .kits
            .get(tick.index)
            .and_then(|k| k.color)
            .map(|rgb| Color::srgb_u8(rgb[0], rgb[1], rgb[2]))
            .unwrap_or(style.shell_color);
        let tint = if shell.supercharged || shell.overdrive {
            Color::srgb(1.0, 0.85, 0.25)
        } else if shell.state == ShellState::Recalling {
            style.recall_color
        } else {
            kit_col
        };
        let emissive = LinearRgba::from(tint) * if offscreen { 2.2 } else { 1.35 };
        let needs_update = materials
            .get(&tick.mat)
            .is_some_and(|m| m.base_color != tint || m.emissive != emissive);
        if needs_update && let Some(mut mat) = materials.get_mut(&tick.mat) {
            mat.base_color = tint;
            mat.emissive = emissive;
        }
    }
}

/// Scales up enemy edge markers when only a few living enemies remain.
fn scarcity_scale(total_foes: usize) -> f32 {
    match total_foes {
        0 => 1.0,
        1 => 2.05,
        2 => 1.65,
        3 => 1.35,
        _ => 1.0,
    }
}

fn ui_exclusion_rects(vp_size: Vec2, combo_active: bool, cleared: bool) -> ([Rect; 4], usize) {
    let cx = vp_size.x * 0.5;
    let rects = [
        // Top-left HealthHud gems.
        Rect::new(0.0, 0.0, 190.0, 84.0),
        // Top-right ScoreHud (+ ClearedBadge when room is cleared).
        Rect::new(
            vp_size.x - 172.0,
            0.0,
            vp_size.x,
            if cleared { 108.0 } else { 78.0 },
        ),
        // Bottom-center ClipHud shell dock.
        Rect::new(cx - 182.0, vp_size.y - 112.0, cx + 182.0, vp_size.y),
        Rect::new(cx - 108.0, 0.0, cx + 108.0, 86.0),
    ];
    (rects, if combo_active { 4 } else { 3 })
}

/// Pushes a marker position outside every HUD exclusion rect while staying on screen.
fn avoid_ui(mut pos: Vec2, radius: f32, rects: &[Rect], vp_size: Vec2) -> Vec2 {
    let center = vp_size * 0.5;
    let min_x = EDGE_MARGIN_PX;
    let max_x = (vp_size.x - EDGE_MARGIN_PX).max(min_x);
    let min_y = EDGE_MARGIN_PX;
    let max_y = (vp_size.y - EDGE_MARGIN_PX).max(min_y);
    let pad = radius + 12.0;

    for _ in 0..4 {
        let mut moved = false;
        for rect in rects {
            let x0 = rect.min.x - pad;
            let x1 = rect.max.x + pad;
            let y0 = rect.min.y - pad;
            let y1 = rect.max.y + pad;
            if pos.x > x0 && pos.x < x1 && pos.y > y0 && pos.y < y1 {
                // Pick the smallest push that stays inside the screen margin.
                let candidates = [
                    Vec2::new(pos.x, y0),
                    Vec2::new(pos.x, y1),
                    Vec2::new(x0, pos.y),
                    Vec2::new(x1, pos.y),
                ];
                let best = candidates
                    .into_iter()
                    .filter(|c| c.x >= min_x && c.x <= max_x && c.y >= min_y && c.y <= max_y)
                    .min_by(|a, b| a.distance_squared(pos).total_cmp(&b.distance_squared(pos)));
                pos = match best {
                    Some(c) => c,
                    None => pos.lerp(center, 0.25),
                };
                moved = true;
            }
        }
        pos.x = pos.x.clamp(min_x, max_x);
        pos.y = pos.y.clamp(min_y, max_y);
        if !moved {
            break;
        }
    }
    pos
}

struct PipTarget {
    pos: Vec2,
    color: Color,
    border: Color,
    arrow_color: Color,
    size: f32,
    show_halo: bool,
    halo_color: Color,
}

#[derive(Clone, Copy)]
struct PlacedPip {
    center: Vec2,
    dir: Vec2,
    color: Color,
    border: Color,
    arrow_color: Color,
    size: f32,
    show_halo: bool,
    halo_color: Color,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_edge_pips(
    ui_scale: Res<UiScale>,
    window: Query<&Window, With<PrimaryWindow>>,
    pixel: Res<PixelMode>,
    time: Res<Time>,
    paused: Res<Paused>,
    session: Res<Session>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut pips: Query<(&EdgePip, &mut Node, &mut Visibility)>,
    mut cores: Query<
        (
            &EdgePipCore,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        (
            Without<EdgePip>,
            Without<EdgePipArrow>,
            Without<EdgePipHalo>,
        ),
    >,
    mut arrows: Query<
        (&EdgePipArrow, &mut Node, &mut BorderColor, &mut UiTransform),
        (Without<EdgePip>, Without<EdgePipCore>, Without<EdgePipHalo>),
    >,
    mut halos: Query<
        (&EdgePipHalo, &mut Node, &mut BorderColor, &mut Visibility),
        (
            Without<EdgePip>,
            Without<EdgePipCore>,
            Without<EdgePipArrow>,
        ),
    >,
) {
    // The markers sit above the iris, so they wait for a door to be walked through.
    let through_a_door = matches!(
        session.run.transition,
        TransitionPhase::GateIn { .. } | TransitionPhase::GateOut { .. }
    );
    if paused.0 || through_a_door || session.run.phase != RunPhase::Playing {
        for (_, _, mut vis) in &mut pips {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    }

    let (cam, cam_xform) = camera.into_inner();
    // The pips are UI nodes, so everything here is measured in scaled UI pixels.
    let unit = ui_scale.0.max(0.1);
    // In Pixel Mode the camera draws to a small image, so map its points back to the window.
    let window_size = window.single().map_or(Vec2::new(1280.0, 720.0), |w| {
        Vec2::new(w.width(), w.height())
    });
    let vp_size = window_size / unit;
    let on_screen = |at: Vec3| {
        cam.world_to_viewport(cam_xform, at)
            .map(|vp| pixel.to_window(vp, window_size) / unit)
    };
    let center = vp_size * 0.5;
    let half_w = (center.x - EDGE_MARGIN_PX).max(40.0);
    let half_h = (center.y - EDGE_MARGIN_PX).max(40.0);
    let t = time.elapsed_secs();
    let pulse = 0.88 + 0.12 * (t * 5.2).sin();
    let alert_pulse = 0.84 + 0.24 * (t * 7.8).sin().abs();

    let mut targets: Vec<PipTarget> = Vec::new();
    let is_offscreen = |pos: Vec2| -> Option<Vec2> {
        let vp = on_screen(Vec3::new(pos.x, 0.6, pos.y)).ok()?;
        let out = vp.x < 18.0 || vp.x > vp_size.x - 18.0 || vp.y < 18.0 || vp.y > vp_size.y - 18.0;
        out.then_some(vp)
    };

    // 1) Open exit gates when room is cleared (highest priority!).
    if session.game.world.cleared {
        for arch in &session.run.archways {
            if is_offscreen(arch.pos).is_some() {
                let col = if arch.risky {
                    Color::srgba(1.0, 0.62, 0.20, 0.95)
                } else {
                    Color::srgba(0.22, 0.92, 0.85, 0.95)
                };
                targets.push(PipTarget {
                    pos: arch.pos,
                    color: col,
                    border: Color::srgba(1.0, 0.98, 0.90, 0.92),
                    arrow_color: col.mix(&Color::WHITE, 0.45),
                    size: 18.0 * pulse,
                    show_halo: true,
                    halo_color: col.with_alpha(0.55),
                });
            }
        }
    }

    // 2) Nearest offscreen living enemies (larger & brighter when few enemies remain!).
    let player = session.game.player.pos;
    let total_foes = session.game.world.bodies().filter(|b| b.foe).count();
    let few_scale = scarcity_scale(total_foes);
    let few_left = total_foes > 0 && total_foes <= 3;

    let mut foes: Vec<(f32, Vec2)> = session
        .game
        .world
        .bodies()
        .filter(|b| b.foe && is_offscreen(b.pos).is_some())
        .map(|b| (b.pos.distance(player), b.pos))
        .collect();
    foes.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (dist, pos) in foes.into_iter().take(6) {
        if targets.len() >= MAX_PIPS {
            break;
        }
        let close = (1.0 - ((dist - 12.0) / 36.0).clamp(0.0, 1.0)) * 0.42 + 0.58;
        let base_size = 11.5 + 4.5 * close;
        let size = (base_size * few_scale * if few_left { alert_pulse } else { pulse }).min(36.0);
        let core_col = if few_left {
            Color::srgba(1.0, 0.22, 0.34, 0.95)
        } else {
            Color::srgba(0.98, 0.22, 0.34, 0.84 * close)
        };
        let border_col = if total_foes == 1 {
            Color::srgba(1.0, 0.82, 0.24, 0.98)
        } else {
            Color::srgba(0.14, 0.12, 0.20, 0.90)
        };
        targets.push(PipTarget {
            pos,
            color: core_col,
            border: border_col,
            arrow_color: if total_foes == 1 {
                Color::srgba(1.0, 0.62, 0.10, 0.98)
            } else {
                Color::srgba(0.88, 0.12, 0.26, 0.96)
            },
            size,
            show_halo: few_left,
            halo_color: core_col.with_alpha(0.45 + 0.35 * (t * 6.0).sin().abs()),
        });
    }

    let combo_active = session.game.combo >= 2
        && (session.game.tunables.combo_decay_secs.is_none() || session.game.combo_timer > 0.0);
    let (ui_rects, ui_rect_count) =
        ui_exclusion_rects(vp_size, combo_active, session.game.world.cleared);
    let ui_rects = &ui_rects[..ui_rect_count];
    let mut placed = Vec::with_capacity(targets.len());
    for target in &targets {
        let Ok(vp) = on_screen(Vec3::new(target.pos.x, 0.6, target.pos.y)) else {
            continue;
        };
        let dir = (vp - center).normalize_or(Vec2::NEG_Y);
        let tx = if dir.x.abs() > 1e-4 {
            half_w / dir.x.abs()
        } else {
            f32::INFINITY
        };
        let ty = if dir.y.abs() > 1e-4 {
            half_h / dir.y.abs()
        } else {
            f32::INFINITY
        };
        let raw_edge = center + dir * tx.min(ty);
        let safe_pos = avoid_ui(raw_edge, target.size * 0.85, ui_rects, vp_size);
        placed.push(PlacedPip {
            center: safe_pos,
            dir,
            color: target.color,
            border: target.border,
            arrow_color: target.arrow_color,
            size: target.size,
            show_halo: target.show_halo,
            halo_color: target.halo_color,
        });
    }

    for (pip, mut node, mut vis) in &mut pips {
        if let Some(p) = placed.get(pip.slot) {
            let box_size = p.size * 1.9;
            node.left = px(p.center.x - box_size * 0.5);
            node.top = px(p.center.y - box_size * 0.5);
            node.width = px(box_size);
            node.height = px(box_size);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
    for (core, mut node, mut bg, mut border) in &mut cores {
        if let Some(p) = placed.get(core.0) {
            let inner = (p.size * 0.82).max(8.0);
            node.width = px(inner);
            node.height = px(inner);
            node.border = UiRect::all(px(if p.show_halo { 2.0 } else { 1.5 }));
            bg.0 = p.color;
            *border = BorderColor::all(p.border);
        }
    }
    for (arrow, mut node, mut border, mut xform) in &mut arrows {
        if let Some(p) = placed.get(arrow.0) {
            let box_size = p.size * 1.9;
            let arrow_size = (p.size * 0.66).clamp(10.0, 21.0);
            let reach = p.size * 0.48;
            let offset = p.dir * reach;
            node.width = px(arrow_size);
            node.height = px(arrow_size);
            node.left = px(box_size * 0.5 + offset.x - arrow_size * 0.5);
            node.top = px(box_size * 0.5 + offset.y - arrow_size * 0.5);
            let thick = (p.size * 0.18).clamp(2.8, 4.6);
            node.border = UiRect {
                left: px(0.0),
                bottom: px(0.0),
                top: px(thick),
                right: px(thick),
            };
            *border = BorderColor::all(p.arrow_color);
            // Unrotated `top + right` corner points at (-FRAC_PI_4); shift by +FRAC_PI_4 to align with `dir`.
            xform.rotation = Rot2::radians(p.dir.y.atan2(p.dir.x) + std::f32::consts::FRAC_PI_4);
        }
    }
    for (halo, mut node, mut border, mut vis) in &mut halos {
        if let Some(p) = placed.get(halo.0)
            && p.show_halo
        {
            let h_size = p.size * (1.28 + 0.18 * (t * 6.0).sin().abs());
            node.width = px(h_size);
            node.height = px(h_size);
            *border = BorderColor::all(p.halo_color);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scarcity_scale_enlarges_markers_for_last_three_enemies() {
        assert_eq!(scarcity_scale(5), 1.0);
        assert!(scarcity_scale(3) > scarcity_scale(4));
        assert!(scarcity_scale(2) > scarcity_scale(3));
        assert!(scarcity_scale(1) >= 2.0);
    }

    #[test]
    fn avoid_ui_pushes_markers_clear_of_hud_rects() {
        let vp = Vec2::new(1280.0, 720.0);
        let (rects, count) = ui_exclusion_rects(vp, true, true);
        let rects = &rects[..count];
        // Right inside top-left HealthHud, top-center ComboHud, top-right ScoreHud, bottom-center ClipHud.
        for bad in [
            Vec2::new(42.0, 42.0),
            Vec2::new(640.0, 42.0),
            Vec2::new(1238.0, 42.0),
            Vec2::new(640.0, 678.0),
        ] {
            let safe = avoid_ui(bad, 14.0, rects, vp);
            for rect in rects {
                let inside = safe.x > rect.min.x
                    && safe.x < rect.max.x
                    && safe.y > rect.min.y
                    && safe.y < rect.max.y;
                assert!(
                    !inside,
                    "marker pushed from {bad} landed inside HUD rect {rect:?} at {safe}"
                );
            }
        }
    }
}
