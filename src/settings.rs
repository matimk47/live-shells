//! Keeps the video menu's choices from one launch to the next.

use bevy::prelude::*;

use crate::camera::PixelMode;
use crate::frame_cap::FrameCap;
use crate::persistence::{self, Video};
use crate::player::PlaySettings;
use crate::vfx::Shake;

/// Starts from what the player last chose and keeps their changes. Demo runs leave this out,
/// so that screenshots and benchmarks never depend on it.
pub fn remember(app: &mut App) {
    let video = persistence::load_video();
    let pixel = if video.retro {
        PixelMode::retro()
    } else if video.pixel {
        PixelMode::on()
    } else {
        PixelMode::default()
    };
    app.insert_resource(FrameCap(video.frame_cap))
        .insert_resource(pixel)
        .insert_resource(Shake::scaled(video.shake))
        .insert_resource(PlaySettings {
            bank_preview: video.bank_preview,
            style: video.style,
            shell_speed: video.shell_speed,
            fresh_shells: video.fresh_shells,
        })
        .add_systems(Last, keep);
}

/// Saves when a choice differs from the last frame's. The resources themselves change far
/// more often than that.
fn keep(
    cap: Res<FrameCap>,
    pixel: Res<PixelMode>,
    shake: Res<Shake>,
    play: Res<PlaySettings>,
    mut last: Local<Option<Video>>,
) {
    let now = Video {
        frame_cap: cap.0,
        pixel: pixel.enabled,
        retro: pixel.retro,
        shake: shake.scale,
        bank_preview: play.bank_preview,
        style: play.style,
        shell_speed: play.shell_speed,
        fresh_shells: play.fresh_shells,
    };
    if last.is_some_and(|last| last != now) {
        persistence::save_video(&now);
    }
    *last = Some(now);
}
