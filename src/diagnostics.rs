//! Startup logging for optional hardware, and the `--bench` frame timer. A missing audio
//! device is reported by Bevy itself.

use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;

/// Gamepads present at launch are reported within the first few frames.
const GAMEPAD_GRACE_SECS: f32 = 1.0;

/// The frame rate the game is meant to hold.
const TARGET_FPS: f32 = 240.0;

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (log_new_gamepads, warn_if_no_gamepad));
}

/// Times every frame for a while, prints their spread and closes the game.
#[derive(Resource, Clone, Copy)]
pub struct Bench {
    /// Seconds to let shaders compile and the scene settle first.
    pub after: f32,
    pub secs: f32,
}

/// Turns the timer on, along with the GPU time of each render pass.
pub fn bench(app: &mut App, bench: Bench) {
    app.add_plugins(RenderDiagnosticsPlugin)
        .insert_resource(bench)
        .add_systems(Last, time_frames);
}

fn time_frames(
    time: Res<Time<Real>>,
    bench: Res<Bench>,
    store: Res<DiagnosticsStore>,
    mut timed: Local<Vec<(f32, f32)>>,
    mut exit: MessageWriter<AppExit>,
) {
    let elapsed = time.elapsed_secs() - bench.after;
    if elapsed < 0.0 {
        return;
    }
    if elapsed < bench.secs {
        timed.push((elapsed, time.delta_secs() * 1000.0));
        return;
    }
    if timed.is_empty() {
        return;
    }
    let mut frames: Vec<f32> = timed.iter().map(|&(_, ms)| ms).collect();
    frames.sort_by(f32::total_cmp);
    let count = frames.len();
    let at = |q: f32| frames[((count - 1) as f32 * q).round() as usize];
    let mean = frames.iter().sum::<f32>() / count as f32;
    let budget = 1000.0 / TARGET_FPS;
    let over = frames.iter().filter(|&&ms| ms > budget).count();
    println!(
        "bench frames={count} fps={:.0} p50={:.2} p99={:.2} p99.9={:.2} max={:.2} over={:.2}%",
        1000.0 / mean,
        at(0.5),
        at(0.99),
        at(0.999),
        at(1.0),
        100.0 * over as f32 / count as f32,
    );
    // When the worst frames came, to tie a hitch to what was happening.
    timed.sort_by(|a, b| b.1.total_cmp(&a.1));
    let worst: Vec<String> = timed
        .iter()
        .take(6)
        .map(|(at, ms)| format!("{ms:.1}ms@{at:.1}s"))
        .collect();
    println!("bench worst {}", worst.join(" "));
    let mut passes: Vec<(&str, f64)> = store
        .iter()
        .filter_map(|d| Some((d.path().as_str(), d.average()?)))
        .filter(|(path, _)| path.ends_with("elapsed_gpu"))
        .collect();
    passes.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (path, ms) in passes {
        println!("bench gpu {ms:.3} {path}");
    }
    timed.clear();
    exit.write(AppExit::Success);
}

/// Saves `frames` consecutive frames from `at` seconds on, with time moving by a fixed step so
/// that slow saving does not show, then closes.
pub fn film(app: &mut App, path: std::path::PathBuf, at: f32, frames: u32) {
    const STEP: std::time::Duration = std::time::Duration::from_nanos(33_333_333);
    app.add_systems(
        PostUpdate,
        move |mut commands: Commands,
              time: Res<Time<Real>>,
              session: Res<crate::session::Session>,
              camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
              mut clock: ResMut<bevy::time::TimeUpdateStrategy>,
              mut taken: Local<u32>,
              mut exit: MessageWriter<AppExit>| {
            if time.elapsed_secs() < at {
                return;
            }
            *clock = bevy::time::TimeUpdateStrategy::ManualDuration(STEP);
            // A few frames more, for the last ones to be written.
            if *taken >= frames {
                *taken += 1;
                if *taken > frames + 30 {
                    exit.write(AppExit::Success);
                }
                return;
            }
            let pos = session.game.player.pos;
            let (camera, eye) = *camera;
            if let Ok(spot) = camera.world_to_viewport(eye, Vec3::new(pos.x, 0.7, pos.y)) {
                println!("film {:03} {:.0} {:.0}", *taken, spot.x, spot.y);
            }
            let name = path.with_extension(format!("{:03}.png", *taken));
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(name));
            *taken += 1;
        },
    );
}

fn log_new_gamepads(pads: Query<(&Name, &Gamepad), Added<Gamepad>>) {
    for (name, pad) in &pads {
        info!(
            "gamepad connected: {name} (vendor {:04x?}, product {:04x?})",
            pad.vendor_id(),
            pad.product_id()
        );
    }
}

fn warn_if_no_gamepad(
    time: Res<Time<Real>>,
    pads: Query<(), With<Gamepad>>,
    mut done: Local<bool>,
) {
    if *done || time.elapsed_secs() < GAMEPAD_GRACE_SECS {
        return;
    }
    *done = true;
    if pads.is_empty() {
        warn!("no gamepad detected; keyboard and mouse only until one is connected");
    }
}
