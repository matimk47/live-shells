//! Engine-light game logic. Nothing here may depend on Bevy or open a window.
//!
//! The ground plane is 2D: `Vec2::x` is world X and `Vec2::y` is world Z (towards the camera).

pub mod aim;
pub mod arena;
pub mod bank;
pub mod behaviors;
pub mod catch;
pub mod collision;
pub mod content;
pub mod entity;
pub mod framing;
pub mod game;
pub mod hooks;
pub mod layout;
pub mod modes;
pub mod nav;
pub mod pedestal;
pub mod player;
pub mod practice;
pub mod progression;
pub mod props;
pub mod registry;
pub mod script;
pub mod shell;
pub mod trace;
pub mod tuning;
pub mod world;
pub mod worldgen;
