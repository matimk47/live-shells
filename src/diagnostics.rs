//! Startup logging for optional hardware. A missing audio device is reported by Bevy itself.

use bevy::prelude::*;

/// Gamepads present at launch are reported within the first few frames.
const GAMEPAD_GRACE_SECS: f32 = 1.0;

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (log_new_gamepads, warn_if_no_gamepad));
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
