//! Exit archway gates, glowing floor threshold runners and floating reward emblems.
//! Gates stay low and sit inside the north wall line so they read unmistakably from the
//! tilted 54° camera. When the last foe falls they light up one after another.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::GameContent;
use crate::mesh::{Model, arc, profile};
use crate::session::Session;
use crate::shading::{EditionMat, FxMat, FxMode, Surface, make_edition_mat, make_fx_mat};
use crate::style::Style;
use crate::vfx::ParticleStore;

// The portal shader rounds the upper half of the opening above this joint.
pub(crate) const SPRING: f32 = 1.05;
const RISE: f32 = SPRING / 1.56;
pub(crate) const COURT_HEIGHT: f32 = 1.36;

fn upright() -> Transform {
    Transform::from_rotation(Quat::from_rotation_x(PI * 0.5)).with_scale(Vec3::new(1., 1., RISE))
}

pub(crate) fn arch_trim() -> Mesh {
    arc(18, PI * 0.5, 1.57, 1.66, 0.07).transformed_by(upright())
}

/// Nine cut stones on a recessed bed. The taller courtyard gates use the
/// same opening as the reward gates so the veil fits both silhouettes.
pub(crate) fn stone_arch(style: &Style, sealed: bool) -> Model {
    let mut model = Model::default();
    let trim = if sealed { &style.slate } else { &style.brass };
    for x in [-1.89, 1.89] {
        let foot = Vec3::new(x, 0., 0.);
        model.add(
            &style.wall_top,
            profile(8, &[(0., 0.54), (0.16, 0.54), (0.26, 0.42)]),
            foot,
        );
        model.add(
            &style.wall,
            profile(8, &[(0.26, 0.4), (0.84, 0.34), (0.94, 0.46)]),
            foot,
        );
        model.add(trim, profile(8, &[(0.94, 0.47), (SPRING, 0.47)]), foot);
    }
    let joint = Vec3::Y * SPRING;
    model.add(
        &style.slate,
        arc(18, PI * 0.5, 1.61, 2.12, 0.72).transformed_by(upright()),
        joint,
    );
    for i in -4i32..=4 {
        let key = i == 0;
        let paint = if key {
            trim
        } else if i % 2 == 0 {
            &style.wall_alt
        } else {
            &style.wall_top
        };
        let turn = Transform::from_rotation(Quat::from_rotation_y(i as f32 * PI / 9.));
        let stone = arc(
            2,
            PI / 18. - 0.008,
            1.56,
            if key { 2.46 } else { 2.22 },
            if key { 1.06 } else { 0.88 },
        );
        model.add(
            paint,
            stone.transformed_by(turn).transformed_by(upright()),
            joint,
        );
    }
    model
}

const ORB_BASE_Y: f32 = 1.05;
/// Pull the gate forward inside the north wall face so the whole silhouette is visible.
pub const INSIDE_OFFSET_Z: f32 = 0.55;

/// A beat after the last foe falls, while the view swings towards the doors.
const BEAT: f32 = 0.35;
/// Seconds between one gate lighting and the next.
const STAGGER: f32 = 0.18;
/// When each part of a gate starts, after the gate's turn has come.
const STRIP_AT: f32 = 0.0;
const FLOOR_AT: f32 = 0.1;
const VEIL_AT: f32 = 0.2;
const ORB_AT: f32 = 0.35;
/// The demonstration over the gate comes last, and takes this long to unfold.
pub const STAGE_AT: f32 = 0.55;
pub const STAGE_SECS: f32 = 0.45;

/// Seconds from the clearing being won to the turn of the gate at `door`.
pub fn gate_wait(door: usize) -> f32 {
    BEAT + door as f32 * STAGGER
}

/// From 0 to 1 as `t` does, overshooting a little before it settles.
pub fn pop(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + u * u * (2.70158 * u + 1.70158)
}

/// A part of a gate's open look on its way in.
#[derive(Component)]
struct Arrive {
    /// Seconds since this part's turn came: negative while it waits.
    age: f32,
    secs: f32,
    motion: Motion,
    /// The locked part it takes over from.
    replaces: Option<Entity>,
    /// Where sparks fly as it lands, and their colour.
    splash: Option<(Vec2, Color)>,
}

