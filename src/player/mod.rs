//! Cloaked skater, spring scarf, shield petals, aim pointer and dash ring.

mod apparel;
mod hands;

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::tuning::player as tune;

use crate::mesh::{Brush, Faces, Model, profile};
use crate::session::{Session, gate_sink};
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
    last_back: Vec3,
    in_mirror: bool,
}

// Only the skater keeps moving in the mirror. Accumulate deltas so switching
// between real time and game time never jumps to a different animation phase.
#[derive(Default)]
pub(crate) struct SkaterClock;

pub(crate) fn tick_skater(
    mirror: crate::ui::Mirror,
    session: Res<Session>,
    game: Res<Time>,
    real: Res<Time<Real>>,
    mut clock: ResMut<Time<SkaterClock>>,
) {
    clock.advance_by(if mirror.open(&session) {
        real.delta()
    } else {
        game.delta()
    });
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Time<SkaterClock>>()
        .add_systems(PreUpdate, tick_skater)
        .add_systems(Startup, spawn)
        .add_systems(
            Update,
            (
                follow,
                scarf.after(follow).after(hands::animate),
                hands::animate,
                apparel::dress,
                ground_marks,
                studs,
                petals,
            ),
        );
}

/// An ivory travelling coat on twin runners.
fn runners(s: &Style) -> Model {
    let mut p = Model::default();
    for side in [-1.0_f32, 1.0] {
        let v = |x: f32, y, z| vec3(x * side, y, z);
        let runner = Transform::from_translation(v(0.245, 0.085, 0.015))
            .with_rotation(Quat::from_rotation_y(-side * 0.14))
            .with_scale(vec3(0.18, 1.0, 0.61));
        p.put(
            &s.ink,
            profile(6, &[(0.0, 0.79), (0.07, 1.0), (0.19, 0.81)]),
            runner,
        );
        p.put(&s.trim, profile(6, &[(0.04, 0.99), (0.09, 1.02)]), runner);
        p.strut(
            &s.slate,
            v(0.24, 0.22, 0.0),
            v(0.18, 0.57, 0.06),
            0.14,
            0.17,
        );
    }
    p
}

fn coat(s: &Style) -> Model {
    let mut p = Model::default();
    // A flared, swept-back hem and a broad shoulder mantle.
    let coat = Transform::from_xyz(0.0, 0.26, 0.14)
        .with_rotation(Quat::from_rotation_x(-0.24))
        .with_scale(vec3(0.91, 1.0, 1.05));
    p.put(&s.ink, profile(10, &[(0.0, 0.56), (0.07, 0.55)]), coat);
    p.put(
        &s.brass,
        profile(10, &[(0.055, 0.575), (0.115, 0.56)]),
        coat,
    );
    p.put(
        &s.player,
        profile(10, &[(0.115, 0.56), (0.42, 0.4), (0.68, 0.27)]),
        coat,
    );
    p.stack(&s.slate, 8, &[(0.79, 0.367), (0.94, 0.398), (1.095, 0.26)]);
    p.stack(&s.recall, 8, &[(0.99, 0.32), (1.09, 0.365), (1.16, 0.295)]);
    hood(&mut p, s);
    p
}

/// The cowl is folded over a ridge, with a projecting brow and a recessed mask.
/// Each section runs from the peak down the right cheek and back along the left.
fn hood(p: &mut Model, s: &Style) {
    let section = |peak: Vec3, temple: Vec3, jaw: Vec3| {
        let mirror = |v: Vec3| vec3(-v.x, v.y, v.z);
        [peak, temple, jaw, mirror(jaw), mirror(temple)]
    };
    let brow = section(
        vec3(0.0, 1.61, -0.49),
        vec3(0.32, 1.44, -0.32),
        vec3(0.235, 1.12, -0.205),
    );
    let crown = section(
        vec3(0.0, 1.86, 0.13),
        vec3(0.346, 1.47, 0.085),
        vec3(0.286, 1.12, 0.15),
    );
    let back = section(
        vec3(0.0, 1.47, 0.444),
        vec3(0.196, 1.32, 0.37),
        vec3(0.164, 1.12, 0.296),
    );
    let opening = section(
        vec3(0.0, 1.54, -0.473),
        vec3(0.262, 1.415, -0.324),
        vec3(0.175, 1.135, -0.231),
    );
    let mask = section(
        vec3(0.0, 1.5, -0.35),
        vec3(0.244, 1.395, -0.268),
        vec3(0.165, 1.13, -0.19),
    );
    let mut cloth = Faces::default();
    let mut edge = Faces::default();
    let mut lining = Faces::default();
    for i in 0..5 {
        let j = (i + 1) % 5;
        for (a, b) in [(&brow, &crown), (&crown, &back)] {
            cloth.face(&[a[i], b[i], b[j]]);
            cloth.face(&[a[i], b[j], a[j]]);
        }
        edge.face(&[brow[i], brow[j], opening[j], opening[i]]);
        lining.face(&[opening[i], opening[j], mask[j], mask[i]]);
    }
    let mut end = back;
    end.reverse();
    cloth.face(&end);
    lining.face(&mask);
    p.add(&s.player, cloth.mesh(), Vec3::ZERO);
    p.add(&s.brass, edge.mesh(), Vec3::ZERO);
    p.add(&s.ink, lining.mesh(), Vec3::ZERO);
    for side in [-1.0_f32, 1.0] {
        p.strut(
            &s.shell_next,
            vec3(0.0, 1.32, -0.335),
            vec3(side * 0.148, 1.364, -0.312),
            0.03,
            0.024,
        );
    }
    p.strut(&s.brass, brow[0], crown[0], 0.032, 0.017);
}

