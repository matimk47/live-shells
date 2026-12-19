//! Procedural volumetric-feeling cloud sea rendered on a vast two-tier horizontal plane
//! beneath the monolith plinth and outer canyon walls. Uses `clouds.wesl` domain-warped fBM
//! with directional height-derivative self-shading — zero polygon clipping, zero hard red
//! background edges in any window aspect ratio.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::GameContent;
use crate::session::Session;
use crate::shading::{CloudMat, CloudUniform};
use crate::style::Style;

/// Height of the primary sunlit cloud deck hugging the plinth waist & causeway piers.
const CLOUD_Y: f32 = -6.8;

#[derive(Component)]
struct CloudSea;

#[derive(Resource)]
struct CloudHandle(Handle<CloudMat>);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, update);
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<CloudMat>>,
) {
    let handle = mats.add(CloudMat {
        data: CloudUniform {
            crest: Vec4::new(0.96, 0.91, 0.85, 0.0),
            trough: Vec4::new(0.62, 0.56, 0.62, 16.0),
            horizon: Vec4::new(0.88, 0.82, 0.78, 0.0),
            sun: Vec4::new(-0.7, -0.7, 0.0, 0.0),
        },
    });
    commands.spawn((
        CloudSea,
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(260.0)))),
        MeshMaterial3d(handle.clone()),
        Transform::from_xyz(0.0, CLOUD_Y, 0.0),
        NotShadowCaster,
    ));
    commands.insert_resource(CloudHandle(handle));
}

fn update(
    time: Res<Time<Real>>,
    session: Res<Session>,
    content: Res<GameContent>,
    style: Res<Style>,
    day_cycle: Res<crate::style::DayCycle>,
    handle: Res<CloudHandle>,
    mut mats: ResMut<Assets<CloudMat>>,
    mut sea: Single<&mut Transform, With<CloudSea>>,
) {
    let Some(mut mat) = mats.get_mut(&handle.0) else {
        return;
    };
    let center = session.game.arena.center();
    let p = session.game.player.pos;
    let max_r = session
        .game
        .arena
        .boundary
        .iter()
        .map(|pt| pt.distance(center))
        .fold(14.0, f32::max);
    // Keep the vast cloud plane following the skater so scrolling never nears an edge.
    sea.translation = Vec3::new(p.x, CLOUD_Y, p.y);

    let fog = LinearRgba::from(style.fog_color);
    let crest_tint = day_cycle
        .sun_color
        .mix(&LinearRgba::new(0.95, 0.94, 0.96, 1.0), 0.35);
    let trough_tint = LinearRgba::new(0.18, 0.19, 0.30, 1.0)
        .mix(&LinearRgba::new(0.46, 0.41, 0.50, 1.0), day_cycle.daylight);
    let crest = fog.mix(&crest_tint, 0.62);
    let trough = fog.mix(&trough_tint, 0.48);
    let az = (content
        .0
        .content
        .regions
        .get(session.region)
        .map_or(135.0_f32, |r| r.environment.sun_azimuth_deg)
        + day_cycle.azimuth_offset_deg)
        .to_radians();
    // Match Bevy's directional sun direction on the XZ plane.
    let sun_xz = Vec2::new(-az.sin(), -az.cos()).normalize_or(Vec2::new(-0.7, -0.7));

    mat.data.crest = Vec4::new(crest.red, crest.green, crest.blue, time.elapsed_secs());
    mat.data.trough = Vec4::new(trough.red, trough.green, trough.blue, max_r);
    mat.data.horizon = Vec4::new(fog.red, fog.green, fog.blue, 0.0);
    mat.data.sun = Vec4::new(sun_xz.x, sun_xz.y, center.x, center.y);
}
