//! Owns the running `sim::game::Game`, seamless clearing progression, and XDG save hooks.

use bevy::prelude::*;
use sim::content::ShapeDefinition;
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::registry::Catalog;
use sim::tuning::shell as shell_tune;
use sim::worldgen::{self, ArchReward, Archway, ClearingPlan};
use sim::{practice, script};

use crate::GameContent;
use crate::persistence::{self, RunSave};

pub const DEFAULT_SHAPE: &str = "wide_basin";
pub const SANDBOX_SHAPE: &str = "sandbox_room";
/// What every slot holds at the start.
const STARTING_SHELL: &str = "kinetic_standard";
/// Distance from an open exit archway that triggers seamless transition.
const ARCH_TRIGGER_RADIUS: f32 = 2.6;
/// Seconds for the soft fade when all shield petals shatter.
const RESET_FADE_SECS: f32 = 0.52;

/// Endless run metadata persisted across clearings via `persistence::RunSave`.
#[derive(Debug, Clone)]
pub struct RunState {
    pub seed: u64,
    pub depth: u32,
    pub best_depth: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub archways: Vec<Archway>,
    pub dropped_shell: Option<(String, Vec2)>,
    pub next_replace_slot: usize,
    pub is_warden: bool,
    pub save_enabled: bool,
    pub lost_fade: f32,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            seed: 0x11FE_54E1_1500_0001,
            depth: 0,
            best_depth: 0,
            streak: 0,
            best_streak: 0,
            archways: Vec::new(),
            dropped_shell: None,
            next_replace_slot: 0,
            is_warden: false,
            save_enabled: true,
            lost_fade: 0.0,
        }
    }
}

#[derive(Resource)]
pub struct Session {
    pub game: Game,
    /// Index into the loaded regions, for the palette and music.
    pub region: usize,
    /// Shallow ponds as centre and radius. Only the view cares.
    pub water: Vec<(Vec2, f32)>,
    /// Bumped whenever the arena or its contents are replaced, so views rebuild.
    pub layout: u32,
    /// Endless progression state (archways, depth, streaks, dropped shell).
    pub run: RunState,
    /// In the practice clearing or generated run (not sandbox).
    practice: bool,
    refill: practice::Refill,
}

impl Session {
    pub fn new(shape: &ShapeDefinition, catalog: &Catalog) -> Self {
        let mut game = Game::from_shape(shape);
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        let mut session = Self::around(game);
        session.water = ponds(shape);
        session.fill(shape, catalog);
        session.sync_archways_from_plan(catalog, false);
        session
    }

    /// Resumes from a validated `RunSave` if all saved IDs still exist in `catalog`.
    pub fn resume(save: RunSave, catalog: &Catalog) -> Option<Self> {
        let regions = &catalog.content.regions;
        let region = save.region % regions.len();
        let plan = worldgen::generate(catalog, save.seed, region, save.depth, false);
        let shape = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == plan.shape_id)?;
        let mut game = Game::from_shape(shape);
        let clip_size = save
            .shells
            .len()
            .clamp(shell_tune::START_CLIP, shell_tune::MAX_CLIP);
        game.set_clip_size(clip_size);
        for slot in 0..clip_size {
            let id = save
                .shells
                .get(slot)
                .map(String::as_str)
                .unwrap_or(STARTING_SHELL);
            if !game.load_shell(slot, catalog, id) {
                game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }
        for mod_id in &save.mods {
            game.add_mod(catalog, mod_id);
        }
        game.player.petals = save.petals.clamp(1, game.player.max_petals);
        worldgen::populate(&mut game, catalog, &plan);
        let mut session = Self::around(game);
        session.region = region;
        session.water = ponds(shape);
        session.practice = false;
        session.run = RunState {
            seed: save.seed,
            depth: save.depth,
            best_depth: save.best_depth.max(save.depth),
            streak: save.streak,
            best_streak: save.best_streak.max(save.streak),
            archways: plan.archways,
            dropped_shell: None,
            next_replace_slot: 0,
            is_warden: plan.is_warden,
            save_enabled: true,
            lost_fade: 0.0,
        };
        Some(session)
    }

    fn sync_archways_from_plan(&mut self, catalog: &Catalog, risky: bool) {
        let plan = worldgen::generate(catalog, self.run.seed, self.region, self.run.depth, risky);
        self.run.archways = plan.archways;
        self.run.is_warden = plan.is_warden;
    }

