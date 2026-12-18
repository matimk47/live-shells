//! Views of everything in the sim's world: hazards, enemies and dummies, their projectiles and
//! the markings they put on the floor.

mod models;

pub use models::rock;

use std::collections::HashSet;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::content::Look;
use sim::entity::{Body, Ink, Mark};
use sim::game::Event;

use crate::GameContent;
use crate::session::{Session, SimEvent};
use crate::shading::Surface;
use crate::style::{Style, Tints, outline};

const FLASH_SECS: f32 = 0.1;
/// How high airborne things float.
const HOVER: f32 = 1.0;
/// How high a geyser lifts what it catches.
const LIFT: f32 = 0.9;
/// Height that lines across the air are drawn at: where shells fly.
const LINE_HEIGHT: f32 = 0.6;

#[derive(Component)]
struct BodyView {
    uid: u32,
    kind: Arc<str>,
    /// The node lifted and tilted above the floor point.
    model: Entity,
    parts: Vec<(Entity, Handle<Surface>)>,
    flash_left: f32,
    flashing: bool,
    /// Where it was drawn last, for rolling and hopping.
    last: Vec2,
}

/// One slot of the pool that draws shots, shards, pickups and falling slabs.
#[derive(Component)]
struct Flyer;

#[derive(Resource)]
struct FlyerMeshes {
    shot: Handle<Mesh>,
    shard: Handle<Mesh>,
    pickup: Handle<Mesh>,
    slab: Handle<Mesh>,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, flyer_meshes)
        .add_systems(Update, (sync, animate).chain())
        .add_systems(Update, (flyers, marks));
}

fn sync(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut tints: ResMut<Tints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Surface>>,
    views: Query<(Entity, &BodyView)>,
    mut layout: Local<Option<u32>>,
) {
    let world = &session.game.world;
    let rebuild = *layout != Some(session.layout);
    *layout = Some(session.layout);
    let mut shown = HashSet::new();
    for (entity, view) in &views {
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
            main,
            style: &style,
            shield_arc: param("armor_half_deg", 65.0).to_radians(),
            reach: param("reach", 4.0),
        });
        let model = commands
            .spawn((Transform::default(), Visibility::default()))
            .id();
        let parts: Vec<_> = parts
            .into_iter()
            .map(|part| {
                let id = commands
                    .spawn((
                        MeshMaterial3d(part.material.clone()),
                        part.transform,
                        Visibility::default(),
                    ))
                    .id();
                // Ink and glints are details drawn on top of something already outlined.
                if part.material != style.ink && part.material != style.flash {
                    outline(&mut commands, &mut meshes, &style, id, &part.mesh);
                }
                commands.entity(id).insert(Mesh3d(meshes.add(part.mesh)));
                commands.entity(model).add_child(id);
                (id, part.material)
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
            height += body.radius * 0.92;
            let distance = travelled.length();
            if distance > 1e-4 {
                let along = Vec3::new(travelled.x, 0.0, travelled.y) / distance;
                let axis = Dir3::new(Vec3::Y.cross(along)).unwrap_or(Dir3::X);
                model.rotate(Quat::from_axis_angle(*axis, distance / body.radius));
            }
        }
        Look::Bell => height += body.radius * 0.8,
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
        model.rotation = Quat::from_rotation_z(wobble);
    }
    // A wounded thing sags.
    let sag = if body.health < body.max_health {
        0.75
    } else {
        1.0
    };
    model.scale = Vec3::new(1.0, sag, 1.0);
}

fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    mut events: MessageReader<SimEvent>,
    mut views: Query<(&mut BodyView, &mut Transform, &mut Visibility)>,
    mut models: Query<&mut Transform, Without<BodyView>>,
    mut skins: Query<&mut MeshMaterial3d<Surface>>,
) {
    let struck: HashSet<u32> = events
        .read()
        .filter_map(|e| match e.0 {
            Event::Struck { uid, .. } => Some(uid),
            _ => None,
        })
        .collect();
    let alpha = fixed.overstep_fraction();
    for (mut view, mut transform, mut visibility) in &mut views {
        let Some(body) = session.game.world.get(view.uid).map(|e| &e.body) else {
            continue;
        };
        let pos = body.prev_pos.lerp(body.pos, alpha);
        let travelled = pos - view.last;
        view.last = pos;
        transform.translation = Vec3::new(pos.x, 0.0, pos.y);
        if body.look != Look::Boulder {
            transform.look_to(Vec3::new(body.facing.x, 0.0, body.facing.y), Vec3::Y);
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

fn flyer_meshes(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(FlyerMeshes {
        shot: meshes.add(Sphere::new(0.24)),
        shard: meshes.add(models::rock(0.2, 3)),
        pickup: meshes.add(Torus::new(0.22, 0.4)),
        slab: meshes.add(Cuboid::new(1.5, 0.35, 1.5)),
    });
}

/// Draws the small things that come and go, reusing a pool of entities.
fn flyers(
    mut commands: Commands,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    style: Res<Style>,
    meshes: Res<FlyerMeshes>,
    mut pool: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<Surface>,
            &mut Transform,
            &mut Visibility,
        ),
        With<Flyer>,
    >,
) {
    let world = &session.game.world;
    let alpha = fixed.overstep_fraction();
    let spin = Quat::from_rotation_y(time.elapsed_secs() * 3.0);
    let at = |p: Vec2, height: f32| Transform::from_xyz(p.x, height, p.y);
    let mut wanted = Vec::new();
    for shot in &world.shots {
        let material = if shot.friendly {
            &style.shell
        } else {
            &style.target
        };
        let pos = shot.prev_pos.lerp(shot.pos, alpha);
        wanted.push((&meshes.shot, material, at(pos, LINE_HEIGHT)));
    }
    for shard in &world.shards {
        let pos = shard.prev_pos.lerp(shard.pos, alpha);
        let mut transform = at(pos, LINE_HEIGHT);
        transform.look_to(Vec3::new(shard.vel.x, 0.0, shard.vel.y), Vec3::Y);
        transform.scale = Vec3::new(0.7, 0.7, 2.0);
        wanted.push((&meshes.shard, &style.gold, transform));
    }
    for pickup in &world.pickups {
        let transform = at(pickup.pos, 0.5).with_rotation(spin * Quat::from_rotation_x(1.2));
        wanted.push((&meshes.pickup, &style.gold, transform));
    }
    for impact in world.impacts.iter().filter(|i| i.warn) {
        let height = (impact.fuse / 0.5).min(1.0) * 2.4 + 0.2;
        wanted.push((&meshes.slab, &style.wall_top, at(impact.pos, height)));
    }

    let mut wanted = wanted.into_iter();
    for (mut mesh, mut material, mut transform, mut visibility) in &mut pool {
        match wanted.next() {
            Some((new_mesh, new_material, new_transform)) => {
                mesh.0 = new_mesh.clone();
                material.0 = new_material.clone();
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
}

/// Draws one marking. `place` maps a floor point and height into the world.
pub fn draw_mark(
    gizmos: &mut Gizmos,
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

fn marks(session: Res<Session>, style: Res<Style>, mut gizmos: Gizmos) {
    for mark in session.game.marks() {
        draw_mark(&mut gizmos, mark, &style, 1.0, |p, height| {
            Vec3::new(p.x, height, p.y)
        });
    }
}
