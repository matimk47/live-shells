//! A deterministic stand-in player for the smoke test and unattended screenshots.

use glam::Vec2;

use crate::collision::point_in_polygon;
use crate::content::ShapeDefinition;
use crate::game::{Game, Input, STEP_HZ};
use crate::shell::ShellState;
use crate::tuning::shell::MAX_CLIP;

/// Intent for the given step number: skate in loops, shoot at targets, recall now and then.
pub fn input(game: &Game, step: u64) -> Input {
    let secs = step as f32 / STEP_HZ as f32;
    let phase = step % 360;
    let alive: Vec<Vec2> = game
        .targets
        .iter()
        .filter(|t| t.alive())
        .map(|t| t.pos)
        .collect();
    let aim = match alive.len() {
        0 => Vec2::from_angle(secs * 1.7),
        n => alive[(step / 45) as usize % n] - game.player.pos,
    };
    Input {
        move_dir: Vec2::from_angle(secs * 0.8) * 0.9,
        aim: Some(aim),
        fire: step % 45 == 1,
        recall_held: (240..300).contains(&phase),
        recall_released: phase == 300,
        dash: step % 170 == 90,
    }
}

/// Plays `steps` steps in a shape and checks nothing escapes or goes non-finite.
pub fn smoke_run(shape: &ShapeDefinition, steps: u64) -> Result<(), String> {
    for clip in [MAX_CLIP - 1, MAX_CLIP] {
        let mut game = Game::from_shape(shape);
        game.set_clip_size(clip);
        game.spawn_dummies();
        let mut events = Vec::new();
        for step in 0..steps {
            let intent = input(&game, step);
            game.step(&intent, 1.0 / STEP_HZ as f32, &mut events);
            events.clear();

            let fail = |what: String| Err(format!("{}: step {step}: {what}", shape.id));
            if !point_in_polygon(game.player.pos, &game.arena.boundary) {
                return fail(format!("player left the floor at {}", game.player.pos));
            }
            for (i, shell) in game.shells.iter().enumerate() {
                let resting_inside = matches!(shell.state, ShellState::Idle | ShellState::Caught)
                    || point_in_polygon(shell.pos, &game.arena.boundary);
                if !shell.pos.is_finite()
                    || (shell.state != ShellState::Recalling && !resting_inside)
                {
                    return fail(format!("shell {i} ({:?}) at {}", shell.state, shell.pos));
                }
            }
        }
    }
    Ok(())
}