#[derive(Clone, Copy)]
enum Motion {
    /// Stretches out from nothing along `axes`, holding still the point `pivot` away from its
    /// resting place `rest`.
    Grow { axes: Vec3, pivot: Vec3, rest: Vec3 },
    /// Takes over at full size and swells once.
    Swell,
}

#[derive(Component)]
struct ArchView;

/// A bobbing emblem: its phase.
#[derive(Component)]
struct RewardOrb(f32);

#[derive(Component)]
struct RewardHalo(f32);

#[derive(Component)]
struct ArchLight {
    open: bool,
    phase: f32,
    /// Seconds since the light began to come up: negative while it waits.
    age: f32,
}

#[derive(Default)]
struct ArchState {
    layout: Option<u32>,
    open: bool,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (rebuild, arrive, animate).chain());
}

fn hex_to_color(rgb: [u8; 3]) -> Color {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
}

pub fn reward_color(content: &GameContent, shell: &str, fallback: Color) -> Color {
    content
        .0
        .shell_def(shell)
        .and_then(|d| d.color.as_deref())
        .or_else(|| content.0.mod_def(shell).and_then(|d| d.color.as_deref()))
        .and_then(sim::content::parse_hex)
        .map_or(fallback, hex_to_color)
}

/// Turquoise for a chill way on, amber for a risky one.
pub fn theme_color(risky: bool) -> Color {
    if risky {
        Color::srgb(1.0, 0.62, 0.22)
    } else {
        Color::srgb(0.22, 0.90, 0.84)
    }
}

