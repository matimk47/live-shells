//! Tilted telephoto camera: fits the clearing to the window, leans towards the aim, eases
//! out when shells rest near the edges, adds micro shake, selective bloom, grain/vignette
//! and optional 640×360 nearest-neighbor Pixel Mode.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::ImageSampler;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::post_process::effect_stack::ChromaticAberration;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;
use sim::framing::{center_offset, required_distance};
use sim::tuning::camera::{DISTANCE, FOV_Y_DEG, MAX_ZOOM_OUT, PITCH_DEG};

use crate::arena::WALL_HEIGHT;
use crate::session::Session;
use crate::shading::Film;
use crate::style::Style;
use crate::vfx::Shake;

const LOOK_AHEAD: f32 = 0.9;
/// Critically damped spring for the look-ahead.
const SPRING: f32 = 36.0;
const DAMPING: f32 = 12.0;
/// Room left around the outline for the look-ahead and rim walls.
const MARGIN: f32 = 1.0;
/// Shells beyond this share of the way to the edge ease the camera out.
const EDGE: f32 = 0.75;
const EDGE_ZOOM: f32 = 1.1;

/// Resolution of the optional low-res Pixel Mode render target.
pub const PIXEL_WIDTH: u32 = 640;
pub const PIXEL_HEIGHT: u32 = 360;

/// Toggle for the crisp 640×360 nearest-neighbor Pixel Mode.
#[derive(Resource, Default)]
pub struct PixelMode {
    pub enabled: bool,
    applied: bool,
    image: Option<Handle<Image>>,
}

impl PixelMode {
    /// Maps a primary-window cursor position into the 640×360 render target when active.
    pub fn map_cursor(&self, cursor: Vec2, window_size: Vec2) -> Option<Vec2> {
        if !self.enabled {
            return Some(cursor);
        }
        let target = Vec2::new(PIXEL_WIDTH as f32, PIXEL_HEIGHT as f32);
        let scale = (window_size.x / target.x).min(window_size.y / target.y);
        if scale <= 0.0 {
            return None;
        }
        let drawn = target * scale;
        let offset = (window_size - drawn) * 0.5;
        let local = (cursor - offset) / scale;
        if local.x < 0.0 || local.y < 0.0 || local.x > target.x || local.y > target.y {
            return None;
        }
        Some(local)
    }
}

#[derive(Component)]
struct PixelDisplay;

#[derive(Component)]
struct PixelCamera;

#[derive(Component, Default)]
struct Rig {
    lean: Vec2,
    lean_velocity: Vec2,
    zoom: f32,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<PixelMode>()
        .add_systems(Startup, spawn)
        .add_systems(Update, (follow, update_film, sync_pixel_mode).chain());
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        // Clean hardware MSAA: rock-steady edges with zero SSAO boil or FXAA/grain flicker.
        Msaa::Sample4,
        // Natural PBR tonemapping keeps highlights crisp on brass, glass and opal shells.
        Tonemapping::TonyMcMapface,
        DebandDither::Enabled,
        DistanceFog {
            color: Color::srgb(0.84, 0.78, 0.72),
            falloff: FogFalloff::Linear {
                start: 56.0,
                end: 92.0,
            },
            ..default()
        },
        // Lush selective bloom giving warm halation on brass glints, opal shells and energy slits.
        Bloom {
            intensity: 0.22,
            low_frequency_boost: 0.72,
            low_frequency_boost_curvature: 0.92,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 1.05,
                threshold_softness: 0.35,
            },
            composite_mode: BloomCompositeMode::Additive,
            ..default()
        },
        // Subtle outer-edge chromatic dispersion.
        ChromaticAberration {
            intensity: 0.006,
            max_samples: 6,
            ..default()
        },
        Film {
            params: Vec4::new(0.0, 0.012, 0.50, 1.0),
        },
        Projection::from(PerspectiveProjection {
            fov: FOV_Y_DEG.to_radians(),
            ..default()
        }),
        Transform::default(),
        Rig {
            zoom: 1.0,
            ..default()
        },
    ));
}

fn update_film(style: Res<Style>, camera: Single<(&mut DistanceFog, &Transform), With<Camera3d>>) {
    let (mut fog, transform) = camera.into_inner();
    fog.color = style.fog_color;
    // Anchor haze beyond the back wall so the entire courtyard stays crisp and steady.
    let dist = transform.translation.length().max(28.0);
    fog.falloff = FogFalloff::Linear {
        start: dist + 20.0,
        end: dist + 62.0,
    };
}

