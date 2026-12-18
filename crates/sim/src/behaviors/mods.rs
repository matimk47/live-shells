//! The four frame mods. Each changes how shells behave, never how hard they hit outright.

use glam::Vec2;

use crate::content::Tag;
use crate::entity::{Ink, Mark};
use crate::game::Input;
use crate::hooks::{Cast, Hooks};
use crate::pedestal::Stage;
use crate::registry::Reader;
use crate::shell::ShellState;
use crate::world::Flash;

const STAND: Vec2 = Vec2::new(0.0, 3.0);

/// Recalled shells swing out the way the skater is moving.
#[derive(Debug)]
pub struct CurvedRecall {
    curve: f32,
}

impl CurvedRecall {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            curve: params.positive("curve"),
        })
    }
}

impl Hooks for CurvedRecall {
    fn on_recall_tick(&mut self, cast: &mut Cast, _dt: f32) {
        cast.shell.drift = self.recall_drift(cast.shell.pos, cast.player.pos, cast.player.vel);
    }

    fn recall_drift(&self, shell: Vec2, player: Vec2, player_vel: Vec2) -> Vec2 {
        let towards = player - shell;
        let along = towards.normalize_or_zero();
        let sideways = player_vel - along * player_vel.dot(along);
        // The swing fades out close in, so the shell still arrives.
        sideways * self.curve * (towards.length() / 6.0).min(1.0)
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(STAND);
            stage.post(Vec2::new(1.4, -0.5));
        }
        let mut input = stage.script(&[(0.3, Vec2::NEG_Y)], &[1.8]);
        if stage.between(1.7, 2.3) {
            input.move_dir = Vec2::X;
        }
        input
    }
}

/// The first bounce of a flight speeds a shell up and makes it hit a little harder.
#[derive(Debug)]
pub struct Superheated {
    boost: f32,
    bonus: f32,
}

impl Superheated {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            boost: params.positive("speed_boost"),
            bonus: params.positive("damage_bonus"),
        })
    }
}

impl Hooks for Superheated {
    fn on_bounce(&mut self, cast: &mut Cast) {
        let live = matches!(cast.shell.state, ShellState::Launched | ShellState::Flying);
        if live && cast.shell.heat == 0.0 {
            cast.shell.vel *= self.boost;
            cast.shell.heat = self.bonus;
        }
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(Vec2::new(-2.0, 3.0));
            stage.post(Vec2::new(2.0, -1.0));
        }
        stage.script(&[(0.3, Vec2::new(0.45, -1.0))], &[2.3])
    }
}

/// A forgiving catch with a burst of speed after it.
#[derive(Debug)]
pub struct WideCatch {
    scale: f32,
    pulse: f32,
}

impl WideCatch {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            scale: params.within("window_scale", 1.0, 3.0),
            pulse: params.positive("pulse_secs"),
        })
    }
}

impl Hooks for WideCatch {
    fn catch_window_scale(&self) -> f32 {
        self.scale
    }

    fn on_catch(&mut self, cast: &mut Cast, _perfect: bool) {
        cast.player.boost = cast.player.boost.max(self.pulse);
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(Vec2::new(-2.5, 2.5));
        }
        let mut input = stage.script(&[(0.3, Vec2::new(0.3, -1.0))], &[1.7]);
        // Tap as the shell closes in, which is the Perfect Catch.
        let me = stage.game.player.pos;
        input.dash = stage
            .game
            .shells
            .iter()
            .any(|s| s.state == ShellState::Recalling && s.pos.distance(me) < 3.0);
        if stage.between(2.2, 2.8) {
            input.move_dir = Vec2::X;
        }
        input
    }
}

/// Catching a shell pushes everything nearby away and swats incoming shots.
#[derive(Debug)]
pub struct Shockwave {
    radius: f32,
    force: f32,
}

impl Shockwave {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            radius: params.positive("radius"),
            force: params.positive("force"),
        })
    }
}

impl Hooks for Shockwave {
    fn on_catch(&mut self, cast: &mut Cast, _perfect: bool) {
        let center = cast.player.pos;
        let near: Vec<(u32, Vec2)> = cast
            .world
            .bodies()
            .filter(|b| b.solid() && b.pos.distance(center) <= self.radius + b.radius)
            .map(|b| (b.uid, (b.pos - center).normalize_or(Vec2::X)))
            .collect();
        for (uid, away) in near {
            cast.world.apply_force(uid, away * self.force);
        }
        cast.world
            .shots
            .retain(|s| s.friendly || s.pos.distance(center) > self.radius);
        cast.world.flashes.push(Flash::new(
            Mark::Ring {
                center,
                radius: self.radius,
                ink: Ink::Shimmer,
            },
            0.25,
        ));
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(Vec2::new(0.0, 1.0));
            for spot in [(-1.6, 1.0), (1.6, 1.4), (0.3, 2.7)] {
                stage.prop(spot.into(), 0.35, &[Tag::Movable], 1.0);
            }
        }
        stage.script(&[(0.3, Vec2::NEG_Y)], &[1.8])
    }
}
