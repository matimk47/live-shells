//! Tilted telephoto camera: follows the skater, leans towards the aim and towards what has to
//! be seen (a miniboss, the thick of the foes, the open doors), eases out when shells rest far off, adds
//! micro shake, selective bloom, grain/vignette and the optional low-res looks: 640×360 Pixel
//! Mode and 320×180 8-bit mode.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::ImageSampler;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;
use sim::framing::{interest, lean_towards, required_distance};
use sim::tuning::camera::{FOV_Y_DEG, MAX_ZOOM_OUT, PITCH_DEG};

use crate::session::{
    GATE_IN_SECS, LAUNCH_SECS, RESET_FADE_SECS, RunPhase, Session, TransitionPhase,
};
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
/// How briskly the view swings to something worth seeing. Slow enough not to jolt when the
/// last foe falls and the doors take over.
const INTEREST_EASE: f32 = 2.6;
/// The farthest the view leans off the skater, as a share of half the screen.
const LEAN_LIMIT: f32 = 0.5;
/// How much farther back the camera stands in the courtyard, so that more doors are in view.
const HUB_PULL_BACK: f32 = 0.2;
/// How much closer it comes as a courtyard door is walked through.
const GATE_PUSH_IN: f32 = 0.22;
/// Shells beyond this distance from the player gently nudge zoom out during recall.
const RECALL_ZOOM_OUT: f32 = 1.16;

/// Outside the classic style the camera stands off between these multiples of its usual
/// distance: as near as keeps the shells and the closest foes in view.
const UP_CLOSE_ZOOM: (f32, f32) = (1.1, 1.42);
/// Spare room round what that view has to hold.
const UP_CLOSE_MARGIN: f32 = 1.1;
/// Foes within this of the skater are part of the fight it frames.
const UP_CLOSE_REACH: f32 = 17.0;

/// Resolution of the optional low-res Pixel Mode render target.
pub const PIXEL_WIDTH: u32 = 640;
pub const PIXEL_HEIGHT: u32 = 360;

/// Resolution of 8-bit mode, a home console's in 16:9.
pub const RETRO_WIDTH: u32 = 320;
pub const RETRO_HEIGHT: u32 = 180;
/// Width of the aim dashes and other hairlines, in pixels of whatever is drawn to.
const LINE_WIDTH: f32 = 3.0;

/// The low-res looks. At most one is on at a time.
#[derive(Resource, Default)]
pub struct PixelMode {
    /// The crisp 640×360 nearest-neighbor Pixel Mode.
    pub enabled: bool,
    /// 8-bit mode: 320×180 in a dithered palette.
    pub retro: bool,
    /// The size of the target the world is being drawn to.
    applied: Option<UVec2>,
}

impl PixelMode {
    pub fn on() -> Self {
        Self {
            enabled: true,
            ..default()
        }
    }

    pub fn retro() -> Self {
        Self {
            retro: true,
            ..default()
        }
    }

    pub fn toggle_pixel(&mut self) {
        self.enabled = !self.enabled;
        self.retro &= !self.enabled;
    }

    pub fn toggle_retro(&mut self) {
        self.retro = !self.retro;
        self.enabled &= !self.retro;
    }

    /// The low-res target the world is drawn to, or `None` to draw straight to the window.
    pub fn target(&self) -> Option<UVec2> {
        if self.retro {
            Some(UVec2::new(RETRO_WIDTH, RETRO_HEIGHT))
        } else {
            self.enabled
                .then_some(UVec2::new(PIXEL_WIDTH, PIXEL_HEIGHT))
        }
    }

    /// Where a point of the world camera's viewport lands in the window.
    pub fn to_window(&self, at: Vec2, window_size: Vec2) -> Vec2 {
        let Some(target) = self.target().map(|t| t.as_vec2()) else {
            return at;
        };
        let scale = (window_size.x / target.x).min(window_size.y / target.y);
        (window_size - target * scale) * 0.5 + at * scale
    }

