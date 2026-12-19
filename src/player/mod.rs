//! The skater's view: tall sculptural cloaked traveler on a slate-and-brass hover-disc,
//! spring scarf, aim pointer and dash ring. Shield petals arrive in Phase 5.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::tuning::player as tune;

use crate::mesh::Brush;
use crate::session::Session;
use crate::shading::Surface;
use crate::style::{Style, Tints};
use crate::vfx::Glows;

/// Height of the aim dashes: the level shells fly at and the mouse points at.
const AIM_HEIGHT: f32 = 0.6;
/// Nodes in the flowing scarf ribbon.
const SCARF_NODES: usize = 9;
const SCARF_STEP: f32 = 0.25;

#[derive(Component)]
struct PlayerView;

/// A small brushed-brass/opal bead on the cloak for each fitted mod.
#[derive(Component)]
struct ModStud;

/// One of the 3 orbiting translucent shield petals (diegetic health).
#[derive(Component)]
struct ShieldPetal(usize);

#[derive(Resource)]
struct Scarf {
    nodes: [Vec3; SCARF_NODES],
    vel: [Vec3; SCARF_NODES],
    mesh: Handle<Mesh>,
    ready: bool,
    last_layout: Option<u32>,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_systems(Update, (follow, scarf, ground_marks, studs, petals));
}

fn faceted(mesh: Mesh) -> Mesh {
    mesh.with_duplicated_vertices().with_computed_flat_normals()
}

fn spawn(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let root = commands
        .spawn((PlayerView, Transform::default(), Visibility::default()))
        .id();

    // Three translucent orbiting shield petals (diegetic health, no UI bar).
    let petal_mesh = meshes.add(faceted(Sphere::new(0.18).mesh().ico(0).unwrap()));
    for i in 0..3 {
        let angle = i as f32 * std::f32::consts::TAU / 3.0;
        let p = commands
            .spawn((
                ShieldPetal(i),
                Mesh3d(petal_mesh.clone()),
                MeshMaterial3d(style.shell_next.clone()),
                Transform::from_xyz(angle.cos() * 1.05, 1.48, angle.sin() * 1.05)
                    .with_scale(Vec3::new(0.7, 1.65, 0.35)),
                NotShadowCaster,
                Visibility::Visible,
            ))
            .id();
        commands.entity(root).add_child(p);
    }

    // Soft contact shadow directly under the hovering skiff.
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Circle::new(tune::RADIUS * 1.4))),
        MeshMaterial3d(style.contact_shadow.clone()),
        Transform::from_xyz(0.0, 0.02, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        NotShadowCaster,
    ));

    let mut add_part = |mesh: Mesh, material: &Handle<Surface>, at: Transform| {
        let part = commands
            .spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                at,
                Visibility::default(),
            ))
            .id();
        commands.entity(root).add_child(part);
    };

    // Dark slate octagonal hover-disc with subtle brushed-brass trim rim and glowing edge.
    add_part(
        faceted(
            ConicalFrustum {
                radius_top: tune::RADIUS * 0.90,
                radius_bottom: tune::RADIUS * 1.12,
                height: 0.14,
            }
            .mesh()
            .resolution(8)
            .build(),
        ),
        &style.ink,
        Transform::from_xyz(0.0, 0.12, 0.0),
    );
    add_part(
        Mesh::from(Torus::new(tune::RADIUS * 0.92, tune::RADIUS * 1.03)),
        &style.brass,
        Transform::from_xyz(0.0, 0.18, 0.0),
    );
    add_part(
        Mesh::from(Torus::new(tune::RADIUS * 0.72, tune::RADIUS * 0.80)),
        &style.trim,
        Transform::from_xyz(0.0, 0.21, 0.0),
    );

    // Tall elongated faceted cloak (Journey / Hades inspired verticality).
    add_part(
        faceted(
            ConicalFrustum {
                radius_top: 0.24,
                radius_bottom: 0.52,
                height: 0.84,
            }
            .mesh()
            .resolution(8)
            .build(),
        ),
        &style.player,
        Transform::from_xyz(0.0, 0.62, 0.0),
    );

    // Cool slate shoulder mantle & brushed-brass gorget collar.
    add_part(
        faceted(
            ConicalFrustum {
                radius_top: 0.28,
                radius_bottom: 0.40,
                height: 0.22,
            }
            .mesh()
            .resolution(8)
            .build(),
        ),
        &style.slate,
        Transform::from_xyz(0.0, 0.96, 0.0),
    );
    add_part(
        Mesh::from(Torus::new(0.24, 0.30)),
        &style.brass,
        Transform::from_xyz(0.0, 1.08, 0.0),
    );

    // Sculpted angular hood/helm with dark visor and luminous turquoise aperture slit.
    add_part(
        faceted(
            ConicalFrustum {
                radius_top: 0.18,
                radius_bottom: 0.26,
                height: 0.34,
            }
            .mesh()
            .resolution(6)
            .build(),
        ),
        &style.player,
        Transform::from_xyz(0.0, 1.26, -0.02),
    );
    add_part(
        Mesh::from(Cuboid::new(0.28, 0.10, 0.14)),
        &style.ink,
        Transform::from_xyz(0.0, 1.24, -0.20),
    );
    add_part(
        Mesh::from(Cuboid::new(0.20, 0.035, 0.05)),
        &style.shell_next,
        Transform::from_xyz(0.0, 1.24, -0.26),
    );

    // Sleek brass-and-slate rail launcher along the right flank pointing toward -Z.
    add_part(
        faceted(Cuboid::new(0.13, 0.13, 0.78).into()),
        &style.ink,
        Transform::from_xyz(0.36, 0.78, -0.36),
    );
    add_part(
        faceted(Cuboid::new(0.06, 0.04, 0.80).into()),
        &style.brass,
        Transform::from_xyz(0.36, 0.85, -0.36),
    );
    add_part(
        Mesh::from(Torus::new(0.075, 0.125)),
        &style.shell_next,
        Transform::from_xyz(0.36, 0.78, -0.74).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );

    // Flowing spring-physics scarf mesh in world space.
    let scarf_mesh = meshes.add(Brush::default().mesh());
    commands.spawn((
        Mesh3d(scarf_mesh.clone()),
        MeshMaterial3d(style.paint.clone()),
        NotShadowCaster,
    ));
    commands.insert_resource(Scarf {
        nodes: [Vec3::ZERO; SCARF_NODES],
        vel: [Vec3::ZERO; SCARF_NODES],
        mesh: scarf_mesh,
        ready: false,
        last_layout: None,
    });
}

