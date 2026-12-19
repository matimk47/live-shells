//! Self-demonstrating pedestals: a small stage running the real game, so what an item shows
//! is exactly what it does.

use glam::Vec2;

use crate::arena::Arena;
use crate::content::Tag;
use crate::entity::{Body, Tags};
use crate::game::{Event, Game, Input, STEP_HZ};
use crate::hooks::Hooks;
use crate::registry::Catalog;

/// Distance from the centre of a stage to its edges.
pub const STAGE_HALF: f32 = 4.5;
/// Shells move this much slower on a stage, so the eye can follow them.
const SPEED_SCALE: f32 = 0.45;
/// Shells a stage plays with, whatever the run has reached.
const STAGE_CLIP: usize = 3;

#[derive(Debug)]
pub struct Stage {
    pub game: Game,
    /// Steps into the current loop.
    tick: u32,
}

fn tick_at(secs: f32) -> u32 {
    (f64::from(secs) * STEP_HZ).round() as u32
}

impl Stage {
    fn new() -> Self {
        let (near, far) = (STAGE_HALF, STAGE_HALF * 0.55);
        let boundary = [
            (-far, -near),
            (far, -near),
            (near, -far),
            (near, far),
            (far, near),
            (-far, near),
            (-near, far),
            (-near, -far),
        ];
        let arena = Arena {
            boundary: boundary.into_iter().map(Vec2::from).collect(),
            ..Arena::default()
        };
        let mut game = Game::new(arena, Vec2::new(0.0, 3.0));
        // Enough to show shells that work together.
        game.set_clip_size(STAGE_CLIP);
        game.tunables.assist_strength = 0.0;
        game.tunables.speed_scale = SPEED_SCALE;
        Self { game, tick: 0 }
    }

    /// True on the one step `secs` into the loop.
    pub fn at(&self, secs: f32) -> bool {
        self.tick == tick_at(secs)
    }

    pub fn between(&self, from: f32, to: f32) -> bool {
        (tick_at(from)..tick_at(to)).contains(&self.tick)
    }

    /// Starts over once the loop has run for `secs`.
    pub fn loop_every(&mut self, secs: f32) {
        if self.tick >= tick_at(secs) {
            self.tick = 0;
        }
    }

    /// Clears the stage and stands the skater at `player`.
    pub fn set(&mut self, player: Vec2) {
        self.game.reset_play(player);
    }

    /// A breakable post.
    pub fn post(&mut self, pos: Vec2) {
        self.game.add_target(pos, Vec2::ZERO);
    }

    /// A loose block with the given tags.
    pub fn prop(&mut self, pos: Vec2, radius: f32, tags: &[Tag], mass: f32) {
        let mut body = Body::new("prop", pos, radius);
        body.tags = Tags::of(tags);
        body.mass = mass;
        body.drag = 1.2;
        self.game.add_prop(body);
    }

    /// Fires along each direction at its time and recalls at each of `recalls`.
    pub fn script(&self, fires: &[(f32, Vec2)], recalls: &[f32]) -> Input {
        let fire = fires.iter().find(|(secs, _)| self.at(*secs));
        Input {
            aim: fire.map(|&(_, aim)| aim),
            fire: fire.is_some(),
            recall_released: recalls.iter().any(|&secs| self.at(secs)),
            ..Input::default()
        }
    }
}

#[derive(Debug)]
pub struct Pedestal {
    stage: Stage,
    script: Box<dyn Hooks>,
    events: Vec<Event>,
}

impl Pedestal {
    /// A pedestal for a shell, or `None` if the id is unknown.
    pub fn shell(catalog: &Catalog, id: &str) -> Option<Self> {
        let mut stage = Stage::new();
        for slot in 0..stage.game.shells.len() {
            if !stage.game.load_shell(slot, catalog, id) {
                return None;
            }
        }
        let script = catalog.shell_hooks(id)?;
        Some(Self::with(stage, script))
    }

    /// A pedestal for a frame mod, shown on ordinary shells.
    pub fn modifier(catalog: &Catalog, id: &str) -> Option<Self> {
        let mut stage = Stage::new();
        if !stage.game.add_mod(catalog, id) {
            return None;
        }
        let script = catalog.mod_hooks(id)?;
        Some(Self::with(stage, script))
    }

    fn with(stage: Stage, script: Box<dyn Hooks>) -> Self {
        Self {
            stage,
            script,
            events: Vec::new(),
        }
    }

    pub fn step(&mut self, dt: f32) {
        let input = self.script.demo_behavior(&mut self.stage);
        self.events.clear();
        self.stage.game.step(&input, dt, &mut self.events);
        self.stage.tick += 1;
    }

    pub fn game(&self) -> &Game {
        &self.stage.game
    }

    /// What happened on the last step.
    pub fn events(&self) -> &[Event] {
        &self.events
    }
}
