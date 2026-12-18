//! Owns the running `sim::game::Game` and advances it at a fixed rate.

use bevy::prelude::*;
use sim::content::ShapeDefinition;
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::script;

pub const DEFAULT_SHAPE: &str = "wide_basin";
pub const SANDBOX_SHAPE: &str = "sandbox_room";

#[derive(Resource)]
pub struct Session {
    pub game: Game,
    /// Index into the loaded regions, for the palette.
    pub region: usize,
    /// Bumped whenever the arena is replaced, so views rebuild.
    pub layout: u32,
}

impl Session {
    pub fn new(shape: &ShapeDefinition) -> Self {
        let mut game = Game::from_shape(shape);
        game.spawn_dummies();
        Self {
            game,
            region: 0,
            layout: 0,
        }
    }

    /// Replaces the clearing, keeping the sandbox's settings.
    pub fn load(&mut self, shape: &ShapeDefinition) {
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        game.set_clip_size(self.game.shells.len());
        game.spawn_dummies();
        self.game = game;
        self.layout += 1;
    }
}

/// Player intent gathered from devices since the last simulation step.
#[derive(Resource, Default)]
pub struct Intent(pub Input);

impl Intent {
    /// Reads the intent for one step. Edges are consumed, held state stays.
    fn take(&mut self) -> Input {
        let out = self.0;
        self.0.fire = false;
        self.0.recall_released = false;
        self.0.dash = false;
        out
    }
}

/// When present, a scripted player drives the game instead of the devices.
#[derive(Resource, Default)]
pub struct Demo(u64);

#[derive(Message, Clone, Copy)]
pub struct SimEvent(pub Event);

pub fn plugin(app: &mut App) {
    app.insert_resource(Time::<Fixed>::from_hz(STEP_HZ))
        .init_resource::<Intent>()
        .add_message::<SimEvent>()
        .add_systems(FixedUpdate, step);
}

fn step(
    time: Res<Time>,
    mut session: ResMut<Session>,
    mut intent: ResMut<Intent>,
    demo: Option<ResMut<Demo>>,
    mut out: MessageWriter<SimEvent>,
    mut events: Local<Vec<Event>>,
) {
    let input = match demo {
        Some(mut demo) => {
            demo.0 += 1;
            script::input(&session.game, demo.0 - 1)
        }
        None => intent.take(),
    };
    session.game.step(&input, time.delta_secs(), &mut events);
    out.write_batch(events.drain(..).map(SimEvent));
}
