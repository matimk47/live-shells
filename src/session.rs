//! Owns the running `sim::game::Game` and advances it at a fixed rate.

use bevy::prelude::*;
use sim::content::ShapeDefinition;
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::registry::Catalog;
use sim::{practice, script};

use crate::GameContent;

pub const DEFAULT_SHAPE: &str = "wide_basin";
pub const SANDBOX_SHAPE: &str = "sandbox_room";
/// What every slot holds at the start.
const STARTING_SHELL: &str = "kinetic_standard";

/// How long a cleared practice clearing stays empty before it refills.
const REFILL_SECS: f32 = 3.0;

#[derive(Resource)]
pub struct Session {
    pub game: Game,
    /// Index into the loaded regions, for the palette.
    pub region: usize,
    /// Bumped whenever the arena or its contents are replaced, so views rebuild.
    pub layout: u32,
    /// In the practice clearing, which refills once cleared.
    practice: bool,
    refill_in: Option<f32>,
}

impl Session {
    pub fn new(shape: &ShapeDefinition, catalog: &Catalog) -> Self {
        let mut game = Game::from_shape(shape);
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        let mut session = Self::around(game);
        session.fill(shape, catalog);
        session
    }

    /// Changes the clip size; a new slot gets the starting shell.
    pub fn set_clip_size(&mut self, size: usize, catalog: &Catalog) {
        let old = self.game.shells.len();
        self.game.set_clip_size(size);
        for slot in old..self.game.shells.len() {
            self.game.load_shell(slot, catalog, STARTING_SHELL);
        }
    }

    /// A session with nothing added to the clearing.
    pub fn around(game: Game) -> Self {
        Self {
            game,
            region: 0,
            layout: 0,
            practice: false,
            refill_in: None,
        }
    }

    fn fill(&mut self, shape: &ShapeDefinition, catalog: &Catalog) {
        self.practice = shape.id != SANDBOX_SHAPE;
        self.refill_in = None;
        if self.practice {
            practice::lay_out(&mut self.game, catalog);
        } else {
            self.game.spawn_dummies();
        }
    }

    /// Replaces the clearing, keeping the loadout and the sandbox's settings.
    pub fn load(&mut self, shape: &ShapeDefinition, catalog: &Catalog) {
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        game.set_clip_size(self.game.shells.len());
        for (slot, kit) in self.game.kits.iter().enumerate() {
            game.load_shell(slot, catalog, &kit.id);
        }
        for kit in &self.game.mods {
            game.add_mod(catalog, &kit.id);
        }
        self.game = game;
        self.fill(shape, catalog);
        self.layout += 1;
    }

    /// Removes everything from the clearing.
    pub fn clear(&mut self) {
        self.game.world = Default::default();
        self.refill_in = None;
        self.layout += 1;
    }

    fn refill(&mut self, dt: f32, cleared: bool, catalog: &Catalog) {
        if cleared && self.practice {
            self.refill_in = Some(REFILL_SECS);
        }
        let Some(left) = self.refill_in else {
            return;
        };
        if left > dt {
            self.refill_in = Some(left - dt);
            return;
        }
        self.clear();
        practice::lay_out(&mut self.game, catalog);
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
    content: Res<GameContent>,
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
    let dt = time.delta_secs();
    session.game.step(&input, dt, &mut events);
    let cleared = events.contains(&Event::RoomCleared);
    session.refill(dt, cleared, &content.0);
    out.write_batch(events.drain(..).map(SimEvent));
}