#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    old_arch: Query<Entity, With<ArchView>>,
    mut state: Local<ArchState>,
) {
    let open = session.game.world.cleared && !session.run.archways.is_empty();
    let moved = state.layout != Some(session.layout);
    // Only doors opening before the player's eyes are animated, not ones found open.
    let lighting = open && !state.open && !moved;
    if moved || state.open != open {
        for entity in &old_arch {
            commands.entity(entity).despawn();
        }
        state.layout = Some(session.layout);
        state.open = open;

        let masonry: Vec<_> = stone_arch(&style, false)
            .0
            .into_iter()
            .map(|(paint, mesh)| (paint, meshes.add(mesh)))
            .collect();
        let inlay_mesh = meshes.add(arch_trim());
        let portal_mesh = meshes.add(Rectangle::new(3.18, SPRING * 2.));
        let runner_mesh = meshes.add(Cuboid::new(3.1, 0.04, 2.35));
        let chevron_mesh = meshes.add(Cuboid::new(1.55, 0.05, 0.24));
        let halo_mesh = meshes.add(
            Torus::new(0.56, 0.62)
                .mesh()
                .major_resolution(8)
                .minor_resolution(4)
                .build(),
        );

        for (i, arch) in session.run.archways.iter().enumerate() {
            let phase = i as f32 * 1.7;
            let theme_color = theme_color(arch.risky);
            let root = commands
                .spawn((
                    ArchView,
                    Transform::from_xyz(arch.pos.x, 0.0, arch.pos.y + INSIDE_OFFSET_Z),
                    Visibility::default(),
                ))
                .id();

            for (paint, mesh) in &masonry {
                commands.entity(root).with_child((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(paint.clone()),
                    Transform::default(),
                ));
            }

            // The parts that change between the locked look and the open one. Lighting spawns
            // both, and each open part retires its locked twin as it arrives.
            let mut spawn_look = |lit: bool| {
                // A twin on its way out sits a hair back, so that the two never flicker.
                let sunk = if lighting && !lit { 0.006 } else { 0.0 };

                // Glowing front inlay strip around the arch.
                let inlay_mat = surfaces.add(StandardMaterial {
                    base_color: if lit {
                        theme_color
                    } else {
                        Color::srgb(0.55, 0.52, 0.46)
                    },
                    emissive: LinearRgba::from(theme_color) * if lit { 2.4 } else { 0.45 },
                    unlit: true,
                    ..default()
                });
                let inlay = commands
                    .spawn((
                        ChildOf(root),
                        Mesh3d(inlay_mesh.clone()),
                        MeshMaterial3d(inlay_mat),
                        Transform::from_xyz(0.0, SPRING, 0.54 - sunk),
                        NotShadowCaster,
                    ))
                    .id();

                // Ground threshold runner extending south into the playable floor.
                let runner_mat = surfaces.add(StandardMaterial {
                    base_color: theme_color.with_alpha(if lit { 0.38 } else { 0.11 }),
                    emissive: LinearRgba::from(theme_color) * if lit { 1.35 } else { 0.18 },
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let runner = commands
                    .spawn((
                        ChildOf(root),
                        Mesh3d(runner_mesh.clone()),
                        MeshMaterial3d(runner_mat),
                        Transform::from_xyz(0.0, 0.025 - sunk, 1.25),
                        NotShadowCaster,
                    ))
                    .id();

                // Twin angled floor chevrons pointing clearly through the gate exit.
                let chev_mat = surfaces.add(StandardMaterial {
                    base_color: theme_color.with_alpha(if lit { 0.85 } else { 0.30 }),
                    emissive: LinearRgba::from(theme_color) * if lit { 2.1 } else { 0.25 },
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let [left, right] = [(-0.56_f32, 0.52), (0.56, -0.52)].map(|(sx, rot)| {
                    commands
                        .spawn((
                            ChildOf(root),
                            Mesh3d(chevron_mesh.clone()),
                            MeshMaterial3d(chev_mat.clone()),
                            Transform::from_xyz(sx, 0.032 - sunk, 1.55)
                                .with_rotation(Quat::from_rotation_y(rot)),
                            NotShadowCaster,
                        ))
                        .id()
                });

                let orb = (!arch.shell.is_empty()).then(|| {
                    // Trinkets use their dedicated geometric relic mesh; shells use the Balatro
                    // edition orb preview.
                    let (core, rim, edition, glow) = if arch.is_mod {
                        let behavior = content
                            .0
                            .mod_def(&arch.shell)
                            .map_or("", |d| d.behavior_id.as_str());
                        (
                            crate::altar::relic_mesh(behavior),
                            None,
                            crate::shells::edition_for_behavior("").0,
                            if lit { 2.0 } else { 0.45 },
                        )
                    } else {
                        let behavior = content
                            .0
                            .shell_def(&arch.shell)
                            .map_or("", |d| d.behavior_id.as_str());
                        let (c, r) = crate::shells::model(behavior, 0.42);
                        (
                            c,
                            Some(r),
                            crate::shells::edition_for_behavior(behavior).0,
                            if lit { 1.65 } else { 0.25 },
                        )
                    };
                    let orb_col = reward_color(&content, &arch.shell, style.shell_color);
                    let orb_mat = editions.add(make_edition_mat(
                        if lit {
                            orb_col
                        } else {
                            orb_col.mix(&Color::srgb(0.45, 0.48, 0.55), 0.48)
                        },
                        LinearRgba::from(orb_col) * glow,
                        0.15,
                        0.60,
                        edition,
                        if lit { 1.45 } else { 0.45 },
                        phase * 0.4,
                    ));
                    let orb = commands
                        .spawn((
                            ChildOf(root),
                            RewardOrb(phase),
                            Mesh3d(meshes.add(core)),
                            MeshMaterial3d(orb_mat),
                            Transform::from_xyz(0.0, ORB_BASE_Y, 1.05),
                        ))
                        .id();

                    if let Some(rim) = rim {
                        commands.entity(orb).with_child((
                            Mesh3d(meshes.add(rim)),
                            MeshMaterial3d(style.brass.clone()),
                        ));
                    }
                    orb
                });
                ([inlay, runner, left, right], orb)
            };
            let locked = lighting.then(|| spawn_look(false));
            let ([inlay, runner, left, right], orb) = spawn_look(open);
            if orb.is_some() {
                commands.entity(root).with_child((
                    RewardHalo(phase),
                    Mesh3d(halo_mesh.clone()),
                    MeshMaterial3d(style.brass.clone()),
                    Transform::from_xyz(0.0, ORB_BASE_Y, 1.05),
                    NotShadowCaster,
                ));
            }
            // Dynamic exit gate beacon light (softly glows at night when locked, blazes when open).
            commands.entity(root).with_child((
                ArchLight {
                    open,
                    phase,
                    age: if lighting {
                        -(gate_wait(i) + VEIL_AT)
                    } else {
                        f32::INFINITY
                    },
                },
                PointLight {
                    color: theme_color,
                    intensity: 0.0,
                    range: if open { 15.0 } else { 8.0 },
                    radius: 0.45,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.45, 1.25),
            ));

            if open {
                let accent = if arch.risky {
                    Color::srgb(1.0, 0.90, 0.55)
                } else {
                    Color::srgb(0.82, 1.0, 0.98)
                };
                // Domain-warped Hades-style swirling astral vortex veil inside every open gate.
                let veil = fx_mats.add(make_fx_mat(
                    theme_color,
                    accent,
                    1.2,
                    FxMode::PortalVeil,
                    0.0,
                    phase,
                    1.15,
                ));
                let veil = commands
                    .spawn((
                        ChildOf(root),
                        Mesh3d(portal_mesh.clone()),
                        MeshMaterial3d(veil),
                        Transform::from_xyz(0.0, SPRING, 0.08),
                        NotShadowCaster,
                    ))
                    .id();

                if let Some(([old_inlay, old_runner, old_left, old_right], old_orb)) = locked {
                    let turn = gate_wait(i);
                    let mut bring_in =
                        |part: Entity, at: f32, secs: f32, motion, replaces, splash| {
                            commands.entity(part).insert((
                                Visibility::Hidden,
                                Arrive {
                                    age: -(turn + at),
                                    secs,
                                    motion,
                                    replaces,
                                    splash,
                                },
                            ));
                        };
                    let grow = |axes, pivot, rest| Motion::Grow { axes, pivot, rest };
                    let strip = grow(Vec3::X, Vec3::ZERO, Vec3::new(0.0, SPRING, 0.54));
                    bring_in(inlay, STRIP_AT, 0.25, strip, Some(old_inlay), None);
                    // Unrolls from the gate into the room.
                    let floor = grow(
                        Vec3::Z,
                        Vec3::new(0.0, 0.0, -1.175),
                        Vec3::new(0.0, 0.025, 1.25),
                    );
                    bring_in(runner, FLOOR_AT, 0.35, floor, Some(old_runner), None);
                    for (part, old, sx) in [(left, old_left, -0.56), (right, old_right, 0.56)] {
                        let arm = grow(Vec3::X, Vec3::ZERO, Vec3::new(sx, 0.032, 1.55));
                        bring_in(part, FLOOR_AT + 0.25, 0.25, arm, Some(old), None);
                    }
                    // Pours down from the keystone.
                    let pour = grow(
                        Vec3::Y,
                        Vec3::new(0.0, SPRING, 0.0),
                        Vec3::new(0.0, SPRING, 0.08),
                    );
                    let foot = Vec2::new(arch.pos.x, arch.pos.y + INSIDE_OFFSET_Z + 0.3);
                    bring_in(veil, VEIL_AT, 0.35, pour, None, Some((foot, theme_color)));
                    if let Some(orb) = orb {
                        bring_in(orb, ORB_AT, 0.4, Motion::Swell, old_orb, None);
                    }
                }
            }
        }
    }
}

fn arrive(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: ResMut<ParticleStore>,
    mut parts: Query<(Entity, &mut Arrive, &mut Transform, &mut Visibility)>,
) {
    for (entity, mut part, mut at, mut visibility) in &mut parts {
        part.age += time.delta_secs();
        if part.age < 0.0 {
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        let t = (part.age / part.secs).min(1.0);
        match part.motion {
            Motion::Grow { axes, pivot, rest } => {
                // Never quite nothing: a flattened mesh has no normals to light.
                let left = (1.0 - t).powi(3).min(0.999);
                let scale = Vec3::ONE - axes * left;
                at.scale = scale;
                at.translation = rest + pivot * (Vec3::ONE - scale);
            }
            Motion::Swell => {
                if let Some(old) = part.replaces.take() {
                    commands.entity(old).try_despawn();
                }
                at.scale = Vec3::splat(1.0 + 0.45 * (t * PI).sin());
            }
        }
        if t >= 1.0 {
            if let Some(old) = part.replaces.take() {
                commands.entity(old).try_despawn();
            }
            if let Some((foot, color)) = part.splash {
                let glow = color.to_linear() * 2.0;
                particles.sparks(foot, 16, 4.0, glow);
                particles.ring(foot, 0.5, 2.6, 0.5, glow, true);
            }
            commands.entity(entity).remove::<Arrive>();
        }
    }
}

fn animate(
    time: Res<Time>,
    day_cycle: Res<crate::style::DayCycle>,
    mut orbs: Query<(&RewardOrb, &mut Transform), Without<RewardHalo>>,
    mut halos: Query<(&RewardHalo, &mut Transform), Without<RewardOrb>>,
    mut lights: Query<(&mut ArchLight, &mut PointLight)>,
) {
    let t = time.elapsed_secs();
    let lamp = day_cycle.lantern_factor(0.05);
    for (orb, mut at) in &mut orbs {
        at.translation.y = ORB_BASE_Y + (t * 2.3 + orb.0).sin() * 0.14;
        at.rotation = Quat::from_rotation_y(t * 1.65 + orb.0) * Quat::from_rotation_x(0.35);
    }
    for (halo, mut at) in &mut halos {
        at.translation.y = ORB_BASE_Y + (t * 2.3 + halo.0).sin() * 0.14;
        at.rotation = Quat::from_rotation_z(t * 1.1 + halo.0) * Quat::from_rotation_x(1.1);
    }
    for (mut arch_light, mut light) in &mut lights {
        arch_light.age += time.delta_secs();
        let pulse = 0.92 + 0.08 * (t * 3.1 + arch_light.phase).sin();
        let locked = 70_000.0 * lamp;
        let wanted = if arch_light.open {
            let up = (arch_light.age / 0.4).clamp(0.0, 1.0);
            locked.lerp(95_000.0 + 185_000.0 * lamp, up) * pulse
        } else {
            locked * pulse
        };
        if (light.intensity - wanted).abs() > 25.0 || (wanted == 0.0 && light.intensity != 0.0) {
            light.intensity = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shading::{Floor, StoneMat};
    use sim::modes::{ChallengeSeal, GameMode};

    #[test]
    fn clearing_with_all_seals_opens_the_gate_without_a_reward_orb() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/content");
        let catalog = sim::registry::Catalog::load(&root).unwrap();
        let shape = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == crate::session::DEFAULT_SHAPE)
            .unwrap();
        let mut session = Session::new(shape, &catalog, crate::session::FIXED_SEED);
        session.run.selected_seals = Default::default();
        for seal in ChallengeSeal::ALL {
            session.run.selected_seals.toggle(seal);
        }
        session.start_mode_run(GameMode::Endless, &catalog);
        assert_eq!(session.run.archways.len(), 1);
        assert!(session.run.archways[0].shell.is_empty());

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Surface>()
            .init_asset::<Floor>()
            .init_asset::<StoneMat>()
            .init_asset::<EditionMat>()
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<FxMat>()
            .insert_resource(session)
            .insert_resource(GameContent(catalog))
            .add_plugins(crate::style::plugin)
            .add_systems(Update, rebuild);
        app.update();
        app.world_mut().resource_mut::<Session>().game.world.cleared = true;
        app.update();
        let world = app.world_mut();
        // Inlay, runner, two chevrons and the portal veil still animate.
        assert_eq!(world.query::<&Arrive>().iter(world).count(), 5);
        assert_eq!(world.query::<&RewardOrb>().iter(world).count(), 0);
    }
}
