//! A deterministic stand-in player for the smoke test and unattended screenshots.

use glam::Vec2;

use crate::collision::point_in_polygon;
use crate::content::ShapeDefinition;
use crate::game::{Game, Input, STEP_HZ};
use crate::pedestal::Pedestal;
use crate::registry::Catalog;
use crate::shell::ShellState;
use crate::tuning::shell::{MAX_CLIP, START_CLIP};

/// Intent for the given step number: skate in loops, shoot at targets, recall now and then.
pub fn input(game: &Game, step: u64) -> Input {
    let secs = step as f32 / STEP_HZ as f32;
    let phase = step % 360;
    let count = game.world.bodies().filter(|b| !b.floor).count();
    let aim = if count == 0 {
        Vec2::from_angle(secs * 1.7)
    } else {
        let pick = (step / 45) as usize % count;
        let pos = game
            .world
            .bodies()
            .filter(|b| !b.floor)
            .nth(pick)
            .map_or(game.player.pos, |b| b.pos);
        pos - game.player.pos
    };
    Input {
        move_dir: Vec2::from_angle(secs * 0.8) * 0.9,
        aim: Some(aim),
        fire: step % 45 == 1,
        recall_held: (240..300).contains(&phase),
        recall_released: phase == 300,
        dash: step % 170 == 90,
        cycle: 0,
    }
}

/// Fails if the player or a shell has left the floor, or anything has gone non-finite.
fn check(game: &Game) -> Result<(), String> {
    let inside = |p: Vec2| p.is_finite() && point_in_polygon(p, &game.arena.boundary);
    if !inside(game.player.pos) {
        return Err(format!("player left the floor at {}", game.player.pos));
    }
    for (i, shell) in game.shells.iter().enumerate() {
        let carried = matches!(shell.state, ShellState::Idle | ShellState::Caught);
        let ok = carried
            || (shell.pos.is_finite()
                && (shell.state == ShellState::Recalling || inside(shell.pos)));
        if !ok {
            return Err(format!("shell {i} ({:?}) at {}", shell.state, shell.pos));
        }
    }
    if let Some(body) = game.world.bodies().find(|b| !inside(b.pos)) {
        return Err(format!("{} left the floor at {}", body.kind, body.pos));
    }
    Ok(())
}

/// Puts one of everything in the clearing.
fn fill(game: &mut Game, catalog: &Catalog) {
    let center = game.arena.center();
    let c = &catalog.content;
    let spawnable = c.enemies.iter().chain(&c.hazards).chain(&c.wardens);
    for (i, def) in spawnable.enumerate() {
        let spot = center + Vec2::from_angle(i as f32 * 2.4) * (3.0 + (i % 4) as f32 * 2.5);
        for n in 0..def.cluster {
            let offset = Vec2::from_angle(n as f32 * 1.6) * (n as f32 * 0.5);
            game.spawn_entity(catalog, &def.id, spot + offset, center - spot);
        }
    }
    game.add_target(center, Vec2::new(3.0, 0.0));
}

/// Plays `steps` steps of a full clearing in a shape, rotating through every shell and mod.
pub fn smoke_run(catalog: &Catalog, shape: &ShapeDefinition, steps: u64) -> Result<(), String> {
    let content = &catalog.content;
    let dt = 1.0 / STEP_HZ as f32;
    for clip in [START_CLIP, MAX_CLIP] {
        let mut game = Game::from_shape(shape);
        game.set_clip_size(clip);
        fill(&mut game, catalog);
        let mut events = Vec::new();
        for step in 0..steps {
            if step % 900 == 0 {
                let turn = (step / 900) as usize;
                for slot in 0..clip {
                    let def = &content.shells[(turn * clip + slot) % content.shells.len()];
                    game.load_shell(slot, catalog, &def.id);
                }
                game.mods.clear();
                if let Some(def) = content.mods.get(turn % (content.mods.len() + 1)) {
                    game.add_mod(catalog, &def.id);
                }
                if turn % 3 == 2 {
                    game.world = Default::default();
                    fill(&mut game, catalog);
                }
            }
            let intent = input(&game, step);
            game.step(&intent, dt, &mut events);
            events.clear();
            check(&game).map_err(|e| format!("{}: step {step}: {e}", shape.id))?;
        }
    }
    Ok(())
}

/// Runs every pedestal for a while and checks its stage stays sound.
pub fn smoke_pedestals(catalog: &Catalog, steps: u64) -> Result<(), String> {
    let c = &catalog.content;
    let shells = c
        .shells
        .iter()
        .map(|d| (&d.id, Pedestal::shell(catalog, &d.id)));
    let mods = c
        .mods
        .iter()
        .map(|d| (&d.id, Pedestal::modifier(catalog, &d.id)));
    for (id, pedestal) in shells.chain(mods) {
        let mut pedestal = pedestal.ok_or_else(|| format!("no pedestal for `{id}`"))?;
        for step in 0..steps {
            pedestal.step(1.0 / STEP_HZ as f32);
            check(pedestal.game()).map_err(|e| format!("pedestal `{id}`: step {step}: {e}"))?;
        }
    }
    Ok(())
}
