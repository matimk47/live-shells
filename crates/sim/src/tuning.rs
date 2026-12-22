//! Locked constants from SPEC.md section 9. Distances are metres, times are seconds.

pub mod player {
    pub const RADIUS: f32 = 0.6;
    pub const MAX_SPEED: f32 = 11.0;
    pub const ACCEL: f32 = 42.0;
    pub const STOP_SECS: f32 = 0.25;
    pub const DASH_SPEED: f32 = 19.0;
    pub const DASH_SECS: f32 = 0.18;
    pub const DASH_COOLDOWN_SECS: f32 = 0.85;
    /// A roll, in the gunplay style, takes the place of the dash.
    pub const ROLL_SECS: f32 = 0.3;
    pub const ROLL_COOLDOWN_SECS: f32 = 0.6;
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
    /// Engine ceiling for clip size across modes (pro/ascent modes can grow up to `MAX_CLIP`).
    /// Default Endless uses `progression::ENDLESS_START_CLIP..=ENDLESS_MAX_CLIP`.
    pub const START_CLIP: usize = 2;
    pub const MAX_CLIP: usize = 7;
}

pub mod input {
    pub const STICK_DEADZONE: f32 = 0.15;
    pub const BUFFER_SECS: f32 = 0.12;
}

pub mod arena {
    pub const MIN_RADIUS: f32 = 16.0;
    pub const MAX_RADIUS: f32 = 52.0;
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

/// How bodies, verbs and hazards behave. Not fixed by the spec.
pub mod world {
    /// Share of a shell's momentum passed to what it strikes.
    pub const SHELL_PUSH: f32 = 0.25;
    pub const RESTITUTION: f32 = 0.7;
    /// A heavy body moving faster than this crushes what it runs into.
    pub const CRUSH_SPEED: f32 = 3.0;
    pub const CRUSH_DAMAGE: f32 = 2.0;
    pub const CRUSH_COOLDOWN_SECS: f32 = 0.5;
    /// Delay before an explosive body bursts, so chains read as a ripple.
    pub const BLAST_FUSE_SECS: f32 = 0.12;
    pub const SLAB_FORCE: f32 = 6.0;
    pub const SHOCK_STUN_SECS: f32 = 0.8;
    pub const SHOCK_COOLDOWN_SECS: f32 = 0.6;
    pub const SHOCK_RANGE: f32 = 3.5;
    /// Power kept on each arc to a neighbour, and the least that still arcs.
    pub const SHOCK_FALLOFF: f32 = 0.6;
    pub const SHOCK_MIN_POWER: f32 = 0.3;
    pub const BEAM_FORCE: f32 = 5.0;
    pub const STUN_DRAG: f32 = 4.0;
    pub const SHOT_RADIUS: f32 = 0.22;
    pub const SHOT_SECS: f32 = 6.0;
    pub const SHARD_RADIUS: f32 = 0.18;
    pub const PLAYER_SHOVE: f32 = 0.5;
    pub const PLAYER_BLAST_SHARE: f32 = 0.5;
    pub const HURT_INVULN_SECS: f32 = 1.2;
    pub const HURT_KNOCKBACK: f32 = 8.0;
    pub const BOOST_SPEED: f32 = 1.35;
    pub const PICKUP_SECS: f32 = 8.0;
    pub const PICKUP_RADIUS: f32 = 0.5;
    /// Protection given by collecting a shimmer.
    pub const SHIMMER_SECS: f32 = 2.0;
    /// Brief protection after a close call so a follow-up hit cannot punish the dodge right away.
    pub const NEAR_MISS_GRACE_SECS: f32 = 0.5;
    pub const DUMMY_RESPAWN_SECS: f32 = 3.0;
}
