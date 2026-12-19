//! The drop around the arena: one vast plane far below the plinth, painted by `clouds.wesl` with
//! mist and stars in the region's colours.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::session::Session;
use crate::shading::{CloudMat, CloudUniform};
use crate::style::{DayCycle, Style};

/// Height of the mist, hiding the foot of the plinth.
const CLOUD_Y: f32 = -9.0;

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
    let handle = mats.add(CloudMat::default());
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
    style: Res<Style>,
    day_cycle: Res<DayCycle>,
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
    // Keep the plane following the player so scrolling never nears an edge.
    sea.translation = Vec3::new(p.x, CLOUD_Y, p.y);

    let color = |c: Color, a: f32| LinearRgba::from(c).to_vec3().extend(a);
    mat.data = CloudUniform {
        deep: color(style.sky_color, time.elapsed_secs()),
        mist: color(style.fog_color, max_r),
        glow: color(style.glow_color, 1.0 - day_cycle.daylight),
        at: Vec4::new(p.x, p.y, center.x, center.y),
    };
}
