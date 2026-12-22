//! Lifecycle hooks shared by shells and frame mods.
//!
//! A shell's hooks run for that shell only. A mod's run for every shell.

use std::fmt::Debug;

use glam::Vec2;

use crate::arena::Arena;
use crate::entity::{Mark, Peer};
use crate::game::{Event, Input};
use crate::pedestal::Stage;
use crate::player::Player;
use crate::shell::Shell;
use crate::world::World;

/// What a hook can read and change, about one shell.
pub struct Cast<'a> {
    pub shell: &'a mut Shell,
    pub index: usize,
    /// Every shell in the clip as this step began.
    pub peers: &'a [Peer],
    pub player: &'a mut Player,
    pub world: &'a mut World,
    pub arena: &'a Arena,
    pub events: &'a mut Vec<Event>,
}

pub trait Hooks: Debug + Send + Sync {
    fn on_fire(&mut self, _cast: &mut Cast) {}
    fn on_bounce(&mut self, _cast: &mut Cast) {}
    fn on_hit(&mut self, _cast: &mut Cast, _uid: u32) {}
    /// Another shell has flown into this one where it lies. Only for shells that `bursts`.
    fn on_struck(&mut self, _cast: &mut Cast) {}
    fn on_settle(&mut self, _cast: &mut Cast) {}
    fn on_recall_start(&mut self, _cast: &mut Cast) {}
    fn on_recall_tick(&mut self, _cast: &mut Cast, _dt: f32) {}
    /// Sideways velocity a recall picks up at `shell`, which the preview also follows.
    fn recall_drift(&self, _shell: Vec2, _player: Vec2, _player_vel: Vec2) -> Vec2 {
        Vec2::ZERO
    }
    fn on_catch(&mut self, _cast: &mut Cast, _perfect: bool) {}
    fn on_tick(&mut self, _cast: &mut Cast, _dt: f32) {}
    fn on_room_clear(&mut self, _player: &mut Player, _world: &mut World) {}

    /// How much this widens the Perfect Catch window.
    fn catch_window_scale(&self) -> f32 {
        1.0
    }

    /// Whether a shell of this kind holds one end of a wire of its own.
    fn strings_wire(&self) -> bool {
        false
    }

    /// Whether another shell can set this one off (`Tunables::drop_and_burst`).
    fn bursts(&self) -> bool {
        false
    }

    /// Whether this bends a flying shell's heading after launch (so a straight bank preview
    /// would mislead).
    fn curves_flight(&self) -> bool {
        false
    }

    fn marks(&self, _shell: &Shell, _peers: &[Peer], _skater: Vec2, _out: &mut Vec<Mark>) {}

    /// How strongly this shell is pulling on its surroundings, 0 to 1.
    fn field_strength(&self, _shell: &Shell) -> f32 {
        0.0
    }

    /// Drives a pedestal's small stage so the item shows what it does. Called once a step;
    /// returns what the stand-in skater does.
    fn demo_behavior(&self, pedestal: &mut Stage) -> Input;
}
