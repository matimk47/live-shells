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
use sim::tuning::camera::{FOV_Y_DEG, MAX_ZOOM_OUT, PITCH_DEG};

use crate::session::{LAUNCH_SECS, RESET_FADE_SECS, RunPhase, Session};
use crate::shading::Film;
use crate::style::Style;
use crate::vfx::Shake;

/// Tight follow distance so characters, carved stone, and bullet fans read boldly while
/// large ~80×53 m labyrinth rooms scroll smoothly offscreen.
const FOLLOW_DISTANCE: f32 = 24.5;
const TITLE_DISTANCE: f32 = 19.5;
const LOOK_AHEAD: f32 = 2.3;
/// Critically damped spring for the look-ahead and camera focus.
const SPRING: f32 = 36.0;
const DAMPING: f32 = 12.0;
const FOCUS_EASE: f32 = 7.5;
/// Shells beyond this distance from the player gently nudge zoom out during recall.
const RECALL_ZOOM_OUT: f32 = 1.16;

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
    pub fn on() -> Self {
        Self {
            enabled: true,
            ..default()
        }
    }

    /// Where a point of the world camera's viewport lands in the window.
    pub fn to_window(&self, at: Vec2, window_size: Vec2) -> Vec2 {
        if !self.enabled {
            return at;
        }
        let target = Vec2::new(PIXEL_WIDTH as f32, PIXEL_HEIGHT as f32);
        let scale = (window_size.x / target.x).min(window_size.y / target.y);
        (window_size - target * scale) * 0.5 + at * scale
    }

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
    focus: Vec2,
    lean: Vec2,
    lean_velocity: Vec2,
    zoom: f32,
    target: Vec3,
}

/// Demo only: frame the whole room from above, to review how it is laid out.
#[derive(Resource)]
pub struct Overview;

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
        // Crisp selective bloom (kept tight so sunlit stone stays sharp and high-contrast).
        Bloom {
            intensity: 0.26,
            low_frequency_boost: 0.55,
            low_frequency_boost_curvature: 0.85,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 0.9,
                threshold_softness: 0.4,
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
            params: Vec4::new(0.0, 0.006, 0.68, 1.0),
            ..default()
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

fn update_film(
    style: Res<Style>,
    camera: Single<(&mut DistanceFog, &Transform, &Rig), With<Camera3d>>,
) {
    let (mut fog, transform, rig) = camera.into_inner();
    fog.color = style.fog_color;
    // Anchor haze to camera-to-target distance so scrolling across big rooms stays crisp.
    let dist = transform.translation.distance(rig.target).max(20.0);
    fog.falloff = FogFalloff::Linear {
        start: dist + 18.0,
        end: dist + 58.0,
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
    fixed: Res<Time<Fixed>>,
    session: Res<Session>,
    shake: Res<Shake>,
    overview: Option<Res<Overview>>,
    camera: Single<(&Camera, &mut Transform, &mut Rig), With<Camera3d>>,
) {
    let (camera, mut transform, mut rig) = camera.into_inner();
    let game = &session.game;
    let player_pos = game
        .player
        .prev_pos
        .lerp(game.player.pos, fixed.overstep_fraction());
    let pitch = PITCH_DEG.to_radians();
    let fov = FOV_Y_DEG.to_radians();
    let aspect = camera
        .logical_viewport_size()
        .map_or(16.0 / 9.0, |size| size.x / size.y.max(1.0));
    let (min_b, max_b) = game.arena.bounds();
    let center = (min_b + max_b) * 0.5;
    let half = ((max_b - min_b) * 0.5).max(Vec2::ONE);

    // Subtle zoom-out when shells are far away or recall is held.
    let farthest = game
        .shells
        .iter()
        .filter(|s| s.is_out())
        .map(|s| s.pos.distance(game.player.pos))
        .fold(0.0_f32, f32::max);
    let spread_t = ((farthest - 10.0) / 16.0).clamp(0.0, 1.0);
    let recall_bias = if game.recall_held { 0.06 } else { 0.0 };
    let zoom_goal = (1.0 + (RECALL_ZOOM_OUT - 1.0) * spread_t + recall_bias).min(MAX_ZOOM_OUT);

    // Capped so a long hitch cannot make the spring explode.
    let dt = time.delta_secs().min(0.05);
    rig.zoom += (zoom_goal - rig.zoom) * (1.0 - (-2.8 * dt).exp());

    let distance = match session.run.phase {
        RunPhase::Title { .. } => TITLE_DISTANCE,
        RunPhase::Launching { timer } => {
            let t = (timer / LAUNCH_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t) * (1.0 - t);
            TITLE_DISTANCE + (FOLLOW_DISTANCE * rig.zoom - TITLE_DISTANCE) * ease
        }
        RunPhase::Dying { timer } => {
            let t = (timer / RESET_FADE_SECS).clamp(0.0, 1.0);
            let ease = t * t * (3.0 - 2.0 * t);
            FOLLOW_DISTANCE * rig.zoom * (1.0 - 0.18 * ease)
        }
        RunPhase::Playing => FOLLOW_DISTANCE * rig.zoom,
    };
    let pull = (game.player.aim * LOOK_AHEAD - rig.lean) * SPRING - rig.lean_velocity * DAMPING;
    rig.lean_velocity += pull * dt;
    let step = rig.lean_velocity * dt;
    rig.lean += step;

    // Gentle soft clamp so the viewport keeps the playable floor prominent while still showing
    // the monolith rim and cloud sea along room edges.
    let vis_half_y = (distance * (fov * 0.5).tan() / pitch.sin()).max(5.0);
    let vis_half_x = (vis_half_y * aspect).max(7.0);
    let clamp_x = (half.x - vis_half_x * 0.65).max(0.0);
    let clamp_y = (half.y - vis_half_y * 0.62).max(0.0);

    let desired = player_pos + rig.lean;
    let clamped = Vec2::new(
        desired.x.clamp(center.x - clamp_x, center.x + clamp_x),
        desired.y.clamp(center.y - clamp_y, center.y + clamp_y),
    );
    if rig.focus.distance(clamped) > 22.0 {
        // Snap cleanly across room transitions instead of panning across the cloud void.
        rig.focus = clamped;
    } else {
        rig.focus = rig.focus.lerp(clamped, 1.0 - (-FOCUS_EASE * dt).exp());
    }

    let (focus, distance) = if overview.is_some() {
        let fit = (half.y * pitch.sin()).max(half.x / aspect);
        (center, fit * 1.12 / (fov * 0.5).tan())
    } else {
        (rig.focus, distance)
    };
    let target = Vec3::new(focus.x, 0.0, focus.y) + shake.offset;
    rig.target = target;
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