fn follow(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    view: Single<(&mut Transform, &mut Visibility), With<PlayerView>>,
    style: Res<Style>,
    mut glows: ResMut<Glows>,
) {
    let (mut transform, mut visibility) = view.into_inner();
    let player = &session.game.player;
    let pos = player.prev_pos.lerp(player.pos, fixed.overstep_fraction());
    let bob = (time.elapsed_secs() * 4.2).sin() * 0.035;
    transform.translation = Vec3::new(pos.x, bob, pos.y);
    // A ring of pale light, so the player is never lost in a crowd.
    let tint = LinearRgba::from(style.shell_color).mix(&LinearRgba::WHITE, 0.45);
    glows.floor(pos, 2.1, tint, 0.2);
    transform.look_to(Vec3::new(player.aim.x, 0.0, player.aim.y), Vec3::Y);
    let forward = Vec2::new(player.aim.x, player.aim.y);
    let side = Vec2::new(-forward.y, forward.x);
    let pitch_lean = -(player.vel.dot(forward) / tune::MAX_SPEED).clamp(-1.0, 1.0) * 0.13;
    let roll_lean = -(player.vel.dot(side) / tune::MAX_SPEED).clamp(-1.0, 1.0) * 0.20;
    transform.rotate_local_x(pitch_lean);
    transform.rotate_local_z(roll_lean);

    // Blinks while recovering from a hit; a shimmer shows its own ring instead.
    let hidden =
        player.invuln > 0.0 && player.shimmer <= 0.0 && (time.elapsed_secs() * 12.0).sin() < -0.3;
    visibility.set_if_neq(if hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
}

fn scarf(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut scarf: ResMut<Scarf>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brush: Local<Brush>,
) {
    let player = &session.game.player;
    let pos = player.prev_pos.lerp(player.pos, fixed.overstep_fraction());
    let anchor = Vec3::new(
        pos.x - player.aim.x * 0.22,
        1.04,
        pos.y - player.aim.y * 0.22,
    );
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs().min(0.033);

    if !scarf.ready || scarf.last_layout != Some(session.layout) {
        scarf.ready = true;
        scarf.last_layout = Some(session.layout);
        for i in 0..SCARF_NODES {
            scarf.nodes[i] =
                anchor + Vec3::new(-player.aim.x, 0.0, -player.aim.y) * (i as f32 * SCARF_STEP);
            scarf.vel[i] = Vec3::ZERO;
        }
    }

    scarf.nodes[0] = anchor;
    scarf.vel[0] = Vec3::ZERO;

    let wind_dir = Vec3::new(0.65, 0.0, 0.76);
    for i in 1..SCARF_NODES {
        let wave = (elapsed * 7.2 - i as f32 * 0.8).sin() * 1.3;
        let gust = Vec3::new(
            wind_dir.x * 2.4 - player.aim.x * 1.8,
            wave * 0.50 - 0.60,
            wind_dir.z * 2.4 - player.aim.y * 1.8,
        );
        let flutter = Vec3::new(-wind_dir.z, 0.0, wind_dir.x) * (wave * 0.75);
        scarf.vel[i] += (gust + flutter) * dt;
        scarf.vel[i] *= (1.0 - 5.2 * dt).max(0.0);
        let v = scarf.vel[i];
        scarf.nodes[i] += v * dt;
        scarf.nodes[i].y = scarf.nodes[i].y.clamp(0.32, 1.32);
    }

    for _ in 0..3 {
        scarf.nodes[0] = anchor;
        for i in 1..SCARF_NODES {
            let prev = scarf.nodes[i - 1];
            let delta = scarf.nodes[i] - prev;
            let len = delta.length();
            if len > 1e-4 {
                let target = prev + delta * (SCARF_STEP / len);
                let correction = target - scarf.nodes[i];
                scarf.nodes[i] = target;
                scarf.vel[i] += correction * 6.0;
            }
        }
    }

    let base_col = LinearRgba::from(style.recall_color);
    let tip_col = LinearRgba::from(Color::srgb(0.95, 0.78, 0.44));
    let mut points = Vec::with_capacity(SCARF_NODES);
    for (i, &node) in scarf.nodes.iter().enumerate() {
        let t = i as f32 / (SCARF_NODES - 1) as f32;
        let width = 0.28 * (1.0 - t * 0.52) + 0.04;
        let col = base_col.mix(&tip_col, t * 0.48).with_alpha(0.96 - t * 0.14);
        points.push((node, width, col));
    }

    brush.clear();
    brush.ribbon(&points);
    if let Some(mut mesh) = meshes.get_mut(&scarf.mesh) {
        brush.write(&mut mesh);
    }
}

fn studs(
    mut commands: Commands,
    session: Res<Session>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
    view: Single<Entity, With<PlayerView>>,
    shown: Query<Entity, With<ModStud>>,
    mut built: Local<Vec<Arc<str>>>,
) {
    let mods = &session.game.mods;
    if built.iter().eq(mods.iter().map(|m| &m.id)) {
        return;
    }
    *built = mods.iter().map(|m| m.id.clone()).collect();
    for stud in &shown {
        commands.entity(stud).despawn();
    }
    for (i, kit) in mods.iter().enumerate() {
        let material = kit.color.map_or_else(
            || style.gold.clone(),
            |rgb| tints.get(&mut materials, rgb, 12),
        );
        let angle = (i as f32 - (mods.len() - 1) as f32 / 2.0) * 0.65;
        let at = Vec3::new(angle.sin(), 0.0, angle.cos()) * (tune::RADIUS * 0.72);
        let stud = commands
            .spawn((
                ModStud,
                Mesh3d(meshes.add(Sphere::new(0.10))),
                MeshMaterial3d(material),
                Transform::from_translation(at + Vec3::Y * 0.72),
            ))
            .id();
        commands.entity(*view).add_child(stud);
    }
}

fn ground_marks(
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut gizmos: Gizmos,
) {
    const HEIGHT: f32 = 0.04;
    let game = &session.game;
    let pos = game
        .player
        .prev_pos
        .lerp(game.player.pos, fixed.overstep_fraction());
    let at = |offset: Vec2| Vec3::new(pos.x + offset.x, HEIGHT, pos.y + offset.y);

    // Faint dashes along the assisted shot line.
    let dir = game.shot_direction();
    let faint = style.shell_color.with_alpha(0.75);
    for dash in 0..4 {
        let start = 1.7 + dash as f32 * 0.8;
        let raise = Vec3::Y * (AIM_HEIGHT - HEIGHT);
        gizmos.line(
            at(dir * start) + raise,
            at(dir * (start + 0.35)) + raise,
            faint,
        );
    }

    // A raised gold halo while a shimmer protects.
    if game.player.shimmer > 0.0 {
        for height in [0.6, 1.15] {
            gizmos.circle(
                Isometry3d::new(
                    at(Vec2::ZERO) + Vec3::Y * height,
                    Quat::from_rotation_x(FRAC_PI_2),
                ),
                tune::RADIUS + 0.32,
                Color::srgb(1.0, 0.92, 0.65),
            );
        }
    }

    // A second ring while a catch's burst of speed lasts.
    if game.player.boost > 0.0 {
        gizmos.circle(
            Isometry3d::new(at(Vec2::ZERO), Quat::from_rotation_x(FRAC_PI_2)),
            tune::RADIUS + 0.42,
            style.recall_color,
        );
    }

    // Subtle crisp turquoise-gold wind ring when room-clear haste is active.
    if game.world.cleared {
        gizmos.circle(
            Isometry3d::new(
                at(Vec2::ZERO) + Vec3::Y * 0.03,
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            tune::RADIUS + 0.56,
            Color::srgba(0.24, 0.94, 0.86, 0.48),
        );
    }

    // The ring refills as the dash recharges and vanishes when ready.
    if game.player.cooldown_left > 0.0 {
        let ready = 1.0 - game.player.cooldown_left / tune::DASH_COOLDOWN_SECS;
        let segments = (ready * 32.0).ceil().max(1.0) as usize;
        gizmos.linestrip(
            (0..=segments).map(|i| {
                let angle = i as f32 / segments as f32 * ready * std::f32::consts::TAU;
                at(Vec2::from_angle(angle) * (tune::RADIUS + 0.25))
            }),
            Color::WHITE.with_alpha(0.85),
        );
    }
}

fn petals(
    time: Res<Time>,
    session: Res<Session>,
    mut query: Query<(&ShieldPetal, &mut Transform, &mut Visibility)>,
    mut last_alive: Local<Option<usize>>,
    mut heal_pop: Local<f32>,
) {
    let dt = time.delta_secs().min(0.05);
    let alive = session.game.player.petals as usize;
    if let Some(prev) = *last_alive
        && alive > prev
    {
        *heal_pop = 0.72;
    }
    *last_alive = Some(alive);
    *heal_pop = (*heal_pop - dt).max(0.0);
    let pop_t = (*heal_pop / 0.72).clamp(0.0, 1.0);

    let t = time.elapsed_secs();
    let count = alive.max(1) as f32;
    let orbit_r = 1.05 + pop_t * 0.42;
    let base_scale = Vec3::new(0.7, 1.65, 0.35);
    for (petal, mut at, mut vis) in &mut query {
        if petal.0 < alive {
            *vis = Visibility::Visible;
            let angle = t * (1.35 + pop_t * 3.0) + petal.0 as f32 * std::f32::consts::TAU / count;
            let bob = (t * 2.4 + petal.0 as f32 * 1.9).sin() * 0.08 + pop_t * 0.25;
            at.translation = Vec3::new(angle.cos() * orbit_r, 1.48 + bob, angle.sin() * orbit_r);
            at.rotation = Quat::from_rotation_y(-angle + FRAC_PI_2);
            let boost = if petal.0 + 1 == alive && pop_t > 0.0 {
                1.0 + pop_t * pop_t * 0.65
            } else {
                1.0 + pop_t * 0.18
            };
            at.scale = base_scale * boost;
        } else {
            *vis = Visibility::Hidden;
        }
    }
}