fn sync_pixel_mode(
    mut commands: Commands,
    mut mode: ResMut<PixelMode>,
    mut images: ResMut<Assets<Image>>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera3d: Single<Entity, With<Camera3d>>,
    display_cam: Query<Entity, With<PixelCamera>>,
    mut display_sprite: Query<(Entity, &mut Transform), With<PixelDisplay>>,
) {
    if mode.enabled != mode.applied {
        mode.applied = mode.enabled;
        if mode.enabled {
            let handle = mode.image.clone().unwrap_or_else(|| {
                let mut image = Image::new_target_texture(
                    PIXEL_WIDTH,
                    PIXEL_HEIGHT,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                );
                image.sampler = ImageSampler::nearest();
                let handle = images.add(image);
                mode.image = Some(handle.clone());
                handle
            });
            commands
                .entity(*camera3d)
                .insert(RenderTarget::Image(handle.clone().into()))
                .remove::<IsDefaultUiCamera>();
            commands.spawn((
                PixelCamera,
                Camera2d,
                Camera {
                    order: 1,
                    clear_color: ClearColorConfig::Custom(Color::srgb_u8(0x1E, 0x1B, 0x2E)),
                    ..default()
                },
                IsDefaultUiCamera,
                RenderLayers::layer(1),
            ));
            commands.spawn((
                PixelDisplay,
                Sprite::from_image(handle),
                Transform::default(),
                RenderLayers::layer(1),
            ));
        } else {
            commands
                .entity(*camera3d)
                .insert((RenderTarget::default(), IsDefaultUiCamera));
            for entity in &display_cam {
                commands.entity(entity).despawn();
            }
            for (entity, _) in &display_sprite {
                commands.entity(entity).despawn();
            }
        }
    }
    if !mode.enabled {
        return;
    }
    let Ok(window) = window.single() else {
        return;
    };
    let scale = (window.width() / PIXEL_WIDTH as f32).min(window.height() / PIXEL_HEIGHT as f32);
    for (_, mut transform) in &mut display_sprite {
        transform.scale = Vec3::splat(scale.max(0.01));
    }
}

fn follow(
    time: Res<Time>,
    session: Res<Session>,
    shake: Res<Shake>,
    camera: Single<(&Camera, &mut Transform, &mut Rig), With<Camera3d>>,
) {
    let (camera, mut transform, mut rig) = camera.into_inner();
    let game = &session.game;
    let pitch = PITCH_DEG.to_radians();
    let fov = FOV_Y_DEG.to_radians();
    let aspect = camera
        .logical_viewport_size()
        .map_or(16.0 / 9.0, |size| size.x / size.y.max(1.0));

    let center = game.arena.center();
    let outline = || {
        game.arena.boundary.iter().flat_map(move |&p| {
            let p = p + (p - center).normalize_or_zero() * MARGIN;
            [Vec3::new(p.x, 0.0, p.y), Vec3::new(p.x, WALL_HEIGHT, p.y)]
        })
    };
    let look_at = |distance: f32, lean: Vec2| {
        Vec3::new(
            center.x + lean.x,
            0.0,
            center.y + lean.y + center_offset(distance, pitch, fov),
        )
    };
    let mut distance = DISTANCE;
    for _ in 0..3 {
        distance = required_distance(outline(), look_at(distance, Vec2::ZERO), pitch, fov, aspect)
            .max(DISTANCE);
    }

    let half = game
        .arena
        .boundary
        .iter()
        .fold(Vec2::ONE, |half, &p| half.max((p - center).abs()));
    let spread = game
        .shells
        .iter()
        .filter(|s| s.is_out())
        .map(|s| ((s.pos - center).abs() / half).max_element())
        .fold(0.0, f32::max);
    let edge = ((spread - EDGE) / (1.0 - EDGE)).clamp(0.0, 1.0);
    let zoom_goal = (1.0 + (EDGE_ZOOM - 1.0) * edge).min(MAX_ZOOM_OUT);

    // Capped so a long hitch cannot make the spring explode.
    let dt = time.delta_secs().min(0.05);
    let pull = (game.player.aim * LOOK_AHEAD - rig.lean) * SPRING - rig.lean_velocity * DAMPING;
    rig.lean_velocity += pull * dt;
    let step = rig.lean_velocity * dt;
    rig.lean += step;
    rig.zoom += (zoom_goal - rig.zoom) * (1.0 - (-2.0 * dt).exp());

    let distance = distance * rig.zoom;
    let target = look_at(distance, rig.lean) + shake.offset;
    *transform =
        Transform::from_translation(target + Vec3::new(0.0, pitch.sin(), pitch.cos()) * distance)
            .looking_at(target, Vec3::Y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_mode_maps_centred_cursor_to_low_res_target() {
        let mut mode = PixelMode::default();
        assert_eq!(
            mode.map_cursor(Vec2::new(100.0, 200.0), Vec2::new(1280.0, 720.0)),
            Some(Vec2::new(100.0, 200.0))
        );
        mode.enabled = true;
        assert_eq!(
            mode.map_cursor(Vec2::new(640.0, 360.0), Vec2::new(1280.0, 720.0)),
            Some(Vec2::new(320.0, 180.0))
        );
        // Letterboxed square window: bars at top and bottom.
        assert_eq!(
            mode.map_cursor(Vec2::new(320.0, 10.0), Vec2::new(640.0, 640.0)),
            None
        );
        assert_eq!(
            mode.map_cursor(Vec2::new(320.0, 320.0), Vec2::new(640.0, 640.0)),
            Some(Vec2::new(320.0, 180.0))
        );
    }
}
