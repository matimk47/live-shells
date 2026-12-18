//! Locked constants from SPEC.md section 9. Distances are metres, times are seconds.

pub mod player {
    pub const RADIUS: f32 = 0.6;
    pub const MAX_SPEED: f32 = 11.0;
    pub const ACCEL: f32 = 42.0;
    pub const STOP_SECS: f32 = 0.25;
    pub const DASH_SPEED: f32 = 19.0;
    pub const DASH_SECS: f32 = 0.18;
    pub const DASH_COOLDOWN_SECS: f32 = 0.85;
    pub const SHIELD_PETALS: u32 = 3;
    pub const HIT_SLOWMO_SECS: f32 = 0.45;
}

pub mod shell {
    pub const RADIUS: f32 = 0.35;
    pub const LAUNCH_SPEED: f32 = 28.0;
    pub const RECALL_START_SPEED: f32 = 24.0;
    pub const RECALL_END_SPEED: f32 = 48.0;
    pub const RECALL_LOCKOUT_SECS: f32 = 0.18;
    pub const PERFECT_CATCH_SECS: f32 = 0.22;
    pub const MAX_BOUNCES: u32 = 4;
    pub const SETTLE_SPEED: f32 = 5.0;
    pub const START_CLIP: usize = 3;
    pub const MAX_CLIP: usize = 4;
}

pub mod input {
    pub const STICK_DEADZONE: f32 = 0.15;
    pub const BUFFER_SECS: f32 = 0.12;
}

pub mod arena {
    pub const MIN_RADIUS: f32 = 14.0;
    pub const MAX_RADIUS: f32 = 18.0;
    pub const MIN_DOORWAY: f32 = 4.5;
    pub const MIN_OBSTACLE_GAP: f32 = 3.2;
    pub const ENEMY_SPAWN_CLEARANCE: f32 = 9.0;
}

pub mod combat {
    pub const TELEGRAPH_MIN_SECS: f32 = 0.85;
    pub const TELEGRAPH_MAX_SECS: f32 = 1.20;
    pub const PROJECTILE_MIN_SPEED: f32 = 8.5;
    pub const PROJECTILE_MAX_SPEED: f32 = 13.0;
    pub const PENDULUM_REVIVE_SECS: f32 = 4.5;
}

pub mod camera {
    pub const PITCH_DEG: f32 = 54.0;
    pub const FOV_Y_DEG: f32 = 36.0;
    pub const DISTANCE: f32 = 34.0;
    pub const MAX_ZOOM_OUT: f32 = 1.2;
}
