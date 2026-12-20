//! Views of everything in the sim's world: hazards, enemies and dummies, their projectiles and
//! the markings they put on the floor.

mod death;
mod models;

pub use models::rock;

use std::collections::HashSet;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::content::Look;
use sim::entity::{Body, Ink, Mark};
use sim::game::Event;
use sim::world::ShotKind;

use crate::GameContent;
use crate::mesh::{arc, profile};
use crate::session::{Session, SimEvent};
use crate::shading::{
    EditionKind, EditionMat, FxMat, FxMode, LaserMat, Surface, make_edition_mat, make_fx_mat,
    make_laser_mat,
};
use crate::style::{Style, Tints};
use crate::vfx::Glows;

const FLASH_SECS: f32 = 0.1;
/// How high airborne things float.
const HOVER: f32 = 1.0;
/// How high a geyser lifts what it catches.
const LIFT: f32 = 0.9;
/// Height of shots and aim lines.
const LINE_HEIGHT: f32 = 0.6;
const BEAM_HEIGHT: f32 = LINE_HEIGHT + 0.35;

#[derive(Component)]
struct BodyView {
    uid: u32,
    kind: Arc<str>,
    /// The node lifted and tilted above the floor point.
    model: Entity,
    parts: Vec<(Entity, Handle<Surface>)>,
    flash_left: f32,
    flashing: bool,
    has_shields: bool,
    foe_radius: Option<f32>,
    /// Where it was drawn last, for rolling and hopping.
    last: Vec2,
}

#[derive(Component)]
struct VentSpiral {
    mat: Handle<FxMat>,
}

/// One slot of the pool that draws shots, shards, pickups and falling slabs.
#[derive(Component)]
struct Flyer;

/// Dedicated glowing Edition shader pool for enemy projectiles matched by `ShotKind`.
#[derive(Component)]
struct EnemyShotOrb;

/// Most dynamic point lights pooled simultaneously for bullets & shards so dense patterns stay fast.
const MAX_SHOT_LIGHTS: usize = 8;

/// Pooled dynamic point light following active shots/shards closest to the player.
#[derive(Component)]
struct ShotLight;

/// Pooled multi-layer volumetric 3D gacha-style laser assembly for one `world.lasers` segment.
#[derive(Component)]
struct LaserRig {
    core: Entity,
    core_mat: Handle<StandardMaterial>,
    sheath: Entity,
    sheath_mat: Handle<LaserMat>,
    helix: Entity,
    helix_mat: Handle<LaserMat>,
    muzzle_cone: Entity,
    muzzle_sigil: Entity,
    muzzle_sigil_mat: Handle<LaserMat>,
    muzzle_ring: Entity,
    impact_orb: Entity,
    impact_star: Entity,
    impact_star_mat: Handle<LaserMat>,
    muzzle_light: Entity,
    impact_light: Entity,
}

#[derive(Resource)]
struct LaserAssets {
    /// Open-ended cylinder along +Y with height 1.0 and radius 1.0.
    beam_cyl: Handle<Mesh>,
    /// Open-ended tapered flare cone pointing along +Y away from the muzzle.
    flare_cone: Handle<Mesh>,
    /// Double-sided quad facing ±Y (rotated so ±Y aligns with beam direction for sigil aperture).
    sigil_quad: Handle<Mesh>,
    /// Crisp horizontal ground star disc (faces +Y upward toward the camera).
    ground_quad: Handle<Mesh>,
    /// Metallic/energy orbiting framing ring around the muzzle aperture.
    muzzle_torus: Handle<Mesh>,
    /// Glowing impact sphere core.
    orb: Handle<Mesh>,
    core_hot: Handle<StandardMaterial>,
    core_mirrored: Handle<StandardMaterial>,
    core_warn: Handle<StandardMaterial>,
    ring_hot: Handle<StandardMaterial>,
    ring_mirrored: Handle<StandardMaterial>,
}

#[derive(Component)]
struct ThreatRing {
    phase: f32,
}

#[derive(Resource)]
struct FlyerMeshes {
    shot: Handle<Mesh>,
    dart: Handle<Mesh>,
    chime: Handle<Mesh>,
    bastion: Handle<Mesh>,
    prism: Handle<Mesh>,
    shard: Handle<Mesh>,
    pickup: Handle<Mesh>,
    slab: Handle<Mesh>,
}

#[derive(Resource)]
struct ShotMaterials {
    dart: Handle<EditionMat>,
    chime: Handle<EditionMat>,
    bastion: Handle<EditionMat>,
    prism: Handle<EditionMat>,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, flyer_meshes)
        .add_systems(
            Update,
            (death::advance, sync, animate, pulse_affordances).chain(),
        )
        .add_systems(Update, (flyers, lasers, marks));
}