    fn apply_plan(&mut self, plan: ClearingPlan, catalog: &Catalog) {
        let Some(shape) = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == plan.shape_id)
        else {
            return;
        };
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        game.player.petals = self.game.player.petals.max(1);
        game.set_clip_size(self.game.shells.len());
        for (slot, kit) in self.game.kits.iter().enumerate() {
            game.load_shell(slot, catalog, &kit.id);
        }
        for kit in &self.game.mods {
            game.add_mod(catalog, &kit.id);
        }
        worldgen::populate(&mut game, catalog, &plan);
        self.game = game;
        self.region = plan.region;
        self.water = ponds(shape);
        self.practice = false;
        self.refill = Default::default();
        self.run.depth = plan.depth;
        self.run.best_depth = self.run.best_depth.max(plan.depth);
        self.run.archways = plan.archways;
        self.run.is_warden = plan.is_warden;
        self.run.dropped_shell = None;
        self.layout += 1;
    }

    /// Equips an archway reward (expanding clip up to 4 slots or popping oldest shell out).
    fn equip_reward(&mut self, reward: &ArchReward, catalog: &Catalog) {
        match reward {
            ArchReward::Shell(id) => {
                if self.game.shells.len() < shell_tune::MAX_CLIP {
                    let slot = self.game.shells.len();
                    self.set_clip_size(slot + 1, catalog);
                    self.game.load_shell(slot, catalog, id);
                } else {
                    let slot = self.run.next_replace_slot % self.game.shells.len();
                    self.run.next_replace_slot = (slot + 1) % self.game.shells.len();
                    self.game.load_shell(slot, catalog, id);
                }
            }
            ArchReward::Mod(id) => {
                self.game.add_mod(catalog, id);
            }
        }
    }

    fn save_run(&self) {
        if !self.run.save_enabled || self.run.is_warden {
            return;
        }
        persistence::save(&RunSave {
            seed: self.run.seed,
            region: self.region,
            depth: self.run.depth,
            best_depth: self.run.best_depth,
            streak: self.run.streak,
            best_streak: self.run.best_streak,
            petals: self
                .game
                .player
                .petals
                .clamp(1, self.game.player.max_petals),
            shells: self.game.kits.iter().map(|k| k.id.to_string()).collect(),
            mods: self.game.mods.iter().map(|k| k.id.to_string()).collect(),
        });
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
            water: Vec::new(),
            layout: 0,
            run: RunState::default(),
            practice: false,
            refill: Default::default(),
        }
    }

    fn fill(&mut self, shape: &ShapeDefinition, catalog: &Catalog) {
        self.practice = shape.id != SANDBOX_SHAPE;
        self.refill = Default::default();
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
        self.water = ponds(shape);
        self.fill(shape, catalog);
        self.run.archways.clear();
        self.run.dropped_shell = None;
        self.layout += 1;
    }

    /// Removes everything from the clearing.
    pub fn clear(&mut self) {
        self.game.world.clear();
        self.refill = Default::default();
        self.run.archways.clear();
        self.run.dropped_shell = None;
        self.layout += 1;
    }

    fn reset_run(&mut self, catalog: &Catalog) {
        let Some(shape) = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == DEFAULT_SHAPE)
        else {
            return;
        };
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        practice::lay_out(&mut game, catalog);
        self.game = game;
        self.region = 0;
        self.water = ponds(shape);
        self.practice = true;
        self.refill = Default::default();
        self.run.depth = 0;
        self.run.streak = 0;
        self.run.dropped_shell = None;
        self.run.lost_fade = 0.0;
        self.sync_archways_from_plan(catalog, false);
        self.layout += 1;
        self.save_run();
    }

    fn transition_via(&mut self, index: usize, catalog: &Catalog) {
        let Some(arch) = self.run.archways.get(index).cloned() else {
            return;
        };
        let old_shell = (self.game.shells.len() >= shell_tune::MAX_CLIP).then(|| {
            self.game.kits[self.run.next_replace_slot % self.game.shells.len()]
                .id
                .to_string()
        });
        self.equip_reward(&arch.reward, catalog);
        self.run.streak += 1;
        self.run.best_streak = self.run.best_streak.max(self.run.streak);
        let plan = worldgen::generate(
            catalog,
            self.run.seed,
            arch.next_region,
            arch.next_depth,
            arch.risky,
        );
        self.apply_plan(plan, catalog);
        // If clip was full, leave the popped oldest shell right behind the new entrance!
        if let Some(old_id) = old_shell {
            self.run.dropped_shell = Some((old_id, self.game.spawn() + Vec2::new(0.0, 2.0)));
        }
        self.save_run();
    }

    fn check_archways(&mut self, catalog: &Catalog) {
        if !self.game.world.cleared || self.run.archways.is_empty() {
            return;
        }
        let pos = self.game.player.pos;
        if let Some(index) = self
            .run
            .archways
            .iter()
            .position(|a| a.pos.distance(pos) <= ARCH_TRIGGER_RADIUS)
        {
            self.transition_via(index, catalog);
        }
    }

    fn check_dropped_shell(&mut self, catalog: &Catalog) {
        let Some((ref id, pos)) = self.run.dropped_shell else {
            return;
        };
        if self.game.player.pos.distance(pos) <= 1.25 {
            let slot = self.run.next_replace_slot % self.game.shells.len();
            self.game.load_shell(slot, catalog, id);
            self.run.dropped_shell = None;
        }
    }

    fn refill(&mut self, dt: f32, cleared: bool, catalog: &Catalog) {
        // Keep practice clearing refilling only if there are no active exit archways.
        if self.practice
            && self.run.archways.is_empty()
            && self.refill.step(&mut self.game, catalog, dt, cleared)
        {
            self.layout += 1;
        }
    }
}

fn ponds(shape: &ShapeDefinition) -> Vec<(Vec2, f32)> {
    shape
        .water
        .iter()
        .map(|pond| (Vec2::new(pond.center.0, pond.center.1), pond.radius))
        .collect()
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
    let dt = time.delta_secs();
    if session.run.lost_fade > 0.0 {
        session.run.lost_fade += dt;
        if session.run.lost_fade >= RESET_FADE_SECS {
            session.reset_run(&content.0);
        }
        return;
    }

    let input = match demo {
        Some(mut demo) => {
            demo.0 += 1;
            script::input(&session.game, demo.0 - 1)
        }
        None => intent.take(),
    };
    session.game.step(&input, dt, &mut events);
    if events.contains(&Event::RunLost) {
        session.run.lost_fade = dt.max(0.01);
    }
    let cleared = events.contains(&Event::RoomCleared);
    session.refill(dt, cleared, &content.0);
    session.check_dropped_shell(&content.0);
    session.check_archways(&content.0);
    out.write_batch(events.drain(..).map(SimEvent));
}
