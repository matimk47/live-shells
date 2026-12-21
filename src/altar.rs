//! Dedicated Trinket Altar raised in cleared Warden chambers. Visually distinct from shell
//! archways: a stepped octagonal stone plinth with brass trim and four corner pins holding a
//! faceted geometric relic. Skating over it equips or swaps the single held trinket.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::GameContent;
use crate::archways::reward_color;
use crate::mesh::{Model, profile};
use crate::session::Session;
use crate::shading::Surface;
use crate::style::Style;

const RELIC_BASE_Y: f32 = 1.25;
const RISE_SECS: f32 = 0.35;
const ALTAR_RADIUS: f32 = 1.12;

#[derive(Component)]
struct AltarRoot;

#[derive(Component)]
struct AltarRelic;

#[derive(Component)]
struct AltarLight;

#[derive(Component)]
struct AltarRing;

#[derive(Resource, Default)]
struct AltarCache {
    layout: u32,
    raised: bool,
    mod_id: String,
    age: f32,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<AltarCache>()
        .add_systems(Update, (sync_altar, animate_altar).chain());
}

/// Dedicated flat-shaded low-poly relic geometry for a trinket mod (never a shell orb).
pub(crate) fn relic_mesh(behavior: &str) -> Mesh {
    match behavior {
        // Faceted hexagonal shock ring.
        "catch_shockwave" => Torus::new(0.24, 0.085)
            .mesh()
            .major_resolution(6)
            .minor_resolution(4)
            .build(),
        // Sharp double-pyramid hearth crystal.
        "superheated_bounce" => profile(4, &[(0.0, 0.0), (0.28, 0.30), (0.62, 0.0)]),
        // Wide faceted crown/star gem.
        "wide_catch" => profile(6, &[(0.0, 0.0), (0.12, 0.38), (0.26, 0.24), (0.44, 0.08)]),
        // Default tilted faceted octahedron for custom RON mods.
        _ => profile(6, &[(0.0, 0.0), (0.26, 0.28), (0.54, 0.0)]),
    }
}

fn altar_model(style: &Style) -> Model {
    let mut model = Model::default();
    // Stepped octagonal matte stone plinth with a brass collar.
    model.stack(
        &style.slate,
        8,
        &[(0.0, ALTAR_RADIUS + 0.14), (0.18, ALTAR_RADIUS + 0.06)],
    );
    model.stack(
        &style.wall_alt,
        8,
        &[(0.18, ALTAR_RADIUS), (0.44, ALTAR_RADIUS - 0.10)],
    );
    model.stack(
        &style.brass,
        8,
        &[(0.44, ALTAR_RADIUS - 0.07), (0.52, ALTAR_RADIUS - 0.07)],
    );
    model.stack(
        &style.wall_top,
        8,
        &[(0.52, ALTAR_RADIUS - 0.10), (0.60, ALTAR_RADIUS - 0.18)],
    );
    // Four short chamfered corner pins so the silhouette clearly reads as an altar.
    for i in 0..4 {
        let angle = (i as f32 + 0.5) * PI * 0.5;
        let offset = Vec3::new(
            angle.cos() * (ALTAR_RADIUS - 0.22),
            0.56,
            angle.sin() * (ALTAR_RADIUS - 0.22),
        );
        model.add(
            &style.brass,
            profile(4, &[(0.0, 0.10), (0.26, 0.07), (0.34, 0.0)]),
            offset,
        );
    }
    model
}