fn sync(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    views: Query<(Entity, &BodyView, &Transform)>,
    mut deaths: death::Deaths,
    mut layout: Local<Option<u32>>,
) {
    let world = &session.game.world;
    let rebuild = *layout != Some(session.layout);
    *layout = Some(session.layout);
    let mut shown = HashSet::new();
    let kills = deaths.read();
    for (entity, view, root) in &views {
        if !rebuild
            && let Some(radius) = view.foe_radius
            && let Some(&pos) = kills.get(&view.uid)
        {
            deaths.spawn(&mut commands, &session, view, root, pos, radius);
        }
        let same = !rebuild
            && world
                .get(view.uid)
                .is_some_and(|e| e.body.kind == view.kind);
        if same {
            shown.insert(view.uid);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for body in world.entities.iter().map(|e| &e.body) {
        if shown.contains(&body.uid) {
            continue;
        }
        // Things that are there to be shot at glow harder.
        let glow = match body.look {
            Look::Crystal | Look::Knot => 7,
            _ => 3,
        };
        let main = body.color.map_or_else(
            || style.target.clone(),
            |rgb| tints.get(&mut materials, rgb, glow),
        );
        let param = |name: &str, default: f32| {
            content
                .0
                .entity_def(&body.kind)
                .and_then(|(def, _)| def.params.get(name).copied())
                .unwrap_or(default)
        };
        let parts = models::build(&models::Shape {
            look: body.look,
            radius: body.radius,
            half_length: body.half_length,
            seed: body.uid,
            main: main.clone(),
            style: &style,
            shield_arc: param("armor_half_deg", 65.0).to_radians(),
            reach: param("reach", 4.0),
        });
        let model = commands
            .spawn((Transform::default(), Visibility::default()))
            .id();
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(paint, mesh)| {
                let mut part = commands.spawn((ChildOf(model), Mesh3d(meshes.add(mesh))));
                match body.look {
                    Look::Crystal if paint == main => {
                        part.insert(MeshMaterial3d(style.crystal_ed.clone()));
                    }
                    Look::Boulder if paint == main => {
                        part.insert(MeshMaterial3d(style.boulder_ed.clone()));
                    }
                    _ => {
                        part.insert(MeshMaterial3d(paint.clone()));
                    }
                }
                (part.id(), paint)
            })
            .collect();
        let root = commands
            .spawn((
                BodyView {
                    uid: body.uid,
                    kind: body.kind.clone(),
                    model,
                    parts,
                    flash_left: 0.0,
                    flashing: false,
                    has_shields: false,
                    foe_radius: body.foe.then_some(body.radius),
                    last: body.pos,
                },
                Transform::from_xyz(body.pos.x, 0.0, body.pos.y),
                Visibility::default(),
            ))
            .add_child(model)
            .id();
        if body.airborne {
            let shadow = commands
                .spawn((
                    Mesh3d(meshes.add(Circle::new(body.radius * 1.15))),
                    MeshMaterial3d(style.contact_shadow.clone()),
                    Transform::from_xyz(0.0, 0.02, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                ))
                .id();
            commands.entity(root).add_child(shadow);
            commands.entity(shadow).insert(NotShadowCaster);
        }

        // Unmistakable enemy threat signature: animated rotating geometric crimson rune on EVERY foe & warden.
        // Neutral hazards NEVER receive a crimson sigil.
        if body.foe {
            let size = body.radius * 3.05;
            let sigil = fx_mats.add(make_fx_mat(
                Color::srgb(1.0, 0.16, 0.34),
                Color::srgb(1.0, 0.62, 0.42),
                1.05,
                FxMode::EnemyRune,
                0.0,
                body.uid as f32 * 0.9,
                1.0,
            ));
            let ring = commands
                .spawn((
                    ThreatRing {
                        phase: body.uid as f32 * 0.9,
                    },
                    Mesh3d(meshes.add(Rectangle::new(size, size))),
                    MeshMaterial3d(sigil),
                    Transform::from_xyz(0.0, 0.042, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ))
                .id();
            commands.entity(root).add_child(ring);

            // Sanctum Wardens also get an outer Balatro Polychrome ground aura ring!
            if matches!(body.look, Look::Bastion | Look::Pendulum | Look::Weaver) {
                let outer_r = body.radius * 1.56;
                let aura_mat = editions.add(make_edition_mat(
                    Color::srgb(0.95, 0.35, 0.55),
                    LinearRgba::new(0.8, 0.15, 0.35, 1.0),
                    0.22,
                    0.65,
                    EditionKind::Polychrome,
                    1.25,
                    body.uid as f32 * 0.3,
                ));
                let aura = commands
                    .spawn((
                        Mesh3d(meshes.add(Annulus::new(outer_r, outer_r + 0.14))),
                        MeshMaterial3d(aura_mat),
                        Transform::from_xyz(0.0, 0.032, 0.0)
                            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                        NotShadowCaster,
                    ))
                    .id();
                commands.entity(root).add_child(aura);
            }
        } else {
            // Diegetic neutral-object affordances using domain-warped FX shaders.
            match body.look {
                Look::Crystal => {
                    if let Some(blast) = body.blast {
                        let size = blast.radius * 1.92;
                        let rune = fx_mats.add(make_fx_mat(
                            Color::srgb(1.0, 0.56, 0.14),
                            Color::srgb(1.0, 0.90, 0.45),
                            0.72,
                            FxMode::BlastRune,
                            0.0,
                            body.uid as f32,
                            1.1,
                        ));
                        let decal = commands
                            .spawn((
                                Mesh3d(meshes.add(Rectangle::new(size, size))),
                                MeshMaterial3d(rune),
                                Transform::from_xyz(0.0, 0.028, 0.0).with_rotation(
                                    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                                ),
                                NotShadowCaster,
                            ))
                            .id();
                        commands.entity(root).add_child(decal);
                    }
                }
                Look::Mirror => {
                    // Holographic Balatro edition pane on reflective mirrors screams "BOUNCE HERE!".
                    let pane_w = body.half_length * 2.0;
                    let holo = editions.add(make_edition_mat(
                        Color::srgb(0.62, 0.94, 1.0),
                        LinearRgba::new(0.18, 0.55, 0.72, 1.0),
                        0.08,
                        0.92,
                        EditionKind::Holographic,
                        1.05,
                        body.uid as f32 * 0.25,
                    ));
                    let pane = commands
                        .spawn((
                            Mesh3d(meshes.add(Cuboid::new(pane_w, 1.05, 0.12))),
                            MeshMaterial3d(holo),
                            Transform::from_xyz(0.0, 0.72, 0.0),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(pane);
                    let cyan = Color::srgb(0.28, 0.92, 0.96);
                    let bar_mat = materials.add(StandardMaterial {
                        base_color: cyan.with_alpha(0.55),
                        emissive: LinearRgba::from(cyan) * 1.25,
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..default()
                    });
                    let bar = commands
                        .spawn((
                            Mesh3d(meshes.add(Cuboid::new(pane_w, 0.03, 0.16))),
                            MeshMaterial3d(bar_mat),
                            Transform::from_xyz(0.0, 0.025, 0.0),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(bar);
                }
                Look::Boulder => {
                    // Neutral silver-cyan base ring marks boulders as movable tools (not foes).
                    let slate = Color::srgb(0.58, 0.84, 0.92);
                    let mat = materials.add(StandardMaterial {
                        base_color: slate.with_alpha(0.32),
                        emissive: LinearRgba::from(slate) * 0.55,
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..default()
                    });
                    let r = body.radius * 1.12;
                    let ring = commands
                        .spawn((
                            Mesh3d(meshes.add(Annulus::new(r, r + 0.08))),
                            MeshMaterial3d(mat),
                            Transform::from_xyz(0.0, 0.022, 0.0)
                                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(ring);
                }
                Look::Vent => {
                    // Swirling domain-warped turquoise plasma/steam vortex inside the vent grate.
                    let size = body.radius * 2.15;
                    let spiral = fx_mats.add(make_fx_mat(
                        Color::srgb(0.16, 0.88, 0.88),
                        Color::srgb(0.84, 1.0, 0.98),
                        0.95,
                        FxMode::ThermalSpiral,
                        0.0,
                        body.uid as f32,
                        1.0,
                    ));
                    let ring = commands
                        .spawn((
                            VentSpiral {
                                mat: spiral.clone(),
                            },
                            Mesh3d(meshes.add(Rectangle::new(size, size))),
                            MeshMaterial3d(spiral),
                            Transform::from_xyz(0.0, 0.036, 0.0)
                                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(ring);
                }
                Look::Knot => {
                    // Drop-zone warning ring ahead of the stake shows where the stone slab lands.
                    let reach = param("reach", 4.0);
                    let slab_r = param("slab_radius", 1.8);
                    let gold = Color::srgb(1.0, 0.74, 0.30);
                    let mat = materials.add(StandardMaterial {
                        base_color: gold.with_alpha(0.32),
                        emissive: LinearRgba::from(gold) * 1.1,
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..default()
                    });
                    let zone = commands
                        .spawn((
                            Mesh3d(meshes.add(Annulus::new(slab_r - 0.10, slab_r))),
                            MeshMaterial3d(mat),
                            Transform::from_xyz(0.0, 0.028, -reach)
                                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(zone);
                }
                Look::Sphere if body.kind.as_ref() == "practice_dummy" => {
                    let calm = Color::srgb(0.84, 0.86, 0.92);
                    let mat = materials.add(StandardMaterial {
                        base_color: calm.with_alpha(0.28),
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..default()
                    });
                    let r = body.radius * 1.12;
                    let ring = commands
                        .spawn((
                            Mesh3d(meshes.add(Annulus::new(r, r + 0.07))),
                            MeshMaterial3d(mat),
                            Transform::from_xyz(0.0, 0.024, 0.0)
                                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                            NotShadowCaster,
                        ))
                        .id();
                    commands.entity(root).add_child(ring);
                }
                _ => {}
            }
        }
    }
}

fn pulse_affordances(
    time: Res<Time>,
    session: Res<Session>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    mut threats: Query<(&ThreatRing, &mut Transform)>,
    vents: Query<&VentSpiral>,
) {
    let t = time.elapsed_secs();
    for (ring, mut at) in &mut threats {
        let s = 1.0 + 0.045 * (t * 3.8 + ring.phase).sin();
        at.scale = Vec3::new(s, s, 1.0);
    }
    let vent_alpha = if session.game.world.cleared {
        0.16
    } else {
        0.95
    };
    for vent in &vents {
        let dirty = fx_mats
            .get(&vent.mat)
            .is_some_and(|m| m.data.color.w != vent_alpha);
        if dirty && let Some(mut mat) = fx_mats.get_mut(&vent.mat) {
            mat.data.color.w = vent_alpha;
        }
    }
}

/// The height and tilt of a body's model above its floor point.
fn pose(body: &Body, time: f32, model: &mut Transform, travelled: Vec2) {
    let phase = body.uid as f32;
    let mut height = if body.airborne {
        HOVER + (time * 2.0 + phase).sin() * 0.12
    } else {
        0.0
    };
    height += LIFT * (body.lift * 3.0).min(1.0);
    match body.look {
        // Rolls rather than turns.
        Look::Boulder => {
            height += body.radius * 0.99;
            let distance = travelled.length();
            if distance > 1e-4 {
                let along = Vec3::new(travelled.x, 0.0, travelled.y) / distance;
                let axis = Dir3::new(Vec3::Y.cross(along)).unwrap_or(Dir3::X);
                model.rotate(Quat::from_axis_angle(*axis, distance / body.radius));
            }
        }
        Look::Bell | Look::Pendulum => height += body.radius * 0.8,
        Look::Pebble if body.vel.length_squared() > 0.2 => {
            height += (time * 9.0 + phase * 1.7).sin().abs() * 0.12;
        }
        _ => {}
    }
    model.translation.y = height;
    if body.look != Look::Boulder {
        let wobble = if body.stun > 0.0 {
            (time * 30.0).sin() * 0.12
        } else {
            0.0
        };
        let swing = match body.look {
            Look::Bell | Look::Pendulum => (time * 2.8 + phase).sin() * 0.13,
            _ => 0.0,
        };
        model.rotation = Quat::from_rotation_z(wobble + swing);
    }
    // A wounded thing sags.
    // Keep gun barrels and laser optics lined up with their projectiles.
    let sag = if body.health < body.max_health && !matches!(body.look, Look::Turret | Look::Lancer)
    {
        0.85
    } else {
        1.0
    };
    model.scale = Vec3::new(1.0, sag, 1.0);
}

#[allow(clippy::too_many_arguments)]
fn animate(
    mut commands: Commands,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut events: MessageReader<SimEvent>,
    mut views: Query<(Entity, &mut BodyView, &mut Transform, &mut Visibility)>,
    mut models: Query<&mut Transform, Without<BodyView>>,
    mut skins: Query<&mut MeshMaterial3d<Surface>>,
    mut glows: ResMut<Glows>,
    mut struck: Local<Vec<u32>>,
) {
    struck.clear();
    for e in events.read() {
        if let Event::Struck { uid, .. } = e.0 {
            struck.push(uid);
        }
    }
    let alpha = fixed.overstep_fraction();
    for (root, mut view, mut transform, mut visibility) in &mut views {
        let Some(body) = session.game.world.get(view.uid).map(|e| &e.body) else {
            continue;
        };
        if !view.has_shields
            && let Some((count, _angle, half_plate)) = body.shield_plates
        {
            view.has_shields = true;
            let ring_r = body.radius + 0.62;
            let barrier_mat = editions.add(make_edition_mat(
                Color::srgb(0.95, 0.34, 0.22),
                LinearRgba::new(1.55, 0.48, 0.20, 1.0),
                0.24,
                0.78,
                EditionKind::Foil,
                1.35,
                body.uid as f32 * 0.17,
            ));
            // The root faces the centre of plate zero. Radial cuts leave the
            // gaps open all the way from the inside rail to the outside edge.
            let slab = meshes.add(arc(5, half_plate, ring_r - 0.17, ring_r + 0.14, 1.52));
            let rail = meshes.add(arc(5, half_plate, ring_r - 0.22, ring_r + 0.2, 0.16));
            let band = meshes.add(arc(5, half_plate, ring_r - 0.19, ring_r + 0.17, 0.24));
            for i in 0..count {
                let turn = Quat::from_rotation_y(std::f32::consts::TAU * i as f32 / count as f32);
                let at = |y| Transform::from_xyz(0.0, y, 0.0).with_rotation(turn);
                for (mesh, paint, y) in [
                    (&slab, &style.ink, 0.9),
                    (&rail, &style.brass, 1.66),
                    (&rail, &style.brass, 0.14),
                ] {
                    commands.spawn((
                        ChildOf(root),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(paint.clone()),
                        at(y),
                    ));
                }
                commands.spawn((
                    ChildOf(root),
                    Mesh3d(band.clone()),
                    MeshMaterial3d(barrier_mat.clone()),
                    at(0.92),
                    NotShadowCaster,
                ));
            }
        }
        let pos = body.prev_pos.lerp(body.pos, alpha);
        // A red pool under everything that means harm.
        if body.foe && body.alive() {
            let tint = LinearRgba::from(style.telegraph_color);
            glows.floor(pos, body.radius * 2.8, tint, 0.2);
        }
        let travelled = pos - view.last;
        view.last = pos;
        let next_pos = Vec3::new(pos.x, 0.0, pos.y);
        if !transform.translation.abs_diff_eq(next_pos, 1e-4) {
            transform.translation = next_pos;
        }
        if body.look != Look::Boulder {
            let dir = Vec3::new(body.facing.x, 0.0, body.facing.y);
            if dir.length_squared() > 1e-6 {
                let mut probe = Transform::IDENTITY;
                probe.look_to(dir, Vec3::Y);
                if !transform.rotation.abs_diff_eq(probe.rotation, 1e-4) {
                    transform.rotation = probe.rotation;
                }
            }
        }
        visibility.set_if_neq(if body.alive() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Ok(mut model) = models.get_mut(view.model) {
            pose(body, time.elapsed_secs(), &mut model, travelled);
        }

        view.flash_left = if struck.contains(&view.uid) {
            FLASH_SECS
        } else {
            (view.flash_left - time.delta_secs()).max(0.0)
        };
        let flashing = view.flash_left > 0.0;
        if flashing == view.flashing {
            continue;
        }
        view.flashing = flashing;
        for (part, normal) in &view.parts {
            if let Ok(mut material) = skins.get_mut(*part) {
                material.0 = if flashing {
                    style.flash.clone()
                } else {
                    normal.clone()
                };
            }
        }
    }
}

fn double_sided_xz_quad(size: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let h = size * 0.5;
    // Two opposing faces so the vertical muzzle charge sigil stays visible from every angle.
    let positions = vec![
        [-h, 0.0, -h],
        [h, 0.0, -h],
        [h, 0.0, h],
        [-h, 0.0, h],
        [-h, 0.0, -h],
        [h, 0.0, -h],
        [h, 0.0, h],
        [-h, 0.0, h],
    ];
    let normals = vec![
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let uvs = vec![
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let indices = vec![0u32, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

fn open_frustum_mesh(radius_bottom: f32, radius_top: f32, height: f32, segs: u32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let half = height * 0.5;
    let slope = (radius_bottom - radius_top) / height;
    let mut positions = Vec::with_capacity((segs as usize + 1) * 2);
    let mut normals = Vec::with_capacity((segs as usize + 1) * 2);
    let mut uvs = Vec::with_capacity((segs as usize + 1) * 2);
    let mut indices = Vec::with_capacity(segs as usize * 6);
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let a = u * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        let n = Vec3::new(c, slope, s).normalize();
        positions.push([radius_top * c, half, radius_top * s]);
        normals.push(n.to_array());
        uvs.push([u, 0.0]);
        positions.push([radius_bottom * c, -half, radius_bottom * s]);
        normals.push(n.to_array());
        uvs.push([u, 1.0]);
    }
    for i in 0..segs {
        let i0 = i * 2;
        let i1 = i0 + 1;
        let i2 = i0 + 2;
        let i3 = i0 + 3;
        indices.extend_from_slice(&[i0, i2, i1, i2, i3, i1]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

fn flyer_meshes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut editions: ResMut<Assets<EditionMat>>,
) {
    commands.insert_resource(LaserAssets {
        beam_cyl: meshes.add(
            Cylinder::new(1.0, 1.0)
                .mesh()
                .resolution(20)
                .without_caps()
                .build(),
        ),
        flare_cone: meshes.add(open_frustum_mesh(0.96, 0.16, 1.0, 20)),
        sigil_quad: meshes.add(double_sided_xz_quad(1.0)),
        ground_quad: meshes.add(Rectangle::new(1.0, 1.0)),
        muzzle_torus: meshes.add(Torus::new(0.42, 0.48).mesh().build()),
        orb: meshes.add(Sphere::new(1.0).mesh().uv(16, 10)),
        core_warn: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.55, 0.78, 0.85),
            emissive: LinearRgba::new(2.6, 0.45, 1.2, 1.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
        core_hot: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.96, 0.98),
            emissive: LinearRgba::new(6.8, 3.2, 4.8, 1.0),
            unlit: true,
            ..default()
        }),
        core_mirrored: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 1.0, 1.0),
            emissive: LinearRgba::new(2.5, 6.2, 6.8, 1.0),
            unlit: true,
            ..default()
        }),
        ring_hot: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.72, 0.35),
            emissive: LinearRgba::new(4.2, 1.8, 0.65, 1.0),
            unlit: true,
            ..default()
        }),
        ring_mirrored: materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 1.0, 1.0),
            emissive: LinearRgba::new(1.1, 4.5, 4.8, 1.0),
            unlit: true,
            ..default()
        }),
    });
    for _ in 0..MAX_SHOT_LIGHTS {
        commands.spawn((
            ShotLight,
            PointLight {
                color: Color::WHITE,
                intensity: 0.0,
                range: 5.5,
                radius: 0.22,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    let dart_mesh = meshes.add(profile(
        6,
        &[(-0.39, 0.13), (-0.22, 0.09), (-0.12, 0.18), (0.39, 0.0)],
    ));
    let chime_mesh = meshes.add(profile(
        8,
        &[(-0.26, 0.0), (-0.1, 0.28), (0.09, 0.25), (0.26, 0.0)],
    ));
    let bastion_mesh = meshes.add(models::rock(0.28, 13));
    let prism_mesh = meshes.add(profile(4, &[(-0.32, 0.0), (-0.07, 0.23), (0.4, 0.0)]));
    commands.insert_resource(FlyerMeshes {
        shot: meshes.add(profile(8, &[(-0.22, 0.0), (0.0, 0.26), (0.22, 0.0)])),
        dart: dart_mesh,
        chime: chime_mesh,
        bastion: bastion_mesh,
        prism: prism_mesh,
        shard: meshes.add(
            profile(4, &[(-0.2, 0.0), (0.0, 0.21), (0.2, 0.0)])
                .rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        ),
        pickup: meshes.add(arc(8, std::f32::consts::PI, 0.22, 0.4, 0.12)),
        slab: meshes.add(models::slab()),
    });
    commands.insert_resource(ShotMaterials {
        dart: editions.add(make_edition_mat(
            Color::srgb(1.0, 0.24, 0.28),
            LinearRgba::new(2.2, 0.42, 0.30, 1.0),
            0.12,
            0.65,
            EditionKind::Holographic,
            1.45,
            0.0,
        )),
        chime: editions.add(make_edition_mat(
            Color::srgb(0.24, 0.92, 0.84),
            LinearRgba::new(0.45, 1.95, 1.65, 1.0),
            0.10,
            0.72,
            EditionKind::Polychrome,
            1.35,
            0.22,
        )),
        bastion: editions.add(make_edition_mat(
            Color::srgb(0.95, 0.36, 0.16),
            LinearRgba::new(2.0, 0.58, 0.18, 1.0),
            0.22,
            0.85,
            EditionKind::Foil,
            1.55,
            0.08,
        )),
        prism: editions.add(make_edition_mat(
            Color::srgb(0.94, 0.38, 1.0),
            LinearRgba::new(1.85, 0.55, 2.35, 1.0),
            0.06,
            0.82,
            EditionKind::Polychrome,
            1.65,
            0.62,
        )),
    });
}

/// Draws the small things that come and go, reusing a pool of entities.
#[allow(clippy::too_many_arguments)]
fn flyers(
    mut commands: Commands,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    day_cycle: Res<crate::style::DayCycle>,
    style: Res<Style>,
    meshes: Res<FlyerMeshes>,
    shot_mats: Res<ShotMaterials>,
    mut pool: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<Surface>,
            &mut Transform,
            &mut Visibility,
        ),
        (With<Flyer>, Without<EnemyShotOrb>, Without<ShotLight>),
    >,
    mut shot_pool: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<EditionMat>,
            &mut Transform,
            &mut Visibility,
        ),
        (With<EnemyShotOrb>, Without<Flyer>, Without<ShotLight>),
    >,
    mut shot_lights: Query<
        (&mut PointLight, &mut Transform, &mut Visibility),
        (With<ShotLight>, Without<Flyer>, Without<EnemyShotOrb>),
    >,
    mut glows: ResMut<Glows>,
) {
    let world = &session.game.world;
    let alpha = fixed.overstep_fraction();
    let player_pos = session.game.player.pos;
    let elapsed = time.elapsed_secs();
    let night_boost = 1.0 + (1.0 - day_cycle.daylight) * 1.15;
    let spin = Quat::from_rotation_y(elapsed * 3.0);
    let fast_spin = Quat::from_rotation_y(elapsed * 6.5) * Quat::from_rotation_x(elapsed * 3.2);
    let at = |p: Vec2, height: f32| Transform::from_xyz(p.x, height, p.y);
    let mut wanted: Vec<(&Handle<Mesh>, &Handle<Surface>, Transform)> = Vec::new();
    let mut enemy_shots: Vec<(&Handle<Mesh>, &Handle<EditionMat>, Transform)> = Vec::new();
    let mut light_candidates: Vec<(f32, Vec2, Color, f32, f32)> = Vec::new();
    for shot in &world.shots {
        let pos = shot.prev_pos.lerp(shot.pos, alpha);
        let dist2 = pos.distance_squared(player_pos);
        if shot.friendly {
            wanted.push((&meshes.shot, &style.shell, at(pos, LINE_HEIGHT)));
            light_candidates.push((dist2, pos, style.shell_color, 44_000.0, 6.2));
        } else {
            let dir = Vec3::new(shot.vel.x, 0.0, shot.vel.y).normalize_or(Vec3::NEG_Z);
            let (mesh, mat, transform, light_col) = match shot.kind {
                ShotKind::Dart => {
                    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
                    (
                        &meshes.dart,
                        &shot_mats.dart,
                        at(pos, LINE_HEIGHT)
                            .with_rotation(rot)
                            .with_scale(Vec3::new(1.0, 1.35, 1.0)),
                        Color::srgb(1.0, 0.28, 0.24),
                    )
                }
                ShotKind::Chime => (
                    &meshes.chime,
                    &shot_mats.chime,
                    at(pos, LINE_HEIGHT)
                        .with_rotation(spin)
                        .with_scale(Vec3::new(1.05, 1.25, 1.05)),
                    Color::srgb(0.24, 0.96, 0.86),
                ),
                ShotKind::Bastion => (
                    &meshes.bastion,
                    &shot_mats.bastion,
                    at(pos, LINE_HEIGHT)
                        .with_rotation(fast_spin)
                        .with_scale(Vec3::splat(1.22)),
                    Color::srgb(1.0, 0.48, 0.16),
                ),
                ShotKind::Prism => {
                    let rot = Quat::from_rotation_arc(Vec3::Y, dir)
                        * Quat::from_rotation_y(elapsed * 7.0);
                    (
                        &meshes.prism,
                        &shot_mats.prism,
                        at(pos, LINE_HEIGHT)
                            .with_rotation(rot)
                            .with_scale(Vec3::new(0.85, 1.45, 0.85)),
                        Color::srgb(0.95, 0.36, 1.0),
                    )
                }
            };
            glows.air(transform.translation, 0.95, light_col.to_linear(), 0.75);
            glows.floor(pos, 1.3, light_col.to_linear(), 0.16);
            enemy_shots.push((mesh, mat, transform));
            light_candidates.push((dist2, pos, light_col, 34_000.0, 5.4));
        }
    }
    for shard in &world.shards {
        let pos = shard.prev_pos.lerp(shard.pos, alpha);
        let mut transform = at(pos, LINE_HEIGHT);
        transform.look_to(Vec3::new(shard.vel.x, 0.0, shard.vel.y), Vec3::Y);
        transform.scale = Vec3::new(0.7, 0.7, 2.0);
        wanted.push((&meshes.shard, &style.gold, transform));
        light_candidates.push((
            pos.distance_squared(player_pos),
            pos,
            Color::srgb(1.0, 0.82, 0.30),
            48_000.0,
            6.5,
        ));
    }
    for pickup in &world.pickups {
        let transform = at(pickup.pos, 0.5).with_rotation(spin * Quat::from_rotation_x(1.2));
        wanted.push((&meshes.pickup, &style.gold, transform));
        let gold = LinearRgba::from(Color::srgb(1.0, 0.75, 0.25));
        glows.air(transform.translation, 0.9, gold, 0.4);
        glows.floor(pickup.pos, 1.4, gold, 0.18);
    }
    for impact in world.impacts.iter().filter(|i| i.warn) {
        let height = (impact.fuse / 0.5).min(1.0) * 2.4 + 0.2;
        wanted.push((&meshes.slab, &style.wall_top, at(impact.pos, height)));
    }

    let mut enemy_iter = enemy_shots.into_iter();
    for (mut mesh, mut mat, mut transform, mut visibility) in &mut shot_pool {
        match enemy_iter.next() {
            Some((new_mesh, new_mat, new_transform)) => {
                if mesh.0 != *new_mesh {
                    mesh.0 = new_mesh.clone();
                }
                if mat.0 != *new_mat {
                    mat.0 = new_mat.clone();
                }
                *transform = new_transform;
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (mesh, mat, transform) in enemy_iter {
        commands.spawn((
            EnemyShotOrb,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            transform,
            Visibility::default(),
            NotShadowCaster,
        ));
    }

    let mut wanted = wanted.into_iter();
    for (mut mesh, mut material, mut transform, mut visibility) in &mut pool {
        match wanted.next() {
            Some((new_mesh, new_material, new_transform)) => {
                if mesh.0 != *new_mesh {
                    mesh.0 = new_mesh.clone();
                }
                if material.0 != *new_material {
                    material.0 = new_material.clone();
                }
                *transform = new_transform;
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (mesh, material, transform) in wanted {
        commands.spawn((
            Flyer,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            transform,
            Visibility::default(),
        ));
    }

    // Prioritize the closest projectiles so every nearby volley paints dynamic colored light on the arena.
    light_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lit = light_candidates.into_iter();
    for (mut light, mut transform, mut vis) in &mut shot_lights {
        match lit.next() {
            Some((_, pos, col, base_lm, range)) => {
                let wanted_lm = base_lm * night_boost;
                if light.color != col {
                    light.color = col;
                }
                if (light.intensity - wanted_lm).abs() > 25.0 {
                    light.intensity = wanted_lm;
                }
                if light.range != range {
                    light.range = range;
                }
                transform.translation = Vec3::new(pos.x, LINE_HEIGHT + 0.12, pos.y);
                vis.set_if_neq(Visibility::Inherited);
            }
            None => {
                if light.intensity != 0.0 {
                    light.intensity = 0.0;
                }
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Draws one marking. `place` maps a floor point and height into the world.
pub fn draw_mark<G: GizmoConfigGroup>(
    gizmos: &mut Gizmos<G>,
    mark: Mark,
    style: &Style,
    scale: f32,
    place: impl Fn(Vec2, f32) -> Vec3,
) {
    let color = |ink: Ink| match ink {
        Ink::Telegraph => style.telegraph_color,
        Ink::Warning => style.telegraph_color.with_alpha(0.75),
        Ink::Wire => Color::srgb(0.55, 1.0, 0.42),
        Ink::Rope => Color::srgba(0.45, 0.3, 0.18, 0.85),
        Ink::Field => Color::srgba(0.6, 0.42, 1.0, 0.75),
        Ink::Puff => style.water_color,
        Ink::Blast => Color::srgb(1.0, 0.55, 0.15),
        Ink::Shimmer => Color::srgb(1.0, 0.95, 0.7),
        Ink::Cushion => Color::srgba(0.75, 0.92, 1.0, 0.8),
    };
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    match mark {
        Mark::Line { a, b, ink } => {
            let (from, to) = match ink {
                // The rope climbs from the knot to the slab it holds.
                Ink::Rope => (place(a, 1.2 * scale), place(b, 2.6 * scale)),
                _ => (place(a, LINE_HEIGHT * scale), place(b, LINE_HEIGHT * scale)),
            };
            gizmos.line(from, to, color(ink));
        }
        Mark::Ring {
            center,
            radius,
            ink,
        } => {
            // A puff stands up as a column.
            let heights: &[f32] = match ink {
                Ink::Puff => &[0.08, 0.5, 0.95],
                Ink::Blast | Ink::Shimmer => &[0.5],
                _ => &[0.07],
            };
            for &height in heights {
                gizmos.circle(
                    Isometry3d::new(place(center, height * scale), flat),
                    radius * scale,
                    color(ink),
                );
            }
        }
    }
}

fn spawn_laser_rig(
    commands: &mut Commands,
    assets: &LaserAssets,
    laser_mats: &mut Assets<LaserMat>,
) -> Entity {
    let dummy_c = LinearRgba::new(2.0, 0.4, 1.2, 1.0);
    let dummy_a = LinearRgba::new(1.0, 0.95, 1.0, 1.0);
    let sheath_mat = laser_mats.add(make_laser_mat(dummy_c, dummy_a, 0.9, 0.0, 8.0, 1.0, 0.0));
    let helix_mat = laser_mats.add(make_laser_mat(dummy_c, dummy_a, 0.95, 1.0, 8.0, 1.0, 0.7));
    let muzzle_sigil_mat =
        laser_mats.add(make_laser_mat(dummy_c, dummy_a, 1.0, 2.0, 1.0, 1.0, 0.3));
    let impact_star_mat = laser_mats.add(make_laser_mat(dummy_c, dummy_a, 1.0, 4.0, 1.0, 1.0, 1.1));

    let core = commands
        .spawn((
            Mesh3d(assets.beam_cyl.clone()),
            MeshMaterial3d(assets.core_hot.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let sheath = commands
        .spawn((
            Mesh3d(assets.beam_cyl.clone()),
            MeshMaterial3d(sheath_mat.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let helix = commands
        .spawn((
            Mesh3d(assets.beam_cyl.clone()),
            MeshMaterial3d(helix_mat.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let muzzle_cone = commands
        .spawn((
            Mesh3d(assets.flare_cone.clone()),
            MeshMaterial3d(sheath_mat.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let muzzle_sigil = commands
        .spawn((
            Mesh3d(assets.sigil_quad.clone()),
            MeshMaterial3d(muzzle_sigil_mat.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let muzzle_ring = commands
        .spawn((
            Mesh3d(assets.muzzle_torus.clone()),
            MeshMaterial3d(assets.ring_hot.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let impact_orb = commands
        .spawn((
            Mesh3d(assets.orb.clone()),
            MeshMaterial3d(assets.core_hot.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let impact_star = commands
        .spawn((
            Mesh3d(assets.ground_quad.clone()),
            MeshMaterial3d(impact_star_mat.clone()),
            Transform::default(),
            NotShadowCaster,
        ))
        .id();
    let muzzle_light = commands
        .spawn((
            PointLight {
                color: Color::srgb(1.0, 0.25, 0.65),
                intensity: 0.0,
                range: 10.5,
                radius: 0.35,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::default(),
        ))
        .id();
    let impact_light = commands
        .spawn((
            PointLight {
                color: Color::srgb(1.0, 0.45, 0.72),
                intensity: 0.0,
                range: 12.0,
                radius: 0.45,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::default(),
        ))
        .id();

    commands
        .spawn((
            LaserRig {
                core,
                core_mat: assets.core_hot.clone(),
                sheath,
                sheath_mat,
                helix,
                helix_mat,
                muzzle_cone,
                muzzle_sigil,
                muzzle_sigil_mat,
                muzzle_ring,
                impact_orb,
                impact_star,
                impact_star_mat,
                muzzle_light,
                impact_light,
            },
            Transform::default(),
            Visibility::Hidden,
        ))
        .add_children(&[
            core,
            sheath,
            helix,
            muzzle_cone,
            muzzle_sigil,
            muzzle_ring,
            impact_orb,
            impact_star,
            muzzle_light,
            impact_light,
        ])
        .id()
}

#[allow(clippy::too_many_arguments)]
fn lasers(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<Session>,
    day_cycle: Res<crate::style::DayCycle>,
    assets: Res<LaserAssets>,
    mut laser_mats: ResMut<Assets<LaserMat>>,
    mut pool: Query<(&mut LaserRig, &mut Visibility)>,
    mut transforms: Query<&mut Transform>,
    mut std_mats: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut lights: Query<&mut PointLight>,
) {
    let t = time.elapsed_secs();
    let pulse = 0.88 + 0.14 * (t * 28.0).sin();
    let slow_pulse = 0.82 + 0.18 * (t * 10.0).sin();
    let night_boost = 1.0 + (1.0 - day_cycle.daylight) * 0.85;
    let beam_y = BEAM_HEIGHT;

    let mut idx = 0usize;
    let mut wanted = session.game.world.lasers.iter();
    for (mut rig, mut vis) in &mut pool {
        let Some(seg) = wanted.next() else {
            vis.set_if_neq(Visibility::Hidden);
            if let Ok(mut l) = lights.get_mut(rig.muzzle_light)
                && l.intensity != 0.0
            {
                l.intensity = 0.0;
            }
            if let Ok(mut l) = lights.get_mut(rig.impact_light)
                && l.intensity != 0.0
            {
                l.intensity = 0.0;
            }
            continue;
        };
        let index = idx;
        idx += 1;
        vis.set_if_neq(Visibility::Inherited);
        let delta = seg.b - seg.a;
        let len = delta.length().max(0.08);
        let dir3 = Vec3::new(delta.x, 0.0, delta.y).normalize_or(Vec3::X);
        let start3 = Vec3::new(seg.a.x, beam_y, seg.a.y);
        let end3 = Vec3::new(seg.b.x, beam_y, seg.b.y);
        let mid3 = (start3 + end3) * 0.5;
        let beam_rot = Quat::from_rotation_arc(Vec3::Y, dir3);

        let (primary, accent, light_col, core_handle, ring_handle) = if seg.mirrored {
            (
                LinearRgba::new(0.28, 3.8, 5.2, 1.0),
                LinearRgba::new(0.95, 1.0, 1.0, 1.0),
                Color::srgb(0.28, 0.92, 1.0),
                assets.core_mirrored.clone(),
                assets.ring_mirrored.clone(),
            )
        } else if seg.hot {
            (
                LinearRgba::new(4.8, 0.32, 2.25, 1.0),
                LinearRgba::new(1.0, 0.90, 0.62, 1.0),
                Color::srgb(1.0, 0.24, 0.62),
                assets.core_hot.clone(),
                assets.ring_hot.clone(),
            )
        } else {
            (
                LinearRgba::new(2.2, 0.22, 0.88, 1.0),
                LinearRgba::new(1.0, 0.72, 0.86, 1.0),
                Color::srgb(1.0, 0.28, 0.60),
                assets.core_warn.clone(),
                assets.ring_hot.clone(),
            )
        };

        if rig.core_mat != core_handle {
            rig.core_mat = core_handle.clone();
            if let Ok(mut m) = std_mats.get_mut(rig.core) {
                m.0 = core_handle.clone();
            }
            if let Ok(mut m) = std_mats.get_mut(rig.impact_orb) {
                m.0 = core_handle;
            }
            if let Ok(mut m) = std_mats.get_mut(rig.muzzle_ring) {
                m.0 = ring_handle;
            }
        }

        let core_r = if seg.hot {
            0.14 * pulse
        } else {
            0.032 * slow_pulse
        };
        let sheath_r = if seg.hot {
            (if seg.mirrored { 0.56 } else { 0.48 }) * pulse
        } else {
            0.22 * slow_pulse
        };
        let helix_r = if seg.hot { sheath_r * 1.38 } else { 0.001 };

        if let Ok(mut tr) = transforms.get_mut(rig.core) {
            tr.translation = mid3;
            tr.rotation = beam_rot;
            tr.scale = Vec3::new(core_r, len, core_r);
        }
        if let Ok(mut tr) = transforms.get_mut(rig.sheath) {
            tr.translation = mid3;
            tr.rotation = beam_rot;
            tr.scale = Vec3::new(sheath_r, len, sheath_r);
        }
        if let Ok(mut tr) = transforms.get_mut(rig.helix) {
            tr.translation = mid3;
            tr.rotation = beam_rot * Quat::from_rotation_y(t * 4.2 + index as f32);
            tr.scale = Vec3::new(helix_r, len, helix_r);
        }
        let cone_scale = if seg.hot { 0.72 * pulse } else { 0.001 };
        if let Ok(mut tr) = transforms.get_mut(rig.muzzle_cone) {
            tr.translation = start3 + dir3 * 0.55;
            tr.rotation = beam_rot;
            tr.scale = Vec3::new(cone_scale, if seg.hot { 1.35 } else { 0.001 }, cone_scale);
        }
        let sigil_size = if seg.hot {
            2.15 * pulse
        } else {
            1.45 * slow_pulse
        };
        if let Ok(mut tr) = transforms.get_mut(rig.muzzle_sigil) {
            tr.translation = start3 + dir3 * 0.14;
            tr.rotation = beam_rot * Quat::from_rotation_y(t * if seg.hot { 3.5 } else { 1.4 });
            tr.scale = Vec3::splat(sigil_size);
        }
        let ring_scale = if seg.hot {
            1.45 * pulse
        } else {
            1.05 * slow_pulse
        };
        if let Ok(mut tr) = transforms.get_mut(rig.muzzle_ring) {
            tr.translation = start3 + dir3 * 0.34;
            tr.rotation = beam_rot * Quat::from_rotation_y(-t * 2.6);
            tr.scale = Vec3::splat(ring_scale);
        }
        let orb_r = if seg.hot {
            0.38 * pulse
        } else {
            0.14 * slow_pulse
        };
        if let Ok(mut tr) = transforms.get_mut(rig.impact_orb) {
            tr.translation = end3;
            tr.rotation = Quat::IDENTITY;
            tr.scale = Vec3::splat(orb_r);
        }
        let star_size = if seg.hot {
            2.85 * pulse
        } else {
            1.25 * slow_pulse
        };
        if let Ok(mut tr) = transforms.get_mut(rig.impact_star) {
            tr.translation = Vec3::new(seg.b.x, 0.06, seg.b.y);
            tr.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
                * Quat::from_rotation_z(-t * if seg.hot { 3.0 } else { 1.2 });
            tr.scale = Vec3::splat(star_size);
        }

        if let Some(mut mat) = laser_mats.get_mut(&rig.sheath_mat) {
            mat.data.color = Vec4::new(
                primary.red,
                primary.green,
                primary.blue,
                if seg.hot { 0.92 } else { 0.58 },
            );
            mat.data.accent = Vec4::new(accent.red, accent.green, accent.blue, t);
            mat.data.params = Vec4::new(
                if seg.hot { 0.0 } else { 3.0 },
                len,
                if seg.hot {
                    1.15 * pulse
                } else {
                    0.85 * slow_pulse
                },
                index as f32 * 0.7,
            );
        }
        if let Some(mut mat) = laser_mats.get_mut(&rig.helix_mat) {
            mat.data.color = Vec4::new(
                primary.red,
                primary.green,
                primary.blue,
                if seg.hot { 0.98 } else { 0.0 },
            );
            mat.data.accent = Vec4::new(accent.red, accent.green, accent.blue, t);
            mat.data.params = Vec4::new(1.0, len, 1.35 * pulse, index as f32 * 1.3);
        }
        if let Some(mut mat) = laser_mats.get_mut(&rig.muzzle_sigil_mat) {
            mat.data.color = Vec4::new(
                primary.red,
                primary.green,
                primary.blue,
                if seg.hot { 1.0 } else { 0.82 },
            );
            mat.data.accent = Vec4::new(accent.red, accent.green, accent.blue, t);
            mat.data.params = Vec4::new(2.0, 1.0, if seg.hot { 1.35 } else { 0.95 }, index as f32);
        }
        if let Some(mut mat) = laser_mats.get_mut(&rig.impact_star_mat) {
            mat.data.color = Vec4::new(
                primary.red,
                primary.green,
                primary.blue,
                if seg.hot { 0.95 } else { 0.55 },
            );
            mat.data.accent = Vec4::new(accent.red, accent.green, accent.blue, t);
            mat.data.params = Vec4::new(4.0, 1.0, if seg.hot { 1.25 } else { 0.7 }, index as f32);
        }

        if let Ok(mut tr) = transforms.get_mut(rig.muzzle_light) {
            tr.translation = start3 + dir3 * 0.5;
        }
        if let Ok(mut l) = lights.get_mut(rig.muzzle_light) {
            l.color = light_col;
            l.intensity = (if seg.hot { 210_000.0 * pulse } else { 65_000.0 }) * night_boost;
        }
        if let Ok(mut tr) = transforms.get_mut(rig.impact_light) {
            tr.translation = end3 - dir3 * 0.35;
        }
        if let Ok(mut l) = lights.get_mut(rig.impact_light) {
            l.color = light_col;
            l.intensity = (if seg.hot { 240_000.0 * pulse } else { 42_000.0 }) * night_boost;
        }
    }
    for _seg in wanted {
        spawn_laser_rig(&mut commands, &assets, &mut laser_mats);
    }
}

fn marks(session: Res<Session>, style: Res<Style>, mut gizmos: Gizmos) {
    for mark in session.game.marks() {
        draw_mark(&mut gizmos, mark, &style, 1.0, |p, height| {
            Vec3::new(p.x, height, p.y)
        });
    }
}