fn spawn(mut commands: Commands, style: Res<Style>, mut meshes: ResMut<Assets<Mesh>>) {
    let root = commands
        .spawn((PlayerView, Transform::default(), Visibility::default()))
        .id();

    // Three translucent orbiting shield petals (diegetic health, no UI bar).
    let petal_mesh = meshes.add(profile(5, &[(-0.2, 0.0), (0.035, 0.225), (0.2, 0.0)]));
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

    // Pivot the coat and casting arms together while the runners stay planted.
    let torso = commands
        .spawn((ChildOf(root), Transform::default(), Visibility::default()))
        .id();
    for (parent, model) in [(root, runners(&style)), (torso, coat(&style))] {
        for (paint, mesh) in model.0 {
            let is_cloak = paint == style.player;
            let e = commands
                .spawn((
                    ChildOf(parent),
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(paint),
                ))
                .id();
            if is_cloak {
                commands.entity(e).insert(crate::profiles::CloakPart);
            }
        }
    }
    hands::spawn(&mut commands, torso, &style, &mut meshes);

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
        last_back: Vec3::Z,
        in_mirror: false,
    });
}

fn follow(
    mirror: crate::ui::Mirror,
    time: Res<Time<SkaterClock>>,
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
    let drop_total = crate::session::DROP_IN_SECS;
    let (drop_y, squash) = if session.run.drop_in > 0.0 {
        let p = 1.0 - (session.run.drop_in / drop_total).clamp(0.0, 1.0);
        if p < 0.62 {
            // Fast gravity drop from above onto the sunlit flagstones.
            let t = p / 0.62;
            let height = 5.4 * (1.0 - t * t);
            (
                height,
                Vec3::new(0.92 + 0.08 * t, 1.12 - 0.12 * t, 0.92 + 0.08 * t),
            )
        } else {
            // Crisp elastic landing squash and settle.
            let t = (p - 0.62) / 0.38;
            let pulse = (t * std::f32::consts::PI).sin() * (1.0 - t * 0.35);
            let sy = 1.0 - 0.22 * pulse;
            let sxz = 1.0 + 0.14 * pulse;
            (0.0, Vec3::new(sxz, sy, sxz))
        }
    } else {
        (0.0, Vec3::ONE)
    };
    // Stepping into a courtyard door: up off the floor, turning, and gone into the veil.
    let sink = gate_sink(session.run.transition);
    let gone = sink * sink;
    transform.translation = Vec3::new(pos.x, bob + drop_y + gone * 1.15, pos.y);
    transform.scale = squash * (1.0 - 0.9 * gone);
    // A ring of pale light, so the player is never lost in a crowd.
    let tint = LinearRgba::from(style.shell_color).mix(&LinearRgba::WHITE, 0.45);
    let glow_scale = if drop_y > 0.0 {
        (1.0 + drop_y * 0.16).min(1.8)
    } else {
        1.0
    };
    glows.floor(pos, 2.1 * glow_scale * (1.0 - sink), tint, 0.2);
    transform.look_to(Vec3::new(player.aim.x, 0.0, player.aim.y), Vec3::Y);
    transform.rotate_y(gone * std::f32::consts::TAU * 1.5);
    let forward = Vec2::new(player.aim.x, player.aim.y);
    let side = Vec2::new(-forward.y, forward.x);
    let pitch_lean = -(player.vel.dot(forward) / tune::MAX_SPEED).clamp(-1.0, 1.0) * 0.13;
    let roll_lean = -(player.vel.dot(side) / tune::MAX_SPEED).clamp(-1.0, 1.0) * 0.20;
    transform.rotate_local_x(pitch_lean);
    transform.rotate_local_z(roll_lean);

    if mirror.open(&session) {
        transform.rotation = Quat::from_rotation_y(std::f32::consts::PI + 0.36 + mirror.turn());
        *visibility = Visibility::Inherited;
        return;
    }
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
    mirror: crate::ui::Mirror,
    time: Res<Time<SkaterClock>>,
    skater: Single<&Transform, With<PlayerView>>,
    torso: Single<&Transform, With<hands::Rig>>,
    session: Res<Session>,
    style: Res<Style>,
    mut scarf: ResMut<Scarf>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut brush: Local<Brush>,
) {
    // Attach the first fold to the moving collar, including lean and bob.
    let skater = skater.mul_transform(**torso);
    let anchor = skater.transform_point(vec3(0.0, 1.09, 0.27));
    let back = skater.back().with_y(0.0).normalize_or(Vec3::Z);
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs().min(0.033);

    // A skater shrunk into a door takes the scarf along.
    let dressing = mirror.open(&session);
    if !scarf.ready || scarf.last_layout != Some(session.layout) || skater.scale.x < 0.7 {
        scarf.ready = true;
        scarf.last_layout = Some(session.layout);
        for i in 0..SCARF_NODES {
            scarf.nodes[i] = anchor + back * (i as f32 * SCARF_STEP);
            scarf.vel[i] = Vec3::ZERO;
        }
    } else if dressing || scarf.in_mirror {
        // Carry the existing folds and momentum around the collar, including
        // the abrupt change from aiming to facing the mirror and back.
        let old = scarf.last_back;
        let turn = Quat::from_rotation_y(old.cross(back).y.atan2(old.dot(back)));
        let collar = scarf.nodes[0];
        for i in 2..SCARF_NODES {
            scarf.nodes[i] = anchor + turn * (scarf.nodes[i] - collar);
            scarf.vel[i] = turn * scarf.vel[i];
        }
    }
    scarf.in_mirror = dressing;
    scarf.last_back = back;

    scarf.nodes[0] = anchor;
    scarf.nodes[1] = anchor + back * SCARF_STEP;

    // A cross breeze lets the loose end read beside the shoulders.
    let wind_dir = if dressing {
        back.cross(Vec3::Y) * 1.65
    } else {
        Vec3::new(0.65, 0.0, 0.76)
    };
    for i in 2..SCARF_NODES {
        let wave = (elapsed * 7.2 - i as f32 * 0.8).sin() * 1.3;
        let gust = Vec3::new(
            wind_dir.x * 1.6 + back.x * 2.3,
            wave * 0.50 - 0.60,
            wind_dir.z * 1.6 + back.z * 2.3,
        );
        let flutter = Vec3::new(-wind_dir.z, 0.0, wind_dir.x) * (wave * 0.75);
        scarf.vel[i] += (gust + flutter) * dt;
        scarf.vel[i] *= (1.0 - 5.2 * dt).max(0.0);
        let v = scarf.vel[i];
        scarf.nodes[i] += v * dt;
        scarf.nodes[i].y = scarf.nodes[i].y.clamp(0.32, 1.32);
    }

    for _ in 0..3 {
        for i in 2..SCARF_NODES {
            let prev = scarf.nodes[i - 1];
            let delta = scarf.nodes[i] - prev;
            let len = delta.length();
            if len > 1e-4 {
                let mut target = prev + delta * (SCARF_STEP / len);
                // Keep the loose end outside the shoulders on a sharp turn.
                let offset = (target - skater.translation).with_y(0.0);
                if offset.length_squared() < 0.72 * 0.72 {
                    target += offset.normalize_or(back) * 0.72 - offset;
                }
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
                Mesh3d(meshes.add(profile(6, &[(-0.11, 0.0), (0.0, 0.105), (0.11, 0.0)]))),
                MeshMaterial3d(material),
                Transform::from_translation(at + Vec3::Y * 0.72),
            ))
            .id();
        commands.entity(*view).add_child(stud);
    }
}

fn ground_marks(
    mirror: crate::ui::Mirror,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut gizmos: Gizmos,
) {
    const HEIGHT: f32 = 0.04;
    let game = &session.game;
    if mirror.open(&session) || gate_sink(session.run.transition) > 0.0 {
        return;
    }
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
    mirror: crate::ui::Mirror,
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
    let gone = mirror.open(&session) || gate_sink(session.run.transition) > 0.3;
    for (petal, mut at, mut vis) in &mut query {
        if petal.0 < alive && !gone {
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
