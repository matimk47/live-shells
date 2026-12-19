//! Owns the running `sim::game::Game`, seamless clearing progression, and XDG save hooks.

use std::collections::BTreeSet;
use std::hash::{BuildHasher, RandomState};

use bevy::prelude::*;
use sim::content::{Inlay, ShapeDefinition};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::registry::Catalog;
use sim::worldgen::{self, ArchReward, Archway, ClearingPlan, Loadout};
use sim::{practice, progression, script};

use crate::GameContent;
use crate::persistence::{self, RunSave};

pub const DEFAULT_SHAPE: &str = "wide_basin";
pub const SANDBOX_SHAPE: &str = "sandbox_room";
/// The seed of demo runs, so their rooms never change.
pub const FIXED_SEED: u64 = 0x11FE_54E1_1500_0001;
/// What every slot holds at the start.
const STARTING_SHELL: &str = "kinetic_standard";
/// Distance from an open exit archway that triggers seamless transition.
const ARCH_TRIGGER_RADIUS: f32 = 2.6;
/// Seconds for the soft fade when all shield petals shatter.
pub const RESET_FADE_SECS: f32 = 0.85;
/// Grace lockout before a key press restarts after death (avoids accidental skips).
pub const DEATH_LOCKOUT_SECS: f32 = 0.85;
/// Kinetic intro launch burst duration when starting from the live title courtyard.
pub const LAUNCH_SECS: f32 = 0.55;
/// Hades-style chamber transition sweep durations.
pub const EXIT_TRANSITION_SECS: f32 = 0.28;
pub const ENTER_TRANSITION_SECS: f32 = 0.36;
/// Duration of the subtle biome/chamber reveal banner on room entry.
pub const BANNER_SECS: f32 = 2.1;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum RunPhase {
    #[default]
    Playing,
    Title {
        clock: f32,
    },
    Launching {
        timer: f32,
    },
    Dying {
        timer: f32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum TransitionPhase {
    #[default]
    None,
    Exiting {
        arch_index: usize,
        timer: f32,
    },
    Entering {
        timer: f32,
    },
}

/// A shell that a reward pushed out of the clip, waiting to be taken back.
#[derive(Debug, Clone)]
pub struct DroppedShell {
    pub id: String,
    /// The slot it came out of.
    pub slot: usize,
    pub pos: Vec2,
}

/// Endless run metadata persisted across clearings via `persistence::RunSave`.
#[derive(Debug, Clone)]
pub struct RunState {
    pub seed: u64,
    pub depth: u32,
    pub best_depth: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub best_score: u64,
    pub best_combo: u32,
    pub archways: Vec<Archway>,
    pub dropped_shell: Option<DroppedShell>,
    pub next_replace_slot: usize,
    /// Every shell equipped so far, so the doors can lead with others.
    pub equipped: BTreeSet<String>,
    pub is_warden: bool,
    /// What the room is called, for the banner on the way in.
    pub room_name: String,
    /// This clearing was entered through a Risk door.
    pub risky: bool,
    pub save_enabled: bool,
    pub lost_fade: f32,
    pub phase: RunPhase,
    pub transition: TransitionPhase,
    pub banner_title: String,
    pub banner_sub: String,
    pub banner_timer: f32,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            seed: FIXED_SEED,
            depth: 0,
            best_depth: 0,
            streak: 0,
            best_streak: 0,
            best_score: 0,
            best_combo: 0,
            archways: Vec::new(),
            dropped_shell: None,
            next_replace_slot: 0,
            equipped: BTreeSet::new(),
            is_warden: false,
            room_name: String::new(),
            risky: false,
            save_enabled: true,
            lost_fade: 0.0,
            phase: RunPhase::Playing,
            transition: TransitionPhase::None,
            banner_title: String::new(),
            banner_sub: String::new(),
            banner_timer: 0.0,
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
    /// Designs set into the floor of the room.
    pub inlays: Vec<Inlay>,
    /// Bumped whenever the arena or its contents are replaced, so views rebuild.
    pub layout: u32,
    /// Endless progression state (archways, depth, streaks, dropped shell).
    pub run: RunState,
    /// In the practice clearing or generated run (not sandbox).
    practice: bool,
    refill: practice::Refill,
}

impl Session {
    /// A fresh run, standing in its first clearing.
    pub fn new(shape: &ShapeDefinition, catalog: &Catalog, seed: u64) -> Self {
        let mut game = Game::from_shape(shape);
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        let mut session = Self::around(game);
        session.run.seed = seed;
        session.open_first_clearing(catalog);
        session
    }

    /// Puts the run straight into a chamber, so that the demo flags can show any of them.
    /// Names a room to have that one, whatever the generator would have picked.
    pub fn jump(&mut self, catalog: &Catalog, region: usize, depth: u32, room: Option<&str>) {
        self.set_clip_size(progression::clip_size(depth), catalog);
        let loadout = self.loadout();
        let region = region % catalog.content.regions.len();
        let plan =
            worldgen::generate_in(catalog, self.run.seed, region, depth, false, &loadout, room);
        self.apply_plan(plan, catalog);
        self.show_chamber_banner(catalog);
    }

    /// Generates depth 0 of the run and moves the current loadout into it.
    fn open_first_clearing(&mut self, catalog: &Catalog) {
        let loadout = self.loadout();
        let plan = worldgen::generate(catalog, self.run.seed, 0, 0, false, &loadout);
        self.run.risky = false;
        self.apply_plan(plan, catalog);
    }

    /// What the next doors should steer away from. Also notes the clip as equipped.
    fn loadout(&mut self) -> Loadout {
        let held: BTreeSet<String> = self.game.kits.iter().map(|k| k.id.to_string()).collect();
        self.run.equipped.extend(held.iter().cloned());
        Loadout {
            equipped: self.run.equipped.clone(),
            held,
            mods: self.game.mods.iter().map(|k| k.id.to_string()).collect(),
        }
    }

    /// Resumes from a validated `RunSave` if all saved IDs still exist in `catalog`.
    pub fn resume(save: RunSave, catalog: &Catalog) -> Option<Self> {
        let regions = &catalog.content.regions;
        let region = save.region % regions.len();
        // Depth decides the clip, so a save from before this rule is resized to match.
        let clip_size = progression::clip_size(save.depth);
        let held: Vec<&str> = (0..clip_size)
            .map(|slot| save.shells.get(slot).map_or(STARTING_SHELL, String::as_str))
            .collect();
        let mut equipped: BTreeSet<String> = save.equipped.iter().cloned().collect();
        equipped.extend(held.iter().map(|&id| id.to_string()));
        let loadout = Loadout {
            equipped: equipped.clone(),
            held: held.iter().map(|&id| id.to_string()).collect(),
            mods: save.mods.iter().cloned().collect(),
        };
        let plan = worldgen::generate(catalog, save.seed, region, save.depth, save.risky, &loadout);
        let mut game = Game::from_shape(&plan.room);
        game.set_clip_size(clip_size);
        for (slot, id) in held.into_iter().enumerate() {
            if !game.load_shell(slot, catalog, id) {
                game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }
        for mod_id in &save.mods {
            game.add_mod(catalog, mod_id);
        }
        game.player.petals = save.petals.clamp(1, game.player.max_petals);
        game.score = save.score;
        game.best_combo = save.best_combo;
        worldgen::populate(&mut game, catalog, &plan);
        let mut session = Self::around(game);
        session.region = region;
        session.water = ponds(&plan.room);
        session.inlays = plan.room.inlays.clone();
        session.practice = false;
        session.run = RunState {
            seed: save.seed,
            depth: save.depth,
            best_depth: save.best_depth.max(save.depth),
            streak: save.streak,
            best_streak: save.best_streak.max(save.streak),
            best_score: save.best_score.max(save.score),
            best_combo: save.best_combo,
            archways: plan.archways,
            dropped_shell: None,
            next_replace_slot: save.next_replace,
            equipped,
            is_warden: plan.is_warden,
            room_name: plan.room.name,
            risky: save.risky,
            save_enabled: true,
            lost_fade: 0.0,
            phase: RunPhase::Playing,
            transition: TransitionPhase::None,
            banner_title: String::new(),
            banner_sub: String::new(),
            banner_timer: 0.0,
        };
        session.show_chamber_banner(catalog);
        Some(session)
    }

    fn show_chamber_banner(&mut self, catalog: &Catalog) {
        let name = catalog
            .content
            .regions
            .get(self.region)
            .map(|r| r.name.to_uppercase())
            .unwrap_or_else(|| "SANCTUM".into());
        self.run.banner_title = name;
        let chamber = if self.run.is_warden {
            "SANCTUM WARDEN".into()
        } else {
            format!("CHAMBER {}", self.run.depth + 1)
        };
        let room = self.run.room_name.to_uppercase();
        self.run.banner_sub = if room.is_empty() {
            chamber
        } else {
            format!("{chamber} · {room}")
        };
        self.run.banner_timer = BANNER_SECS;
    }

    fn apply_plan(&mut self, plan: ClearingPlan, catalog: &Catalog) {
        let mut game = Game::from_shape(&plan.room);
        game.tunables = self.game.tunables;
        game.player.petals = self.game.player.petals.max(1);
        game.score = self.game.score;
        game.combo = self.game.combo;
        game.best_combo = self.game.best_combo;
        game.combo_timer = self.game.combo_timer;
        game.last_score_gain = self.game.last_score_gain;
        game.last_score_age = self.game.last_score_age;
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
        self.water = ponds(&plan.room);
        self.inlays = plan.room.inlays.clone();
        self.practice = false;
        self.refill = Default::default();
        self.run.depth = plan.depth;
        self.run.best_depth = self.run.best_depth.max(plan.depth);
        self.run.archways = plan.archways;
        self.run.is_warden = plan.is_warden;
        self.run.room_name = plan.room.name;
        self.run.dropped_shell = None;
        self.layout += 1;
    }

    /// Takes an archway's reward on the way to `next_depth`, growing the clip if that depth
    /// earns a shell. A new shell reward fills the new slot; with no new slot it replaces the
    /// oldest, which is returned with its slot so it can be dropped.
    fn equip_reward(
        &mut self,
        reward: &ArchReward,
        next_depth: u32,
        catalog: &Catalog,
    ) -> Option<(String, usize)> {
        let held = self.game.shells.len();
        self.set_clip_size(progression::clip_size(next_depth), catalog);
        let id = match reward {
            ArchReward::Shell(id) => id,
            ArchReward::Mod(id) => {
                self.game.add_mod(catalog, id);
                return None;
            }
        };
        let clip = self.game.shells.len();
        if clip > held {
            self.game.load_shell(held, catalog, id);
            return None;
        }
        let slot = self.run.next_replace_slot % clip;
        self.run.next_replace_slot = (slot + 1) % clip;
        let old = self.game.kits[slot].id.to_string();
        self.game.load_shell(slot, catalog, id);
        Some((old, slot))
    }

    fn save_run(&self) {
        if !self.run.save_enabled || self.run.is_warden {
            return;
        }
        persistence::save(&self.snapshot());
    }

    /// Everything needed to come back to this clearing.
    fn snapshot(&self) -> RunSave {
        RunSave {
            seed: self.run.seed,
            region: self.region,
            depth: self.run.depth,
            best_depth: self.run.best_depth,
            streak: self.run.streak,
            best_streak: self.run.best_streak,
            score: self.game.score,
            best_score: self.run.best_score.max(self.game.score),
            best_combo: self.run.best_combo.max(self.game.best_combo),
            petals: self
                .game
                .player
                .petals
                .clamp(1, self.game.player.max_petals),
            shells: self.game.kits.iter().map(|k| k.id.to_string()).collect(),
            mods: self.game.mods.iter().map(|k| k.id.to_string()).collect(),
            equipped: self.run.equipped.iter().cloned().collect(),
            risky: self.run.risky,
            next_replace: self.run.next_replace_slot,
        }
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
            inlays: Vec::new(),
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
        self.inlays = shape.inlays.clone();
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

    pub fn reset_run(&mut self, catalog: &Catalog) {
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
        game.best_combo = self.run.best_combo;
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        self.game = game;
        self.run.seed = random_seed();
        self.run.streak = 0;
        self.run.next_replace_slot = 0;
        self.run.equipped.clear();
        self.run.lost_fade = 0.0;
        self.run.phase = RunPhase::Playing;
        self.run.transition = TransitionPhase::None;
        self.open_first_clearing(catalog);
        self.show_chamber_banner(catalog);
        self.save_run();
    }

    fn transition_via(&mut self, index: usize, catalog: &Catalog) {
        let Some(arch) = self.run.archways.get(index).cloned() else {
            return;
        };
        let old_shell = self.equip_reward(&arch.reward, arch.next_depth, catalog);
        self.run.streak += 1;
        self.run.best_streak = self.run.best_streak.max(self.run.streak);
        let loadout = self.loadout();
        let plan = worldgen::generate(
            catalog,
            self.run.seed,
            arch.next_region,
            arch.next_depth,
            arch.risky,
            &loadout,
        );
        self.run.risky = arch.risky;
        self.apply_plan(plan, catalog);
        // A replaced shell is left right behind the new entrance, to be taken back.
        if let Some((id, slot)) = old_shell {
            self.run.dropped_shell = Some(DroppedShell {
                id,
                slot,
                pos: self.game.spawn() + Vec2::new(0.0, 2.0),
            });
        }
        self.show_chamber_banner(catalog);
        self.save_run();
    }

    fn check_archways(&mut self) {
        if !self.game.world.cleared
            || self.run.archways.is_empty()
            || self.run.transition != TransitionPhase::None
        {
            return;
        }
        let pos = self.game.player.pos;
        if let Some(index) = self
            .run
            .archways
            .iter()
            .position(|a| a.pos.distance(pos) <= ARCH_TRIGGER_RADIUS)
        {
            self.run.transition = TransitionPhase::Exiting {
                arch_index: index,
                timer: 0.0,
            };
        }
    }

    /// Skating over a popped shell takes it back, undoing the swap.
    fn check_dropped_shell(&mut self, catalog: &Catalog) {
        let player = self.game.player.pos;
        let Some(dropped) = self
            .run
            .dropped_shell
            .take_if(|dropped| dropped.pos.distance(player) <= 1.25)
        else {
            return;
        };
        self.game.load_shell(dropped.slot, catalog, &dropped.id);
        // It is the oldest again, so the next reward takes its place.
        self.run.next_replace_slot = dropped.slot;
        self.save_run();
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

/// A new seed on every call, from the randomness the standard library keys its hashers with.
pub fn random_seed() -> u64 {
    RandomState::new().hash_one(0u8)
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
    if session.run.banner_timer > 0.0 {
        session.run.banner_timer = (session.run.banner_timer - dt).max(0.0);
    }

    match session.run.phase {
        RunPhase::Title { clock } => {
            // Live animated title vista: skater gracefully carves a warm-up figure-8 loop
            // with orbiting shells and billowing scarf while the courtyard breathes around them.
            let next_c = clock + dt;
            session.run.phase = RunPhase::Title { clock: next_c };
            let move_dir = Vec2::new((next_c * 0.85).cos() * 0.62, (next_c * 1.7).sin() * 0.34);
            let aim = Some(move_dir.normalize_or(Vec2::NEG_Y));
            let game = &mut session.game;
            game.player.step(dt, move_dir, &game.arena);
            if let Some(a) = aim {
                game.player.aim = a;
            }
            game.time += dt;
            intent.take();
            return;
        }
        RunPhase::Launching { timer } => {
            let next_t = timer + dt;
            let launch = Input {
                move_dir: Vec2::NEG_Y,
                aim: Some(Vec2::NEG_Y),
                dash: timer == 0.0,
                ..Input::default()
            };
            session.game.step(&launch, dt, &mut events);
            out.write_batch(events.drain(..).map(SimEvent));
            intent.take();
            if next_t >= LAUNCH_SECS {
                session.run.phase = RunPhase::Playing;
                session.show_chamber_banner(&content.0);
            } else {
                session.run.phase = RunPhase::Launching { timer: next_t };
            }
            return;
        }
        RunPhase::Dying { timer } => {
            // Hold on the dramatic fallen screen until the player presses a key after lockout.
            let next_t = timer + dt;
            session.run.phase = RunPhase::Dying { timer: next_t };
            session.run.lost_fade = next_t;
            intent.take();
            return;
        }
        RunPhase::Playing => {}
    }

    // Hades-style seamless exit sweep -> chamber swap -> entrance glide.
    match session.run.transition {
        TransitionPhase::Exiting { arch_index, timer } => {
            let next_t = timer + dt;
            // Glide softly north into the archway as the wipe closes.
            let glide = Input {
                move_dir: Vec2::NEG_Y * 0.72,
                ..Input::default()
            };
            session.game.step(&glide, dt, &mut events);
            out.write_batch(events.drain(..).map(SimEvent));
            intent.take();
            if next_t >= EXIT_TRANSITION_SECS {
                session.transition_via(arch_index, &content.0);
                session.run.transition = TransitionPhase::Entering { timer: 0.0 };
            } else {
                session.run.transition = TransitionPhase::Exiting {
                    arch_index,
                    timer: next_t,
                };
            }
            return;
        }
        TransitionPhase::Entering { timer } => {
            let next_t = timer + dt;
            // Skate briskly forward through the south entrance archway as the curtain opens.
            if next_t >= ENTER_TRANSITION_SECS {
                session.run.transition = TransitionPhase::None;
            } else {
                session.run.transition = TransitionPhase::Entering { timer: next_t };
            }
            let input = Input {
                move_dir: Vec2::NEG_Y * 0.55,
                ..Input::default()
            };
            session.game.step(&input, dt, &mut events);
            out.write_batch(events.drain(..).map(SimEvent));
            intent.take();
            return;
        }
        TransitionPhase::None => {}
    }

    let input = match demo {
        Some(mut demo) => {
            demo.0 += 1;
            script::input(&session.game, demo.0 - 1)
        }
        None => intent.take(),
    };
    session.game.step(&input, dt, &mut events);
    session.run.best_score = session.run.best_score.max(session.game.score);
    session.run.best_combo = session.run.best_combo.max(session.game.best_combo);
    if events.contains(&Event::RunLost) {
        session.run.lost_fade = dt.max(0.01);
        session.run.phase = RunPhase::Dying { timer: 0.0 };
    }
    let cleared = events.contains(&Event::RoomCleared);
    if cleared {
        session.run.banner_title = "CHAMBER CLEARED".into();
        session.run.banner_sub = if session.run.archways.is_empty() {
            "+SPEED".into()
        } else {
            "GATES OPEN · +SPEED".into()
        };
        session.run.banner_timer = BANNER_SECS;
    }
    session.refill(dt, cleared, &content.0);
    session.check_dropped_shell(&content.0);
    session.check_archways();
    out.write_batch(events.drain(..).map(SimEvent));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sim::tuning::shell as shell_tune;

    use super::*;

    fn catalog() -> Catalog {
        Catalog::load(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/content"
        )))
        .expect("shipped content loads")
    }

    fn fresh(catalog: &Catalog) -> Session {
        let shape = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == DEFAULT_SHAPE)
            .expect("default shape");
        let mut session = Session::new(shape, catalog, FIXED_SEED);
        session.run.save_enabled = false;
        session
    }

    #[test]
    fn a_run_grows_from_one_shell_to_seven_and_starts_over_at_one() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        assert_eq!(session.game.shells.len(), 1);

        for depth in 1..=14 {
            session.transition_via(0, &catalog);
            assert_eq!(session.run.depth, depth);
            assert_eq!(
                session.game.shells.len(),
                progression::clip_size(depth),
                "depth {depth}"
            );
        }
        assert_eq!(session.game.shells.len(), shell_tune::MAX_CLIP);

        session.reset_run(&catalog);
        assert_eq!(session.run.depth, 0);
        assert_eq!(session.game.shells.len(), 1);
    }

    #[test]
    fn a_shell_reward_fills_a_new_slot_and_otherwise_replaces_the_oldest() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        let heavy = ArchReward::Shell("heavy_slug".into());
        let prism = ArchReward::Shell("prism_shell".into());

        let popped = session.equip_reward(&heavy, 1, &catalog);
        assert_eq!(popped, Some((STARTING_SHELL.to_string(), 0)));
        assert_eq!(session.game.shells.len(), 1);

        assert_eq!(session.equip_reward(&prism, 2, &catalog), None);
        let ids: Vec<&str> = session.game.kits.iter().map(|k| &*k.id).collect();
        assert_eq!(ids, ["heavy_slug", "prism_shell"]);
    }

    fn offered(session: &Session) -> Vec<String> {
        session
            .run
            .archways
            .iter()
            .filter_map(|a| match &a.reward {
                ArchReward::Shell(id) => Some(id.clone()),
                ArchReward::Mod(_) => None,
            })
            .collect()
    }

    #[test]
    fn doors_lead_with_shells_the_run_has_not_equipped() {
        let catalog = catalog();
        let shells = catalog.content.shells.len();
        let mut session = fresh(&catalog);
        // The chambers before the first Warden, whose doors all offer shells.
        for _ in 0..4 {
            let doors = offered(&session);
            let unique: BTreeSet<&String> = doors.iter().collect();
            assert_eq!(unique.len(), doors.len(), "{doors:?}");
            let fresh_shells = shells - session.run.equipped.len();
            let new = doors
                .iter()
                .filter(|id| !session.run.equipped.contains(*id))
                .count();
            assert_eq!(new, doors.len().min(fresh_shells), "{doors:?}");
            session.transition_via(0, &catalog);
        }
        assert_eq!(session.run.equipped.len(), 5);

        session.reset_run(&catalog);
        assert_eq!(
            session.run.equipped,
            BTreeSet::from([STARTING_SHELL.to_string()])
        );
    }

    #[test]
    fn every_new_run_gets_its_own_seed() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        let mut seeds = BTreeSet::from([session.run.seed]);
        for _ in 0..3 {
            session.reset_run(&catalog);
            seeds.insert(session.run.seed);
        }
        assert_eq!(seeds.len(), 4);
    }

    #[test]
    fn a_resumed_run_remembers_what_it_has_equipped() {
        let catalog = catalog();
        let tried = ["heavy_slug", "prism_shell", "tether_shell"];
        let save = RunSave {
            seed: 7,
            region: 0,
            depth: 3,
            best_depth: 3,
            streak: 3,
            best_streak: 3,
            score: 0,
            best_score: 0,
            best_combo: 0,
            petals: 3,
            shells: vec!["arc_shell".into(), STARTING_SHELL.into()],
            mods: Vec::new(),
            equipped: tried.map(String::from).to_vec(),
            risky: false,
            next_replace: 0,
        };
        let session = Session::resume(save, &catalog).expect("resumes");
        // Vortex is the one shell this run has never had.
        assert!(offered(&session).contains(&"vortex_shell".to_string()));
        assert_eq!(session.run.equipped.len(), 5);
    }

    fn clip(session: &Session) -> Vec<String> {
        session.game.kits.iter().map(|k| k.id.to_string()).collect()
    }

    #[test]
    fn taking_a_popped_shell_back_undoes_the_swap() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.transition_via(0, &catalog);
        session.transition_via(0, &catalog);
        let before = clip(&session);
        // The third chamber adds no slot, so its reward pushes a shell out.
        session.transition_via(0, &catalog);
        assert_ne!(clip(&session), before);
        let dropped = session.run.dropped_shell.clone().expect("one popped out");

        session.game.player.pos = dropped.pos;
        session.check_dropped_shell(&catalog);
        assert_eq!(clip(&session), before);
        assert!(session.run.dropped_shell.is_none());
        assert_eq!(session.run.next_replace_slot, dropped.slot);
    }

    #[test]
    fn a_resumed_risk_chamber_is_the_same_chamber() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        let risk = session
            .run
            .archways
            .iter()
            .position(|a| a.risky)
            .expect("a Risk door");
        session.transition_via(risk, &catalog);
        let bodies = |s: &Session| {
            s.game
                .world
                .bodies()
                .map(|b| (b.kind.to_string(), b.pos))
                .collect::<Vec<_>>()
        };

        let resumed = Session::resume(session.snapshot(), &catalog).expect("resumes");
        assert!(resumed.run.risky);
        assert_eq!(bodies(&resumed), bodies(&session));
        assert_eq!(offered(&resumed), offered(&session));
    }
}
