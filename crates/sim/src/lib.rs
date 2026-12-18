//! Engine-light game logic. Nothing here may depend on Bevy or open a window.
//!
//! The ground plane is 2D: `Vec2::x` is world X and `Vec2::y` is world Z (towards the camera).

pub mod aim;
pub mod arena;
pub mod catch;
pub mod collision;
pub mod content;
pub mod framing;
pub mod game;
pub mod player;
pub mod script;
pub mod shell;
pub mod target;
pub mod tuning;
pub mod worldgen;