    /// Maps a primary-window cursor position into the low-res render target when there is one.
    pub fn map_cursor(&self, cursor: Vec2, window_size: Vec2) -> Option<Vec2> {
        let Some(target) = self.target().map(|t| t.as_vec2()) else {
            return Some(cursor);
        };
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
    /// The eased lean towards the point of interest.
    seek: Vec2,
    /// The layout `seek` belongs to; a new room starts level.
    layout: u32,
    /// How far into the courtyard's wider view the camera is, from 0 to 1.
    hub_pull: f32,
    portrait: f32,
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
    let mut camera = commands.spawn((
        Camera3d::default(),
        bevy::light::cluster::ClusterConfig::FixedZ {
            total: 256,
            z_slices: 1,
            z_config: default(),
            dynamic_resizing: false,
        },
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
            max_mip_dimension: 256,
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
    // Direct drawing is faster, but on Metal it leaves out the floor.
    if !cfg!(target_os = "macos") {
        camera.insert(bevy::render::view::NoIndirectDrawing);
    }
}

fn update_film(
    style: Res<Style>,
    camera: Single<(&mut DistanceFog, &Transform, &Rig), With<Camera3d>>,
) {
    let (mut fog, transform, rig) = camera.into_inner();
    if fog.color != style.fog_color {
        fog.color = style.fog_color;
    }
    // Anchor haze to camera-to-target distance so scrolling across big rooms stays crisp.
    let dist = transform.translation.distance(rig.target).max(20.0);
    let wanted = FogFalloff::Linear {
        start: dist + 18.0,
        end: dist + 58.0,
    };
    let changed = match fog.falloff {
        FogFalloff::Linear { start, end } => {
            (start - (dist + 18.0)).abs() > 0.05 || (end - (dist + 58.0)).abs() > 0.05
        }
        _ => true,
    };
    if changed {
        fog.falloff = wanted;
    }
}

fn sync_pixel_mode(
    mut commands: Commands,
    mut mode: ResMut<PixelMode>,
    mut images: ResMut<Assets<Image>>,
    mut gizmos: ResMut<GizmoConfigStore>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera3d: Single<(Entity, &mut Camera, &mut Projection, &mut Film), With<Camera3d>>,
    display_cam: Query<Entity, With<PixelCamera>>,
    mut display_sprite: Query<(Entity, &mut Transform), With<PixelDisplay>>,
) {
    let (camera3d, mut camera, mut projection, mut film) = camera3d.into_inner();
    let wanted = mode.target();
    if wanted != mode.applied {
        mode.applied = wanted;
        // `bevy_render::camera_system` does not watch `RenderTarget` changes on its own, so
        // switching back to the window would leave `target_info` stuck at the low-res image size
        // (making UI layout 2x–4x too large until a window resize).
        camera.computed.target_info = None;
        projection.set_changed();
        for entity in &display_cam {
            commands.entity(entity).despawn();
        }
        for (entity, _) in &display_sprite {
            commands.entity(entity).despawn();
        }
        film.retro.x = f32::from(u8::from(mode.retro));
        // A hairline as wide as ever would be a girder at 320×180.
        gizmos.config_mut::<DefaultGizmoConfigGroup>().0.line.width =
            if mode.retro { 1.0 } else { LINE_WIDTH };
        if let Some(size) = wanted {
            let mut image =
                Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
            image.sampler = ImageSampler::nearest();
            let handle = images.add(image);
            commands
                .entity(camera3d)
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
                .entity(camera3d)
                .insert((RenderTarget::default(), IsDefaultUiCamera));
        }
    }
    let (Some(size), Ok(window)) = (wanted, window.single()) else {
        return;
    };
    let scale = (window.width() / size.x as f32).min(window.height() / size.y as f32);
    for (_, mut transform) in &mut display_sprite {
        transform.scale = Vec3::splat(scale.max(0.01));
    }
}

fn follow(
    mirror: crate::ui::Mirror,
    real: Res<Time<Real>>,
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
    let up_close =
        game.tunables.up_close && !session.in_hub() && session.run.phase == RunPhase::Playing;
    let flying: Vec<Vec2> = game
        .shells
        .iter()
        .filter(|s| up_close && s.is_out())
        .map(|s| s.pos)
        .collect();
    let zoom_goal = if up_close {
        let foes = game
            .world
            .bodies()
            .filter(|b| b.foe && b.alive() && b.pos.distance(player_pos) < UP_CLOSE_REACH)
            .map(|b| b.pos);
        let points = flying.iter().copied().chain(foes).chain([player_pos]);
        let needed = required_distance(
            points.map(|p| Vec3::new(p.x, 0.0, p.y)),
            Vec3::new(rig.focus.x, 0.0, rig.focus.y),
            pitch,
            fov,
            aspect,
        );
        (needed * UP_CLOSE_MARGIN / FOLLOW_DISTANCE).clamp(UP_CLOSE_ZOOM.0, UP_CLOSE_ZOOM.1)
    } else {
        (1.0 + (RECALL_ZOOM_OUT - 1.0) * spread_t + recall_bias).min(MAX_ZOOM_OUT)
    };

    // Capped so a long hitch cannot make the spring explode.
    let dt = time.delta_secs().min(0.05);
    // Quick to make room for a shell, slow to close in again.
    let zoom_ease = match (up_close, zoom_goal > rig.zoom) {
        (true, true) => 5.0,
        (true, false) => 1.4,
        _ => 2.8,
    };
    rig.zoom += (zoom_goal - rig.zoom) * (1.0 - (-zoom_ease * dt).exp());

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
        RunPhase::Victory { timer } => {
            let t = (timer / 0.9).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t) * (1.0 - t);
            FOLLOW_DISTANCE * rig.zoom * (1.0 + 0.14 * ease)
        }
        RunPhase::Playing => FOLLOW_DISTANCE * rig.zoom,
    };
    // Ease out on arriving in the courtyard; a run starts at its usual distance.
    let pull_goal = if session.run.phase == RunPhase::Playing {
        1.0
    } else {
        0.0
    };
    if session.in_hub() {
        rig.hub_pull += (pull_goal - rig.hub_pull) * (1.0 - (-2.2 * dt).exp());
    } else {
        rig.hub_pull = 0.0;
    }
    let entering = match session.run.transition {
        TransitionPhase::GateIn { timer } => {
            let t = (timer / GATE_IN_SECS).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        _ => 0.0,
    };
    let distance =
        distance * (1.0 + HUB_PULL_BACK * rig.hub_pull) * (1.0 - GATE_PUSH_IN * entering);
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

    // Lean on towards whatever has to be seen, keeping the skater well on screen.
    let reach = Vec2::new(distance * (fov * 0.5).tan() * aspect, vis_half_y) * LEAN_LIMIT;
    if rig.layout != session.layout {
        rig.layout = session.layout;
        rig.seek = Vec2::ZERO;
    }
    let door = session
        .gate
        .as_ref()
        .filter(|_| entering > 0.0)
        .map(|gate| gate.mouth);
    let seeking = if door.is_some() {
        door
    } else if session.run.phase == RunPhase::Playing {
        let exits: Vec<Vec2> = session.run.archways.iter().map(|a| a.pos).collect();
        let foes = interest(&game.world, player_pos, session.run.is_warden, &exits);
        // The shells matter as much as the foes they are thrown at.
        let shells = (!flying.is_empty() && !game.world.cleared)
            .then(|| flying.iter().sum::<Vec2>() / flying.len() as f32);
        match (foes, shells) {
            (Some(foes), Some(shells)) => Some((foes + shells) * 0.5),
            (foes, shells) => foes.or(shells),
        }
    } else {
        None
    };
    let goal = seeking.map_or(Vec2::ZERO, |at| lean_towards(player_pos, at, reach));
    let ease = 1.0 - (-INTEREST_EASE * dt).exp();
    rig.seek = rig.seek.lerp(goal, ease);

    let desired = player_pos + (rig.lean + rig.seek).clamp(-reach, reach);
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
    // Virtual time stops in the mirror. Ease the lens on real time instead.
    let goal = f32::from(mirror.open(&session));
    rig.portrait += (goal - rig.portrait) * (1. - (-12. * real.delta_secs()).exp());
    if !session.in_hub() || (goal - rig.portrait).abs() < 0.001 {
        rig.portrait = goal;
    }
    let blend = rig.portrait;
    let pitch = pitch + (0.32 - pitch) * blend;
    let close = 5.4;
    // Leave the right side for the controls.
    let portrait = Vec3::new(
        player_pos.x + close * (fov * 0.5).tan() * aspect * 0.46,
        1.1,
        player_pos.y,
    );
    let target = (Vec3::new(focus.x, 0.0, focus.y) + shake.offset).lerp(portrait, blend);
    let distance = distance + (close - distance) * blend;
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
        // 8-bit mode replaces Pixel Mode and maps into its own, smaller target.
        mode.toggle_retro();
        assert!(!mode.enabled);
        assert_eq!(
            mode.map_cursor(Vec2::new(640.0, 360.0), Vec2::new(1280.0, 720.0)),
            Some(Vec2::new(160.0, 90.0))
        );
        assert_eq!(
            mode.to_window(Vec2::new(160.0, 90.0), Vec2::new(1280.0, 720.0)),
            Vec2::new(640.0, 360.0)
        );
        mode.toggle_pixel();
        assert!(!mode.retro);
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