fn sync_altar(
    mut commands: Commands,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut cache: ResMut<AltarCache>,
    existing: Query<Entity, With<AltarRoot>>,
) {
    let active = session.run.altar.as_ref().filter(|a| a.raised);
    let wanted_id = active.map_or("", |a| a.mod_id.as_str());
    let wanted_raised = active.is_some();

    if cache.layout == session.layout && cache.raised == wanted_raised && cache.mod_id == wanted_id
    {
        return;
    }

    let just_raised = cache.layout != session.layout || cache.raised != wanted_raised;
    cache.layout = session.layout;
    cache.raised = wanted_raised;
    cache.mod_id = wanted_id.to_owned();
    if just_raised {
        cache.age = 0.0;
    }

    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let Some(altar) = active else {
        return;
    };

    let root = commands
        .spawn((
            AltarRoot,
            Transform::from_xyz(
                altar.pos.x,
                if just_raised { -0.7 } else { 0.0 },
                altar.pos.y,
            ),
            Visibility::Inherited,
        ))
        .id();

    let model = altar_model(&style);
    for (material, mesh) in model.0 {
        commands.entity(root).with_child((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
        ));
    }

    // Recessed dark basin on top of the plinth.
    commands.entity(root).with_child((
        Mesh3d(
            meshes.add(
                Cylinder::new(ALTAR_RADIUS - 0.34, 0.04)
                    .mesh()
                    .resolution(8)
                    .build(),
            ),
        ),
        MeshMaterial3d(surfaces.add(StandardMaterial {
            base_color: Color::srgb_u8(0x1C, 0x1F, 0x36),
            unlit: true,
            ..default()
        })),
        Transform::from_xyz(0.0, 0.60, 0.0),
        NotShadowCaster,
    ));

    if altar.mod_id.is_empty() {
        return;
    }

    let behavior = content
        .0
        .mod_def(&altar.mod_id)
        .map_or("", |d| d.behavior_id.as_str());
    let color = reward_color(&content, &altar.mod_id, Color::srgb_u8(0xFF, 0xD1, 0x66));
    let relic_mat = surfaces.add(StandardMaterial {
        base_color: color,
        emissive: LinearRgba::from(color) * 2.2,
        unlit: true,
        ..default()
    });
    let ring_mat = surfaces.add(StandardMaterial {
        base_color: color.with_alpha(0.65),
        emissive: LinearRgba::from(color) * 1.4,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    commands.entity(root).with_child((
        AltarRelic,
        Mesh3d(meshes.add(relic_mesh(behavior))),
        MeshMaterial3d(relic_mat),
        Transform::from_xyz(0.0, RELIC_BASE_Y, 0.0),
        NotShadowCaster,
    ));

    commands.entity(root).with_child((
        AltarRing,
        Mesh3d(
            meshes.add(
                Torus::new(ALTAR_RADIUS + 0.16, ALTAR_RADIUS + 0.24)
                    .mesh()
                    .major_resolution(16)
                    .minor_resolution(4)
                    .build(),
            ),
        ),
        MeshMaterial3d(ring_mat),
        Transform::from_xyz(0.0, 0.05, 0.0),
        NotShadowCaster,
    ));

    commands.entity(root).with_child((
        AltarLight,
        PointLight {
            color,
            intensity: 4500.0,
            range: 8.5,
            radius: 0.35,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.0, 1.35, 0.0),
    ));
}

fn animate_altar(
    time: Res<Time>,
    mut cache: ResMut<AltarCache>,
    mut roots: Query<&mut Transform, (With<AltarRoot>, Without<AltarRelic>, Without<AltarRing>)>,
    mut relics: Query<&mut Transform, (With<AltarRelic>, Without<AltarRoot>, Without<AltarRing>)>,
    mut rings: Query<&mut Transform, (With<AltarRing>, Without<AltarRoot>, Without<AltarRelic>)>,
    mut lights: Query<&mut PointLight, With<AltarLight>>,
) {
    if !cache.raised {
        return;
    }
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    cache.age = (cache.age + dt).min(RISE_SECS);
    let ease = 1.0 - (1.0 - (cache.age / RISE_SECS)).powi(3);
    let y = -0.7 * (1.0 - ease);
    for mut tr in &mut roots {
        tr.translation.y = y;
    }
    for mut tr in &mut relics {
        tr.translation.y = RELIC_BASE_Y + (t * 2.4).sin() * 0.10;
        tr.rotation =
            Quat::from_rotation_y(t * 1.15) * Quat::from_rotation_x(0.28 + (t * 1.3).sin() * 0.08);
    }
    let pulse = 1.0 + (t * 2.8).sin() * 0.04;
    for mut tr in &mut rings {
        tr.scale = Vec3::new(pulse, 1.0, pulse);
    }
    for mut light in &mut lights {
        light.intensity = 3800.0 + (t * 2.8).sin() * 700.0;
    }
}
